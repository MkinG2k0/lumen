mod features;
mod panel;
mod prefs;

pub use features::*;
pub use panel::*;
pub use prefs::*;

use serde::Deserialize;

pub(super) fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct RegionArgs {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub shortcut_error: Option<String>,
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", now_ms(), n)
}

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::{DockPrefs, DockThemeColors, Features, WindowPrefs};

    #[test]
    fn old_prefs_keep_the_win_menu() {
        let prefs: WindowPrefs = serde_json::from_str("{}").expect("prefs");
        assert!(prefs.win_menu);
        assert!(prefs.welcomed);
        assert!(prefs.panel_ignored_ports.is_empty());
        assert!(prefs.obsidian_path.is_empty());
        assert_eq!(prefs.dock.theme, "windows");
        assert!(prefs.dock.custom_theme.is_none());
        assert!(!prefs.ups_show_temperature);
        assert!(!WindowPrefs::default().welcomed);
        assert!(!WindowPrefs::default().ups_show_temperature);
    }

    #[test]
    fn dock_theme_clamps_and_validates_custom_colors() {
        let mut prefs = DockPrefs {
            theme: "unknown".into(),
            custom_theme: Some(DockThemeColors {
                bg: " #202020 ".into(),
                ink: "#F3F3F3".into(),
                surface: "#323232".into(),
                accent: "#C6C6C6".into(),
            }),
            ..DockPrefs::default()
        };
        prefs = prefs.clamped();
        assert_eq!(prefs.theme, "windows");
        assert_eq!(
            prefs.custom_theme,
            Some(DockThemeColors {
                bg: "#202020".into(),
                ink: "#f3f3f3".into(),
                surface: "#323232".into(),
                accent: "#c6c6c6".into(),
            })
        );

        let bad = DockPrefs {
            theme: "lumen".into(),
            custom_theme: Some(DockThemeColors {
                bg: "not-hex".into(),
                ink: "#f3f3f3".into(),
                surface: "#323232".into(),
                accent: "#c6c6c6".into(),
            }),
            ..DockPrefs::default()
        }
        .clamped();
        assert_eq!(bad.theme, "lumen");
        assert!(bad.custom_theme.is_none());
    }

    #[test]
    fn empty_features_json_keeps_defaults() {
        let features: Features = serde_json::from_str("{}").expect("features");
        let defaults = Features::default();
        for (id, on) in defaults.rows() {
            assert_eq!(features.on(&id), on, "{id}");
        }
    }

    #[test]
    fn partial_features_json_overrides_one_flag() {
        let features: Features =
            serde_json::from_str(r#"{"capture":true,"clipboard":false}"#).expect("features");
        assert!(features.on("capture"));
        assert!(!features.on("clipboard"));
        assert!(features.on("load"));
        assert!(!features.on("notes"));
    }

    #[test]
    fn every_flag_roundtrips_and_unknown_is_rejected() {
        let defaults = Features::default();
        assert!(defaults.rows().len() >= 15);
        for (id, on) in defaults.rows() {
            let mut next = defaults.clone();
            next.set_flag(&id, !on).expect(&id);
            assert_eq!(next.on(&id), !on, "{id}");
        }
        assert!(defaults.clone().set_flag("nope", true).is_err());
        assert!(!defaults.on("nope"));
    }
}
