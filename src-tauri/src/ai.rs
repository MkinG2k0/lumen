use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::models::AiConfigStatus;
use crate::state::AppState;

pub(crate) const DEFAULT_ENDPOINT: &str = "https://api.deepseek.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AiDisk {
    #[serde(default)]
    api_key: String,
    #[serde(default = "default_endpoint")]
    endpoint: String,
}

fn default_endpoint() -> String {
    DEFAULT_ENDPOINT.into()
}

fn config_file(root: &Path) -> PathBuf {
    root.join("ai.json")
}

fn normalize_key(raw: &str) -> String {
    raw.trim().trim_start_matches("Bearer ").trim().to_string()
}

fn normalize_endpoint(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        DEFAULT_ENDPOINT.into()
    } else {
        trimmed
    }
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

fn read_disk(root: &Path) -> AiDisk {
    std::fs::read(config_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| AiDisk {
            api_key: String::new(),
            endpoint: DEFAULT_ENDPOINT.into(),
        })
}

fn write_disk(root: &Path, disk: &AiDisk) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(disk).map_err(|err| err.to_string())?;
    std::fs::write(config_file(root), bytes).map_err(|err| err.to_string())
}

fn status_of(root: &Path) -> AiConfigStatus {
    let disk = read_disk(root);
    let key = normalize_key(&disk.api_key);
    if key.is_empty() {
        AiConfigStatus {
            saved: false,
            hint: String::new(),
            endpoint: normalize_endpoint(&disk.endpoint),
        }
    } else {
        AiConfigStatus {
            saved: true,
            hint: hint(&key),
            endpoint: normalize_endpoint(&disk.endpoint),
        }
    }
}

/// Key + base URL for future OpenAI-compatible clients (DeepSeek и др.).
#[allow(dead_code)]
pub(crate) fn load_credentials(root: &Path) -> Result<(String, String), String> {
    let disk = read_disk(root);
    let key = normalize_key(&disk.api_key);
    if key.is_empty() {
        return Err("В настройках нет ИИ API-ключа".into());
    }
    Ok((key, normalize_endpoint(&disk.endpoint)))
}

#[tauri::command]
pub fn ai_config_status(state: State<'_, AppState>) -> AiConfigStatus {
    status_of(&state.root)
}

#[tauri::command]
pub fn ai_config_save(
    state: State<'_, AppState>,
    api_key: String,
    endpoint: String,
) -> Result<AiConfigStatus, String> {
    let mut key = normalize_key(&api_key);
    if key.is_empty() {
        key = normalize_key(&read_disk(&state.root).api_key);
    }
    if key.is_empty() {
        return Err("Вставь API-ключ".into());
    }
    if key.len() < 8 {
        return Err("Ключ слишком короткий".into());
    }
    let endpoint = normalize_endpoint(&endpoint);
    if !(endpoint.starts_with("http://") || endpoint.starts_with("https://")) {
        return Err("Эндпоинт должен начинаться с http:// или https://".into());
    }
    write_disk(
        &state.root,
        &AiDisk {
            api_key: key,
            endpoint,
        },
    )?;
    Ok(status_of(&state.root))
}

#[tauri::command]
pub fn ai_config_clear(state: State<'_, AppState>) -> Result<AiConfigStatus, String> {
    let path = config_file(&state.root);
    if path.exists() {
        std::fs::remove_file(path).map_err(|err| err.to_string())?;
    }
    Ok(status_of(&state.root))
}
