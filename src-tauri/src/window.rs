use std::time::{Duration, Instant};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, ShortcutState};

use crate::paste::{input_anchor, remember_paste_target};
use windows::Win32::Foundation::RECT;
use crate::state::{guard, AppState};

pub fn place(window: &WebviewWindow) {
    let Ok(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        cursor.x >= pos.x as f64
            && cursor.x < pos.x as f64 + size.width as f64
            && cursor.y >= pos.y as f64
            && cursor.y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 460.0_f64;
    let height = ((size.height as f64 / scale) - 48.0).clamp(520.0, 700.0);
    let x = pos.x as f64 / scale + (size.width as f64 / scale - width) / 2.0;
    let y = pos.y as f64 / scale + 16.0;
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn place_near_input(window: &WebviewWindow) {
    let Some(anchor) = input_anchor() else {
        place_near_cursor(window);
        return;
    };
    place_near_rect(window, anchor);
}

fn place_near_rect(window: &WebviewWindow, anchor: RECT) {
    let center_x = (anchor.left + anchor.right) as f64 / 2.0;
    let center_y = (anchor.top + anchor.bottom) as f64 / 2.0;
    let Ok(monitors) = window.available_monitors() else {
        place(window);
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        center_x >= pos.x as f64
            && center_x < pos.x as f64 + size.width as f64
            && center_y >= pos.y as f64
            && center_y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        place_near_cursor(window);
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 420.0_f64;
    let height = ((size.height as f64 / scale) - 80.0).clamp(420.0, 560.0);
    let margin = 12.0;
    let gap = 8.0;
    let work_left = pos.x as f64 / scale;
    let work_top = pos.y as f64 / scale;
    let work_right = work_left + size.width as f64 / scale;
    let work_bottom = work_top + size.height as f64 / scale;
    let field_left = anchor.left as f64 / scale;
    let field_top = anchor.top as f64 / scale;
    let field_right = anchor.right as f64 / scale;
    let field_bottom = anchor.bottom as f64 / scale;
    let mut x = field_left;
    let mut y = field_bottom + gap;
    if y + height > work_bottom - margin {
        y = field_top - height - gap;
    }
    if y < work_top + margin {
        y = field_top;
        x = field_right + gap;
        if x + width > work_right - margin {
            x = field_left - width - gap;
        }
    }
    x = x.clamp(work_left + margin, (work_right - width - margin).max(work_left + margin));
    y = y.clamp(work_top + margin, (work_bottom - height - margin).max(work_top + margin));
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn place_near_cursor(window: &WebviewWindow) {
    let Ok(cursor) = window.cursor_position() else {
        place(window);
        return;
    };
    let Ok(monitors) = window.available_monitors() else {
        place(window);
        return;
    };
    let monitor = monitors.into_iter().find(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        cursor.x >= pos.x as f64
            && cursor.x < pos.x as f64 + size.width as f64
            && cursor.y >= pos.y as f64
            && cursor.y < pos.y as f64 + size.height as f64
    });
    let Some(monitor) = monitor else {
        place(window);
        return;
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let pos = monitor.position();
    let width = 420.0_f64;
    let height = ((size.height as f64 / scale) - 80.0).clamp(420.0, 560.0);
    let margin = 12.0;
    let left = pos.x as f64 / scale;
    let top = pos.y as f64 / scale;
    let right = left + size.width as f64 / scale;
    let bottom = top + size.height as f64 / scale;
    let cursor_x = cursor.x / scale;
    let cursor_y = cursor.y / scale;
    let mut x = cursor_x + 14.0;
    let mut y = cursor_y + 18.0;
    if x + width > right - margin {
        x = cursor_x - width - 14.0;
    }
    if y + height > bottom - margin {
        y = cursor_y - height - 18.0;
    }
    x = x.clamp(left + margin, (right - width - margin).max(left + margin));
    y = y.clamp(top + margin, (bottom - height - margin).max(top + margin));
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn hide_if_clipboard_blur(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !*guard(&state.dismiss_on_blur) || Instant::now() < *guard(&state.blur_after) {
        return;
    }
    if guard(&state.capture).is_some() {
        return;
    }
    *guard(&state.dismiss_on_blur) = false;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

pub fn open(app: &AppHandle, mode: &str) {
    remember_paste_target(app);
    if let Some(state) = app.try_state::<AppState>() {
        *guard(&state.dismiss_on_blur) = mode == "clipboard";
        *guard(&state.blur_after) = Instant::now() + Duration::from_millis(280);
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if mode == "clipboard" {
        place_near_input(&window);
    } else {
        place(&window);
    }
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit("visor-open", mode);
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        open(app, "home");
    }
}

pub fn install_shortcuts(app: &AppHandle) {
    let result = app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                if shortcut.matches(Modifiers::ALT, Code::KeyX) {
                    toggle(app);
                } else if shortcut.matches(Modifiers::ALT, Code::KeyV) {
                    open(app, "clipboard");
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
    if let Err(err) = app
        .global_shortcut()
        .register("alt+x")
        .and_then(|_| app.global_shortcut().register("alt+v"))
    {
        if let Some(state) = app.try_state::<AppState>() {
            *guard(&state.shortcut_error) = Some(format!("Сочетание занято: {err}"));
        }
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Показать", true, None::<&str>)?;
    let buffer = MenuItem::with_id(app, "clipboard", "Буфер", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &buffer, &quit])?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Lumen  ·  Alt+X")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => open(app, "home"),
            "clipboard" => open(app, "clipboard"),
            "quit" => app.exit(0),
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

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn show_window(app: AppHandle, mode: String) {
    open(&app, &mode);
}

#[tauri::command]
pub fn app_status(state: tauri::State<'_, AppState>) -> crate::models::AppStatus {
    crate::models::AppStatus {
        shortcut_error: guard(&state.shortcut_error).clone(),
    }
}
