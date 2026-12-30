use std::collections::HashSet;

use serde_json::Value;

use crate::core::catalog;
use crate::core::models::{
    normalize_clipboard_layout, normalize_dictation_hud_position, normalize_dictation_language,
    normalize_dictation_stop_word, normalize_zones_layout, WindowPrefs,
};

fn install_recursive(
    prefs: &mut WindowPrefs,
    id: &str,
    visited: &mut HashSet<String>,
    installed_order: &mut Vec<String>,
) -> Result<(), String> {
    if !visited.insert(id.to_string()) {
        return Ok(());
    }
    let Some(entry) = catalog::entry(id) else {
        return Err("Неизвестное расширение".into());
    };
    for dep in &entry.requires {
        install_recursive(prefs, dep, visited, installed_order)?;
    }
    let was_installed = prefs.is_installed(id);
    prefs.installed_features.set(id, true)?;
    prefs.features.set_flag(id, true)?;
    if !was_installed {
        installed_order.push(id.to_string());
    }
    Ok(())
}

/// Устанавливает расширение из магазина (и его жёсткие зависимости `requires`) и включает его.
pub fn install(prefs: &mut WindowPrefs, id: &str) -> Result<Vec<String>, String> {
    if !catalog::known(id) {
        return Err("Неизвестное расширение".into());
    }
    if !catalog::available_in_current_build(id) {
        return Err("Расширение доступно только в dev-режиме".into());
    }
    let mut visited = HashSet::new();
    let mut installed = Vec::new();
    install_recursive(prefs, id, &mut visited, &mut installed)?;
    prefs.sync_installed_invariant();
    Ok(installed)
}

/// Удаляет расширение уровня `store`, предварительно выключая его.
pub fn uninstall(prefs: &mut WindowPrefs, id: &str) -> Result<(), String> {
    if !catalog::known(id) {
        return Err("Неизвестное расширение".into());
    }
    if !catalog::can_uninstall(id) {
        return Err("Базовое расширение нельзя удалить — его можно выключить".into());
    }
    for dependent in catalog::dependents(id) {
        if prefs.is_installed(dependent) {
            let label = catalog::entry(dependent)
                .map(|entry| entry.label.as_str())
                .unwrap_or(dependent);
            return Err(format!("От расширения зависит «{label}»"));
        }
    }
    prefs.features.set_flag(id, false)?;
    prefs.installed_features.set(id, false)?;
    prefs.sync_installed_invariant();
    Ok(())
}

/// Читает любую настройку расширения (сначала типизированные поля, затем `extension_settings`).
pub fn read_setting(prefs: &WindowPrefs, ext_id: &str, key: &str) -> Option<Value> {
    if !catalog::known(ext_id) {
        return None;
    }
    match (ext_id, key) {
        ("obsidian", "appendLast") => Some(Value::Bool(prefs.obsidian_append_last)),
        ("obsidian", "vaultPath") => Some(Value::String(prefs.obsidian_path.clone())),
        ("clipboard", "layout") => Some(Value::String(prefs.clipboard_layout.clone())),
        ("clipboard", "closeOnPaste") => Some(Value::Bool(prefs.clipboard_close_on_paste)),
        ("clipboard", "showSaveButton") => Some(Value::Bool(prefs.clipboard_show_save_button)),
        ("clipboard", "saveDir") => Some(Value::String(prefs.clipboard_save_dir.clone())),
        ("audio", "followPlug") => Some(Value::Bool(prefs.audio_follow_plug)),
        ("load", "colorApps") => Some(Value::Bool(prefs.load_color_apps)),
        ("ups", "showTemperature") => Some(Value::Bool(prefs.ups_show_temperature)),
        ("zones", "enabled") => Some(Value::Bool(prefs.zones.enabled)),
        ("zones", "layout") => Some(Value::String(prefs.zones.layout.clone())),
        ("dictation", "hudPosition") => prefs
            .extension_settings
            .get("dictation")
            .and_then(|map| map.get("hudPosition"))
            .cloned()
            .or_else(|| Some(Value::String(prefs.dictation.hud_position.clone()))),
        ("dictation", "language") => prefs
            .extension_settings
            .get("dictation")
            .and_then(|map| map.get("language"))
            .cloned()
            .or_else(|| Some(Value::String(prefs.dictation.language.clone()))),
        ("dictation", "doubleTapLock") => prefs
            .extension_settings
            .get("dictation")
            .and_then(|map| map.get("doubleTapLock"))
            .cloned()
            .or_else(|| Some(Value::Bool(prefs.dictation.double_tap_lock))),
        ("dictation", "stopWord") => prefs
            .extension_settings
            .get("dictation")
            .and_then(|map| map.get("stopWord"))
            .cloned()
            .or_else(|| Some(Value::String(prefs.dictation.stop_word.clone()))),
        _ => prefs
            .extension_settings
            .get(ext_id)
            .and_then(|map| map.get(key))
            .cloned(),
    }
}

