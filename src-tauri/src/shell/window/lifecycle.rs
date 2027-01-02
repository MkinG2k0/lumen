use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

use super::geometry::{dismiss_armed, OpenPlace};
use super::prefs::{apply_geometry, read_geometry, write_prefs};
use super::webview_power;
use super::win32::{
    apply_fixed_size, capture_open, covers_monitor, defer_boot_place, fit_shape, place, restore,
};
use crate::core::catalog;
use crate::core::debug;
use crate::core::models::Features;
use crate::core::state::{guard, AppState};
use crate::features::clipboard::paste::remember_paste_target;

/// После первого show WebView2/DPI на Windows могут сбросить позицию — добиваем отложенно.
static MAIN_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static MAIN_SLEEP_GEN: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
fn should_reveal_popup(want_open: bool, current_gen: u64, expected_gen: u64, visible: bool) -> bool {
    want_open && current_gen == expected_gen && !visible
}

pub fn register_main_hwnd(window: &WebviewWindow) {
    let raw = window.hwnd().ok().map(|h| h.0 as isize).unwrap_or(0);
    MAIN_HWND.store(raw, Ordering::Release);
    webview_power::schedule_idle_sleep(
        window.app_handle(),
        "main",
        &MAIN_SLEEP_GEN,
        Duration::from_secs(8),
    );
}

pub fn is_main_visible_fast() -> bool {
    let raw = MAIN_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(raw as *mut std::ffi::c_void)).as_bool() }
}

#[cfg(test)]
const CLIP_TOGGLE_DEBOUNCE_MS: u64 = 250;

#[cfg(test)]
fn should_ignore_clip_close(now_ms: u64, opened_ms: u64) -> bool {
    opened_ms > 0 && now_ms.saturating_sub(opened_ms) < CLIP_TOGGLE_DEBOUNCE_MS
}

pub(crate) fn arm_dismiss(state: &AppState) {
    let prefs = guard(&state.prefs).clone();
    let mode = guard(&state.open_mode).clone();
    *guard(&state.dismiss_on_blur) = dismiss_armed(prefs.pinned, prefs.close_outside, &mode);
}

pub fn note_focus(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    {
        let mut gen = guard(&state.focus_gen);
        *gen = gen.saturating_add(1);
    }
    arm_dismiss(&state);
}

/// Клик по кнопке в WebView часто даёт ложный blur и сразу возврат фокуса.
/// Прячем только если фокус не вернулся, и заново вооружаем закрытие, когда окно снова в фокусе.
pub fn schedule_hide_on_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let ticket = *guard(&state.focus_gen);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(160));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(state) = handle.try_state::<AppState>() else {
                return;
            };
            if *guard(&state.focus_gen) != ticket {
                return;
            }
            hide_on_blur(&handle);
        });
    });
}

pub fn hide_on_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if guard(&state.prefs).pinned {
        return;
    }
    if *guard(&state.hold_dismiss) {
        return;
    }
    if !*guard(&state.dismiss_on_blur) || Instant::now() < *guard(&state.blur_after) {
        return;
    }
    if capture_open(app) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_focused().unwrap_or(false) {
        arm_dismiss(&state);
        return;
    }
    *guard(&state.dismiss_on_blur) = false;
    hide_main(app);
}

pub fn remember(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if capture_open(app) || covers_monitor(&window) {
        return;
    }
    let pos = read_geometry(&window);
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        apply_geometry(pos, &mut prefs);
        prefs.clone()
    };
    let _ = write_prefs(&state.root, &snapshot);
}

pub fn hide_main(app: &AppHandle) {
    crate::shell::dock::reveal_overlay::hide();
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.hold_dismiss) = false;
        let capturing = capture_open(app);
        if !capturing {
            let pos = read_geometry(&window);
            let snapshot = {
                let mut prefs = guard(&state.prefs);
                apply_geometry(pos, &mut prefs);
                prefs.clone()
            };
            let _ = write_prefs(&state.root, &snapshot);
        }
    }
    let _ = window.hide();
    webview_power::set_low_memory(&window, true);
    webview_power::schedule_idle_sleep(app, "main", &MAIN_SLEEP_GEN, Duration::from_secs(15));
    crate::core::debug::trim_working_set();
}

