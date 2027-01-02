use std::collections::HashMap;
use std::str::FromStr;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::core::catalog;
use crate::core::models::{Features, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::features::translate::screen;
use crate::shell::{window, winkey};

/// Сочетание вне списка действий: перезагружает зависшее окно, даже если JS не крутится.
pub const RELOAD_SHORTCUT: &str = "ctrl+alt+r";

const ACTIONS: &[&str] = &[
    "panel.toggle",
    "hub.open",
    "clipboard.open",
    "audio.open",
    "audio.mic_mute",
    "load.open",
    "sensors.open",
    "fans.open",
    "rgb.open",
    "ambilight.open",
    "hud.open",
    "hud.toggle",
    "hud.cycle_scene",
    "hud.reset_stats",
    "devices.open",
    "ups.open",
    "climate.open",
    "prayer.open",
    "weather.open",
    "phone.open",
    "phone_panel.open",
    "dispatcher.open",
    "translate.open",
    "translate.overlay",
    "translate.copy",
    "translate.repeat",
    "translate.watch",
    "capture.open",
    "capture.region",
    "dictation.open",
    "dictation.hold",
    "notes.open",
    "obsidian.open",
    "timer.open",
    "units.open",
    "chat.open",
    "debug.open",
    "zones.prev",
    "zones.next",
    "zones.cycle_prev",
    "zones.cycle_next",
];

pub fn default_hotkey(action: &str) -> &'static str {
    match action {
        "panel.toggle" => "alt+x",
        "clipboard.open" => "alt+v",
        "audio.open" => "alt+a",
        "translate.overlay" => "ctrl+shift+t",
        "translate.copy" => "ctrl+shift+e",
        "translate.repeat" => "ctrl+shift+y",
        "translate.watch" => "ctrl+shift+w",
        "capture.region" => "printscreen",
        "dictation.hold" => "alt+space",
        "hud.toggle" => "ctrl+shift+f10",
        "hud.cycle_scene" => "ctrl+shift+f11",
        "hud.reset_stats" => "ctrl+shift+f12",
        "zones.prev" => "super+arrowleft",
        "zones.next" => "super+arrowright",
        "zones.cycle_prev" => "super+pageup",
        "zones.cycle_next" => "super+pagedown",
        _ => "",
    }
}

pub fn normalize(raw: &str) -> String {
    let parts: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return String::new();
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key = String::new();
    for part in parts {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "control" | "ctrl" => ctrl = true,
            "option" | "alt" => alt = true,
            "shift" => shift = true,
            "command" | "cmd" | "super" | "meta" | "win" => super_key = true,
            other => {
                if key.is_empty() {
                    let stripped = other.strip_prefix("key").unwrap_or(other);
                    key = match stripped {
                        "pgup" => "pageup".to_string(),
                        "pgdn" => "pagedown".to_string(),
                        "prtsc" | "prtscr" | "prntscrn" | "snapshot" | "printscreen" => {
                            "printscreen".to_string()
                        }
                        _ => stripped.to_string(),
                    };
                }
            }
        }
    }
    if key.is_empty() {
        return String::new();
    }

    let mut ordered = Vec::new();
    if ctrl {
        ordered.push("ctrl");
    }
    if alt {
        ordered.push("alt");
    }
    if shift {
        ordered.push("shift");
    }
    if super_key {
        ordered.push("super");
    }
    ordered.push(key.as_str());
    ordered.join("+")
}

pub fn resolve(prefs: &WindowPrefs, action: &str) -> String {
    if let Some(value) = prefs.hotkeys.get(action) {
        return normalize(value);
    }
    normalize(default_hotkey(action))
}

fn to_shortcut_str(normalized: &str) -> String {
    let mut parts: Vec<&str> = normalized.split('+').filter(|p| !p.is_empty()).collect();
    if let Some(last) = parts.last_mut() {
        *last = match *last {
            "[" => "BracketLeft",
            "]" => "BracketRight",
            "-" => "Minus",
            "=" => "Equal",
            ";" => "Semicolon",
            "'" => "Quote",
            "`" => "Backquote",
            "\\" => "Backslash",
            "," => "Comma",
            "." => "Period",
            "/" => "Slash",
            "arrowleft" => "ArrowLeft",
            "arrowright" => "ArrowRight",
            "arrowup" => "ArrowUp",
            "arrowdown" => "ArrowDown",
            "pageup" => "PageUp",
            "pagedown" => "PageDown",
            "printscreen" => "PrintScreen",
            other => other,
        };
    }
    parts.join("+")
}

