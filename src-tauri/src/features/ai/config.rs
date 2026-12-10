use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::core::models::AiConfigStatus;
use crate::core::secrets::{protect_string, unprotect_string};
use crate::core::state::AppState;

pub(crate) const DEFAULT_ENDPOINT: &str = "https://api.deepseek.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AiDisk {
    #[serde(default)]
    api_key: String,
    #[serde(default = "default_endpoint")]
    endpoint: String,
    #[serde(default)]
    model: String,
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

fn is_loopback_http(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

fn validate_endpoint(endpoint: &str) -> Result<(), String> {
    if endpoint.starts_with("https://") {
        let rest = &endpoint["https://".len()..];
        if rest.is_empty() || rest.starts_with('/') {
            return Err("Укажи корректный https:// эндпоинт".into());
        }
        return Ok(());
    }
    if endpoint.starts_with("http://") {
        if is_loopback_http(endpoint) {
            return Ok(());
        }
        return Err(
            "Для удалённых эндпоинтов нужен https:// (http:// разрешён только для localhost, 127.0.0.1, [::1])"
                .into(),
        );
    }
    Err("Эндпоинт должен начинаться с https:// (или http:// для localhost)".into())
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
    let mut disk = std::fs::read(config_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AiDisk>(&bytes).ok())
        .unwrap_or_else(|| AiDisk {
            api_key: String::new(),
            endpoint: DEFAULT_ENDPOINT.into(),
            model: String::new(),
        });
    if !disk.api_key.is_empty() {
        disk.api_key = unprotect_string(&disk.api_key).unwrap_or_default();
    }
    disk
}

fn write_disk(root: &Path, disk: &AiDisk) -> Result<(), String> {
    let encrypted = AiDisk {
        api_key: protect_string(&disk.api_key)?,
        endpoint: disk.endpoint.clone(),
        model: disk.model.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&encrypted).map_err(|err| err.to_string())?;
    std::fs::write(config_file(root), bytes).map_err(|err| err.to_string())
}

fn status_of(root: &Path) -> AiConfigStatus {
    let disk = read_disk(root);
    let key = normalize_key(&disk.api_key);
    let model = disk.model.trim().to_string();
    if key.is_empty() {
        AiConfigStatus {
            saved: false,
            hint: String::new(),
            endpoint: normalize_endpoint(&disk.endpoint),
            model,
        }
    } else {
        AiConfigStatus {
            saved: true,
            hint: hint(&key),
            endpoint: normalize_endpoint(&disk.endpoint),
            model,
        }
    }
}

/// Key + base URL + optional model for OpenAI-compatible clients.
pub(crate) fn load_credentials(root: &Path) -> Result<(String, String, String), String> {
    let disk = read_disk(root);
    let key = normalize_key(&disk.api_key);
    if key.is_empty() {
        return Err("В настройках нет ИИ API-ключа".into());
    }
    Ok((
        key,
        normalize_endpoint(&disk.endpoint),
        disk.model.trim().to_string(),
    ))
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
    model: Option<String>,
) -> Result<AiConfigStatus, String> {
    let prev = read_disk(&state.root);
    let mut key = normalize_key(&api_key);
    if key.is_empty() {
        key = normalize_key(&prev.api_key);
    }
    if key.is_empty() {
        return Err("Вставь API-ключ".into());
    }
    if key.len() < 8 {
        return Err("Ключ слишком короткий".into());
    }
    let endpoint = normalize_endpoint(&endpoint);
    validate_endpoint(&endpoint)?;
    let model = match model {
        Some(value) => value.trim().to_string(),
        None => prev.model.trim().to_string(),
    };
    write_disk(
        &state.root,
        &AiDisk {
            api_key: key,
            endpoint,
            model,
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

#[cfg(test)]
mod tests {
    use super::{config_file, load_credentials, read_disk, validate_endpoint, write_disk, AiDisk};

    #[test]
    fn validates_remote_https_and_loopback_http() {
        assert!(validate_endpoint("https://api.deepseek.com").is_ok());
        assert!(validate_endpoint("http://localhost:11434/v1").is_ok());
        assert!(validate_endpoint("http://127.0.0.1:8080").is_ok());
        assert!(validate_endpoint("http://[::1]:8000/v1").is_ok());
        assert!(validate_endpoint("http://api.deepseek.com").is_err());
        assert!(validate_endpoint("http://192.168.1.10:8000").is_err());
        assert!(validate_endpoint("ftp://example.com").is_err());
    }

    #[test]
    fn protects_api_key_on_disk() {
        let root = std::env::temp_dir().join(format!("lumen-ai-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        write_disk(
            &root,
            &AiDisk {
                api_key: "sk-secret-value-1234".into(),
                endpoint: "https://api.deepseek.com".into(),
                model: String::new(),
            },
        )
        .unwrap();
        let raw = std::fs::read_to_string(config_file(&root)).unwrap();
        assert!(raw.contains("dpapi:"));
        assert!(!raw.contains("sk-secret-value-1234"));
        let disk = read_disk(&root);
        assert_eq!(disk.api_key, "sk-secret-value-1234");
        let (key, endpoint, model) = load_credentials(&root).unwrap();
        assert_eq!(key, "sk-secret-value-1234");
        assert_eq!(endpoint, "https://api.deepseek.com");
        assert!(model.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