fn clipboard_blocked(app: &AppHandle, mode: &str) -> bool {
    mode == "clipboard"
        && app
            .try_state::<AppState>()
            .is_some_and(|state| !guard(&state.prefs).features.on("clipboard"))
}

pub fn destroy_popup_now(app: &AppHandle, label: &str) {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.destroy();
    }
}

pub fn destroy_idle_popups(_app: &AppHandle) {}

pub fn hide_clipboard(app: &AppHandle) {
    crate::features::clipboard::popup::hide(app);
}

/// Alt+V / Win+V: нативное GPU-окно буфера обмена. В main буфер — через open(..., "clipboard").
pub fn open_clipboard(app: &AppHandle) {
    if clipboard_blocked(app, "clipboard") {
        open(app, "home");
        return;
    }
    crate::features::clipboard::popup::open(app);
}

pub fn toggle_clipboard(app: &AppHandle) {
    if clipboard_blocked(app, "clipboard") {
        open(app, "home");
        return;
    }
    crate::features::clipboard::popup::toggle(app);
}

pub fn hide_audio(app: &AppHandle) {
    crate::features::audio::popup::hide(app);
}

/// Alt+A / Ctrl+A: нативное GPU-окно выбора аудиовыхода и микшера, шапка на курсоре.
pub fn open_audio(app: &AppHandle) {
    crate::features::audio::popup::open(app);
}

pub fn toggle_audio(app: &AppHandle) {
    crate::features::audio::popup::toggle(app);
}

pub fn hide_studio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("studio") {
        let _ = window.set_always_on_top(false);
        let _ = window.hide();
        let _ = window.destroy();
    }
}

pub fn hide_phone_panel_studio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("phone-panel-studio") {
        let _ = window.set_always_on_top(false);
        let _ = window.hide();
        let _ = window.destroy();
    }
}

pub fn open(app: &AppHandle, mode: &str) {
    let mode = if clipboard_blocked(app, mode) {
        "home"
    } else {
        mode
    };
    // Пока фокус ещё в чужом окне — запомнить цель вставки.
    remember_paste_target(app);
    debug::note("info", format!("open {mode}"));
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.open_mode) = mode.to_string();
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(500);
        arm_dismiss(&state);
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let pinned = app
        .try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).pinned);
    let saved = app.try_state::<AppState>().and_then(|state| {
        let prefs = guard(&state.prefs).clone();
        if prefs.x.is_some() && prefs.y.is_some() {
            Some(prefs)
        } else {
            None
        }
    });
    let visible = window.is_visible().unwrap_or(false);
    let covers = covers_monitor(&window);
    // Первый open после старта: is_visible иногда врёт → SizeOnly и дефолт Windows слева.
    let place_kind = if !pinned && MAIN_PLACE_BOOT.load(Ordering::SeqCst) {
        OpenPlace::Place
    } else {
        super::geometry::decide_open_place(pinned, visible, covers, saved.is_some())
    };
    let apply_place = |window: &WebviewWindow| match place_kind {
        OpenPlace::Restore => {
            if let Some(prefs) = saved.as_ref() {
                restore(window, prefs);
            } else {
                place(window);
            }
        }
        OpenPlace::Place => place(window),
        OpenPlace::SizeOnly => apply_fixed_size(window),
        OpenPlace::Leave => {}
    };
    debug::note("info", format!("open {mode} → place"));
    apply_place(&window);
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.set_ignore_cursor_events(false);
    debug::note("info", format!("open {mode} → fit"));
    fit_shape(&window, true);
    webview_power::cancel_idle_sleep(&MAIN_SLEEP_GEN);
    webview_power::wake(&window);
    let _ = window.show();
    let _ = window.set_focus();
    debug::note("info", format!("open {mode} shown"));
    if matches!(place_kind, OpenPlace::Place | OpenPlace::Restore) {
        apply_place(&window);
        if matches!(place_kind, OpenPlace::Place) {
            defer_boot_place(window.clone(), &MAIN_PLACE_BOOT, None);
        }
    }
    let _ = app.emit("visor-open", mode);
}

