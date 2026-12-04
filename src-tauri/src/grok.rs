use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::models::{GrokProduct, GrokUsage, KeyStatus};
use crate::state::{guard, AppState, GrokState};

const BILLING: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const DEFAULT_ISSUER: &str = "https://auth.x.ai";
const DEFAULT_EXPIRES_IN: u64 = 21_600;
/// Treat access as expired this many seconds before JWT `exp` (CLI uses ~5 min).
const EXPIRY_MARGIN_SECS: u64 = 300;

pub(crate) const SESSION_HELP: &str = "Сессия или refresh Grok истекли. В терминале выполни grok login, затем в настройках — «Взять из grok login».";

static REFRESH_LOCK: Mutex<()> = Mutex::new(());

struct AuthEntry {
    map_key: String,
    access: String,
    refresh_token: Option<String>,
    issuer: String,
    client_id: String,
}

struct Refreshed {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

fn key_file(root: &Path) -> PathBuf {
    root.join("grok.key")
}

fn normalize(raw: &str) -> String {
    raw.trim().trim_start_matches("Bearer ").trim().to_string()
}

fn read_key(root: &Path) -> Option<String> {
    let key = std::fs::read_to_string(key_file(root)).ok()?;
    let key = normalize(&key);
    (!key.is_empty()).then_some(key)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|item| item.as_secs())
        .unwrap_or(0)
}

