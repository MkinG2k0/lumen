use std::path::Path;

use tauri::WebviewWindow;

use super::geometry::prefs_size;
use crate::core::debug;
use crate::core::models::{
    clamp_window_margin, normalize_audio_volume_osd_side, normalize_audio_volume_osd_style,
    normalize_clipboard_layout, normalize_theme, normalize_window_monitor,
    normalize_window_position, WindowPrefs,
};
use crate::shell::hotkeys;

/// Раньше `features.taskbar` прятал панель Windows. Теперь это флаг экрана,
/// а видимость панели лежит в `taskbarShown`.
pub fn adopt_taskbar_screen(prefs: &mut WindowPrefs, legacy: bool) -> bool {
    if !legacy {
        return false;
    }
    prefs.taskbar_shown = prefs.features.on("taskbar");
    prefs.features.set_flag("taskbar", true).ok();
    true
}

pub fn adopt_zones_win_hotkeys(prefs: &mut WindowPrefs) -> bool {
    if prefs.zones_hotkeys_v2 {
        return false;
    }
    prefs.zones_hotkeys_v2 = true;
    let legacy: &[(&str, &[&str])] = &[
        ("zones.prev", &["alt+arrowleft", "alt+["]),
        ("zones.next", &["alt+arrowright", "alt+]"]),
        ("zones.cycle_prev", &["super+arrowup"]),
        ("zones.cycle_next", &["super+arrowdown"]),
    ];
    for (action, old_values) in legacy {
        let should_clear = prefs.hotkeys.get(*action).is_some_and(|raw| {
            let norm = hotkeys::normalize(raw);
            old_values.contains(&norm.as_str())
        });
        if should_clear {
            prefs.hotkeys.remove(*action);
        }
    }
    true
}

pub fn adopt_installed_features(prefs: &mut WindowPrefs, legacy: bool) -> bool {
    if !legacy {
        return false;
    }
    let mut changed = false;
    for entry in crate::core::catalog::entries() {
        let should_install = entry.tier == "default" || prefs.features.on(&entry.id);
        if should_install && !prefs.installed_features.has(&entry.id) {
            let _ = prefs.installed_features.set(&entry.id, true);
            changed = true;
        }
    }
    changed
}

pub fn load_prefs(root: &Path) -> WindowPrefs {
    let raw = std::fs::read(root.join("window.json")).ok();
    let value = match raw.as_ref() {
        Some(bytes) => match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(item) => Some(item),
            Err(err) => {
                debug::note("error", format!("window.json: {err}"));
                None
            }
        },
        None => None,
    };
    let parsed = match value.as_ref() {
        Some(item) => match serde_json::from_value::<WindowPrefs>(item.clone()) {
            Ok(prefs) => Some(prefs),
            Err(err) => {
                debug::note("error", format!("window.json: {err}"));
                None
            }
        },
        None => None,
    };
    // Битый файл не затираем дефолтом 460×640 — иначе сохранённый размер пропадает.
    let broken = raw.is_some() && parsed.is_none();
    let mut prefs = parsed.clone().unwrap_or_default();
    let legacy = parsed.is_some()
        && value
            .as_ref()
            .is_some_and(|item| item.get("taskbarShown").is_none());
    let migrated = adopt_taskbar_screen(&mut prefs, legacy);
    let migrated_zones = parsed.is_some() && adopt_zones_win_hotkeys(&mut prefs);
    let legacy_installed = parsed.is_some()
        && value
            .as_ref()
            .is_some_and(|item| item.get("installedFeatures").is_none());
    let migrated_installed = adopt_installed_features(&mut prefs, legacy_installed);
    let synced_invariant = prefs.sync_installed_invariant();
    let synced_clock_format = prefs.sync_toolbar_clock_format();
    let (width, height) = prefs_size(&prefs);
    let theme = normalize_theme(&prefs.theme);
    let clipboard_layout = normalize_clipboard_layout(&prefs.clipboard_layout);
    let audio_volume_osd_style = normalize_audio_volume_osd_style(&prefs.audio_volume_osd_style);
    let audio_volume_osd_side = normalize_audio_volume_osd_side(&prefs.audio_volume_osd_side);
    let window_position = normalize_window_position(&prefs.window_position);
    let window_monitor = normalize_window_monitor(&prefs.window_monitor);
    let window_margin = clamp_window_margin(prefs.window_margin);
    let notifications = prefs.notifications.clone().clamped();
    let dictation = prefs.dictation.clone().clamped();
    let mutated = migrated
        || migrated_zones
        || migrated_installed
        || synced_invariant
        || synced_clock_format
        || prefs.w != Some(width)
        || prefs.h != Some(height)
        || prefs.theme != theme
        || prefs.clipboard_layout != clipboard_layout
        || prefs.audio_volume_osd_style != audio_volume_osd_style
        || prefs.audio_volume_osd_side != audio_volume_osd_side
        || prefs.window_position != window_position
        || prefs.window_monitor != window_monitor
        || prefs.window_margin != window_margin
        || prefs.notifications != notifications
        || prefs.dictation != dictation;
    prefs.w = Some(width);
    prefs.h = Some(height);
    prefs.theme = theme;
    prefs.clipboard_layout = clipboard_layout;
    prefs.audio_volume_osd_style = audio_volume_osd_style;
    prefs.audio_volume_osd_side = audio_volume_osd_side;
    prefs.window_position = window_position;
    prefs.window_monitor = window_monitor;
    prefs.window_margin = window_margin;
    prefs.notifications = notifications;
    prefs.dictation = dictation;
    if mutated && !broken {
        let _ = write_prefs(root, &prefs);
    }
    prefs
}

