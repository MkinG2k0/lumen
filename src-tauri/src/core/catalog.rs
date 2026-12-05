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

#[derive(Debug, Clone, Deserialize)]
pub struct FeatureEntry {
    pub id: String,
    #[allow(dead_code)]
    pub label: String,
    #[serde(default)]
    pub default: bool,
    pub mode: String,
    #[allow(dead_code)]
    pub background: String,
    #[serde(default)]
    pub hotkeys: Vec<HotkeyHook>,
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

pub fn known(id: &str) -> bool {
    entries().iter().any(|entry| entry.id == id)
}

pub fn default_on(id: &str) -> bool {
    entries()
        .iter()
        .find(|entry| entry.id == id)
        .is_some_and(|entry| entry.default)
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
    if matches!(mode, "home" | "settings") {
        return true;
    }
    let owners: Vec<_> = entries()
        .iter()
        .filter(|entry| entry.mode == mode)
        .collect();
    if owners.is_empty() {
        return false;
    }
    owners.iter().any(|entry| features.on(&entry.id))
}

pub fn enabled(app: &tauri::AppHandle, id: &str) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).features.on(id))
}

pub fn require(state: &AppState, id: &str) -> Result<(), String> {
    if guard(&state.prefs).features.on(id) {
        Ok(())
    } else {
        Err("Фича выключена".into())
    }
}

#[cfg(test)]
mod tests {
    use super::{entries, hotkey, known, mode_allowed};
    use crate::core::models::Features;

    #[test]
    fn catalog_covers_every_flag_and_hotkey() {
        let features = Features::default();
        assert_eq!(features.rows().len(), entries().len());
        for entry in entries() {
            assert!(known(&entry.id));
            assert_eq!(features.on(&entry.id), entry.default, "{}", entry.id);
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
        assert!(!mode_allowed("tools", &features));
        features.set_flag("timer", true).unwrap();
        assert!(mode_allowed("tools", &features));
        assert!(mode_allowed("panel", &features));
        features.set_flag("panel", false).unwrap();
        assert!(!mode_allowed("panel", &features));
        assert!(!mode_allowed("missing", &features));
    }
}
