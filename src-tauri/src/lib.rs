mod core;
mod features;
mod shell;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use core::debug;
use core::models::MachineStats;
use core::state::{
    guard, AppState, CaptureState, ChatState, ClipboardState, NotesState,
    PanelState, StatsState,
};
use features::{ambilight, audio, bambu, clipboard, devices, media, phone_companion, prayer, rgb, screenshot, ups, weather, zones};
use features::ai::{chat, config as ai};
use features::notes::{obsidian, vault};
use features::panel::{layout as panel_layout, profiles as panel_profiles, serial as panel, stream as panel_stream};
use features::system::{dispatcher, fans, hud, hwmon, stats};
use features::translate::{capture, screen as screen_translate, text as translate};
use shell::{autostart, dock, hotkeys, taskbar, window, winkey};

pub fn maybe_run_guardian() -> bool {
    shell::guardian::maybe_run_guardian()
}

fn spawn_remaining_features(app: &tauri::AppHandle) {
    let mut spawners: Vec<(&'static str, fn(tauri::AppHandle))> = vec![
        ("clipboard", clipboard::spawn),
        ("audio", audio::spawn),
        ("media", media::spawn),
        ("load", stats::spawn),
        ("sensors", hwmon::spawn),
        ("fans", fans::spawn),
        ("rgb", rgb::spawn),
        ("ambilight", ambilight::spawn),
        ("hud", hud::spawn),
        ("ups", ups::spawn),
        ("prayer", prayer::spawn),
        ("weather", weather::spawn),
        ("bambu", bambu::spawn),
        ("panel", |handle| {
            panel::spawn(handle.clone());
            panel_stream::start(handle);
        }),
        ("phone", phone_companion::spawn),
    ];
    spawners.sort_by_key(|(id, _)| core::catalog::startup_priority(id));
    for (_, spawn_fn) in spawners {
        spawn_fn(app.clone());
    }
}