fn token_to_vk(token: &str) -> Option<u32> {
    match token {
        "arrowleft" => Some(0x25),
        "arrowup" => Some(0x26),
        "arrowright" => Some(0x27),
        "arrowdown" => Some(0x28),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "printscreen" => Some(0x2C),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "space" => Some(0x20),
        "enter" => Some(0x0D),
        "tab" => Some(0x09),
        "[" => Some(0xDB),
        "]" => Some(0xDD),
        "-" => Some(0xBD),
        "=" => Some(0xBB),
        ";" => Some(0xBA),
        "'" => Some(0xDE),
        "`" => Some(0xC0),
        "\\" => Some(0xDC),
        "," => Some(0xBC),
        "." => Some(0xBE),
        "/" => Some(0xBF),
        other if other.len() == 1 => {
            let b = other.as_bytes()[0];
            if b.is_ascii_alphabetic() {
                Some(u32::from(b.to_ascii_uppercase()))
            } else if b.is_ascii_digit() {
                Some(u32::from(b))
            } else {
                None
            }
        }
        other if other.starts_with('f') => {
            let n: u32 = other[1..].parse().ok()?;
            (1..=12).contains(&n).then_some(0x70 + (n - 1))
        }
        _ => None,
    }
}

pub fn parse_hook_chord(normalized: &str, action: &str) -> Option<winkey::ChordBinding> {
    let parts: Vec<&str> = normalized.split('+').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut has_super = false;
    let mut vk = None;
    for part in parts {
        match part {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" => has_super = true,
            other => vk = token_to_vk(other),
        }
    }
    let vk = vk?;
    let is_printscreen = vk == 0x2C;
    if !is_printscreen && !has_super {
        return None;
    }
    Some(winkey::ChordBinding {
        win: has_super,
        ctrl,
        alt,
        shift,
        vk,
        action: action.to_string(),
    })
}

pub(crate) fn parse_hold_binding(
    normalized: &str,
) -> Option<crate::features::dictation::hotkey::HoldBinding> {
    let parts: Vec<&str> = normalized.split('+').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut vk = None;
    for part in parts {
        match part {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" => win = true,
            other => vk = token_to_vk(other),
        }
    }
    let vk = vk?;
    Some(crate::features::dictation::hotkey::HoldBinding {
        ctrl,
        alt,
        shift,
        win,
        vk,
    })
}

#[cfg(test)]
pub fn parse_win_chord(normalized: &str, action: &str) -> Option<winkey::ChordBinding> {
    parse_hook_chord(normalized, action).filter(|binding| binding.win)
}

fn shortcut_id(value: &str) -> Option<u32> {
    let normalized = normalize(value);
    if normalized.is_empty() {
        return None;
    }
    let parsed = to_shortcut_str(&normalized);
    Shortcut::from_str(&parsed).ok().map(|item| item.id())
}

pub fn validate_unique(prefs: &WindowPrefs) -> Result<(), String> {
    let mut seen: HashMap<u32, String> = HashMap::new();
    for action in ACTIONS {
        let value = resolve(prefs, action);
        if value.is_empty() {
            continue;
        }
        let Some(id) = shortcut_id(&value) else {
            return Err(format!("Некорректное сочетание ({action}): {value}"));
        };
        if shortcut_id(RELOAD_SHORTCUT) == Some(id) {
            return Err(format!(
                "Сочетание {value} занято перезагрузкой окна ({RELOAD_SHORTCUT})."
            ));
        }
        if let Some(other) = seen.insert(id, (*action).to_string()) {
            return Err(format!(
                "Сочетание {value} уже занято ({other}). Выберите другое."
            ));
        }
    }
    Ok(())
}