pub(crate) fn write_prefs(root: &Path, prefs: &WindowPrefs) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|err| err.to_string())?;
    std::fs::write(root.join("window.json"), bytes).map_err(|err| err.to_string())
}

pub(crate) fn read_geometry(window: &WebviewWindow) -> Option<(f64, f64)> {
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let pos = window.outer_position().ok()?;
    Some((pos.x as f64 / scale, pos.y as f64 / scale))
}

pub(crate) fn apply_geometry(pos: Option<(f64, f64)>, prefs: &mut WindowPrefs) {
    if let Some((x, y)) = pos {
        prefs.x = Some(x);
        prefs.y = Some(y);
    }
    // Size is fixed in settings — do not overwrite w/h from live window.
}

#[cfg(test)]
mod tests {
    use super::{adopt_taskbar_screen, adopt_zones_win_hotkeys, load_prefs, write_prefs};
    use crate::core::models::WindowPrefs;
    use crate::shell::window::geometry::DEFAULT_W;

    #[test]
    fn legacy_taskbar_flag_becomes_screen_and_keeps_visibility() {
        let mut prefs = WindowPrefs::default();
        prefs.features.set_flag("taskbar", false).unwrap();
        prefs.taskbar_shown = true;
        assert!(adopt_taskbar_screen(&mut prefs, true));
        assert!(prefs.features.on("taskbar"));
        assert!(!prefs.taskbar_shown);
        assert!(!adopt_taskbar_screen(&mut prefs, false));
        assert!(!prefs.taskbar_shown);
    }

