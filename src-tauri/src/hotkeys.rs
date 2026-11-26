use std::collections::HashMap;
use std::str::FromStr;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::models::WindowPrefs;
use crate::state::{guard, AppState};
use crate::window;

const ACTIONS: &[&str] = &[
    "panel.toggle",
    "clipboard.open",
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
    "dropper.open",
    "units.open",
    "cursor.open",
    "chat.open",
    "debug.open",
];

pub fn default_hotkey(action: &str) -> &'static str {
    match action {
        "panel.toggle" => "alt+x",
        "clipboard.open" => "alt+v",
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
            *guard(&state.shortcut_error) =
                Some(format!("Горячие клавиши не включились: {err}"));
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
    if !errors.is_empty() {
        *guard(&state.shortcut_error) = Some(format!(
            "Часть хоткеев не зарегистрировалась: {}. Закройте ScreenLingo или смените сочетания в настройках.",
            errors.join("; ")
        ));
    }
}

fn feature_on(app: &AppHandle, id: &str) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let features = &guard(&state.prefs).features;
    match id {
        "clipboard" => features.clipboard,
        "load" => features.load,
        "devices" => features.devices,
        "dispatcher" => features.dispatcher,
        "translate" => features.translate,
        "capture" => features.capture,
        "notes" => features.notes,
        "obsidian" => features.obsidian,
        "timer" => features.timer,
        "dropper" => features.dropper,
        "units" => features.units,
        "cursor" => features.cursor,
        "chat" => features.chat,
        "debug" => features.debug,
        _ => false,
    }
}

fn open_feature(app: &AppHandle, feature: &str, mode: &str) {
    if feature_on(app, feature) {
        window::open(app, mode);
    } else {
        window::open(app, "home");
    }
}

fn dispatch(app: &AppHandle, action: &str) {
    match action {
        "panel.toggle" => window::toggle(app),
        "clipboard.open" => window::toggle_clipboard(app),
        "load.open" => open_feature(app, "load", "load"),
        "devices.open" => open_feature(app, "devices", "devices"),
        "dispatcher.open" => open_feature(app, "dispatcher", "dispatcher"),
        "translate.open" => open_feature(app, "translate", "translate"),
        "translate.overlay" => {
            if feature_on(app, "translate") {
                crate::screen_translate::start_from_hotkey(
                    app,
                    crate::screen_translate::CaptureIntent::Overlay,
                );
            }
        }
        "translate.copy" => {
            if feature_on(app, "translate") {
                crate::screen_translate::start_from_hotkey(
                    app,
                    crate::screen_translate::CaptureIntent::Copy,
                );
            }
        }
        "translate.repeat" => {
            if feature_on(app, "translate") {
                crate::screen_translate::repeat_last(app);
            }
        }
        "translate.watch" => {
            if feature_on(app, "translate") {
                crate::screen_translate::toggle_watch(app);
            }
        }
        "capture.open" => open_feature(app, "capture", "capture"),
        "notes.open" => open_feature(app, "notes", "notes"),
        "obsidian.open" => open_feature(app, "obsidian", "obsidian"),
        "timer.open" => open_feature(app, "timer", "tools"),
        "dropper.open" => open_feature(app, "dropper", "tools"),
        "units.open" => open_feature(app, "units", "tools"),
        "cursor.open" => open_feature(app, "cursor", "cursor"),
        "chat.open" => open_feature(app, "chat", "chat"),
        "debug.open" => open_feature(app, "debug", "debug"),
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
