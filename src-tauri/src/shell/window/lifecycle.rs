use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_HIDE};

use super::geometry::{dismiss_armed, OpenPlace};
use super::prefs::{apply_geometry, read_geometry, write_prefs};
use super::webview_power;
use super::win32::{
    apply_fixed_size, capture_open, covers_monitor, cursor_in_clip, defer_boot_place, fit_shape,
    place, place_audio_at_cursor, place_clipboard, restore, show_clip_window,
};
use crate::core::catalog;
use crate::core::debug;
use crate::core::models::Features;
use crate::core::state::{guard, AppState};
use crate::features::clipboard::paste::{input_anchor, remember_paste_target};

/// После первого show WebView2/DPI на Windows могут сбросить позицию — добиваем отложенно.
static MAIN_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static CLIP_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static CLIP_WATCH: AtomicU64 = AtomicU64::new(0);
static CLIP_OPEN_GEN: AtomicU64 = AtomicU64::new(0);
static CLIP_SLEEP_GEN: AtomicU64 = AtomicU64::new(0);
static CLIP_WANT_OPEN: AtomicBool = AtomicBool::new(false);
static CLIP_LOADED: AtomicBool = AtomicBool::new(false);
static CLIP_LAST_OPEN_MS: AtomicU64 = AtomicU64::new(0);
static CLIP_PENDING_ANCHOR: Mutex<Option<RECT>> = Mutex::new(None);
static AUDIO_PLACE_BOOT: AtomicBool = AtomicBool::new(true);
static AUDIO_WATCH: AtomicU64 = AtomicU64::new(0);
static AUDIO_OPEN_GEN: AtomicU64 = AtomicU64::new(0);
static AUDIO_SLEEP_GEN: AtomicU64 = AtomicU64::new(0);
static AUDIO_WANT_OPEN: AtomicBool = AtomicBool::new(false);
static AUDIO_LOADED: AtomicBool = AtomicBool::new(false);

const POPUP_IDLE_SLEEP: Duration = Duration::from_secs(5);

fn should_reveal_popup(want_open: bool, current_gen: u64, expected_gen: u64, visible: bool) -> bool {
    want_open && current_gen == expected_gen && !visible
}

pub fn register_main_hwnd(window: &WebviewWindow) {
    let raw = window.hwnd().ok().map(|h| h.0 as isize).unwrap_or(0);
    MAIN_HWND.store(raw, Ordering::Release);
}

pub fn is_main_visible_fast() -> bool {
    let raw = MAIN_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(raw as *mut std::ffi::c_void)).as_bool() }
}

const CLIP_TOGGLE_DEBOUNCE_MS: u64 = 250;
const POPUP_DISMISS_GRACE: Duration = Duration::from_millis(220);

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
    crate::core::debug::trim_working_set();
}

fn clipboard_blocked(app: &AppHandle, mode: &str) -> bool {
    mode == "clipboard"
        && app
            .try_state::<AppState>()
            .is_some_and(|state| !guard(&state.prefs).features.on("clipboard"))
}

pub(crate) fn hide_popup_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(foreign.0), SW_HIDE);
            }
        }
        let _ = window.hide();
    }
}

fn ensure_clipboard_window(app: &AppHandle) -> Option<(WebviewWindow, bool)> {
    if let Some(existing) = app.get_webview_window("clipboard") {
        return Some((existing, false));
    }
    CLIP_LOADED.store(false, Ordering::SeqCst);
    CLIP_PLACE_BOOT.store(true, Ordering::SeqCst);
    let built = tauri::WebviewWindowBuilder::new(
        app,
        "clipboard",
        tauri::WebviewUrl::App("index.html?clipboard=1".into()),
    )
    .title("Буфер")
    .inner_size(360.0, 480.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    fit_shape(&built, true);
    let handle = app.clone();
    built.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_clipboard(&handle);
        }
        tauri::WindowEvent::Resized(_) => {
            if let Some(win) = handle.get_webview_window("clipboard") {
                fit_shape(&win, true);
            }
        }
        tauri::WindowEvent::Destroyed => {
            CLIP_LOADED.store(false, Ordering::SeqCst);
            CLIP_WANT_OPEN.store(false, Ordering::SeqCst);
        }
        _ => {}
    });
    Some((built, true))
}

fn ensure_audio_window(app: &AppHandle) -> Option<(WebviewWindow, bool)> {
    if let Some(existing) = app.get_webview_window("audio") {
        return Some((existing, false));
    }
    AUDIO_LOADED.store(false, Ordering::SeqCst);
    AUDIO_PLACE_BOOT.store(true, Ordering::SeqCst);
    let built = tauri::WebviewWindowBuilder::new(
        app,
        "audio",
        tauri::WebviewUrl::App("index.html?audio=1".into()),
    )
    .title("Аудио")
    .inner_size(380.0, 480.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    fit_shape(&built, true);
    let handle = app.clone();
    built.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_audio(&handle);
        }
        tauri::WindowEvent::Destroyed => {
            AUDIO_LOADED.store(false, Ordering::SeqCst);
            AUDIO_WANT_OPEN.store(false, Ordering::SeqCst);
        }
        _ => {}
    });
    Some((built, true))
}

