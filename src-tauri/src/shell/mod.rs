pub mod autostart;
pub mod dock;
pub mod hotkeys;
pub mod taskbar;
pub mod window;
pub mod winkey;

pub(crate) async fn off_ui<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())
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
