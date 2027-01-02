//! Синхронизация питания USB-панели с состоянием ПК:
//! - При уходе Windows в сон (`WM_POWERBROADCAST` / `PBT_APMSUSPEND`),
//!   выключении (`WM_QUERYENDSESSION` / `WM_ENDSESSION`) или выходе из Lumen
//!   уводит в сон ТОЛЬКО подключённый по USB телефон.
//! - При старте Lumen или пробуждении Windows (`PBT_APMRESUMEAUTOMATIC` /
//!   `PBT_APMRESUMESUSPEND`) сразу открывает панель на USB-подключённом телефоне.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::core::debug;
use crate::core::state::guard;
use crate::features::phone_companion;

use super::{build_status, PhonePanelState};

static WATCH_APP: OnceLock<AppHandle> = OnceLock::new();
static WATCH_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_SLEEP_AT: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_RESUME_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn is_power_sync_enabled(app: &AppHandle) -> bool {
    if !crate::core::catalog::enabled(app, "phone_panel") {
        return false;
    }
    app.try_state::<PhonePanelState>()
        .map(|s| {
            let cfg = guard(&s.config);
            cfg.enabled && cfg.usb_power_sync
        })
        .unwrap_or(false)
}

fn build_device_panel_url(app: &AppHandle, device_id: &str) -> Option<String> {
    let status = build_status(app);
    if status.url.is_empty() {
        return None;
    }
    let sep = if status.url.contains('?') { '&' } else { '?' };
    Some(format!(
        "{}{sep}d={}",
        status.url,
        urlencoding::encode(device_id)
    ))
}

fn wait_for_panel_server(app: &AppHandle, max_wait: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < max_wait {
        let Some(state) = app.try_state::<PhonePanelState>() else {
            return false;
        };
        if state.stop.load(Ordering::Relaxed) {
            return false;
        }
        if state.running.load(Ordering::Relaxed) {
            return true;
        }
        thread::sleep(Duration::from_millis(120));
    }
    app.try_state::<PhonePanelState>()
        .map(|s| s.running.load(Ordering::Relaxed))
        .unwrap_or(false)
}

/// Вызывается из `beacon_loop`, когда обнаружен привязанный телефон с `usb_to_pc == true`.
/// В рамках одной эпохи питания (старт ПК / выход из сна) пробуждает устройство ровно один раз.
pub fn on_usb_device_seen(app: &AppHandle, device_id: &str) {
    if !is_power_sync_enabled(app) {
        return;
    }
    let Some(state) = app.try_state::<PhonePanelState>() else {
        return;
    };
    let epoch = state.power_epoch.load(Ordering::Relaxed);
    {
        let mut woken = guard(&state.woken_in_epoch);
        if woken.get(device_id).copied() == Some(epoch) {
            return;
        }
        woken.insert(device_id.to_string(), epoch);
    }

    let handle = app.clone();
    let did = device_id.to_string();
    thread::Builder::new()
        .name("lumen-panel-usb-wake".into())
        .spawn(move || {
            if !wait_for_panel_server(&handle, Duration::from_secs(6)) {
                return;
            }
            let Some(url) = build_device_panel_url(&handle, &did) else {
                return;
            };
            match phone_companion::wake_panel_on_usb_device_blocking(&handle, &did, &url) {
                Ok(name) => {
                    debug::note(
                        "info",
                        format!("phone_panel: авто-открытие панели на USB-устройстве {name}"),
                    );
                }
                Err(err) => {
                    // Если попытка сорвалась (например, телефон ещё просыпается), сбросим отметку,
                    // чтобы следующий маяк повторил попытку.
                    if let Some(st) = handle.try_state::<PhonePanelState>() {
                        let mut woken = guard(&st.woken_in_epoch);
                        if woken.get(&did).copied() == Some(epoch) {
                            woken.remove(&did);
                        }
                    }
                    debug::note("warn", format!("phone_panel: usb wake {did}: {err}"));
                }
            }
        })
        .ok();
}