fn reset_popup_flags(label: &str) {
    match label {
        "clipboard" => {
            CLIP_LOADED.store(false, Ordering::SeqCst);
            CLIP_WANT_OPEN.store(false, Ordering::SeqCst);
            CLIP_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
            CLIP_SLEEP_GEN.fetch_add(1, Ordering::SeqCst);
        }
        "audio" => {
            AUDIO_LOADED.store(false, Ordering::SeqCst);
            AUDIO_WANT_OPEN.store(false, Ordering::SeqCst);
            AUDIO_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
            AUDIO_SLEEP_GEN.fetch_add(1, Ordering::SeqCst);
        }
        _ => {}
    }
}

pub fn destroy_popup_now(app: &AppHandle, label: &str) {
    reset_popup_flags(label);
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.destroy();
    }
}

pub fn destroy_idle_popups(app: &AppHandle) {
    for label in ["clipboard", "audio"] {
        if let Some(win) = app.get_webview_window(label) {
            if !win.is_visible().unwrap_or(false) {
                reset_popup_flags(label);
                let _ = win.destroy();
            }
        }
    }
}

pub fn hide_clipboard(app: &AppHandle) {
    CLIP_WANT_OPEN.store(false, Ordering::SeqCst);
    CLIP_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
    CLIP_WATCH.fetch_add(1, Ordering::SeqCst);
    CLIP_LAST_OPEN_MS.store(0, Ordering::SeqCst);
    super::clipboard_nav::stop();
    hide_popup_window(app, "clipboard");
    if let Some(win) = app.get_webview_window("clipboard") {
        let _ = win.emit("clipboard-hide", ());
        webview_power::set_low_memory(&win, true);
    }
    webview_power::schedule_idle_sleep(app, "clipboard", &CLIP_SLEEP_GEN, POPUP_IDLE_SLEEP);
}

fn watch_popup_dismiss(
    app: AppHandle,
    label: &'static str,
    counter: &'static AtomicU64,
    hide: fn(&AppHandle),
) {
    let gen = counter.fetch_add(1, Ordering::SeqCst) + 1;
    let hwnd_raw = app
        .get_webview_window(label)
        .and_then(|window| window.hwnd().ok())
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0);
    if hwnd_raw == 0 {
        return;
    }
    let opened_at = Instant::now();
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let mut was_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let mut was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
        while counter.load(Ordering::SeqCst) == gen {
            std::thread::sleep(Duration::from_millis(30));
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return;
            }
            let esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
            if opened_at.elapsed() >= POPUP_DISMISS_GRACE
                && esc
                && !was_esc
                && !crate::shell::start_guard::is_suppressing_escape()
            {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || hide(&handle));
                return;
            }
            was_esc = esc;
            let Some(window) = app.get_webview_window(label) else {
                return;
            };
            let down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            if opened_at.elapsed() >= POPUP_DISMISS_GRACE
                && down
                && !was_down
                && !cursor_in_clip(&window)
            {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || hide(&handle));
                return;
            }
            was_down = down;
        }
    });
}

fn is_window_visible_fast(window: &WebviewWindow) -> bool {
    window
        .hwnd()
        .ok()
        .map(|h| unsafe { IsWindowVisible(HWND(h.0)).as_bool() })
        .unwrap_or_else(|| window.is_visible().unwrap_or(false))
}

pub fn on_clipboard_ready(app: &AppHandle) {
    CLIP_LOADED.store(true, Ordering::SeqCst);
    reveal_clipboard_on_main(app, CLIP_OPEN_GEN.load(Ordering::SeqCst));
}

fn reveal_clipboard_on_main(app: &AppHandle, expected_gen: u64) {
    let Some(window) = app.get_webview_window("clipboard") else {
        return;
    };
    let visible = is_window_visible_fast(&window);
    if !should_reveal_popup(
        CLIP_WANT_OPEN.load(Ordering::SeqCst),
        CLIP_OPEN_GEN.load(Ordering::SeqCst),
        expected_gen,
        visible,
    ) {
        return;
    }
    let anchor = CLIP_PENDING_ANCHOR
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    place_clipboard(&window, anchor.as_ref());
    show_clip_window(&window);
    place_clipboard(&window, anchor.as_ref());
    watch_popup_dismiss(app.clone(), "clipboard", &CLIP_WATCH, hide_clipboard);
    super::clipboard_nav::start(app.clone());
    defer_boot_place(window.clone(), &CLIP_PLACE_BOOT, anchor);
}

