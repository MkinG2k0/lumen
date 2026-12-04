use std::collections::HashMap;
use std::str::FromStr;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::models::{Features, WindowPrefs};
use crate::state::{guard, AppState};
use crate::window;

/// Сочетание вне списка действий: перезагружает зависшее окно, даже если JS не крутится.
pub const RELOAD_SHORTCUT: &str = "ctrl+alt+r";

const ACTIONS: &[&str] = &[
    "panel.toggle",
    "clipboard.open",
    "audio.open",
    "load.open",
    "devices.open",
    "dispatcher.open",
    "translate.open",
    "translate.overlay",
    "translate.copy",
    "translate.repeat",
    "translate.watch",
    "capture.open",
    "notes.open",
    "obsidian.open",
    "timer.open",
    "units.open",
    "cursor.open",
    "chat.open",
    "debug.open",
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
                    key = other.strip_prefix("key").unwrap_or(other).to_string();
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

fn shortcut_id(value: &str) -> Option<u32> {
    let normalized = normalize(value);
    if normalized.is_empty() {
        return None;
    }
    Shortcut::from_str(&normalized).ok().map(|item| item.id())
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
        register_reload(app);
        return;
    }

    let mut errors = Vec::new();
    for action in ACTIONS {
        let value = resolve(&prefs, action);
        if value.is_empty() {
            continue;
        }
        if let Err(err) = app.global_shortcut().register(value.as_str()) {
            errors.push(format!("{value} ({action}): {err}"));
        }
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

fn feature_on(app: &AppHandle, id: &str) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let on = guard(&state.prefs).features.on(id);
    on
}

fn dispatch(app: &AppHandle, action: &str) {
    let features = app
        .try_state::<AppState>()
        .map(|state| guard(&state.prefs).features.clone())
        .unwrap_or_default();
    if let Some(mode) = gated_mode(action, &features) {
        window::open(app, &mode);
        return;
    }
    if translate_action(action) && !feature_on(app, "translate") {
        return;
    }
    match action {
        "panel.toggle" => window::toggle(app),
        "clipboard.open" => {
            if features.on("clipboard") {
                window::toggle_clipboard(app);
            }
        }
        "audio.open" => {
            if features.on("audio") {
                window::toggle_audio(app);
            }
        }
        "translate.overlay" => crate::screen_translate::start_from_hotkey(
            app,
            crate::screen_translate::CaptureIntent::Overlay,
        ),
        "translate.copy" => crate::screen_translate::start_from_hotkey(
            app,
            crate::screen_translate::CaptureIntent::Copy,
        ),
        "translate.repeat" => crate::screen_translate::repeat_last(app),
        "translate.watch" => crate::screen_translate::toggle_watch(app),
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
    let binding = crate::catalog::hotkey(action)?;
    if binding.kind != "mode" {
        return None;
    }
    Some(if features.on(binding.feature) {
        binding.mode.to_string()
    } else {
        "home".to_string()
    })
}

pub fn translate_action(action: &str) -> bool {
    crate::catalog::hotkey(action).is_some_and(|binding| binding.kind == "action")
}

#[cfg(test)]
mod tests {
    use super::{gated_mode, translate_action, ACTIONS};
    use crate::models::Features;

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
        assert!(translate_action("translate.overlay"));
        assert!(!translate_action("translate.open"));
    }

    #[test]
    fn reload_chord_is_reserved() {
        use super::validate_unique;
        use crate::models::WindowPrefs;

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
    fn every_open_action_except_panel_and_clipboard_popup_is_gated() {
        for action in ACTIONS {
            if *action == "panel.toggle"
                || *action == "clipboard.open"
                || *action == "audio.open"
                || translate_action(action)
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
}
