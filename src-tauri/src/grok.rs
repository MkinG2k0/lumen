use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::State;

use crate::models::{GrokProduct, GrokUsage, KeyStatus};
use crate::state::{guard, AppState};

const BILLING: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";

fn key_file(root: &Path) -> PathBuf {
    root.join("grok.key")
}

fn normalize(raw: &str) -> String {
    raw.trim().trim_start_matches("Bearer ").trim().to_string()
}

pub(crate) fn session_key(root: &Path) -> Option<String> {
    read_key(root)
}

fn read_key(root: &Path) -> Option<String> {
    let key = std::fs::read_to_string(key_file(root)).ok()?;
    let key = normalize(&key);
    (!key.is_empty()).then_some(key)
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
pub fn grok_key_status(state: State<'_, AppState>) -> KeyStatus {
    status_of(&state.root)
}

#[tauri::command]
pub fn grok_key_save(state: State<'_, AppState>, key: String) -> Result<KeyStatus, String> {
    let key = normalize(&key);
    reject_wrong_kind(&key)?;
    write_key(&state.root, &key)
}

#[tauri::command]
pub fn grok_key_clear(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    let path = key_file(&state.root);
    if path.exists() {
        std::fs::remove_file(path).map_err(|err| err.to_string())?;
    }
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn grok_key_import(state: State<'_, AppState>) -> Result<KeyStatus, String> {
    let key = import_login_key()?;
    reject_wrong_kind(&key)?;
    write_key(&state.root, &key)
}

pub(crate) fn fetch_usage(root: &Path) -> Result<GrokUsage, String> {
    let key = read_key(root).ok_or("Ключ Grok не задан")?;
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
        return Err("Ключ не принят. Войди снова через grok login и подставь ключ заново.".into());
    }
    if !status.is_success() {
        return Err(format!("Grok не отдал лимит ({})", status.as_u16()));
    }
    let value: Value = response
        .json()
        .map_err(|_| "Ответ с лимитом не читается".to_string())?;
    parse_usage(&value).ok_or("В ответе нет процента недельного лимита".into())
}

#[tauri::command]
pub fn grok_usage(state: State<'_, AppState>) -> Result<GrokUsage, String> {
    let usage = fetch_usage(&state.root)?;
    *guard(&state.grok_cache) = Some((Instant::now(), usage.clone()));
    Ok(usage)
}

fn import_login_key() -> Result<String, String> {
    let mut saw_file = false;
    for path in auth_files() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        saw_file = true;
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if let Some(key) = token_from(&value) {
            return Ok(key);
        }
    }
    if saw_file {
        return Err(
            "Файл входа Grok есть, но ключ в нём не найден. Выполни grok login ещё раз.".into(),
        );
    }
    Err("Файл входа Grok не найден. В терминале выполни grok login, затем нажми ещё раз.".into())
}

fn auth_files() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(home) = std::env::var("USERPROFILE") {
        paths.push(PathBuf::from(home).join(".grok").join("auth.json"));
    }
    if let Ok(home) = std::env::var("GROK_HOME") {
        paths.push(PathBuf::from(home).join("auth.json"));
    }
    paths
}

fn token_from(value: &Value) -> Option<String> {
    if let Some(key) = token_fields(value) {
        return Some(key);
    }
    let mut best: Option<(String, String)> = None;
    for child in value.as_object()?.values() {
        let Some(key) = token_fields(child) else {
            continue;
        };
        let stamp = child
            .get("expires_at")
            .or_else(|| child.get("create_time"))
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string();
        let replace = match &best {
            Some((prev, _)) => stamp.as_str() > prev.as_str(),
            None => true,
        };
        if replace {
            best = Some((stamp, key));
        }
    }
    best.map(|(_, key)| key)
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

#[cfg(test)]
mod tests {
    use super::token_from;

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