/// Alt+V / Win+V: компактное окно буфера. В main буфер — через open(..., "clipboard").
pub fn open_clipboard(app: &AppHandle) {
    if clipboard_blocked(app, "clipboard") {
        open(app, "home");
        return;
    }
    remember_paste_target(app);
    let anchor = input_anchor();
    if let Some(state) = app.try_state::<AppState>() {
        // Не трогаем open_mode main — попап живёт отдельно.
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(500);
    }
    webview_power::cancel_idle_sleep(&CLIP_SLEEP_GEN);
    let Some((window, created)) = ensure_clipboard_window(app) else {
        return;
    };
    webview_power::wake(&window);
    let gen = CLIP_OPEN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    CLIP_WANT_OPEN.store(true, Ordering::SeqCst);
    *CLIP_PENDING_ANCHOR
        .lock()
        .unwrap_or_else(|err| err.into_inner()) = anchor;
    CLIP_LAST_OPEN_MS.store(crate::shell::winkey::monotonic_ms(), Ordering::SeqCst);
    place_clipboard(&window, anchor.as_ref());
    let _ = window.emit("clipboard-open", gen);

    let wait_ms = if created || !CLIP_LOADED.load(Ordering::SeqCst) {
        450
    } else {
        120
    };
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(wait_ms));
        if CLIP_OPEN_GEN.load(Ordering::SeqCst) != gen || !CLIP_WANT_OPEN.load(Ordering::SeqCst) {
            return;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            reveal_clipboard_on_main(&target, gen);
        });
    });
}

pub fn toggle_clipboard(app: &AppHandle) {
    let want_open = CLIP_WANT_OPEN.load(Ordering::SeqCst);
    let visible = app
        .get_webview_window("clipboard")
        .is_some_and(|window| is_window_visible_fast(&window));
    if visible || want_open {
        let now = crate::shell::winkey::monotonic_ms();
        let opened = CLIP_LAST_OPEN_MS.load(Ordering::SeqCst);
        if should_ignore_clip_close(now, opened) {
            return;
        }
        hide_clipboard(app);
        return;
    }
    open_clipboard(app);
}

pub fn hide_audio(app: &AppHandle) {
    AUDIO_WANT_OPEN.store(false, Ordering::SeqCst);
    AUDIO_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
    AUDIO_WATCH.fetch_add(1, Ordering::SeqCst);
    hide_popup_window(app, "audio");
    if let Some(win) = app.get_webview_window("audio") {
        let _ = win.emit("audio-hide", ());
        webview_power::set_low_memory(&win, true);
    }
    webview_power::schedule_idle_sleep(app, "audio", &AUDIO_SLEEP_GEN, POPUP_IDLE_SLEEP);
}

pub fn on_audio_ready(app: &AppHandle) {
    AUDIO_LOADED.store(true, Ordering::SeqCst);
    reveal_audio_on_main(app, AUDIO_OPEN_GEN.load(Ordering::SeqCst));
}

fn reveal_audio_on_main(app: &AppHandle, expected_gen: u64) {
    let Some(window) = app.get_webview_window("audio") else {
        return;
    };
    let visible = is_window_visible_fast(&window);
    if !should_reveal_popup(
        AUDIO_WANT_OPEN.load(Ordering::SeqCst),
        AUDIO_OPEN_GEN.load(Ordering::SeqCst),
        expected_gen,
        visible,
    ) {
        return;
    }
    place_audio_at_cursor(&window);
    show_clip_window(&window);
    place_audio_at_cursor(&window);
    watch_popup_dismiss(app.clone(), "audio", &AUDIO_WATCH, hide_audio);
    nudge_audio(window.clone());
}

/// Alt+A: компактное окно выхода и микшера, центр на курсоре.
pub fn open_audio(app: &AppHandle) {
    if app
        .try_state::<AppState>()
        .is_some_and(|state| !guard(&state.prefs).features.on("audio"))
    {
        return;
    }
    webview_power::cancel_idle_sleep(&AUDIO_SLEEP_GEN);
    let Some((window, created)) = ensure_audio_window(app) else {
        return;
    };
    webview_power::wake(&window);
    let gen = AUDIO_OPEN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    AUDIO_WANT_OPEN.store(true, Ordering::SeqCst);
    place_audio_at_cursor(&window);
    let _ = window.emit("audio-open", gen);

    let wait_ms = if created || !AUDIO_LOADED.load(Ordering::SeqCst) {
        450
    } else {
        120
    };
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(wait_ms));
        if AUDIO_OPEN_GEN.load(Ordering::SeqCst) != gen || !AUDIO_WANT_OPEN.load(Ordering::SeqCst) {
            return;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            reveal_audio_on_main(&target, gen);
        });
    });
}

pub fn toggle_audio(app: &AppHandle) {
    let want_open = AUDIO_WANT_OPEN.load(Ordering::SeqCst);
    let visible = app
        .get_webview_window("audio")
        .is_some_and(|window| is_window_visible_fast(&window));
    if visible || want_open {
        hide_audio(app);
        return;
    }
    open_audio(app);
}

fn nudge_audio(window: WebviewWindow) {
    let boot = AUDIO_PLACE_BOOT.swap(false, Ordering::SeqCst);
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        let delays: &[u64] = if boot { &[16, 64, 160] } else { &[32] };
        for delay in delays {
            std::thread::sleep(Duration::from_millis(*delay));
            let win = window.clone();
            let _ = app.run_on_main_thread(move || {
                if win.is_visible().unwrap_or(false) {
                    place_audio_at_cursor(&win);
                }
            });
        }
    });
}

pub fn hide_studio(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("studio") {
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
    webview_power::set_low_memory(&window, false);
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
            | "phone"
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