fn jwt_exp(key: &str) -> Option<u64> {
    let payload = key.split('.').nth(1)?;
    let mut padded = payload.replace('-', "+").replace('_', "/");
    while padded.len() % 4 != 0 {
        padded.push('=');
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(padded.as_bytes())
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("exp")?
        .as_u64()
        .or_else(|| value.get("exp")?.as_i64().map(|item| item as u64))
}

fn token_expired_at(key: &str, now: u64) -> bool {
    let Some(exp) = jwt_exp(key) else {
        return false;
    };
    now + EXPIRY_MARGIN_SECS >= exp
}

fn token_expired(key: &str) -> bool {
    token_expired_at(key, now_secs())
}

fn reject_expired(key: &str) -> Result<(), String> {
    if token_expired(key) {
        return Err(SESSION_HELP.into());
    }
    Ok(())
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

fn write_key(root: &Path, key: &str) -> Result<KeyStatus, String> {
    std::fs::write(key_file(root), key).map_err(|err| err.to_string())?;
    Ok(KeyStatus {
        saved: true,
        hint: hint(key),
    })
}

fn reject_wrong_kind(key: &str) -> Result<(), String> {
    if key.len() < 20 {
        return Err("Ключ слишком короткий".into());
    }
    if key.starts_with("xai-") {
        return Err(
            "Это ключ API xAI. Недельный процент им не читается. Нужен ключ входа после grok login."
                .into(),
        );
    }
    Ok(())
}

#[tauri::command]
pub fn grok_key_status(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::catalog::require(&state, "chat")?;
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn grok_key_save(state: State<'_, AppState>, key: String) -> Result<KeyStatus, String> {
    crate::catalog::require(&state, "chat")?;
    let key = normalize(&key);
    reject_wrong_kind(&key)?;
    reject_expired(&key)?;
    write_key(&state.root, &key)
}

#[tauri::command]
pub fn grok_key_clear(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::catalog::require(&state, "chat")?;
    let path = key_file(&state.root);
    if path.exists() {
        std::fs::remove_file(path).map_err(|err| err.to_string())?;
    }
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn grok_key_import(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    crate::catalog::require(&state, "chat")?;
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

const USAGE_CACHE_FOR: Duration = Duration::from_secs(90);

fn grok_refreshing() -> &'static AtomicBool {
    static FLAG: AtomicBool = AtomicBool::new(false);
    &FLAG
}

fn schedule_grok(app: AppHandle, root: PathBuf) {
    if !crate::catalog::enabled(&app, "chat") {
        return;
    }
    if grok_refreshing()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        if !crate::catalog::enabled(&app, "chat") {
            grok_refreshing().store(false, Ordering::SeqCst);
            return;
        }
        let result = fetch_usage(&root);
        grok_refreshing().store(false, Ordering::SeqCst);
        match result {
            Ok(usage) => {
                crate::debug::event(format!("grok {:.0}%", usage.used_percent));
                if let Some(state) = app.try_state::<GrokState>() {
                    *guard(&state.cache) = Some((Instant::now(), usage.clone()));
                }
                let _ = app.emit("grok-updated", &usage);
            }
            Err(err) => {
                crate::debug::event(format!("grok: {err}"));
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
    crate::catalog::require(&state, "chat")?;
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
    if !crate::catalog::enabled(app, "chat") {
        return None;
    }
    app.try_state::<GrokState>()
        .and_then(|state| guard(&state.cache).as_ref().map(|(_, usage)| usage.clone()))
}

fn auth_files() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(home) = std::env::var("GROK_HOME") {
        paths.push(PathBuf::from(home).join("auth.json"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        paths.push(PathBuf::from(home).join(".grok").join("auth.json"));
    }
    if let Ok(home) = std::env::var("HOME") {
        paths.push(PathBuf::from(home).join(".grok").join("auth.json"));
    }
    paths
}

fn load_auth_store() -> Result<(PathBuf, Value), String> {
    let mut saw_file = false;
    for path in auth_files() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        saw_file = true;
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if value.as_object().is_some() {
            return Ok((path, value));
        }
    }
    if saw_file {
        return Err(
            "Файл входа Grok есть, но ключ в нём не найден. Выполни grok login ещё раз.".into(),
        );
    }
    Err("Файл входа Grok не найден. В терминале выполни grok login, затем нажми ещё раз.".into())
}

fn write_auth_store(path: &Path, store: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(store).map_err(|err| err.to_string())?;
    write_atomic(path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|item| item.to_str())
        .unwrap_or("auth.json");
    let tmp = parent.join(format!(".{name}.tmp"));
    std::fs::write(&tmp, bytes).map_err(|err| err.to_string())?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        err.to_string()
    })
}

fn apply_refresh(store: &mut Value, map_key: &str, refreshed: &Refreshed) -> Result<(), String> {
    let entry = store
        .as_object_mut()
        .and_then(|object| object.get_mut(map_key))
        .and_then(|value| value.as_object_mut())
        .ok_or_else(|| "Запись входа Grok пропала во время обновления".to_string())?;
    entry.insert("key".into(), Value::String(refreshed.access_token.clone()));
    if let Some(token) = &refreshed.refresh_token {
        entry.insert("refresh_token".into(), Value::String(token.clone()));
    }
    let now = now_secs();
    entry.insert("create_time".into(), Value::String(unix_to_rfc3339(now)));
    entry.insert(
        "expires_at".into(),
        Value::String(unix_to_rfc3339(now.saturating_add(refreshed.expires_in))),
    );
    Ok(())
}

fn refresh_session(
    issuer: &str,
    client_id: &str,
    refresh_token: &str,
) -> Result<Refreshed, String> {
    if client_id.is_empty() {
        return Err(SESSION_HELP.into());
    }
    let url = format!("{}/oauth2/token", issuer.trim_end_matches('/'));
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| err.to_string())?;
    let body = format!(
        "grant_type=refresh_token&client_id={}&refresh_token={}",
        urlencoding::encode(client_id),
        urlencoding::encode(refresh_token)
    );
    let response = client
        .post(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|_| "Grok auth не ответил".to_string())?;
    let status = response.status();
    let value: Value = response
        .json()
        .map_err(|_| "Ответ Grok auth не читается".to_string())?;
    if !status.is_success() {
        return Err(SESSION_HELP.into());
    }
    parse_refresh_response(&value)
}

fn parse_refresh_response(value: &Value) -> Result<Refreshed, String> {
    let access_token = value
        .get("access_token")
        .and_then(|item| item.as_str())
        .map(normalize)
        .filter(|key| key.len() >= 20 && !key.starts_with("xai-"))
        .ok_or_else(|| SESSION_HELP.to_string())?;
    let refresh_token = value
        .get("refresh_token")
        .and_then(|item| item.as_str())
        .map(|item| item.to_string())
        .filter(|item| !item.is_empty());
    let expires_in = value
        .get("expires_in")
        .and_then(|item| {
            item.as_u64()
                .or_else(|| item.as_i64().map(|n| n as u64))
                .or_else(|| item.as_str().and_then(|s| s.parse().ok()))
        })
        .unwrap_or(DEFAULT_EXPIRES_IN);
    Ok(Refreshed {
        access_token,
        refresh_token,
        expires_in,
    })
}

fn pick_auth_entry(store: &Value) -> Option<(String, AuthEntry)> {
    if let Some(entry) = parse_flat_entry(store) {
        if !token_expired(&entry.access) {
            return Some((entry.map_key.clone(), entry));
        }
    }
    let object = store.as_object()?;
    let mut best: Option<(bool, bool, String, AuthEntry)> = None;
    for (map_key, child) in object {
        let Some(entry) = parse_nested_entry(map_key, child) else {
            continue;
        };
        let dead = token_expired(&entry.access);
        let has_refresh = entry
            .refresh_token
            .as_ref()
            .map(|item| !item.is_empty())
            .unwrap_or(false);
        if dead && !has_refresh {
            continue;
        }
        let stamp = child
            .get("expires_at")
            .or_else(|| child.get("create_time"))
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string();
        let replace = match &best {
            Some((prev_dead, prev_refresh, prev_stamp, _)) => {
                if dead != *prev_dead {
                    !dead
                } else if dead {
                    match (has_refresh, *prev_refresh) {
                        (true, false) => true,
                        (false, true) => false,
                        _ => stamp.as_str() > prev_stamp.as_str(),
                    }
                } else {
                    stamp.as_str() > prev_stamp.as_str()
                }
            }
            None => true,
        };
        if replace {
            best = Some((dead, has_refresh, stamp, entry));
        }
    }
    best.map(|(_, _, _, entry)| (entry.map_key.clone(), entry))
}

fn parse_flat_entry(value: &Value) -> Option<AuthEntry> {
    let access = token_fields(value)?;
    Some(AuthEntry {
        map_key: String::new(),
        access,
        refresh_token: value
            .get("refresh_token")
            .and_then(|item| item.as_str())
            .map(|item| item.to_string()),
        issuer: value
            .get("oidc_issuer")
            .and_then(|item| item.as_str())
            .unwrap_or(DEFAULT_ISSUER)
            .to_string(),
        client_id: value
            .get("oidc_client_id")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

fn parse_nested_entry(map_key: &str, value: &Value) -> Option<AuthEntry> {
    let access = token_fields(value)?;
    let client_id = value
        .get("oidc_client_id")
        .and_then(|item| item.as_str())
        .map(|item| item.to_string())
        .or_else(|| {
            map_key
                .split("::")
                .nth(1)
                .map(|item| item.to_string())
                .filter(|item| !item.is_empty())
        })
        .unwrap_or_default();
    Some(AuthEntry {
        map_key: map_key.to_string(),
        access,
        refresh_token: value
            .get("refresh_token")
            .and_then(|item| item.as_str())
            .map(|item| item.to_string()),
        issuer: value
            .get("oidc_issuer")
            .and_then(|item| item.as_str())
            .unwrap_or(DEFAULT_ISSUER)
            .to_string(),
        client_id,
    })
}

fn token_fields(value: &Value) -> Option<String> {
    for name in ["access_token", "accessToken", "token", "key"] {
        if let Some(key) = value.get(name).and_then(|item| item.as_str()) {
            let key = normalize(key);
            if key.len() >= 20 && !key.starts_with("xai-") {
                return Some(key);
            }
        }
    }
    None
}

fn unix_to_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant civil_from_days (days since Unix epoch).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::{
        apply_refresh, jwt_exp, parse_refresh_response, pick_auth_entry, token_expired,
        token_expired_at, unix_to_rfc3339, write_atomic, write_auth_store, Refreshed,
        EXPIRY_MARGIN_SECS,
    };
    use serde_json::Value;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn token_from(value: &Value) -> Option<String> {
        pick_auth_entry(value).map(|(_, entry)| entry.access)
    }

    #[test]
    fn reads_nested_session_key() {
        let value = serde_json::json!({
            "https://auth.x.ai::client": {
                "key": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.payload.signature",
                "refresh_token": "refresh-token-must-not-be-selected-here",
                "expires_at": "2026-11-24T00:00:00Z"
            }
        });
        let key = token_from(&value).expect("session key");
        assert!(key.starts_with("eyJ"));
    }

    #[test]
    fn prefers_later_session() {
        let value = serde_json::json!({
            "old": {
                "key": "old-session-token-aaaaaaaaaaaa",
                "expires_at": "2026-01-01T00:00:00Z"
            },
            "new": {
                "key": "new-session-token-bbbbbbbbbbbb",
                "expires_at": "2026-12-01T00:00:00Z"
            }
        });
        assert_eq!(
            token_from(&value).as_deref(),
            Some("new-session-token-bbbbbbbbbbbb")
        );
    }

    #[test]
    fn still_reads_flat_access_token() {
        let value = serde_json::json!({
            "access_token": "flat-access-token-0123456789"
        });
        assert_eq!(
            token_from(&value).as_deref(),
            Some("flat-access-token-0123456789")
        );
    }

    #[test]
    fn jwt_exp_reads_claim() {
        // header.payload.sig — payload {"exp":1893456000}
        let key = "eyJhbGciOiJub25lIn0.eyJleHAiOjE4OTM0NTYwMDB9.sig";
        assert_eq!(jwt_exp(key), Some(1_893_456_000));
        assert!(!token_expired(key));
    }

    #[test]
    fn prefers_live_session_over_newer_expired() {
        let live = "eyJhbGciOiJub25lIn0.eyJleHAiOjE4OTM0NTYwMDB9.sig";
        let dead = "eyJhbGciOiJub25lIn0.eyJleHAiOjE2MDAwMDAwMDB9.sig";
        let value = serde_json::json!({
            "old": {
                "key": live,
                "expires_at": "2026-01-01T00:00:00Z"
            },
            "new": {
                "key": dead,
                "expires_at": "2099-01-01T00:00:00Z",
                "refresh_token": "rt-new"
            }
        });
        assert_eq!(token_from(&value).as_deref(), Some(live));
    }

    #[test]
    fn picks_dead_entry_with_refresh() {
        let dead = "eyJhbGciOiJub25lIn0.eyJleHAiOjE2MDAwMDAwMDB9.sig";
        let value = serde_json::json!({
            "https://auth.x.ai::b1a00492-073a-47ea-816f-4c329264a828": {
                "key": dead,
                "refresh_token": "rt-alive",
                "oidc_issuer": "https://auth.x.ai",
                "oidc_client_id": "b1a00492-073a-47ea-816f-4c329264a828",
                "expires_at": "2020-01-01T00:00:00Z"
            }
        });
        let (map_key, entry) = pick_auth_entry(&value).expect("entry");
        assert!(map_key.contains("auth.x.ai"));
        assert_eq!(entry.refresh_token.as_deref(), Some("rt-alive"));
        assert_eq!(entry.client_id, "b1a00492-073a-47ea-816f-4c329264a828");
        assert!(token_expired(&entry.access));
    }

    #[test]
    fn expiry_margin_five_minutes() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let exp = now + EXPIRY_MARGIN_SECS - 1;
        let payload = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            format!(r#"{{"exp":{exp}}}"#),
        );
        let key = format!("eyJhbGciOiJub25lIn0.{payload}.sig");
        assert!(token_expired_at(&key, now));
        let exp_ok = now + EXPIRY_MARGIN_SECS + 60;
        let payload_ok = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            format!(r#"{{"exp":{exp_ok}}}"#),
        );
        let key_ok = format!("eyJhbGciOiJub25lIn0.{payload_ok}.sig");
        assert!(!token_expired_at(&key_ok, now));
    }

    #[test]
    fn parses_refresh_response_json() {
        let value = serde_json::json!({
            "access_token": "new-access-token-0123456789abcdef",
            "refresh_token": "rotated-refresh",
            "expires_in": 21600
        });
        let refreshed = parse_refresh_response(&value).expect("refresh");
        assert_eq!(refreshed.access_token, "new-access-token-0123456789abcdef");
        assert_eq!(refreshed.refresh_token.as_deref(), Some("rotated-refresh"));
        assert_eq!(refreshed.expires_in, 21_600);
    }

    #[test]
    fn parses_refresh_response_default_expires() {
        let value = serde_json::json!({
            "access_token": "new-access-token-0123456789abcdef"
        });
        let refreshed = parse_refresh_response(&value).expect("refresh");
        assert!(refreshed.refresh_token.is_none());
        assert_eq!(refreshed.expires_in, 21_600);
    }

    #[test]
    fn rewrites_auth_json_entry() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-grok-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("auth.json");
        let map_key = "https://auth.x.ai::client-id";
        let mut store = serde_json::json!({
            map_key: {
                "key": "old-access-token-aaaaaaaaaaaa",
                "refresh_token": "old-refresh",
                "oidc_issuer": "https://auth.x.ai",
                "oidc_client_id": "client-id",
                "expires_at": "2020-01-01T00:00:00Z"
            }
        });
        let refreshed = Refreshed {
            access_token: "new-access-token-bbbbbbbbbbbb".into(),
            refresh_token: Some("new-refresh".into()),
            expires_in: 21_600,
        };
        apply_refresh(&mut store, map_key, &refreshed).unwrap();
        write_auth_store(&path, &store).unwrap();
        let loaded: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let entry = loaded.get(map_key).unwrap();
        assert_eq!(
            entry.get("key").and_then(|v| v.as_str()),
            Some("new-access-token-bbbbbbbbbbbb")
        );
        assert_eq!(
            entry.get("refresh_token").and_then(|v| v.as_str()),
            Some("new-refresh")
        );
        assert!(entry.get("expires_at").and_then(|v| v.as_str()).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_file() {
        let dir = std::env::temp_dir().join(format!(
            "lumen-atomic-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("auth.json");
        write_atomic(&path, b"{\"a\":1}").unwrap();
        write_atomic(&path, b"{\"a\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unix_rfc3339_epoch() {
        assert_eq!(unix_to_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(unix_to_rfc3339(1_795_468_587), "2026-11-23T21:16:27Z");
    }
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