/// Межфичевое чтение настройки: возвращает значение только если расширение активно
/// и ключ объявлен в `publicSettings` его манифеста.
pub fn read_public_setting(prefs: &WindowPrefs, ext_id: &str, key: &str) -> Option<Value> {
    if !prefs.is_active(ext_id) || !catalog::is_public_setting(ext_id, key) {
        return None;
    }
    read_setting(prefs, ext_id, key)
}

/// Записывает настройку расширения, синхронизируя встроенные поля или `extension_settings`.
pub fn write_setting(
    prefs: &mut WindowPrefs,
    ext_id: &str,
    key: &str,
    value: Value,
) -> Result<(), String> {
    if !catalog::known(ext_id) {
        return Err("Неизвестное расширение".into());
    }
    match (ext_id, key) {
        ("obsidian", "appendLast") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.obsidian_append_last = v;
        }
        ("obsidian", "vaultPath") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            prefs.obsidian_path = v.trim().to_string();
        }
        ("clipboard", "layout") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            prefs.clipboard_layout = normalize_clipboard_layout(v);
        }
        ("clipboard", "closeOnPaste") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.clipboard_close_on_paste = v;
        }
        ("clipboard", "showSaveButton") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.clipboard_show_save_button = v;
        }
        ("clipboard", "saveDir") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            prefs.clipboard_save_dir = v.trim().to_string();
        }
        ("audio", "followPlug") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.audio_follow_plug = v;
        }
        ("load", "colorApps") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.load_color_apps = v;
        }
        ("ups", "showTemperature") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.ups_show_temperature = v;
        }
        ("zones", "enabled") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось boolean-значение".to_string())?;
            prefs.zones.enabled = v;
        }
        ("zones", "layout") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            prefs.zones.layout = normalize_zones_layout(v);
        }
        ("dictation", key @ ("hudPosition" | "position")) => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            let mapped = if v == "aboveInput" {
                "above-input"
            } else {
                v
            };
            let normalized = normalize_dictation_hud_position(mapped);
            prefs.dictation.hud_position = normalized.clone();
            prefs
                .extension_settings
                .entry("dictation".to_string())
                .or_default()
                .insert(key.to_string(), Value::String(normalized));
        }
        ("dictation", "language") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            let normalized = normalize_dictation_language(v);
            prefs.dictation.language = normalized.clone();
            prefs
                .extension_settings
                .entry("dictation".to_string())
                .or_default()
                .insert("language".to_string(), Value::String(normalized));
        }
        ("dictation", "doubleTapLock") => {
            let v = value
                .as_bool()
                .ok_or_else(|| "Ожидалось логическое значение".to_string())?;
            prefs.dictation.double_tap_lock = v;
            prefs
                .extension_settings
                .entry("dictation".to_string())
                .or_default()
                .insert("doubleTapLock".to_string(), Value::Bool(v));
        }
        ("dictation", "stopWord") => {
            let v = value
                .as_str()
                .ok_or_else(|| "Ожидалась строка".to_string())?;
            let normalized = normalize_dictation_stop_word(v);
            prefs.dictation.stop_word = normalized.clone();
            prefs
                .extension_settings
                .entry("dictation".to_string())
                .or_default()
                .insert("stopWord".to_string(), Value::String(normalized));
        }
        _ => {
            prefs
                .extension_settings
                .entry(ext_id.to_string())
                .or_default()
                .insert(key.to_string(), value);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{install, read_public_setting, read_setting, uninstall, write_setting};
    use crate::core::models::WindowPrefs;

    #[test]
    fn install_and_uninstall_store_extension() {
        let mut prefs = WindowPrefs::default();
        assert!(!prefs.is_installed("obsidian"));
        assert!(!prefs.is_active("obsidian"));

        let added = install(&mut prefs, "obsidian").unwrap();
        assert_eq!(added, vec!["obsidian".to_string()]);
        assert!(prefs.is_installed("obsidian"));
        assert!(prefs.is_active("obsidian"));

        uninstall(&mut prefs, "obsidian").unwrap();
        assert!(!prefs.is_installed("obsidian"));
        assert!(!prefs.is_active("obsidian"));
        assert!(!prefs.features.on("obsidian"));
    }

    #[test]
    fn base_tier_cannot_be_uninstalled() {
        let mut prefs = WindowPrefs::default();
        assert!(prefs.is_installed("clipboard"));
        let err = uninstall(&mut prefs, "clipboard").unwrap_err();
        assert!(err.contains("Базовое"));
        assert!(prefs.is_installed("clipboard"));
    }

    #[test]
    fn public_setting_requires_active_extension_and_allowlist() {
        let mut prefs = WindowPrefs::default();
        prefs.obsidian_path = r"C:\Vault".into();
        prefs.obsidian_append_last = true;

        // Пока obsidian не установлен/выключен — публичное чтение возвращает None.
        assert_eq!(read_public_setting(&prefs, "obsidian", "appendLast"), None);

        install(&mut prefs, "obsidian").unwrap();
        assert_eq!(
            read_public_setting(&prefs, "obsidian", "appendLast"),
            Some(json!(true))
        );
        // Приватный путь к vault чужим фичам не отдаётся.
        assert_eq!(read_public_setting(&prefs, "obsidian", "vaultPath"), None);
        // Для самой фичи чтение доступно.
        assert_eq!(
            read_setting(&prefs, "obsidian", "vaultPath"),
            Some(json!(r"C:\Vault"))
        );

        // При выключении фичи публичное чтение снова скрывает настройку.
        prefs.features.set_flag("obsidian", false).unwrap();
        assert_eq!(read_public_setting(&prefs, "obsidian", "appendLast"), None);
    }

    #[test]
    fn generic_extension_settings_roundtrip_and_typed_normalization() {
        let mut prefs = WindowPrefs::default();
        write_setting(&mut prefs, "clipboard", "layout", json!("bogus")).unwrap();
        assert_eq!(
            read_setting(&prefs, "clipboard", "layout"),
            Some(json!("grid"))
        );

        write_setting(&mut prefs, "notes", "compactView", json!(true)).unwrap();
        assert_eq!(
            read_setting(&prefs, "notes", "compactView"),
            Some(json!(true))
        );
    }

    #[test]
    fn dictation_settings_sync_typed_prefs_and_extension_settings() {
        let mut prefs = WindowPrefs::default();
        write_setting(&mut prefs, "dictation", "hudPosition", json!("aboveInput")).unwrap();
        assert_eq!(prefs.dictation.hud_position, "above-input");
        assert_eq!(
            read_setting(&prefs, "dictation", "hudPosition"),
            Some(json!("above-input"))
        );
        assert_eq!(
            read_public_setting(&prefs, "dictation", "hudPosition"),
            Some(json!("above-input"))
        );

        write_setting(&mut prefs, "dictation", "language", json!("en")).unwrap();
        assert_eq!(prefs.dictation.language, "en");
        assert_eq!(
            read_setting(&prefs, "dictation", "language"),
            Some(json!("en"))
        );

        write_setting(&mut prefs, "dictation", "hudPosition", json!("invalid")).unwrap();
        assert_eq!(prefs.dictation.hud_position, "center");

        assert_eq!(
            read_setting(&prefs, "dictation", "doubleTapLock"),
            Some(json!(true))
        );
        write_setting(&mut prefs, "dictation", "doubleTapLock", json!(false)).unwrap();
        assert!(!prefs.dictation.double_tap_lock);
        assert_eq!(
            read_public_setting(&prefs, "dictation", "doubleTapLock"),
            Some(json!(false))
        );

        assert_eq!(
            read_setting(&prefs, "dictation", "stopWord"),
            Some(json!("стоп"))
        );
        write_setting(&mut prefs, "dictation", "stopWord", json!("  конец  ")).unwrap();
        assert_eq!(prefs.dictation.stop_word, "конец");
        assert_eq!(
            read_public_setting(&prefs, "dictation", "stopWord"),
            Some(json!("конец"))
        );
        write_setting(&mut prefs, "dictation", "stopWord", json!("")).unwrap();
        assert_eq!(prefs.dictation.stop_word, "");
    }
}