fn resolve_app_data_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return std::path::PathBuf::from(appdata).join("app.lumen.desktop");
        }
    }
    std::env::temp_dir().join("lumen")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let root = resolve_app_data_dir();
    std::fs::create_dir_all(root.join("images")).ok();
    std::fs::create_dir_all(root.join("note-images")).ok();
    debug::install(&root);

    // Регистрируем все State до Builder::build(), потому что Tauri создаёт
    // окна из tauri.conf.json до setup(); в релизе WebView2 с прогретым кэшем
    // успевает вызвать IPC-команды раньше, чем выполнится setup().
    let prefs = window::load_prefs(&root);
    let autostart = prefs.autostart;
    if let (Some(width), Some(height)) = (prefs.w, prefs.h) {
        debug::note("info", format!("размер {width:.0}×{height:.0} из файла"));
    }
    let clips = clipboard::load(&root);
    let notes = vault::load(&root);
    let chats = chat::load(&root);
    let panel = panel_layout::load(&root);
    panel_profiles::ensure(&root, &panel);
    let panel_port = panel::load_port_pref(&root);

    let setup_root = root.clone();

    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("lumenshot", |ctx, request, responder| {
            screenshot::serve_protocol(ctx.app_handle().clone(), request, responder);
        })
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !autostart::from_args(&args) {
                window::open_menu(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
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
        })
        .manage(bambu::BambuState::new(&root))
        .manage(ClipboardState {
            clips: Mutex::new(clips),
        })
        .manage(NotesState {
            notes: Mutex::new(notes),
        })
        .manage(ChatState {
            chats: Mutex::new(chats),
        })
        .manage(CaptureState {
            session: Mutex::new(None),
        })
        .manage(screenshot::ScreenshotState::default())
        .manage(StatsState {
            stats: Mutex::new(MachineStats::empty()),
        })
        .manage(hwmon::HwMonState::default())
        .manage(fans::new_state(&root))
        .manage(rgb::new_state(&root))
        .manage(ambilight::new_state(&root))
        .manage(hud::new_state(&root))
        .manage(ups::UpsState::default())
        .manage(prayer::PrayerState::default())
        .manage(weather::WeatherState::default())
        .manage(phone_companion::new_state(&root))
        .manage(PanelState {
            layout: Mutex::new(panel),
            rev: Mutex::new(1),
            live: Mutex::new(core::models::PanelLive {
                port_pref: panel_port.clone(),
                ..core::models::PanelLive::default()
            }),
            port: Mutex::new(panel_port),
            resync: std::sync::atomic::AtomicBool::new(false),
            page_req: Mutex::new(None),
        })
        .setup(move |app| {
            if autostart::can_register_current_exe() {
                let _ = autostart::apply(autostart);
            }
            // Приоритет №1: устройства (и их бинды) стартуют сразу после старта setup,
            // не дожидаясь загрузки остальных фич, окон и трея.
            devices::spawn(app.handle().clone(), setup_root.clone());

            if let Some(studio) = app.get_webview_window("studio") {
                let handle = app.handle().clone();
                studio.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        window::hide_studio(&handle);
                    }
                });
            }

            if let Some(shot_win) = app.get_webview_window("screenshot") {
                let handle = app.handle().clone();
                shot_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        screenshot::cancel_overlay(&handle);
                    }
                });
            }

            if let Some(hud_win) = app.get_webview_window(hud::HUD_WINDOW_LABEL) {
                let handle = app.handle().clone();
                let _ = hud_win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                hud_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        hud::overlay::hide_immediate(&handle);
                    }
                });
            }

            if let Some(notice) = app.get_webview_window(shell::notify::NOTICE_WINDOW_LABEL) {
                let handle = app.handle().clone();
                let _ = notice.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                notice.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        shell::notify::hide_immediate(&handle);
                    }
                });
            }

            if let Some(vol_osd) =
                app.get_webview_window(audio::volume_osd::VOLUME_OSD_WINDOW_LABEL)
            {
                let handle = app.handle().clone();
                let _ = vol_osd.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                vol_osd.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        audio::volume_osd::hide_immediate(&handle);
                    }
                });
            }
            if let Some(state) = app.try_state::<AppState>() {
                let vol_osd_enabled = core::state::guard(&state.prefs).audio_volume_osd;
                if vol_osd_enabled {
                    audio::volume_osd::set_enabled(app.handle(), true);
                }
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
                    WindowEvent::Resized(_) => {
                        if let Some(win) = handle.get_webview_window("clipboard") {
                            window::fit_shape(&win, true);
                        }
                    }
                    // Фокус не забираем, иначе пропадает выделение в поле.
                    // Закрытие — клик снаружи и Alt+V, не blur.
                    _ => {}
                });
            }

            for label in ["dock", "dock-tools", "dock-sensors", "dock-flyout", "start-menu"] {
                let Some(dock) = app.get_webview_window(label) else {
                    continue;
                };
                let handle = app.handle().clone();
                let name = label.to_string();
                dock.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if name == "dock-flyout" {
                            dock::flyout::close(&handle);
                        } else if name == "start-menu" {
                            dock::start_menu::close(&handle);
                        } else if let Some(window) = handle.get_webview_window(&name) {
                            let _ = window.hide();
                        }
                    }
                });
            }

            {
                shell::start_guard::init(app.handle().clone());
                shell::system_notify::init(app.handle().clone());
                let tap_handle = app.handle().clone();
                winkey::set_on_tap(move || {
                    let handle = tap_handle.clone();
                    let _ = tap_handle.run_on_main_thread(move || {
                        let _ = dock::start_menu::toggle(&handle);
                    });
                });
                let chord_handle = app.handle().clone();
                winkey::set_on_chord(move |action| {
                    hotkeys::dispatch(&chord_handle, action);
                });
            }

            if let Some(win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                window::register_main_hwnd(&win);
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
            spawn_remaining_features(app.handle());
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
            clipboard::clipboard_pick_dir,
            clipboard::clipboard_save_to_disk,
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
            screenshot::screenshot_begin,
            screenshot::screenshot_pending,
            screenshot::screenshot_frame,
            screenshot::screenshot_reveal,
            screenshot::screenshot_cancel,
            screenshot::screenshot_save,
            screenshot::screenshot_save_region,
            screenshot::screenshot_copy_only,
            screenshot::screenshot_copy_region,
            screenshot::screenshot_ocr_png,
            screenshot::screenshot_list,
            screenshot::screenshot_read,
            screenshot::screenshot_copy_file,
            screenshot::screenshot_ocr_file,
            screenshot::screenshot_open_file,
            screenshot::screenshot_delete_file,
            screenshot::screenshot_open_dir,
            screenshot::screenshot_pick_dir,
            screenshot::screenshot_set_dir,
            screen_translate::screen_translate_begin,
            screen_translate::screen_translate_region,
            screen_translate::screen_translate_cancel,
            screen_translate::screen_translate_repeat,
            screen_translate::screen_translate_watch,
            screen_translate::screen_translate_hotkey_hint,
            dispatcher::kill_node_processes,
            dispatcher::kill_program,
            dispatcher::kill_port,
            dispatcher::dispatcher_snapshot,
            dispatcher::kill_pid,
            dispatcher::kill_dev_group,
            bambu::bambu_get,
            bambu::bambu_save,
            bambu::bambu_status,
            ai::ai_config_status,
            ai::ai_config_save,
            ai::ai_config_clear,
            chat::chats_list,
            chat::chats_new,
            chat::chats_delete,
            chat::chats_send,
            stats::stats_now,
            stats::stats_snapshot,
            hwmon::hwmon_snapshot,
            hwmon::hwmon_reset_stats,
            hwmon::hwmon_poll_now,
            hwmon::hwmon_elevate,
            hwmon::hwmon_reopen,
            fans::fans_snapshot,
            fans::fans_save_config,
            fans::fans_set_master,
            fans::fans_sync_hardware,
            fans::fans_calibrate_start,
            fans::fans_calibrate_cancel,
            fans::fans_import_json,
            fans::fans_import_dialog,
            fans::fans_export_dialog,
            rgb::rgb_snapshot,
            rgb::rgb_save_config,
            rgb::rgb_set_master,
            rgb::rgb_rescan,
            rgb::rgb_launch_openrgb,
            rgb::rgb_install_openrgb,
            rgb::rgb_preview_heartbeat,
            ambilight::ambilight_snapshot,
            ambilight::ambilight_save_config,
            ambilight::ambilight_set_enabled,
            ambilight::ambilight_list_ports,
            ambilight::ambilight_import_rambibox,
            ambilight::ambilight_preview_heartbeat,
            ambilight::ambilight_blackout,
            hud::hud_config,
            hud::hud_save_config,
            hud::hud_telemetry,
            hud::hud_set_visible,
            hud::hud_set_edit_mode,
            hud::hud_cycle_scene,
            hud::hud_reset_stats,
            hud::hud_list_processes,
            hud::hud_list_monitors,
            hud::hud_elevate,
            debug::debug_snapshot,
            debug::debug_report,
            debug::debug_clear_logs,
            debug::debug_log,
            debug::debug_trim_memory,
            devices::devices_battery,
            ups::ups_status,
            ups::ups_command,
            ups::ups_set_var,
            prayer::prayer_status,
            prayer::prayer_refresh,
            prayer::prayer_prefs,
            prayer::set_prayer_prefs,
            prayer::prayer_detect_geo,
            prayer::prayer_test_notify,
            weather::weather_status,
            weather::weather_refresh,
            weather::weather_prefs,
            weather::set_weather_prefs,
            weather::weather_search_city,
            weather::weather_detect_geo,
            phone_companion::phone_companion_info,
            phone_companion::phone_companion_pair,
            phone_companion::phone_companion_unpair,
            phone_companion::phone_companion_status,
            phone_companion::phone_companion_media,
            phone_companion::phone_companion_thumb,
            phone_companion::phone_companion_download,
            phone_companion::phone_companion_copy_photo,
            phone_companion::phone_companion_media_url,
            phone_companion::phone_companion_set_download_dir,
            phone_companion::phone_companion_pick_download_dir,
            phone_companion::phone_companion_open_download_dir,
            phone_companion::phone_companion_pc_files,
            phone_companion::phone_companion_open_pc_file,
            phone_companion::phone_companion_delete_pc_file,
            phone_companion::phone_companion_action,
            phone_companion::phone_companion_upload,
            devices::devices_snapshot,
            devices::devices_remove,
            devices::peripherals_list,
            devices::peripherals_conflicts,
            devices::peripherals_inspect,
            devices::peripherals_config_get,
            devices::peripherals_config_save_device,
            devices::peripherals_mouse_set_dpi,
            devices::peripherals_mouse_set_report_rate,
            devices::peripherals_mouse_test_haptic,
            devices::peripherals_mouse_switch_host,
            devices::peripherals_mouse_read_onboard,
            devices::peripherals_mouse_write_onboard,
            devices::peripherals_headset_state,
            devices::peripherals_headset_set_eq,
            devices::peripherals_headset_set_sidetone,
            devices::peripherals_headset_set_auto_sleep,
            devices::peripherals_headset_set_mic,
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
            shell::window::commands::hold_dismiss,
            shell::window::commands::hide_window,
            shell::window::commands::popup_ready,
            shell::window::commands::reload_window,
            shell::window::commands::show_window,
            shell::window::commands::open_clipboard_popup,
            shell::window::commands::open_audio_popup,
            audio::audio_snapshot,
            audio::audio_set_device,
            audio::audio_set_level,
            audio::audio_set_muted,
            audio::audio_set_input_device,
            audio::audio_set_mic_level,
            audio::audio_set_mic_muted,
            audio::audio_toggle_mic_mute,
            media::media_snapshot,
            media::media_action,
            media::media_seek,
            media::media_set_volume,
            media::media_set_muted,
            shell::window::commands::set_audio_follow_plug,
            shell::window::commands::set_audio_volume_osd,
            shell::window::commands::set_audio_volume_osd_style,
            shell::window::commands::set_audio_volume_osd_side,
            audio::volume_osd::volume_osd_hover,
            audio::volume_osd::volume_osd_snapshot,
            audio::volume_osd::volume_osd_set_level,
            audio::volume_osd::volume_osd_toggle_mute,
            shell::window::commands::open_panel_studio,
            shell::window::commands::close_panel_studio,
            shell::window::commands::window_prefs,
            shell::window::commands::set_close_outside,
            shell::window::commands::set_remember_last_mode,
            shell::window::commands::set_last_mode,
            shell::window::commands::set_hotkey_hints,
            shell::window::commands::set_hotkey,
            shell::window::commands::set_theme,
            shell::window::commands::set_clipboard_layout,
            shell::window::commands::set_clipboard_close_on_paste,
            shell::window::commands::set_clipboard_show_save_button,
            shell::window::commands::set_clipboard_save_dir,
            shell::window::commands::set_clipboard_size,
            shell::window::commands::set_window_size,
            shell::window::commands::set_window_placement,
            shell::notify::notify_show,
            shell::notify::notify_dismiss,
            shell::notify::notify_hover,
            shell::notify::notify_snapshot,
            shell::notify::set_notifications_prefs,
            shell::window::commands::set_autostart,
            shell::window::commands::set_pinned,
            shell::window::commands::set_feature,
            shell::window::commands::install_extension,
            shell::window::commands::uninstall_extension,
            shell::window::commands::get_extension_setting,
            shell::window::commands::set_extension_setting,
            shell::window::commands::finish_welcome,
            shell::window::commands::set_taskbar_shown,
            shell::window::commands::set_win_menu,
            shell::dock::commands::dock_boot,
            shell::dock::commands::dock_snapshot,
            shell::dock::commands::dock_activate,
            shell::dock::commands::dock_launch,
            shell::dock::commands::dock_close,
            shell::dock::commands::dock_start,
            shell::dock::commands::dock_search,
            shell::dock::commands::dock_tray_click,
            shell::dock::commands::dock_tray_action,
            shell::dock::commands::dock_tray_move,
            shell::dock::commands::dock_apps_reorder,
            shell::dock::commands::dock_apps_dragging,
            shell::dock::commands::dock_app_menu_open,
            shell::dock::commands::dock_app_menu_info,
            shell::dock::commands::dock_app_menu_action,
            shell::dock::tray_drag::dock_tray_drag_start,
            shell::dock::commands::dock_place,
            shell::dock::commands::dock_reveal,
            shell::dock::commands::dock_reveal_zone_preview,
            shell::dock::commands::set_dock,
            shell::dock::editor::dock_editor_boot,
            shell::dock::editor::dock_editor_open,
            shell::dock::editor::dock_editor_close,
            shell::dock::editor::set_shell_layout,
            shell::dock::modules::dock_module_place,
            shell::dock::flyout::dock_flyout_toggle,
            shell::dock::flyout::dock_flyout_resize,
            shell::dock::flyout::dock_flyout_close,
            shell::dock::flyout::dock_flyout_focusable,
            shell::dock::flyout::dock_flyout_state,
            shell::dock::flyout::dock_open_settings,
            shell::dock::start_menu::start_menu_boot,
            shell::dock::start_menu::set_start_menu,
            shell::dock::start_menu::start_menu_toggle,
            shell::dock::start_menu::start_menu_close,
            shell::dock::start_menu::start_menu_catalog,
            shell::dock::start_menu::start_menu_set_pins,
            shell::dock::start_menu::start_menu_reset_pins,
            shell::dock::start_menu::start_menu_launch,
            shell::dock::start_menu::start_menu_open_location,
            shell::dock::start_menu::start_menu_quick_action,
            shell::dock::preview_win::dock_preview_show,
            shell::dock::preview_win::dock_preview_hide,
            shell::dock::lang::dock_lang_list,
            shell::dock::lang::dock_lang_set,
            shell::dock::notifications::dock_notifications_list,
            shell::dock::notifications::dock_notification_dismiss,
            shell::dock::notifications::dock_notifications_clear,
            shell::dock::notifications::dock_dnd_set,
            shell::dock::quick::dock_quick_state,
            shell::dock::quick::dock_wifi_toggle,
            shell::dock::quick::dock_wifi_list,
            shell::dock::quick::dock_wifi_connect,
            shell::dock::quick::dock_wifi_disconnect,
            shell::dock::quick::dock_bt_toggle,
            shell::dock::quick::dock_bt_list,
            shell::dock::quick::dock_bt_toggle_device,
            shell::dock::quick::dock_night_light_toggle,
            shell::dock::quick::dock_volume_set,
            shell::dock::quick::dock_volume_mute,
            shell::dock::quick::dock_audio_outputs,
            shell::dock::quick::dock_audio_select,
            shell::dock::quick::dock_mic_mute,
            shell::window::commands::pick_obsidian_folder,
            shell::window::commands::set_obsidian_path,
            shell::window::commands::set_obsidian_append_last,
            shell::window::commands::set_load_color_apps,
            shell::window::commands::set_ups_link,
            shell::window::commands::set_ups_show_temperature,
            shell::window::commands::set_panel_ignored_ports,
            shell::window::commands::app_status,
            shell::window::commands::reset_all_data,
            shell::window::config_bundle::export_config_bundle,
            shell::window::config_bundle::export_config_save_dialog,
            shell::window::config_bundle::import_config_open_dialog,
            shell::window::config_bundle::import_config_bundle,
            zones::set_zones,
            zones::zones_move,
            zones::zones_cycle,
            zones::zones_fancyzones_layouts,
        ])
        .build(tauri::generate_context!())
        .expect("lumen")
        .run(|app, event| match event {
            tauri::RunEvent::Ready => {
                if let Some(state) = app.try_state::<AppState>() {
                    let prefs = guard(&state.prefs).clone();
                    let show = shell::effective_taskbar_shown(&prefs);
                    let block_menu = shell::effective_block_win_menu(&prefs);
                    let root = state.root.clone();
                    taskbar::boot(&root, show);
                    zones::boot(app, &root, zones::is_active(&prefs));
                    shell::start_guard::boot(&root, block_menu);
                    shell::system_notify::sync(
                        app,
                        prefs.notifications.enabled && prefs.notifications.replace_system,
                    );
                    dock::sync(app, &prefs);
                    if block_menu {
                        if let Err(err) = winkey::set_blocked(true) {
                            debug::note("error", format!("меню Win: {err}"));
                        }
                        dock::start_menu::warmup(app.clone());
                    }
                    if prefs.is_active("capture") {
                        screenshot::warmup(app.clone());
                    }
                }
            }
            tauri::RunEvent::ExitRequested { .. } => {
                shell::shutdown_all(app);
            }
            tauri::RunEvent::Exit => {
                shell::shutdown_all(app);
            }
            _ => {}
        });
}
