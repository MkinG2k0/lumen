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
    #[test]
    fn quick_widget_prefs_preserve_order_and_explicit_empty_layout() {
        use super::{QuickWidget, WindowPrefs};

        let legacy: WindowPrefs = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.dock_quick_widgets, QuickWidget::DEFAULT);

        let mut prefs: WindowPrefs = serde_json::from_str(
            r#"{"dockQuickWidgets":["display","futureWidget","wifi","display"]}"#,
        )
        .unwrap();
        prefs.dock_quick_widgets = QuickWidget::normalize(&prefs.dock_quick_widgets);
        assert_eq!(prefs.dock_quick_widgets, [QuickWidget::Display, QuickWidget::Wifi]);

        prefs.dock_quick_widgets.clear();
        let saved = serde_json::to_string(&prefs).unwrap();
        let reopened: WindowPrefs = serde_json::from_str(&saved).unwrap();
        assert!(reopened.dock_quick_widgets.is_empty());
    }

    use super::{
        clamp_window_margin, normalize_window_monitor, normalize_window_position, DockPrefs,
        DockThemeColors, Features, NormZone, NotificationPrefs, StartMenuPrefs, WindowPrefs,
        ZonesPrefs,
    };

    #[test]
    fn old_prefs_keep_the_win_menu() {
        let prefs: WindowPrefs = serde_json::from_str("{}").expect("prefs");
        assert!(prefs.win_menu);
        assert!(prefs.welcomed);
        assert!(prefs.panel_ignored_ports.is_empty());
        assert!(prefs.obsidian_path.is_empty());
        assert_eq!(prefs.window_position, "top-center");
        assert_eq!(prefs.window_monitor, "cursor");
        assert_eq!(prefs.window_margin, 16);
        assert_eq!(prefs.dock.theme, "windows");
        assert_eq!(prefs.dock.reveal_width, 100);
        assert!(prefs.dock.custom_theme.is_none());
        assert!(!prefs.ups_show_temperature);
        assert_eq!(prefs.zones.layout, "grid-no-space");
        assert_eq!(prefs.zones.mode, "ghost");
        assert_eq!(prefs.zones.ghost_style, "blur");
        assert_eq!(prefs.zones.duration_ms, 220);
        assert_eq!(prefs.zones.fade_ms, 55);
        assert_eq!(prefs.zones.blur_in_ms, 120);
        assert_eq!(prefs.zones.unblur_ms, 160);
        assert_eq!(prefs.zones.gap, 0);
        assert_eq!(prefs.zones.outer_gap, 0);
        assert_eq!(prefs.zones.easing, "quint");
        assert!(!prefs.zones.enabled);
        assert!(prefs.zones.wrap);
        assert!(prefs.zones.drag_shift);
        assert!(prefs.zones.snap_new_windows);
        assert!(prefs.zones.custom_zones.is_empty());
        assert!(!WindowPrefs::default().welcomed);
        assert!(!WindowPrefs::default().ups_show_temperature);
    }

    #[test]
    fn zones_defaults_and_clamps_work() {
        let defaults = ZonesPrefs::default();
        assert!(!defaults.enabled);
        assert_eq!(defaults.layout, "grid-no-space");
        assert_eq!(defaults.mode, "ghost");
        assert_eq!(defaults.ghost_style, "blur");
        assert_eq!(defaults.duration_ms, 220);
        assert_eq!(defaults.fade_ms, 55);
        assert_eq!(defaults.blur_in_ms, 120);
        assert_eq!(defaults.unblur_ms, 160);
        assert_eq!(defaults.gap, 0);
        assert_eq!(defaults.outer_gap, 0);
        assert_eq!(defaults.easing, "quint");
        assert!(defaults.wrap);
        assert!(defaults.drag_shift);
        assert!(defaults.snap_new_windows);
        assert!(defaults.seamless);

        let clamped = ZonesPrefs {
            enabled: false,
            layout: "custom".into(),
            mode: "invalid".into(),
            ghost_style: "bogus".into(),
            duration_ms: 10,
            fade_ms: 999,
            blur_in_ms: 999,
            unblur_ms: 999,
            gap: 200,
            outer_gap: 200,
            easing: "weird".into(),
            wrap: false,
            drag_shift: true,
            snap_new_windows: true,
            seamless: false,
            custom_name: "  My Layout  ".into(),
            custom_zones: vec![NormZone {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 1.0,
            }],
        }
        .clamped();
        assert_eq!(clamped.layout, "grid-no-space");
        assert_eq!(clamped.mode, "ghost");
        assert_eq!(clamped.ghost_style, "blur");
        assert_eq!(clamped.duration_ms, 60);
        assert_eq!(clamped.fade_ms, 200);
        assert_eq!(clamped.blur_in_ms, 500);
        assert_eq!(clamped.unblur_ms, 600);
        assert_eq!(clamped.gap, 48);
        assert_eq!(clamped.outer_gap, 48);
        assert_eq!(clamped.easing, "quint");
        assert!(!clamped.wrap);
        assert!(!clamped.seamless);
        assert_eq!(clamped.custom_name, "My Layout");
        assert!(clamped.custom_zones.is_empty());

        let neg = ZonesPrefs {
            gap: -2,
            outer_gap: -99,
            ..ZonesPrefs::default()
        }
        .clamped();
        assert_eq!(neg.gap, -2);
        assert_eq!(neg.outer_gap, -16);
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
    fn dock_reveal_width_defaults_and_clamps() {
        assert_eq!(DockPrefs::default().reveal_width, 100);
        let low = DockPrefs {
            reveal_width: 0,
            ..DockPrefs::default()
        }
        .clamped();
        assert_eq!(low.reveal_width, 10);
        let high = DockPrefs {
            reveal_width: 999,
            ..DockPrefs::default()
        }
        .clamped();
        assert_eq!(high.reveal_width, 500);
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

    #[test]
    fn start_menu_defaults_and_clamps_work() {
        let defaults = StartMenuPrefs::default();
        assert_eq!(defaults.width, 680);
        assert_eq!(defaults.height, 526);
        assert_eq!(defaults.radius, 26);
        assert_eq!(defaults.opacity, 88);
        assert_eq!(defaults.pinned_cols, 6);
        assert_eq!(defaults.collapsed_rows, 3);
        assert_eq!(defaults.icon_size, 38);
        assert_eq!(defaults.align, "center");
        assert_eq!(defaults.all_view, "categories");
        assert_eq!(defaults.theme, "glass");
        assert!(!defaults.show_search);
        assert!(defaults.quick_downloads);
        assert!(defaults.quick_settings);

        let clamped = StartMenuPrefs {
            width: 100,
            height: 2000,
            radius: 99,
            opacity: 5,
            margin: 120,
            align: "bogus".into(),
            pinned_cols: 12,
            collapsed_rows: 0,
            icon_size: 10,
            all_view: "weird".into(),
            theme: "unknown".into(),
            custom_theme: Some(DockThemeColors {
                bg: "#141716".into(),
                ink: "#F3F4F4".into(),
                surface: "#232827".into(),
                accent: "#D5DDD0".into(),
            }),
            ..StartMenuPrefs::default()
        }
        .clamped();
        assert_eq!(clamped.width, 520);
        assert_eq!(clamped.height, 820);
        assert_eq!(clamped.radius, 40);
        assert_eq!(clamped.opacity, 30);
        assert_eq!(clamped.margin, 48);
        assert_eq!(clamped.align, "center");
        assert_eq!(clamped.pinned_cols, 8);
        assert_eq!(clamped.collapsed_rows, 1);
        assert_eq!(clamped.icon_size, 20);
        assert_eq!(clamped.all_view, "categories");
        assert_eq!(clamped.theme, "glass");
        assert!(clamped.custom_theme.is_some());

        let legacy: StartMenuPrefs = serde_json::from_str(
            r##"{"profileName":"Legacy","avatarColor":"#D91B5C","width":700}"##,
        )
        .expect("legacy StartMenuPrefs fields should be ignored");
        assert_eq!(legacy.width, 700);
    }

    #[test]
    fn window_placement_normalizes_and_clamps() {
        assert_eq!(normalize_window_position("bottom-right"), "bottom-right");
        assert_eq!(normalize_window_position("cursor"), "cursor");
        assert_eq!(normalize_window_position("unknown"), "top-center");
        assert_eq!(normalize_window_monitor("primary"), "primary");
        assert_eq!(normalize_window_monitor("other"), "cursor");
        assert_eq!(clamp_window_margin(0), 0);
        assert_eq!(clamp_window_margin(24), 24);
        assert_eq!(clamp_window_margin(500), 200);
    }

    #[test]
    fn notification_prefs_defaults_and_clamps() {
        let defaults = NotificationPrefs::default();
        assert!(defaults.enabled);
        assert_eq!(defaults.position, "bottom-right");
        assert_eq!(defaults.monitor, "cursor");
        assert_eq!(defaults.margin, 16);
        assert_eq!(defaults.duration_ms, 3200);
        assert!(defaults.show_progress);
        assert!(!defaults.compact);
        assert!(!defaults.sound);
        assert!(!defaults.replace_system);

        let clamped = NotificationPrefs {
            enabled: false,
            position: "center".into(),
            monitor: "bogus".into(),
            margin: 500,
            duration_ms: 100,
            show_progress: false,
            compact: true,
            sound: true,
            replace_system: true,
            target: "phone".into(),
            phone_device_id: Some("  dev-1  ".into()),
        }
        .clamped();
        assert!(!clamped.enabled);
        assert_eq!(clamped.position, "bottom-right");
        assert_eq!(clamped.monitor, "cursor");
        assert_eq!(clamped.margin, 120);
        assert_eq!(clamped.duration_ms, 1000);
        assert!(!clamped.show_progress);
        assert!(clamped.compact);
        assert!(clamped.sound);
        assert!(clamped.replace_system);
        assert_eq!(clamped.target, "phone");
        assert_eq!(clamped.phone_device_id.as_deref(), Some("dev-1"));
    }

    #[test]
    fn dictation_prefs_defaults_and_clamps_work() {
        use super::DictationPrefs;

        let defaults = DictationPrefs::default();
        assert_eq!(defaults.hud_position, "center");
        assert_eq!(defaults.language, "ru");
        assert!(defaults.input_device_id.is_empty());
        assert!(!defaults.copy_on_insert);
        assert!(defaults.double_tap_lock);
        assert_eq!(defaults.stop_word, "стоп");

        let legacy: WindowPrefs = serde_json::from_str("{}").expect("prefs");
        assert_eq!(legacy.dictation, DictationPrefs::default());

        let clamped = DictationPrefs {
            hud_position: "bottom-left".into(),
            language: "de".into(),
            input_device_id: format!("  {}  ", "a".repeat(300)),
            copy_on_insert: true,
            double_tap_lock: false,
            stop_word: format!("  {}  ", "с".repeat(90)),
        }
        .clamped();
        assert_eq!(clamped.hud_position, "center");
        assert_eq!(clamped.language, "ru");
        assert_eq!(clamped.input_device_id.len(), 256);
        assert!(clamped.copy_on_insert);
        assert!(!clamped.double_tap_lock);
        assert_eq!(clamped.stop_word.chars().count(), 64);

        let valid = DictationPrefs {
            hud_position: "above-input".into(),
            language: "auto".into(),
            input_device_id: "mic-1".into(),
            copy_on_insert: true,
            double_tap_lock: true,
            stop_word: "конец".into(),
        }
        .clamped();
        assert_eq!(valid.hud_position, "above-input");
        assert_eq!(valid.language, "auto");
        assert_eq!(valid.input_device_id, "mic-1");
        assert!(valid.copy_on_insert);
        assert!(valid.double_tap_lock);
        assert_eq!(valid.stop_word, "конец");
    }
}
