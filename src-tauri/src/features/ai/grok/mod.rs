mod auth;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::models::{GrokProduct, GrokUsage, KeyStatus};
use crate::core::secrets::{protect_string, unprotect_string};
use crate::core::state::{guard, AppState, GrokState};

use auth::{
    apply_refresh, load_auth_store, normalize, pick_auth_entry, refresh_session, reject_expired,
    reject_wrong_kind, token_expired, write_auth_store,
};

const BILLING: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const USAGE_CACHE_FOR: Duration = Duration::from_secs(90);

pub(crate) const SESSION_HELP: &str = "Сессия или refresh Grok истекли. В терминале выполни grok login, затем в настройках — «Взять из grok login».";

static REFRESH_LOCK: Mutex<()> = Mutex::new(());

fn key_file(root: &Path) -> PathBuf {
    root.join("grok.key")
}

fn read_key(root: &Path) -> Option<String> {
    let stored = std::fs::read_to_string(key_file(root)).ok()?;
    let plain = unprotect_string(stored.trim()).ok()?;
    let key = normalize(&plain);
    (!key.is_empty()).then_some(key)
}

fn write_key(root: &Path, key: &str) -> Result<KeyStatus, String> {
    let protected = protect_string(key)?;
    std::fs::write(key_file(root), protected).map_err(|err| err.to_string())?;
    Ok(KeyStatus {
        saved: true,
        hint: hint(key),
    })
}

fn hint(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("••••{tail}")
}

fn status_of(root: &Path) -> KeyStatus {
    match read_key(root) {
        Some(key) => KeyStatus {
            saved: true,
            hint: hint(&key),
        },
        None => KeyStatus {
            saved: false,
            hint: String::new(),
        },
    }
}

/// Saved session key; imports from `grok login` and OAuth-refreshes when needed.
pub(crate) fn ensure_session_key(root: &Path) -> Result<String, String> {
    if let Some(key) = read_key(root) {
        if !token_expired(&key) {
            return Ok(key);
        }
    }
    resolve_from_auth(root, false)
}

/// Force OAuth refresh (or re-read auth if CLI already rotated). Used after 401.
pub(crate) fn force_refresh_session(root: &Path) -> Result<String, String> {
    resolve_from_auth(root, true)
}

fn resolve_from_auth(root: &Path, force_refresh: bool) -> Result<String, String> {
    let _lock = REFRESH_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if !force_refresh {
        if let Some(key) = read_key(root) {
            if !token_expired(&key) {
                return Ok(key);
            }
        }
    }

    let (path, mut store) = match load_auth_store() {
        Ok(pair) => pair,
        Err(err) => {
            return if read_key(root).is_some() {
                Err(SESSION_HELP.into())
            } else {
                Err(err)
            };
        }
    };

    let Some((map_key, entry)) = pick_auth_entry(&store) else {
        return Err(
            "Файл входа Grok есть, но ключ в нём не найден. Выполни grok login ещё раз.".into(),
        );
    };

    if !force_refresh && !token_expired(&entry.access) {
        reject_wrong_kind(&entry.access)?;
        write_key(root, &entry.access)?;
        return Ok(entry.access);
    }

    let refresh = entry
        .refresh_token
        .clone()
        .filter(|item| !item.is_empty())
        .ok_or_else(|| SESSION_HELP.to_string())?;

    match refresh_session(&entry.issuer, &entry.client_id, &refresh) {
        Ok(refreshed) => {
            apply_refresh(&mut store, &map_key, &refreshed)?;
            write_auth_store(&path, &store)?;
            reject_wrong_kind(&refreshed.access_token)?;
            write_key(root, &refreshed.access_token)?;
            Ok(refreshed.access_token)
        }
        Err(_) => recover_after_refresh_race(root, &refresh),
    }
}

