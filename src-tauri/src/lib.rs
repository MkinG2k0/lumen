mod capture;
mod clipboard;
mod grok;
mod paste;
mod cursorinfo;
mod models;
mod sensors;
mod state;
mod stats;
mod translate;
mod vault;
mod window;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use state::{guard, AppState, Vault};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::open(app, "home");
        }))
        .setup(|app| {
            let root = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("lumen"));
            std::fs::create_dir_all(root.join("images")).ok();
            let clips = clipboard::load(&root);
            let (notes, snippets) = vault::load(&root);
            app.manage(AppState {
                root,
                clips: Mutex::new(clips),
                vault: Mutex::new(Vault { notes, snippets }),
                capture: Mutex::new(None),
                stats: Mutex::new(models::MachineStats::empty()),
                shortcut_error: Mutex::new(None),
                cursor_cache: Mutex::new(None),
                paste_hwnd: Mutex::new(0),
                dismiss_on_blur: Mutex::new(false),
                blur_after: Mutex::new(std::time::Instant::now()),
            });

            if let Some(win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        if let Some(window) = handle.get_webview_window("main") {
                            let _ = window.hide();
                        }
                    }
                    WindowEvent::Focused(false) => window::hide_if_clipboard_blur(&handle),
                    _ => {}
                });
            }

            window::install_shortcuts(app.handle());
            if let Err(err) = window::install_tray(app.handle()) {
                if let Some(state) = app.try_state::<AppState>() {
                    let mut slot = guard(&state.shortcut_error);
                    if slot.is_none() {
                        *slot = Some(format!("Трей не создался: {err}"));
                    }
                }
            }
            clipboard::spawn(app.handle().clone());
            stats::spawn(app.handle().clone());
            window::open(app.handle(), "home");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            clipboard::clipboard_list,
            clipboard::clipboard_copy,
            clipboard::clipboard_paste,
            clipboard::clipboard_remove,
            clipboard::clipboard_pin,
            clipboard::clipboard_clear,
            clipboard::clipboard_write,
            vault::notes_list,
            vault::notes_add,
            vault::notes_delete,
            vault::snippets_list,
            vault::snippets_add,
            vault::snippets_delete,
            translate::translate_text,
            capture::capture_begin,
            capture::capture_recognize,
            capture::capture_cancel,
            cursorinfo::cursor_status,
            grok::grok_key_status,
            grok::grok_key_save,
            grok::grok_key_clear,
            grok::grok_key_import,
            grok::grok_usage,
            stats::stats_now,
            window::hide_window,
            window::show_window,
            window::app_status,
        ])
        .run(tauri::generate_context!())
        .expect("lumen");
}