pub fn install(app: &AppHandle) {
    let result = app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                if shortcut_id(RELOAD_SHORTCUT) == Some(shortcut.id()) {
                    window::reload_focused(app);
                    return;
                }
                let Some(state) = app.try_state::<AppState>() else {
                    return;
                };
                let prefs = guard(&state.prefs).clone();
                let pressed = shortcut.id();
                let mut matched: Option<String> = None;
                for action in ACTIONS {
                    let value = resolve(&prefs, action);
                    if value.is_empty() {
                        continue;
                    }
                    if shortcut_id(&value) == Some(pressed) {
                        matched = Some((*action).to_string());
                        break;
                    }
                }
                drop(prefs);
                if let Some(action) = matched {
                    dispatch(app, &action);
                }
            })
            .build(),
    );
    if let Err(err) = result {
        if let Some(state) = app.try_state::<AppState>() {
            *guard(&state.shortcut_error) = Some(format!("Горячие клавиши не включились: {err}"));
        }
        return;
    }
    apply(app);
}

pub fn apply(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let prefs = guard(&state.prefs).clone();
    let _ = app.global_shortcut().unregister_all();
    *guard(&state.shortcut_error) = None;

    if let Err(err) = validate_unique(&prefs) {
        *guard(&state.shortcut_error) = Some(err);
        let _ = winkey::set_chords(Vec::new());
        let _ = crate::features::dictation::hotkey::sync(app, None);
        crate::features::dictation::hotkey::set_double_tap_lock(prefs.dictation.double_tap_lock);
        register_reload(app);
        return;
    }

    let mut errors = Vec::new();
    let mut win_chords = Vec::new();
    let mut dictation_binding = None;
    for action in ACTIONS {
        if !action_enabled(action, &prefs) {
            continue;
        }
        let value = resolve(&prefs, action);
        if value.is_empty() {
            continue;
        }
        if *action == "dictation.hold" {
            dictation_binding = parse_hold_binding(&value);
            continue;
        }
        if let Some(binding) = parse_hook_chord(&value, action) {
            let uipi_fallback = !binding.win;
            win_chords.push(binding);
            if uipi_fallback {
                // WH_KEYBOARD_LL не получает события при фокусе на elevated/системных модалках (UIPI);
                // тихий RegisterHotKey перекрывает этот случай, если PrintScreen не занят системой.
                let parsed = to_shortcut_str(&value);
                let _ = app.global_shortcut().register(parsed.as_str());
            }
            continue;
        }
        let parsed = to_shortcut_str(&value);
        if let Err(err) = app.global_shortcut().register(parsed.as_str()) {
            errors.push(format!("{value} ({action}): {err}"));
        }
    }
    if let Err(err) = winkey::set_chords(win_chords) {
        errors.push(err);
    }
    crate::features::dictation::hotkey::set_double_tap_lock(prefs.dictation.double_tap_lock);
    if let Err(err) = crate::features::dictation::hotkey::sync(app, dictation_binding) {
        errors.push(err);
    }
    register_reload(app);
    if !errors.is_empty() {
        let line = format!(
            "Часть хоткеев не зарегистрировалась: {}. Закройте ScreenLingo или смените сочетания в настройках.",
            errors.join("; ")
        );
        let mut slot = guard(&state.shortcut_error);
        *slot = Some(match slot.take() {
            Some(prev) => format!("{prev} {line}"),
            None => line,
        });
    }
}

fn register_reload(app: &AppHandle) {
    if let Err(err) = app.global_shortcut().register(RELOAD_SHORTCUT) {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let line = format!("Перезагрузка окна ({RELOAD_SHORTCUT}) не включилась: {err}");
        let mut slot = guard(&state.shortcut_error);
        *slot = Some(match slot.take() {
            Some(prev) => format!("{prev} {line}"),
            None => line,
        });
    }
}

fn action_enabled(action: &str, prefs: &WindowPrefs) -> bool {
    if action.starts_with("zones.") {
        return prefs.is_installed("zones") && crate::features::zones::is_active(prefs);
    }
    match action {
        "clipboard.open" => prefs.is_active("clipboard"),
        "audio.open" => prefs.is_active("audio"),
        _ => match action_feature(action) {
            Some(feat) => prefs.is_active(feat),
            None => true,
        },
    }
}

fn feature_on(app: &AppHandle, id: &str) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let on = guard(&state.prefs).is_active(id);
    on
}

