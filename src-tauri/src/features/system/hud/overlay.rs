use serde::{Deserialize, Serialize};
use tauri::{
    window::Color, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

use super::config::HudConfig;

pub const HUD_WINDOW_LABEL: &str = "hud";
const HUD_WINDOW_VISIBILITY_EVENT: &str = "hud-window-visibility";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudMonitorInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub primary: bool,
}

pub fn list_monitors(app: &AppHandle) -> Vec<HudMonitorInfo> {
    let Some(win) = app
        .get_webview_window(HUD_WINDOW_LABEL)
        .or_else(|| app.get_webview_window("main"))
    else {
        return Vec::new();
    };
    let primary_pos = win
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (*m.position(), *m.size()));
    let Ok(monitors) = win.available_monitors() else {
        return Vec::new();
    };
    monitors
        .into_iter()
        .enumerate()
        .map(|(idx, m)| {
            let pos = *m.position();
            let size = *m.size();
            let primary = primary_pos
                .map(|(pp, ps)| pp.x == pos.x && pp.y == pos.y && ps.width == size.width && ps.height == size.height)
                .unwrap_or(idx == 0);
            let raw_name = m
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Монитор {}", idx + 1));
            let label = format!(
                "{} ({}×{})",
                raw_name.trim_start_matches(r"\\.\"),
                size.width,
                size.height
            );
            HudMonitorInfo {
                id: format!("monitor:{idx}"),
                name: label,
                width: size.width,
                height: size.height,
                x: pos.x,
                y: pos.y,
                scale: m.scale_factor(),
                primary,
            }
        })
        .collect()
}

fn pick_monitor(window: &WebviewWindow, monitor_pref: &str) -> Option<tauri::Monitor> {
    let monitors = window.available_monitors().ok()?;
    if monitors.is_empty() {
        return None;
    }
    if monitor_pref == "cursor" {
        if let Ok(cursor) = window.cursor_position() {
            if let Some(hit) = monitors.iter().find(|m| {
                let p = m.position();
                let s = m.size();
                cursor.x >= p.x as f64
                    && cursor.x < p.x as f64 + s.width as f64
                    && cursor.y >= p.y as f64
                    && cursor.y < p.y as f64 + s.height as f64
            }) {
                return Some(hit.clone());
            }
        }
    }
    if let Some(idx_str) = monitor_pref.strip_prefix("monitor:") {
        if let Ok(idx) = idx_str.parse::<usize>() {
            if let Some(m) = monitors.get(idx) {
                return Some(m.clone());
            }
        }
    }
    window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

/// Применяет Win32-стили click-through (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`).
/// В режиме редактирования (`edit_mode == true`) временно снимает `WS_EX_TRANSPARENT`, чтобы можно было перетаскивать блоки мышью.
pub fn apply_window_styles(window: &WebviewWindow, edit_mode: bool) {
    let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
    let _ = window.set_focusable(false);
    let _ = window.set_ignore_cursor_events(!edit_mode);

    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(foreign.0);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let base_flags = (WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
        let transparent_flag = WS_EX_TRANSPARENT.0 as isize;
        let next = if edit_mode {
            (ex | base_flags) & !transparent_flag
        } else {
            ex | base_flags | transparent_flag
        };
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn ensure_hud_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(HUD_WINDOW_LABEL) {
        return Some(existing);
    }
    let built = WebviewWindowBuilder::new(
        app,
        HUD_WINDOW_LABEL,
        WebviewUrl::App("index.html?hud=1".into()),
    )
    .title("Игровой оверлей")
    .inner_size(1280.0, 720.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    let _ = built.set_background_color(Some(Color(0, 0, 0, 0)));
    let handle = app.clone();
    built.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            hide_immediate(&handle);
        }
    });
    Some(built)
}

/// Синхронизирует видимость, размер на весь выбранный монитор и режим click-through окна `"hud"`.
pub fn sync_window(app: &AppHandle, cfg: &HudConfig, feature_enabled: bool) {
    if !feature_enabled || !cfg.visible {
        hide_immediate(app);
        return;
    }
    let Some(window) = ensure_hud_window(app) else {
        return;
    };

    if let Some(mon) = pick_monitor(&window, &cfg.monitor) {
        let pos = mon.position();
        let size = mon.size();
        let _ = window.set_size(PhysicalSize::new(size.width, size.height));
        let _ = window.set_position(PhysicalPosition::new(pos.x, pos.y));
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(foreign.0),
                    Some(HWND_TOPMOST),
                    pos.x,
                    pos.y,
                    size.width as i32,
                    size.height as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    apply_window_styles(&window, cfg.edit_mode);

    if let Ok(foreign) = window.hwnd() {
        unsafe {
            let _ = ShowWindow(HWND(foreign.0), SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                HWND(foreign.0),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    } else {
        let _ = window.show();
    }
    let _ = app.emit_to(HUD_WINDOW_LABEL, HUD_WINDOW_VISIBILITY_EVENT, true);
}

pub fn hide_immediate(app: &AppHandle) {
    // Keep the WebView2 alive across visibility changes. Destroying it from
    // the UI thread during a hide can stall the entire Windows message loop.
    crate::shell::window::hide_popup_window(app, HUD_WINDOW_LABEL);
    let _ = app.emit_to(HUD_WINDOW_LABEL, HUD_WINDOW_VISIBILITY_EVENT, false);
}
