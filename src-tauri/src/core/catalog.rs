use std::sync::OnceLock;

use serde::Deserialize;
use tauri::Manager;

use crate::core::models::Features;
use crate::core::state::{guard, AppState};

#[derive(Debug, Clone, Deserialize)]
pub struct HotkeyHook {
    pub id: String,
    pub kind: String,
}

fn default_tier() -> String {
    "default".into()
}

fn default_runtime() -> String {
    "builtin".into()
}

fn default_startup_priority() -> u32 {
    100
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureEntry {
    pub id: String,
    #[allow(dead_code)]
    pub label: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub summary: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub category: String,
    #[serde(default = "default_tier")]
    pub tier: String,
    #[serde(default = "default_runtime")]
    #[allow(dead_code)]
    pub runtime: String,
    #[serde(default)]
    pub default: bool,
    #[serde(default = "default_startup_priority")]
    pub startup_priority: u32,
    pub mode: String,
    #[allow(dead_code)]
    pub background: String,
    #[serde(default)]
    pub hotkeys: Vec<HotkeyHook>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub optional_requires: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub provides: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub contributes: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub requirements: Vec<String>,
    #[serde(default)]
    pub public_settings: Vec<String>,
}

pub struct HotkeyBinding {
    pub action: &'static str,
    pub feature: &'static str,
    pub mode: &'static str,
    pub kind: &'static str,
}

pub fn entries() -> &'static [FeatureEntry] {
    static TABLE: OnceLock<Vec<FeatureEntry>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../features.json")).expect("features.json")
        })
        .as_slice()
}

pub fn entry(id: &str) -> Option<&'static FeatureEntry> {
    entries().iter().find(|entry| entry.id == id)
}

pub fn known(id: &str) -> bool {
    entry(id).is_some()
}

pub fn is_dev_only_category(category: &str) -> bool {
    category == "wip"
}

pub fn is_available_in_build(entry: &FeatureEntry, is_dev: bool) -> bool {
    is_dev || !is_dev_only_category(&entry.category)
}

pub fn available_in_current_build(id: &str) -> bool {
    entry(id).is_some_and(|entry| is_available_in_build(entry, cfg!(debug_assertions)))
}

pub fn default_on(id: &str) -> bool {
    entry(id).is_some_and(|entry| entry.default)
}

pub fn default_installed(id: &str) -> bool {
    entry(id).is_some_and(|entry| entry.tier == "default" || entry.default)
}

pub fn can_uninstall(id: &str) -> bool {
    entry(id).is_some_and(|entry| entry.tier == "store")
}

/// Чем меньше число, тем раньше фича запускается при старте.
pub fn startup_priority(id: &str) -> u32 {
    entry(id).map_or_else(default_startup_priority, |entry| entry.startup_priority)
}

#[allow(dead_code)]
pub fn dependents(id: &str) -> Vec<&'static str> {
    entries()
        .iter()
        .filter(|entry| entry.requires.iter().any(|req| req == id))
        .map(|entry| entry.id.as_str())
        .collect()
}

pub fn is_public_setting(ext_id: &str, key: &str) -> bool {
    entry(ext_id).is_some_and(|entry| entry.public_settings.iter().any(|item| item == key))
}

fn leak(value: &str) -> &'static str {
    Box::leak(value.to_string().into_boxed_str())
}

pub fn hotkey(action: &str) -> Option<HotkeyBinding> {
    static TABLE: OnceLock<Vec<HotkeyBinding>> = OnceLock::new();
    let rows = TABLE.get_or_init(|| {
        entries()
            .iter()
            .flat_map(|entry| {
                entry.hotkeys.iter().map(|hook| HotkeyBinding {
                    action: leak(&hook.id),
                    feature: leak(&entry.id),
                    mode: leak(&entry.mode),
                    kind: leak(&hook.kind),
                })
            })
            .collect()
    });
    rows.iter()
        .find(|row| row.action == action)
        .map(|row| HotkeyBinding {
            action: row.action,
            feature: row.feature,
            mode: row.mode,
            kind: row.kind,
        })
}