pub fn dispatch(app: &AppHandle, action: &str) {
    let features = app
        .try_state::<AppState>()
        .map(|state| guard(&state.prefs).features.clone())
        .unwrap_or_default();
    if let Some(mode) = gated_mode(action, &features) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            window::open(&handle, &mode);
        });
        return;
    }
    if let Some(feature) = action_feature(action) {
        if !feature_on(app, feature) {
            return;
        }
    }
    match action {
        "panel.toggle" => {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                window::toggle(&handle);
            });
        }
        "startMenu.toggle" => {
            if features.on("taskbar") {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = crate::shell::dock::start_menu::toggle(&handle);
                });
            }
        }
        "clipboard.open" => {
            if features.on("clipboard") {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    window::toggle_clipboard(&handle);
                });
            }
        }
        "audio.open" => {
            if features.on("audio") {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    window::toggle_audio(&handle);
                });
            }
        }
        "audio.mic_mute" => {
            if features.on("audio") {
                crate::features::audio::toggle_mic_hotkey(app);
            }
        }
        "translate.overlay" => screen::start_from_hotkey(app, screen::CaptureIntent::Overlay),
        "translate.copy" => screen::start_from_hotkey(app, screen::CaptureIntent::Copy),
        "translate.repeat" => screen::repeat_last(app),
        "translate.watch" => screen::toggle_watch(app),
        "capture.region" => crate::features::screenshot::start_from_hotkey(app),
        "hud.toggle" => crate::features::system::hud::toggle_overlay_hotkey(app),
        "hud.cycle_scene" => crate::features::system::hud::cycle_scene_hotkey(app),
        "hud.reset_stats" => crate::features::system::hud::reset_stats_hotkey(app),
        "zones.prev" => {
            let _ = crate::features::zones::move_active(app, -1);
        }
        "zones.next" => {
            let _ = crate::features::zones::move_active(app, 1);
        }
        "zones.cycle_prev" => {
            let _ = crate::features::zones::cycle_active_zone(app, -1);
        }
        "zones.cycle_next" => {
            let _ = crate::features::zones::cycle_active_zone(app, 1);
        }
        _ => {}
    }
}

