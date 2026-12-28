use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(windows)]
fn apply_memory_level(window: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = window.with_webview(move |wv| unsafe {
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(windows))]
fn apply_memory_level(_window: &WebviewWindow, _low: bool) {}

pub fn set_low_memory(window: &WebviewWindow, low: bool) {
    apply_memory_level(window, low);
}

#[cfg(windows)]
pub fn wake(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        let _ = controller.SetIsVisible(true);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
        }
    });
}

#[cfg(not(windows))]
pub fn wake(_window: &WebviewWindow) {}

/// Вызывать только когда окно уже скрыто (`!window.is_visible().unwrap_or(false)`).
#[cfg(windows)]
pub fn sleep_now(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;

    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        // SetIsVisible(false) обязателен до TrySuspend.
        let _ = controller.SetIsVisible(false);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| {
                    crate::core::debug::trim_working_set();
                    Ok(())
                }));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn sleep_now(_window: &WebviewWindow) {}

pub fn cancel_idle_sleep(counter: &'static AtomicU64) {
    counter.fetch_add(1, Ordering::SeqCst);
}

pub fn schedule_idle_sleep(
    app: &AppHandle,
    label: &'static str,
    counter: &'static AtomicU64,
    delay: Duration,
) {
    let gen = counter.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        if counter.load(Ordering::SeqCst) != gen {
            return;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if counter.load(Ordering::SeqCst) != gen {
                return;
            }
            if let Some(win) = target.get_webview_window(label) {
                if !win.is_visible().unwrap_or(false) {
                    sleep_now(&win);
                }
            }
        });
    });
}