fn recover_after_refresh_race(root: &Path, spent_refresh: &str) -> Result<String, String> {
    let Ok((path, mut store)) = load_auth_store() else {
        return Err(SESSION_HELP.into());
    };
    let Some((map_key, entry)) = pick_auth_entry(&store) else {
        return Err(SESSION_HELP.into());
    };
    if !token_expired(&entry.access) {
        reject_wrong_kind(&entry.access)?;
        write_key(root, &entry.access)?;
        return Ok(entry.access);
    }
    let Some(refresh) = entry
        .refresh_token
        .filter(|item| !item.is_empty() && item != spent_refresh)
    else {
        return Err(SESSION_HELP.into());
    };
    let refreshed = refresh_session(&entry.issuer, &entry.client_id, &refresh)?;
    apply_refresh(&mut store, &map_key, &refreshed)?;
    write_auth_store(&path, &store)?;
    reject_wrong_kind(&refreshed.access_token)?;
    write_key(root, &refreshed.access_token)?;
    Ok(refreshed.access_token)
}

#[tauri::command]
pub fn grok_key_status(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::core::catalog::require(&state, "chat")?;
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn grok_key_save(state: State<'_, AppState>, key: String) -> Result<KeyStatus, String> {
    crate::core::catalog::require(&state, "chat")?;
    let key = normalize(&key);
    reject_wrong_kind(&key)?;
    reject_expired(&key)?;
    write_key(&state.root, &key)
}

#[tauri::command]
pub fn grok_key_clear(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::core::catalog::require(&state, "chat")?;
    let path = key_file(&state.root);
    if path.exists() {
        std::fs::remove_file(path).map_err(|err| err.to_string())?;
    }
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn grok_key_import(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::core::catalog::require(&state, "chat")?;
    // Pull from auth.json (refresh if access is dead) even when local grok.key still looks fine.
    let _lock = REFRESH_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (path, mut store) = load_auth_store()?;
    let Some((map_key, entry)) = pick_auth_entry(&store) else {
        return Err(
            "Файл входа Grok есть, но ключ в нём не найден. Выполни grok login ещё раз.".into(),
        );
    };
    if !token_expired(&entry.access) {
        reject_wrong_kind(&entry.access)?;
        return write_key(&state.root, &entry.access);
    }
    let refresh = entry
        .refresh_token
        .clone()
        .filter(|item| !item.is_empty())
        .ok_or_else(|| SESSION_HELP.to_string())?;
    match refresh_session(&entry.issuer, &entry.client_id, &refresh) {
        Ok(refreshed) => {
            apply_refresh(&mut store, &map_key, &refreshed)?;
            write_auth_store(&path, &store)?;
            reject_wrong_kind(&refreshed.access_token)?;
            write_key(&state.root, &refreshed.access_token)
        }
        Err(_) => {
            drop(_lock);
            let key = recover_after_refresh_race(&state.root, &refresh)?;
            Ok(KeyStatus {
                saved: true,
                hint: hint(&key),
            })
        }
    }
}

pub(crate) fn fetch_usage(root: &Path) -> Result<GrokUsage, String> {
    let mut key = ensure_session_key(root)?;
    for attempt in 0..2 {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|err| err.to_string())?;
        let response = client
            .get(BILLING)
            .header("Authorization", format!("Bearer {key}"))
            .header("X-XAI-Token-Auth", "xai-grok-cli")
            .header("Accept", "application/json")
            .send()
            .map_err(|_| "Grok не ответил по лимиту".to_string())?;
        let status = response.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            if attempt == 0 {
                key = force_refresh_session(root)?;
                continue;
            }
            return Err(SESSION_HELP.into());
        }
        if !status.is_success() {
            return Err(format!("Grok не отдал лимит ({})", status.as_u16()));
        }
        let value: Value = response
            .json()
            .map_err(|_| "Ответ с лимитом не читается".to_string())?;
        return parse_usage(&value).ok_or("В ответе нет процента недельного лимита".into());
    }
    Err(SESSION_HELP.into())
}

fn grok_refreshing() -> &'static AtomicBool {
    static FLAG: AtomicBool = AtomicBool::new(false);
    &FLAG
}