/// Запускает пробуждение USB-панелей при старте Lumen или выходе Windows из сна.
pub fn trigger_auto_wake(app: AppHandle, bump_epoch: bool, initial_delay_ms: u64) {
    if !is_power_sync_enabled(&app) {
        return;
    }
    let epoch = if let Some(state) = app.try_state::<PhonePanelState>() {
        if bump_epoch {
            let next = state.power_epoch.fetch_add(1, Ordering::SeqCst) + 1;
            guard(&state.woken_in_epoch).clear();
            next
        } else {
            state.power_epoch.load(Ordering::Relaxed)
        }
    } else {
        return;
    };

    thread::Builder::new()
        .name("lumen-panel-auto-wake".into())
        .spawn(move || {
            if initial_delay_ms > 0 {
                thread::sleep(Duration::from_millis(initial_delay_ms));
            }
            if !is_power_sync_enabled(&app) || !wait_for_panel_server(&app, Duration::from_secs(6)) {
                return;
            }
            // Сначала берём устройства, про которые уже известно usb_to_pc == true;
            // если маяки после пробуждения ещё не пришли, пробуем все привязанные с usbOnly:true
            // (Android сам проигнорирует запрос на не-USB телефонах).
            let mut candidates = phone_companion::usb_connected_device_ids(&app);
            if candidates.is_empty() {
                candidates = phone_companion::paired_devices(&app)
                    .into_iter()
                    .map(|d| d.id)
                    .collect();
            }
            for did in candidates {
                let already = app
                    .try_state::<PhonePanelState>()
                    .map(|st| guard(&st.woken_in_epoch).get(&did).copied() == Some(epoch))
                    .unwrap_or(false);
                if already {
                    continue;
                }
                let Some(url) = build_device_panel_url(&app, &did) else {
                    continue;
                };
                if let Ok(name) = phone_companion::wake_panel_on_usb_device_blocking(&app, &did, &url) {
                    if let Some(st) = app.try_state::<PhonePanelState>() {
                        guard(&st.woken_in_epoch).insert(did.clone(), epoch);
                    }
                    debug::note(
                        "info",
                        format!("phone_panel: авто-пробуждение панели на {name}"),
                    );
                }
            }
        })
        .ok();
}

/// Уводит USB-подключённые панели в сон (с дебаунсом, чтобы не слать дважды при выходе).
pub fn sleep_usb_panels_now(app: &AppHandle, reason: &str) {
    if !is_power_sync_enabled(app) {
        return;
    }
    {
        let mut last = guard(&LAST_SLEEP_AT);
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            return;
        }
        *last = Some(Instant::now());
    }
    debug::note("info", format!("phone_panel: сон USB-панелей ({reason})"));
    phone_companion::sleep_usb_panels_blocking(app, 1200);
}

pub fn spawn(app: AppHandle) {
    let _ = WATCH_APP.set(app.clone());
    trigger_auto_wake(app.clone(), false, 1800);
    #[cfg(windows)]
    spawn_windows_power_window();
}

pub fn shutdown(app: &AppHandle) {
    sleep_usb_panels_now(app, "exit");
    #[cfg(windows)]
    {
        let raw = WATCH_HWND.swap(0, Ordering::SeqCst);
        if raw != 0 {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(windows)]
fn spawn_windows_power_window() {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostQuitMessage, RegisterClassW, TranslateMessage, MSG, WINDOW_STYLE, WNDCLASSW,
        WS_EX_TOOLWINDOW,
    };

    const WM_QUERYENDSESSION: u32 = 0x0011;
    const WM_ENDSESSION: u32 = 0x0016;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const WM_CLOSE: u32 = 0x0010;
    const WM_DESTROY: u32 = 0x0002;
    const PBT_APMSUSPEND: usize = 0x0004;
    const PBT_APMRESUMESUSPEND: usize = 0x0007;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

    unsafe extern "system" fn power_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_POWERBROADCAST => {
                let ev = wparam.0;
                if ev == PBT_APMSUSPEND {
                    if let Some(app) = WATCH_APP.get() {
                        sleep_usb_panels_now(app, "windows_suspend");
                    }
                    return LRESULT(1);
                }
                if ev == PBT_APMRESUMEAUTOMATIC || ev == PBT_APMRESUMESUSPEND {
                    let should_fire = {
                        let mut last = guard(&LAST_RESUME_AT);
                        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
                            false
                        } else {
                            *last = Some(Instant::now());
                            true
                        }
                    };
                    if should_fire {
                        if let Some(app) = WATCH_APP.get() {
                            trigger_auto_wake(app.clone(), true, 3000);
                        }
                    }
                    return LRESULT(1);
                }
            }
            WM_QUERYENDSESSION => {
                if let Some(app) = WATCH_APP.get() {
                    sleep_usb_panels_now(app, "windows_shutdown");
                }
                return LRESULT(1);
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    if let Some(app) = WATCH_APP.get() {
                        sleep_usb_panels_now(app, "windows_endsession");
                    }
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    thread::Builder::new()
        .name("lumen-phone-panel-power".into())
        .spawn(move || unsafe {
            let class_name = w!("Lumen.PhonePanelPowerWatch");
            let instance = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(power_wnd_proc),
                hInstance: instance,
                lpszClassName: class_name,
                ..Default::default()
            });
            // Важно: родитель None (не HWND_MESSAGE), иначе Windows не доставляет
            // широковещательные WM_POWERBROADCAST и WM_QUERYENDSESSION.
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name,
                w!("LumenPowerWatch"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            ) else {
                return;
            };
            WATCH_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            WATCH_HWND.store(0, Ordering::SeqCst);
        })
        .ok();
}
