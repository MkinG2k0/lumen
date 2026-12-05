use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use rusqlite::{Connection, OpenFlags};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::models::CursorStatus;
use crate::core::state::{guard, AppState, CursorState};

const FRESH_FOR: Duration = Duration::from_secs(45);

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

fn state_db() -> Option<std::path::PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let path = std::path::PathBuf::from(appdata)
        .join("Cursor")
        .join("User")
        .join("globalStorage")
        .join("state.vscdb");
    path.exists().then_some(path)
}

fn open_db(path: &std::path::Path) -> Result<Connection, String> {
    let uri = format!(
        "file:///{}?mode=ro&immutable=1",
        path.to_string_lossy().replace('\\', "/")
    );
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|err| err.to_string())
}

fn read_key(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM ItemTable WHERE key = ?1",
        [key],
        |row| match row.get::<_, String>(0) {
            Ok(value) => Ok(value),
            Err(_) => {
                let bytes = row.get::<_, Vec<u8>>(0).unwrap_or_default();
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            }
        },
    )
    .ok()
    .map(|value| value.trim_matches('"').trim().to_string())
    .filter(|value| !value.is_empty())
}

fn user_from_token(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let sub = value.get("sub")?.as_str()?;
    Some(sub.rsplit('|').next().unwrap_or(sub).to_string())
}

fn processes() -> (bool, u32, u64) {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let mut count = 0u32;
    let mut memory = 0u64;
    for process in system.processes().values() {
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        if name == "cursor.exe" {
            count += 1;
            memory = memory.saturating_add(process.memory());
        }
    }
    (count > 0, count, memory / 1024 / 1024)
}

fn apply_usage(status: &mut CursorStatus, value: &serde_json::Value) {
    if let Some(plan) = value.get("membershipType").and_then(|item| item.as_str()) {
        status.plan = Some(plan.to_string());
    }
    status.unlimited = value.get("isUnlimited").and_then(|item| item.as_bool());
    status.cycle_end = value
        .get("billingCycleEnd")
        .and_then(|item| item.as_str())
        .map(|item| item.to_string());
    if let Some(plan) = value.pointer("/individualUsage/plan") {
        status.auto_percent = plan.get("autoPercentUsed").and_then(|item| item.as_f64());
        status.api_percent = plan.get("apiPercentUsed").and_then(|item| item.as_f64());
        status.total_percent = plan.get("totalPercentUsed").and_then(|item| item.as_f64());
    }
    if let Some(on_demand) = value.pointer("/individualUsage/onDemand") {
        let enabled = on_demand.get("enabled").and_then(|item| item.as_bool());
        status.on_demand = Some(match enabled {
            Some(true) => "включён".into(),
            Some(false) => "выключен".into(),
            None => "нет данных".into(),
        });
    }
}

fn fetch_usage(token: &str, status: &mut CursorStatus) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|err| err.to_string())?;
    if let Some(user) = user_from_token(token) {
        let raw = format!("{user}::{token}");
        let cookie = urlencoding::encode(&raw).into_owned();
        let response = client
            .get("https://cursor.com/api/usage-summary")
            .header("Cookie", format!("WorkosCursorSessionToken={cookie}"))
            .header("Origin", "https://cursor.com")
            .header("Referer", "https://cursor.com/dashboard")
            .header("User-Agent", UA)
            .header("Accept", "application/json, text/plain, */*")
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .map_err(|_| "Cursor не ответил по расходу периода".to_string())?;
        if response.status().is_success() {
            let value: serde_json::Value = response
                .json()
                .map_err(|_| "Ответ с расходом не читается".to_string())?;
            apply_usage(status, &value);
            if status.total_percent.is_some() || status.auto_percent.is_some() {
                status.note = "Расход текущего периода из учётной записи Cursor на этом компьютере. Ход отдельной задачи агента сюда не приходит.".into();
                return Ok(());
            }
        }
    }
    let response = client
        .get("https://api2.cursor.sh/auth/full_stripe_profile")
        .header("Authorization", format!("Bearer {token}"))
        .header("User-Agent", UA)
        .send()
        .map_err(|_| "Cursor не ответил по плану".to_string())?;
    if !response.status().is_success() {
        return Err("Сессия Cursor не подтвердила расход. План ниже — из локальной записи.".into());
    }
    let value: serde_json::Value = response
        .json()
        .map_err(|_| "Профиль плана не читается".to_string())?;
    if let Some(plan) = value.get("membershipType").and_then(|item| item.as_str()) {
        status.plan = Some(plan.to_string());
    }
    if let Some(subscription) = value
        .get("subscriptionStatus")
        .and_then(|item| item.as_str())
    {
        status.subscription = Some(subscription.to_string());
    }
    status.note = "План подтверждён. Проценты периода в этом ответе не пришли. Ход отдельной задачи агента Cursor наружу не отдаёт.".into();
    Ok(())
}

fn refreshing() -> &'static AtomicBool {
    static FLAG: AtomicBool = AtomicBool::new(false);
    &FLAG
}