    #[test]
    fn load_prefs_keeps_saved_size() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-keep", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut prefs = WindowPrefs::default();
        prefs.w = Some(520.0);
        prefs.h = Some(890.0);
        write_prefs(&dir, &prefs).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.w, Some(520.0));
        assert_eq!(loaded.h, Some(890.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_prefs_repairs_saved_toolbar_clock_format() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-clock", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut prefs = WindowPrefs::default();
        prefs.dock.hour24 = true;
        prefs.shell_layout = Some(serde_json::json!({
            "version": 1,
            "blocks": [
                {
                    "id": "clock",
                    "kind": "clock",
                    "enabled": true,
                    "whenVisible": "toolbar",
                    "placement": { "mode": "inline", "container": "tools", "order": 4 },
                    "settings": { "hour24": false, "seconds": true, "date": false }
                },
                {
                    "id": "calendar",
                    "kind": "calendar",
                    "settings": { "hour24": false }
                }
            ]
        }));
        write_prefs(&dir, &prefs).unwrap();

        let mut expected = prefs.shell_layout.unwrap();
        expected["blocks"][0]["settings"]["hour24"] = true.into();
        let mut loaded = load_prefs(&dir);
        assert_eq!(loaded.shell_layout.as_ref(), Some(&expected));
        let saved: WindowPrefs =
            serde_json::from_slice(&std::fs::read(dir.join("window.json")).unwrap()).unwrap();
        assert_eq!(saved.shell_layout.as_ref(), Some(&expected));

        loaded.dock.hour24 = false;
        assert!(loaded.sync_toolbar_clock_format());
        expected["blocks"][0]["settings"]["hour24"] = false.into();
        assert_eq!(loaded.shell_layout.as_ref(), Some(&expected));
        assert!(!loaded.sync_toolbar_clock_format());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_window_json_is_left_on_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-broken", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("window.json");
        let raw = b"{\"w\":";
        std::fs::write(&path, raw).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.w, Some(DEFAULT_W));
        assert_eq!(std::fs::read(&path).unwrap(), raw);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_alt_zone_hotkeys_migrate_once_to_win_defaults() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-zones-v2", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy_json = serde_json::json!({
            "hotkeys": {
                "zones.prev": "alt+arrowleft",
                "zones.next": "alt+arrowright",
                "zones.cycle_prev": "super+arrowup",
                "zones.cycle_next": "super+arrowdown",
                "panel.toggle": "ctrl+alt+p"
            }
        });
        std::fs::write(
            dir.join("window.json"),
            serde_json::to_vec_pretty(&legacy_json).unwrap(),
        )
        .unwrap();

        let loaded = load_prefs(&dir);
        assert!(loaded.zones_hotkeys_v2);
        assert!(!loaded.hotkeys.contains_key("zones.prev"));
        assert!(!loaded.hotkeys.contains_key("zones.next"));
        assert!(!loaded.hotkeys.contains_key("zones.cycle_prev"));
        assert!(!loaded.hotkeys.contains_key("zones.cycle_next"));
        assert_eq!(
            loaded.hotkeys.get("panel.toggle").map(String::as_str),
            Some("ctrl+alt+p")
        );

        let mut custom = loaded;
        custom
            .hotkeys
            .insert("zones.prev".into(), "alt+arrowleft".into());
        assert!(!adopt_zones_win_hotkeys(&mut custom));
        assert_eq!(
            custom.hotkeys.get("zones.prev").map(String::as_str),
            Some("alt+arrowleft")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_prefs_keeps_valid_placement_and_clamps_invalid() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-place", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let valid = WindowPrefs {
            window_position: "bottom-right".into(),
            window_monitor: "primary".into(),
            window_margin: 32,
            ..WindowPrefs::default()
        };
        write_prefs(&dir, &valid).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.window_position, "bottom-right");
        assert_eq!(loaded.window_monitor, "primary");
        assert_eq!(loaded.window_margin, 32);

        let invalid = WindowPrefs {
            window_position: "diagonal".into(),
            window_monitor: "secondary".into(),
            window_margin: 999,
            ..WindowPrefs::default()
        };
        write_prefs(&dir, &invalid).unwrap();
        let loaded = load_prefs(&dir);
        assert_eq!(loaded.window_position, "top-center");
        assert_eq!(loaded.window_monitor, "cursor");
        assert_eq!(loaded.window_margin, 200);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_prefs_adopt_enabled_store_features_as_installed() {
        let dir = std::env::temp_dir().join(format!("lumen-prefs-{}-installed", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy_json = serde_json::json!({
            "features": {
                "obsidian": true,
                "panel": true,
                "ups": false
            }
        });
        std::fs::write(
            dir.join("window.json"),
            serde_json::to_vec_pretty(&legacy_json).unwrap(),
        )
        .unwrap();

        let loaded = load_prefs(&dir);
        assert!(loaded.is_installed("clipboard"));
        assert!(loaded.is_installed("obsidian"));
        assert!(loaded.is_active("obsidian"));
        assert!(loaded.is_installed("panel"));
        assert!(loaded.is_active("panel"));
        assert!(!loaded.is_installed("ups"));
        assert!(!loaded.is_active("ups"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