fn schedule_grok(app: AppHandle, root: PathBuf) {
    if !crate::core::catalog::enabled(&app, "chat") {
        return;
    }
    if grok_refreshing()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        if !crate::core::catalog::enabled(&app, "chat") {
            grok_refreshing().store(false, Ordering::SeqCst);
            return;
        }
        let result = fetch_usage(&root);
        grok_refreshing().store(false, Ordering::SeqCst);
        match result {
            Ok(usage) => {
                crate::core::debug::event(format!("grok {:.0}%", usage.used_percent));
                if let Some(state) = app.try_state::<GrokState>() {
                    *guard(&state.cache) = Some((Instant::now(), usage.clone()));
                }
                let _ = app.emit("grok-updated", &usage);
            }
            Err(err) => {
                crate::core::debug::event(format!("grok: {err}"));
                let _ = app.emit("grok-error", err);
            }
        }
    });
}

#[tauri::command]
pub fn grok_usage(
    app: AppHandle,
    state: State<'_, AppState>,
    grok: State<'_, GrokState>,
    force: Option<bool>,
) -> Result<GrokUsage, String> {
    crate::core::catalog::require(&state, "chat")?;
    let force = force.unwrap_or(false);
    let cached = guard(&grok.cache).clone();
    let fresh = cached
        .as_ref()
        .is_some_and(|(at, _)| !force && at.elapsed() < USAGE_CACHE_FOR);
    if !fresh {
        schedule_grok(app, state.root.clone());
    }
    if let Some((_, usage)) = cached {
        return Ok(usage);
    }
    Err("limit-pending".into())
}

#[tauri::command]
pub fn grok_snapshot(app: AppHandle) -> Option<GrokUsage> {
    snapshot(&app)
}

/// Panel port: nothing when chat is off or the usage cache is empty.
pub fn snapshot(app: &AppHandle) -> Option<GrokUsage> {
    if !crate::core::catalog::enabled(app, "chat") {
        return None;
    }
    app.try_state::<GrokState>()
        .and_then(|state| guard(&state.cache).as_ref().map(|(_, usage)| usage.clone()))
}

fn parse_usage(value: &Value) -> Option<GrokUsage> {
    let config = value.get("config").unwrap_or(value);
    let used_percent = number(config.get("creditUsagePercent")?)?;
    let period_end = config
        .pointer("/currentPeriod/end")
        .or_else(|| config.get("billingPeriodEnd"))
        .and_then(|item| item.as_str())
        .map(|item| item.to_string());
    let products = config
        .get("productUsage")
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.get("product").and_then(|part| part.as_str())?;
                    Some(GrokProduct {
                        name: name.to_string(),
                        percent: item.get("usagePercent").and_then(number),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(GrokUsage {
        used_percent,
        period_end,
        products,
        extra_usd: config.get("onDemandUsed").and_then(money_usd),
        extra_cap_usd: config.get("onDemandCap").and_then(money_usd),
        credit_usd: config.get("prepaidBalance").and_then(money_usd),
    })
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|item| item as f64))
        .or_else(|| value.as_str().and_then(|item| item.parse().ok()))
}

fn money_usd(value: &Value) -> Option<f64> {
    let raw = value.get("val").unwrap_or(value);
    number(raw).map(|cents| cents / 100.0)
}

#[cfg(test)]
mod tests {
    use super::{key_file, read_key, write_key};

    #[test]
    fn key_roundtrip_uses_dpapi() {
        let root = std::env::temp_dir().join(format!("lumen-grok-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let token = "eyJhbGciOiJub25lIn0.eyJleHAiOjE4OTM0NTYwMDB9.sig";
        write_key(&root, token).unwrap();
        let raw = std::fs::read_to_string(key_file(&root)).unwrap();
        assert!(raw.starts_with("dpapi:"));
        assert_eq!(read_key(&root).as_deref(), Some(token));
        let _ = std::fs::remove_dir_all(&root);
    }
}