pub fn translate_hint(prefs: &WindowPrefs) -> String {
    let parts = [
        ("translate.overlay", "область"),
        ("translate.copy", "копия OCR"),
        ("translate.repeat", "повтор"),
        ("translate.watch", "наблюдение"),
    ];
    parts
        .iter()
        .filter_map(|(action, label)| {
            let value = resolve(prefs, action);
            if value.is_empty() {
                None
            } else {
                Some(format!("{} {label}", format_hotkey(&value)))
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn format_hotkey(raw: &str) -> String {
    normalize(raw)
        .split('+')
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "super" => "Win".to_string(),
            "arrowleft" => "←".to_string(),
            "arrowright" => "→".to_string(),
            "arrowup" => "↑".to_string(),
            "arrowdown" => "↓".to_string(),
            "pageup" => "PgUp".to_string(),
            "pagedown" => "PgDn".to_string(),
            "printscreen" => "PrtScr".to_string(),
            "space" => "Space".to_string(),
            other if other.len() == 1 => other.to_ascii_uppercase(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn known_action(action: &str) -> bool {
    ACTIONS.contains(&action)
}

/// Куда открывается хоткей с учётом флага. `None` — это не открытие раздела
/// (переключение панели, попап буфера, действие перевода).
pub fn gated_mode(action: &str, features: &Features) -> Option<String> {
    let binding = catalog::hotkey(action)?;
    if binding.kind != "mode" {
        return None;
    }
    Some(
        if catalog::available_in_current_build(binding.feature) && features.on(binding.feature) {
            binding.mode.to_string()
        } else {
            "home".to_string()
        },
    )
}

pub fn action_feature(action: &str) -> Option<&'static str> {
    catalog::hotkey(action)
        .filter(|binding| binding.kind == "action")
        .map(|binding| binding.feature)
}

#[cfg(test)]
pub fn is_action(action: &str) -> bool {
    action_feature(action).is_some()
}

#[cfg(test)]
mod tests {
    use super::{
        format_hotkey, gated_mode, is_action, normalize, parse_hook_chord, parse_win_chord,
        shortcut_id, ACTIONS,
    };
    use crate::core::models::Features;

    #[test]
    fn disabled_feature_opens_home_and_enabled_opens_its_mode() {
        let mut features = Features::default();
        features.set_flag("load", false).unwrap();
        assert_eq!(gated_mode("load.open", &features).as_deref(), Some("home"));
        features.set_flag("load", true).unwrap();
        assert_eq!(gated_mode("load.open", &features).as_deref(), Some("load"));
        features.set_flag("timer", true).unwrap();
        assert_eq!(
            gated_mode("timer.open", &features).as_deref(),
            Some("tools")
        );
        features.set_flag("timer", false).unwrap();
        assert_eq!(gated_mode("timer.open", &features).as_deref(), Some("home"));
        assert_eq!(gated_mode("panel.toggle", &features), None);
        assert_eq!(gated_mode("clipboard.open", &features), None);
        assert!(is_action("translate.overlay"));
        assert!(is_action("zones.prev"));
        assert!(is_action("zones.next"));
        assert!(is_action("zones.cycle_prev"));
        assert!(is_action("zones.cycle_next"));
        assert!(!is_action("translate.open"));
    }

    #[test]
    fn bracket_and_win_arrow_hotkeys_parse_and_resolve_distinct_ids() {
        let left = shortcut_id("alt+[");
        let right = shortcut_id("alt+]");
        assert!(left.is_some());
        assert!(right.is_some());
        assert_ne!(left, right);

        let w_left = shortcut_id("super+arrowleft");
        let w_right = shortcut_id("super+arrowright");
        let w_up = shortcut_id("super+arrowup");
        let w_down = shortcut_id("super+arrowdown");
        let w_pgup = shortcut_id("super+pageup");
        let w_pgdn = shortcut_id("super+pagedown");
        assert!(
            w_left.is_some()
                && w_right.is_some()
                && w_up.is_some()
                && w_down.is_some()
                && w_pgup.is_some()
                && w_pgdn.is_some()
        );
        assert_ne!(w_left, w_right);
        assert_ne!(w_up, w_down);
        assert_ne!(w_left, w_up);
        assert_ne!(w_pgup, w_pgdn);
        assert_ne!(w_pgup, w_left);

        let chord_left = parse_win_chord("super+arrowleft", "zones.prev").expect("left chord");
        assert_eq!(chord_left.vk, 0x25);
        assert!(!chord_left.ctrl && !chord_left.alt && !chord_left.shift);
        let chord_pgup = parse_win_chord("super+pageup", "zones.cycle_prev").expect("pgup chord");
        assert_eq!(chord_pgup.vk, 0x21);
        let chord_pgdn =
            parse_win_chord("super+pagedown", "zones.cycle_next").expect("pgdn chord");
        assert_eq!(chord_pgdn.vk, 0x22);
        assert!(parse_win_chord("alt+[", "zones.prev").is_none());
        assert_eq!(format_hotkey("super+arrowleft"), "Win+←");
        assert_eq!(format_hotkey("super+pageup"), "Win+PgUp");
        assert_eq!(format_hotkey("super+pagedown"), "Win+PgDn");
    }

    #[test]
    fn reload_chord_is_reserved() {
        use super::validate_unique;
        use crate::core::models::WindowPrefs;

        let mut prefs = WindowPrefs::default();
        prefs
            .hotkeys
            .insert("panel.toggle".into(), "ctrl+alt+r".into());
        let err = validate_unique(&prefs).expect_err("chord");
        assert!(err.contains("перезагрузкой"));
        prefs
            .hotkeys
            .insert("panel.toggle".into(), "alt+x".into());
        assert!(validate_unique(&prefs).is_ok());
    }

    #[test]
    fn disabled_features_release_their_action_hotkeys() {
        use super::action_enabled;
        use crate::core::models::WindowPrefs;

        let mut prefs = WindowPrefs::default();
        prefs.zones.enabled = false;
        assert!(!action_enabled("zones.prev", &prefs));
        assert!(!action_enabled("zones.next", &prefs));
        assert!(!action_enabled("zones.cycle_prev", &prefs));
        assert!(!action_enabled("zones.cycle_next", &prefs));

        prefs.zones.enabled = true;
        prefs.features.set_flag("zones", false).unwrap();
        assert!(!action_enabled("zones.prev", &prefs));

        prefs.features.set_flag("zones", true).unwrap();
        assert!(action_enabled("zones.prev", &prefs));

        prefs.features.set_flag("translate", false).unwrap();
        assert!(!action_enabled("translate.overlay", &prefs));
        assert!(!action_enabled("translate.copy", &prefs));
        assert!(!action_enabled("translate.repeat", &prefs));
        assert!(!action_enabled("translate.watch", &prefs));
        assert!(action_enabled("translate.open", &prefs));

        prefs.features.set_flag("clipboard", false).unwrap();
        assert!(!action_enabled("clipboard.open", &prefs));

        prefs.features.set_flag("audio", false).unwrap();
        assert!(!action_enabled("audio.open", &prefs));

        prefs.features.set_flag("capture", false).unwrap();
        assert!(!action_enabled("capture.region", &prefs));
        assert!(action_enabled("capture.open", &prefs));
        prefs.installed_features.set("capture", true).unwrap();
        prefs.features.set_flag("capture", true).unwrap();
        assert!(action_enabled("capture.region", &prefs));
    }

    #[test]
    fn printscreen_parses_formats_and_routes_to_hook_binding() {
        assert_eq!(normalize("PrtScr"), "printscreen");
        assert_eq!(normalize("Ctrl+PrintScreen"), "ctrl+printscreen");
        assert!(shortcut_id("printscreen").is_some());
        assert_eq!(format_hotkey("printscreen"), "PrtScr");
        assert_eq!(format_hotkey("ctrl+printscreen"), "Ctrl+PrtScr");

        let binding = parse_hook_chord("printscreen", "capture.region").expect("printscreen hook");
        assert!(!binding.win);
        assert!(!binding.ctrl && !binding.alt && !binding.shift);
        assert_eq!(binding.vk, 0x2C);
        assert_eq!(binding.action, "capture.region");
        assert!(parse_win_chord("printscreen", "capture.region").is_none());
        assert!(parse_hook_chord("ctrl+shift+4", "capture.region").is_none());
    }

    #[test]
    fn win_v_clipboard_routes_to_hook_binding() {
        assert_eq!(normalize("Win+V"), "super+v");
        let binding = parse_hook_chord("super+v", "clipboard.open").expect("win+v hook");
        assert!(binding.win);
        assert!(!binding.ctrl && !binding.alt && !binding.shift);
        assert_eq!(binding.vk, 0x56);
        assert_eq!(binding.action, "clipboard.open");
        assert_eq!(parse_win_chord("super+v", "clipboard.open"), Some(binding));
        assert!(parse_hook_chord("alt+v", "clipboard.open").is_none());
    }

    #[test]
    fn every_open_action_except_panel_and_clipboard_popup_is_gated() {
        for action in ACTIONS {
            if *action == "panel.toggle"
                || *action == "clipboard.open"
                || *action == "audio.open"
                || is_action(action)
            {
                assert_eq!(gated_mode(action, &Features::default()), None, "{action}");
            } else {
                assert!(
                    gated_mode(action, &Features::default()).is_some(),
                    "{action}"
                );
            }
        }
    }

    #[test]
    fn dictation_hold_defaults_to_alt_space_and_gates_on_feature() {
        use super::{action_enabled, default_hotkey, parse_hold_binding};
        use crate::core::models::WindowPrefs;

        assert_eq!(default_hotkey("dictation.hold"), "alt+space");
        assert_eq!(format_hotkey("alt+space"), "Alt+Space");
        let parsed = parse_hold_binding("alt+space").expect("alt+space binding");
        assert!(parsed.alt && !parsed.ctrl && !parsed.shift && !parsed.win);
        assert_eq!(parsed.vk, 0x20);
        assert!(parse_hold_binding("").is_none());

        let mut prefs = WindowPrefs::default();
        assert!(action_enabled("dictation.hold", &prefs));
        prefs.features.set_flag("dictation", false).unwrap();
        assert!(!action_enabled("dictation.hold", &prefs));
    }

    #[test]
    fn every_catalog_hotkey_is_registered_in_actions() {
        for entry in crate::core::catalog::entries() {
            for hook in &entry.hotkeys {
                assert!(
                    ACTIONS.contains(&hook.id.as_str()),
                    "hotkey '{}' for feature '{}' missing from ACTIONS",
                    hook.id,
                    entry.id
                );
            }
        }
    }
}
