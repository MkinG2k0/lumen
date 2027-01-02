pub mod autostart;
pub mod dock;
pub mod guardian;
pub mod hotkeys;
pub mod native_ui;
pub mod notify;
pub mod start_guard;
pub mod system_notify;
pub mod taskbar;
pub mod window;
pub mod winkey;

use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::core::models::WindowPrefs;

pub fn effective_taskbar_shown(prefs: &WindowPrefs) -> bool {
    !prefs.features.on("taskbar") || prefs.taskbar_shown
}

pub fn effective_block_win_menu(prefs: &WindowPrefs) -> bool {
    prefs.features.on("taskbar") && !prefs.win_menu
}

/// Восстанавливает системные настройки Windows без AppHandle (безопасно для Ctrl+C и panic).
pub fn restore_os_on_exit() {
    crate::features::devices::shutdown();
    crate::features::dictation::restore_on_exit();
    crate::features::audio::volume_osd::restore_on_exit();
    start_guard::restore_on_exit();
    winkey::restore_on_exit();
    system_notify::restore_on_exit();
    crate::features::zones::seamless::restore_on_exit();
    crate::features::zones::win_snap::restore_on_exit();
    crate::features::system::hud::etw::stop_session();
    taskbar::restore_on_exit();
}

/// Полное отключение всех перехватов и возврат Windows в штатное состояние при выходе.
pub fn shutdown_all(app: &tauri::AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    crate::features::devices::shutdown();
    crate::features::dictation::shutdown(app);
    crate::features::audio::volume_osd::shutdown(app);
    crate::features::audio::popup::shutdown();
    crate::features::clipboard::popup::shutdown();
    start_guard::shutdown();
    winkey::shutdown();
    crate::features::zones::shutdown();
    crate::features::system::hud::shutdown(app);
    crate::features::rgb::shutdown(app);
    crate::features::ambilight::shutdown(app);
    crate::features::system::hwmon::shutdown(app);
    crate::features::phone_companion::shutdown(app);
    crate::features::phone_av::shutdown(app);
    crate::features::phone_panel::shutdown(app);
    crate::features::translate::overlay_win::hide();
    crate::features::screenshot::cancel_overlay(app);
    system_notify::shutdown();
    notify::hide_immediate(app);
    dock::start_menu::hide_immediate(app);
    dock::flyout::close_immediate(app);
    dock::preview_win::shutdown();
    dock::reveal_overlay::shutdown();
    dock::tray_drag::cancel();
    dock::tray::stop();
    taskbar::restore_on_exit();
}

pub(crate) async fn off_ui<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())
}

/// Гарантированно ставит задачу в очередь главного цикла Tao асинхронно (с пула Tokio),
/// чтобы `run_on_main_thread` никогда не исполнялся inline внутри WebView2 `WebMessageReceived`
/// (иначе `WebviewWindowBuilder::build()` вызывает WebView2 re-entrancy deadlock).
pub(crate) fn post_to_main(app: &tauri::AppHandle, work: impl FnOnce() + Send + 'static) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = handle.run_on_main_thread(work);
    });
}

pub(crate) async fn run_on_main<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let app = app.clone();
    off_ui(move || {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        app.run_on_main_thread(move || {
            let _ = tx.send(work());
        })
        .map_err(|err| err.to_string())?;
        rx.recv().map_err(|err| err.to_string())
    })
    .await?
}
