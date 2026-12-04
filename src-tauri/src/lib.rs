mod ai;
mod audio;
mod airpods;
mod autostart;
mod bambu;
mod capture;
mod catalog;
mod chat;
mod clipboard;
mod cursorinfo;
mod debug;
mod devices;
mod dispatcher;
mod dock;
mod grok;
mod hotkeys;
mod models;
mod obsidian;
mod overlay_render;
mod overlay_win;
mod panel;
mod panel_layout;
mod panel_profiles;
mod panel_stream;
mod paste;
mod screen_ocr;
mod screen_translate;
mod sensors;
mod state;
mod stats;
mod task_apps;
mod taskbar;
mod tops;
mod translate;
mod vault;
mod window;
mod winkey;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use state::{
    guard, AppState, CaptureState, ChatState, ClipboardState, CursorState, GrokState, NotesState,
    PanelState, StatsState,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !autostart::from_args(&args) {
                window::open_menu(app);
            }
        }))
        .setup(|app| {
            let root = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("lumen"));
            // Страница может вызвать window_prefs, как только состояние
            // зарегистрировано. Размер читаем до этого, иначе поля видят 460×640.
            std::fs::create_dir_all(root.join("images")).ok();
            std::fs::create_dir_all(root.join("note-images")).ok();
            debug::install(&root);
            let prefs = window::load_prefs(&root);
            let autostart = prefs.autostart;
            if let (Some(width), Some(height)) = (prefs.w, prefs.h) {
                debug::note("info", format!("размер {width:.0}×{height:.0} из файла"));
            }
            app.manage(AppState {
                root: root.clone(),
                shortcut_error: Mutex::new(None),
                paste_hwnd: Mutex::new(0),
                paste_focus: Mutex::new(0),
                paste_stream: Mutex::new(0),
                dismiss_on_blur: Mutex::new(false),
                blur_after: Mutex::new(std::time::Instant::now()),
                focus_gen: Mutex::new(0),
                hold_dismiss: Mutex::new(false),
                prefs: Mutex::new(prefs),
                open_mode: Mutex::new(String::from("home")),
            });
            let _ = autostart::apply(autostart);
            let clips = clipboard::load(&root);
            let notes = vault::load(&root);
            let chats = chat::load(&root);
            let panel = panel_layout::load(&root);
            panel_profiles::ensure(&root, &panel);
            let panel_port = panel::load_port_pref(&root);
            app.manage(ClipboardState {
                clips: Mutex::new(clips),
            });
            app.manage(NotesState {
                notes: Mutex::new(notes),
            });
            app.manage(ChatState {
                chats: Mutex::new(chats),
            });
            app.manage(CaptureState {
                session: Mutex::new(None),
            });
            app.manage(StatsState {
                stats: Mutex::new(models::MachineStats::empty()),
            });
            app.manage(CursorState {
                cache: Mutex::new(None),
            });
            app.manage(GrokState {
                cache: Mutex::new(None),
            });
            app.manage(PanelState {
                layout: Mutex::new(panel),
                rev: Mutex::new(1),
                live: Mutex::new(models::PanelLive {
                    port_pref: panel_port.clone(),
                    ..models::PanelLive::default()
                }),
                port: Mutex::new(panel_port),
                resync: std::sync::atomic::AtomicBool::new(false),
                page_req: Mutex::new(None),
            });

            if let Some(studio) = app.get_webview_window("studio") {
                let handle = app.handle().clone();
                studio.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        window::hide_studio(&handle);
                    }
                });
            }

            if let Some(copied) = app.get_webview_window("copied") {
                let handle = app.handle().clone();
                window::fit_shape(&copied, true);
                copied.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        window::hide_copied(&handle);
                    }
                });
            }

            if let Some(audio_win) = app.get_webview_window("audio") {
                let handle = app.handle().clone();
                window::fit_shape(&audio_win, true);
                audio_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        window::hide_audio(&handle);
                    }
                });
            }

            if let Some(clip) = app.get_webview_window("clipboard") {
                let handle = app.handle().clone();
                window::fit_shape(&clip, true);
                clip.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        window::hide_clipboard(&handle);
                    }
                    // Фокус не забираем, иначе пропадает выделение в поле.
                    // Закрытие — клик снаружи и Alt+V, не blur.
                    _ => {}
                });
            }

            for label in ["dock", "dock-tools"] {
                let Some(dock) = app.get_webview_window(label) else {
                    continue;
                };
                let handle = app.handle().clone();
                let name = label.to_string();
                dock.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if let Some(window) = handle.get_webview_window(&name) {
                            let _ = window.hide();
                        }
                    }
                });
            }

            if let Some(win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                window::fit_shape(&win, true);
                window::install_center_width_resize(&win);
                win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        window::hide_main(&handle);
                    }
                    WindowEvent::Focused(false) => window::schedule_hide_on_blur(&handle),
                    WindowEvent::Focused(true) => window::note_focus(&handle),
                    _ => {}
                });
            }

            hotkeys::install(app.handle());
            if let Err(err) = window::install_tray(app.handle()) {
                if let Some(state) = app.try_state::<AppState>() {
                    let mut slot = guard(&state.shortcut_error);
                    if slot.is_none() {
                        *slot = Some(format!("Трей не создался: {err}"));
                    }
                }
                debug::note("error", format!("tray: {err}"));
            }
            debug::note("info", format!("старт Lumen {}", env!("CARGO_PKG_VERSION")));
            clipboard::spawn(app.handle().clone());
            audio::spawn(app.handle().clone());
            stats::spawn(app.handle().clone());
            panel::spawn(app.handle().clone());
            bambu::spawn(app.handle().clone());
            panel_stream::start(app.handle().clone());
            if let Some(state) = app.try_state::<AppState>() {
                devices::spawn(app.handle().clone(), state.root.clone());
            }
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
            vault::notes_update,
            vault::notes_delete,
            obsidian::obsidian_list,
            obsidian::obsidian_read,
            obsidian::obsidian_write,
            obsidian::obsidian_asset,
            obsidian::obsidian_create_from_text,
            obsidian::obsidian_from_clip,
            translate::translate_text,
            capture::capture_begin,
            capture::capture_reveal,
            capture::capture_recognize,
            capture::capture_cancel,
            screen_translate::screen_translate_begin,
            screen_translate::screen_translate_region,
            screen_translate::screen_translate_cancel,
            screen_translate::screen_translate_repeat,
            screen_translate::screen_translate_watch,
            screen_translate::screen_translate_hotkey_hint,
            cursorinfo::cursor_status,
            cursorinfo::cursor_snapshot,
            dispatcher::kill_node_processes,
            dispatcher::kill_program,
            dispatcher::kill_port,
            grok::grok_key_status,
            grok::grok_key_save,
            grok::grok_key_clear,
            grok::grok_key_import,
            grok::grok_usage,
            grok::grok_snapshot,
            bambu::bambu_get,
            bambu::bambu_save,
            ai::ai_config_status,
            ai::ai_config_save,
            ai::ai_config_clear,
            chat::chats_list,
            chat::chats_new,
            chat::chats_delete,
            chat::chats_send,
            stats::stats_now,
            stats::stats_snapshot,
            debug::debug_snapshot,
            debug::debug_report,
            debug::debug_clear_logs,
            debug::debug_log,
            devices::devices_battery,
            devices::devices_snapshot,
            devices::devices_remove,
            panel_layout::panel_layout,
            panel_layout::panel_save,
            panel_layout::panel_live,
            panel_profiles::panel_profiles,
            panel_profiles::panel_profile_use,
            panel_profiles::panel_profile_create,
            panel::panel_resync,
            panel::panel_goto_page,
            panel::panel_ports,
            panel::panel_set_port,
            panel_stream::panel_push_frame,
            panel_stream::panel_stream_status,
            panel_stream::panel_wifi_get,
            panel_stream::panel_wifi_set,
            window::hold_dismiss,
            window::hide_window,
            window::reload_window,
            window::show_window,
            window::open_clipboard_popup,
            window::open_audio_popup,
            audio::audio_snapshot,
            audio::audio_set_device,
            audio::audio_set_level,
            audio::audio_set_muted,
            window::set_audio_follow_plug,
            window::open_panel_studio,
            window::close_panel_studio,
            window::window_prefs,
            window::set_close_outside,
            window::set_remember_last_mode,
            window::set_last_mode,
            window::set_hotkey_hints,
            window::set_hotkey,
            window::set_theme,
            window::set_clipboard_layout,
            window::set_clipboard_close_on_paste,
            window::set_window_size,
            window::set_autostart,
            window::set_pinned,
            window::set_feature,
            window::finish_welcome,
            window::set_taskbar_shown,
            window::set_win_menu,
            dock::dock_boot,
            dock::dock_snapshot,
            dock::dock_activate,
            dock::dock_launch,
            dock::dock_close,
            dock::dock_start,
            dock::dock_search,
            dock::dock_tray_click,
            dock::dock_place,
            dock::dock_reveal,
            dock::set_dock,
            window::set_obsidian_path,
            window::set_obsidian_append_last,
            window::set_load_color_apps,
            window::app_status,
        ])
        .build(tauri::generate_context!())
        .expect("lumen")
        .run(|app, event| match event {
            tauri::RunEvent::Ready => {
                if let Some(state) = app.try_state::<AppState>() {
                    let prefs = guard(&state.prefs).clone();
                    let show = prefs.taskbar_shown;
                    let block_menu = !prefs.win_menu;
                    let root = state.root.clone();
                    taskbar::boot(&root, show);
                    dock::sync(app, &prefs);
                    if block_menu {
                        if let Err(err) = winkey::set_blocked(true) {
                            debug::note("error", format!("меню Win: {err}"));
                        }
                    }
                }
            }
            tauri::RunEvent::Exit => {
                winkey::shutdown();
                taskbar::restore_on_exit();
            }
            _ => {}
        });
}