fn compute_status() -> CursorStatus {
    let (running, process_count, memory_mb) = processes();
    let mut status = CursorStatus {
        running,
        process_count,
        memory_mb,
        plan: None,
        subscription: None,
        auto_percent: None,
        api_percent: None,
        total_percent: None,
        unlimited: None,
        cycle_end: None,
        on_demand: None,
        note: "Локальная сессия Cursor не найдена.".into(),
    };
    if let Some(path) = state_db() {
        if let Ok(conn) = open_db(&path) {
            status.plan = read_key(&conn, "cursorAuth/stripeMembershipType");
            status.subscription = read_key(&conn, "cursorAuth/stripeSubscriptionStatus");
            if let Some(token) = read_key(&conn, "cursorAuth/accessToken") {
                if let Err(err) = fetch_usage(&token, &mut status) {
                    status.note = err;
                }
            } else if status.plan.is_some() {
                status.note = "План прочитан локально. Токена сессии нет, поэтому расход периода не запросить.".into();
            }
        }
    }
    if status.plan.is_none() && !status.running {
        status.note = "Cursor не запущен, и локальная сессия не прочиталась.".into();
    }
    status
}

fn schedule_refresh(app: AppHandle) {
    if !crate::core::catalog::enabled(&app, "cursor") {
        return;
    }
    if refreshing()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        if !crate::core::catalog::enabled(&app, "cursor") {
            refreshing().store(false, Ordering::SeqCst);
            return;
        }
        let status = compute_status();
        crate::core::debug::event(format!(
            "cursor {} proc={} total={}",
            if status.running { "запущен" } else { "нет" },
            status.process_count,
            status
                .total_percent
                .map(|pct| format!("{pct:.0}%"))
                .unwrap_or_else(|| "—".into())
        ));
        if let Some(state) = app.try_state::<CursorState>() {
            *guard(&state.cache) = Some((Instant::now(), status.clone()));
        }
        refreshing().store(false, Ordering::SeqCst);
        let _ = app.emit("cursor-updated", &status);
    });
}

/// Fresh cache → instant. Stale/force → return last snapshot and refresh in background.
#[tauri::command]
pub fn cursor_status(
    app: AppHandle,
    state: State<'_, AppState>,
    cursor: State<'_, CursorState>,
    force: Option<bool>,
) -> Result<CursorStatus, String> {
    crate::core::catalog::require(&state, "cursor")?;
    let force = force.unwrap_or(false);
    let cached = guard(&cursor.cache)
        .as_ref()
        .map(|(at, status)| (at.elapsed(), status.clone()));

    if let Some((age, status)) = cached {
        if force || age >= FRESH_FOR {
            schedule_refresh(app);
        }
        return Ok(status);
    }

    schedule_refresh(app);
    Ok(CursorStatus {
        running: false,
        process_count: 0,
        memory_mb: 0,
        plan: None,
        subscription: None,
        auto_percent: None,
        api_percent: None,
        total_percent: None,
        unlimited: None,
        cycle_end: None,
        on_demand: None,
        note: String::new(),
    })
}

#[tauri::command]
pub fn cursor_snapshot(app: AppHandle) -> Option<CursorStatus> {
    snapshot(&app)
}

/// Panel port: nothing when Cursor is off or the cache is empty.
pub fn snapshot(app: &AppHandle) -> Option<CursorStatus> {
    if !crate::core::catalog::enabled(app, "cursor") {
        return None;
    }
    app.try_state::<CursorState>().and_then(|state| {
        guard(&state.cache)
            .as_ref()
            .map(|(_, status)| status.clone())
    })
}

#[cfg(test)]
mod tests {
    use base64::Engine;

    use super::{apply_usage, user_from_token};
    use crate::core::models::CursorStatus;

    fn token(payload: &str) -> String {
        let body = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
        format!("hdr.{body}.sig")
    }

    #[test]
    fn user_id_is_the_tail_of_sub() {
        let raw = token(r#"{"sub":"user_01|abc"}"#);
        assert_eq!(user_from_token(&raw).as_deref(), Some("abc"));
        assert!(user_from_token("not-a-jwt").is_none());
    }

    #[test]
    fn usage_json_fills_percents_and_on_demand() {
        let mut status = CursorStatus {
            running: true,
            process_count: 1,
            memory_mb: 10,
            plan: None,
            subscription: None,
            auto_percent: None,
            api_percent: None,
            total_percent: None,
            unlimited: None,
            cycle_end: None,
            on_demand: None,
            note: String::new(),
        };
        let value = serde_json::json!({
            "membershipType": "pro",
            "isUnlimited": false,
            "billingCycleEnd": "2026-12-01",
            "individualUsage": {
                "plan": { "autoPercentUsed": 12.5, "apiPercentUsed": 3.0, "totalPercentUsed": 40.0 },
                "onDemand": { "enabled": false }
            }
        });
        apply_usage(&mut status, &value);
        assert_eq!(status.plan.as_deref(), Some("pro"));
        assert_eq!(status.unlimited, Some(false));
        assert_eq!(status.cycle_end.as_deref(), Some("2026-12-01"));
        assert_eq!(status.auto_percent, Some(12.5));
        assert_eq!(status.total_percent, Some(40.0));
        assert_eq!(status.on_demand.as_deref(), Some("выключен"));
    }
}