fn mode_allowed(mode: &str, features: &Features) -> bool {
    catalog::mode_allowed(mode, features)
}

pub(crate) fn is_known_mode(mode: &str) -> bool {
    matches!(
        mode,
        "home"
            | "hub"
            | "clipboard"
            | "audio"
            | "media"
            | "load"
            | "sensors"
            | "fans"
            | "rgb"
            | "ambilight"
            | "hud"
            | "devices"
            | "ups"
            | "climate"
            | "prayer"
            | "weather"
            | "dictation"
            | "phone"
            | "phone_panel"
            | "dispatcher"
            | "translate"
            | "capture"
            | "notes"
            | "obsidian"
            | "tools"
            | "cursor"
            | "chat"
            | "debug"
            | "taskbar"
            | "panel"
            | "zones"
            | "store"
            | "settings"
    )
}

/// Открытие панели без явного раздела: home или последний, если настройка включена.
pub fn open_menu(app: &AppHandle) {
    let mode = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            if prefs.remember_last_mode
                && is_known_mode(&prefs.last_mode)
                && mode_allowed(&prefs.last_mode, &prefs.features)
            {
                prefs.last_mode.clone()
            } else {
                "home".into()
            }
        })
        .unwrap_or_else(|| "home".into());
    open(app, &mode);
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_main(app);
    } else {
        open_menu(app);
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Показать", true, None::<&str>)?;
    let buffer = MenuItem::with_id(app, "clipboard", "Буфер", true, None::<&str>)?;
    let audio = MenuItem::with_id(app, "audio", "Аудио", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &buffer, &audio, &quit])?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../../../icons/32x32.png"))?;
    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Lumen  ·  Alt+X")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => open_menu(app),
            "clipboard" => open(app, "clipboard"),
            "audio" => open_audio(app),
            "quit" => {
                crate::shell::shutdown_all(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Нативная перезагрузка webview: контекст JS сбрасывается, даже если поток страницы завис.
pub fn reload_focused(app: &AppHandle) {
    let windows = app.webview_windows();
    let picked = windows
        .iter()
        .find(|(_, window)| window.is_focused().unwrap_or(false))
        .or_else(|| windows.iter().find(|(label, _)| label.as_str() == "main"));
    let Some((label, window)) = picked else {
        return;
    };
    if let Err(err) = reload_labeled(label, window) {
        debug::note("error", format!("reload {label}: {err}"));
    }
}

pub(crate) fn reload_labeled(label: &str, window: &WebviewWindow) -> Result<(), String> {
    debug::note("info", format!("reload {label}"));
    window.reload().map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::{
        is_known_mode, should_ignore_clip_close, should_reveal_popup, CLIP_TOGGLE_DEBOUNCE_MS,
    };

    #[test]
    fn clip_toggle_debounce_blocks_immediate_close_after_open() {
        assert!(!should_ignore_clip_close(1_000, 0));
        assert!(should_ignore_clip_close(1_050, 1_000));
        assert!(should_ignore_clip_close(1_000 + CLIP_TOGGLE_DEBOUNCE_MS - 1, 1_000));
        assert!(!should_ignore_clip_close(1_000 + CLIP_TOGGLE_DEBOUNCE_MS, 1_000));
    }

    #[test]
    fn popup_reveal_requires_matching_gen_want_open_and_hidden() {
        assert!(should_reveal_popup(true, 3, 3, false));
        assert!(!should_reveal_popup(false, 3, 3, false));
        assert!(!should_reveal_popup(true, 4, 3, false));
        assert!(!should_reveal_popup(true, 3, 3, true));
    }

    #[test]
    fn every_catalog_mode_is_known() {
        for entry in crate::core::catalog::entries() {
            assert!(
                is_known_mode(&entry.mode),
                "mode '{}' for feature '{}' missing from is_known_mode",
                entry.mode,
                entry.id
            );
        }
    }
}