pub fn mode_allowed(mode: &str, features: &Features) -> bool {
    if matches!(mode, "home" | "store" | "settings") {
        return true;
    }
    let owners: Vec<_> = entries()
        .iter()
        .filter(|entry| entry.mode == mode && is_available_in_build(entry, cfg!(debug_assertions)))
        .collect();
    if owners.is_empty() {
        return false;
    }
    owners.iter().any(|entry| features.on(&entry.id))
}

pub fn enabled(app: &tauri::AppHandle, id: &str) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).is_active(id))
}

pub fn require(state: &AppState, id: &str) -> Result<(), String> {
    if !available_in_current_build(id) {
        return Err("Фича доступна только в dev-режиме".into());
    }
    let prefs = guard(&state.prefs);
    if !prefs.is_installed(id) {
        return Err("Расширение не установлено".into());
    }
    if prefs.features.on(id) {
        Ok(())
    } else {
        Err("Фича выключена".into())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        can_uninstall, default_installed, entries, entry, hotkey, is_available_in_build,
        is_public_setting, known, mode_allowed, startup_priority,
    };
    use crate::core::models::Features;

    #[test]
    fn catalog_covers_every_flag_and_hotkey() {
        let features = Features::default();
        assert_eq!(features.rows().len(), entries().len());
        for entry in entries() {
            assert!(known(&entry.id));
            assert_eq!(features.on(&entry.id), entry.default, "{}", entry.id);
            assert!(entry.tier == "default" || entry.tier == "store");
            assert_eq!(entry.runtime, "builtin");
            for hook in &entry.hotkeys {
                let binding = hotkey(&hook.id).expect(&hook.id);
                assert_eq!(binding.feature, entry.id);
                assert_eq!(binding.kind, hook.kind);
            }
        }
        assert!(hotkey("panel.toggle").is_none());
        assert!(!known("nope"));
    }

    #[test]
    fn tools_mode_is_any_of_its_flags() {
        let mut features = Features::default();
        assert!(mode_allowed("store", &features));
        assert!(mode_allowed("home", &features));
        assert!(mode_allowed("settings", &features));
        assert!(!mode_allowed("tools", &features));
        features.set_flag("timer", true).unwrap();
        assert!(mode_allowed("tools", &features));
        assert!(mode_allowed("clipboard", &features));
        features.set_flag("clipboard", false).unwrap();
        assert!(!mode_allowed("clipboard", &features));
        assert!(!mode_allowed("panel", &features));
        features.set_flag("panel", true).unwrap();
        assert!(mode_allowed("panel", &features));
        assert!(!mode_allowed("missing", &features));
    }

    #[test]
    fn tiers_and_public_settings_metadata_are_consistent() {
        assert!(default_installed("clipboard"));
        assert!(!can_uninstall("clipboard"));
        assert!(!default_installed("obsidian"));
        assert!(can_uninstall("obsidian"));
        assert!(is_public_setting("obsidian", "appendLast"));
        assert!(!is_public_setting("obsidian", "vaultPath"));
    }

    #[test]
    fn devices_has_highest_startup_priority() {
        assert_eq!(startup_priority("devices"), 1);
        assert!(startup_priority("devices") < startup_priority("clipboard"));
        assert!(startup_priority("devices") < startup_priority("unknown"));
    }

    #[test]
    fn wip_features_are_available_only_in_dev_builds() {
        let climate = entry("climate").expect("climate");
        let ups = entry("ups").expect("ups");
        let clipboard = entry("clipboard").expect("clipboard");

        assert_eq!(climate.category, "wip");
        assert_eq!(ups.category, "wip");
        assert!(is_available_in_build(climate, true));
        assert!(is_available_in_build(ups, true));
        assert!(!is_available_in_build(climate, false));
        assert!(!is_available_in_build(ups, false));
        assert!(is_available_in_build(clipboard, false));
    }
}
