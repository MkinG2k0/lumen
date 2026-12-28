//! Выделенный высокоприоритетный Win32-поток для всех нативных GPU-окон Lumen.
//!
//! Когда ни одно окно не анимируется — поток спит в `GetMessageW` (0% CPU).
//! Когда хотя бы одно окно анимируется — крутит кадры синхронно с `DwmFlush()`
//! (честная герцовка монитора: 60/120/144/240 Гц), предварительно вычитывая все
//! накопленные Win32-сообщения, чтобы клики и перетаскивания были без задержки.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW, PeekMessageW,
    PostMessageW, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, PM_REMOVE, WM_APP,
    WNDCLASSW, WINDOW_EX_STYLE, WINDOW_STYLE,
};

const WM_RUN_TASKS: u32 = WM_APP + 1;
const DISPATCH_CLASS: windows::core::PCWSTR = w!("Lumen.NativeUiDispatcher");

type Task = Box<dyn FnOnce() + Send + 'static>;
type TickFn = fn(Instant) -> bool;

struct RuntimeHandle {
    hwnd: isize,
    queue: Mutex<VecDeque<Task>>,
}

static RUNTIME: OnceLock<RuntimeHandle> = OnceLock::new();
static TICKERS: Mutex<Vec<TickFn>> = Mutex::new(Vec::new());

thread_local! {
    static ANIMATING: RefCell<bool> = const { RefCell::new(false) };
}

fn ensure_runtime() -> &'static RuntimeHandle {
    RUNTIME.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<isize>(1);
        std::thread::Builder::new()
            .name("lumen-native-ui".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                let hwnd = create_dispatch_window();
                let _ = tx.send(hwnd.0 as isize);
                run_loop();
            })
            .expect("spawn native ui thread");
        let hwnd = rx.recv().unwrap_or(0);
        RuntimeHandle {
            hwnd,
            queue: Mutex::new(VecDeque::new()),
        }
    })
}

/// Ставит задачу в очередь выделенного Native UI потока (неблокирующе).
pub fn post(work: impl FnOnce() + Send + 'static) {
    let rt = ensure_runtime();
    if let Ok(mut queue) = rt.queue.lock() {
        queue.push_back(Box::new(work));
    }
    if rt.hwnd != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(rt.hwnd as *mut _)),
                WM_RUN_TASKS,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// Регистрирует callback покадровой анимации (потокобезопасно, можно вызывать с любого потока).
/// Callback возвращает `true`, пока ему нужны дальнейшие кадры по `DwmFlush()`.
pub fn register_ticker(ticker: TickFn) {
    if let Ok(mut list) = TICKERS.lock() {
        if !list.contains(&ticker) {
            list.push(ticker);
        }
    }
}

/// Пробуждает цикл VSync-анимации (вызывать из Native UI потока при старте анимации).
pub fn request_animation() {
    ANIMATING.with(|flag| *flag.borrow_mut() = true);
}

unsafe fn create_dispatch_window() -> HWND {
    let instance = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(dispatch_proc),
        hInstance: instance,
        lpszClassName: DISPATCH_CLASS,
        ..Default::default()
    });
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        DISPATCH_CLASS,
        w!(""),
        WINDOW_STYLE(0),
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        Some(instance),
        None,
    )
    .unwrap_or_default()
}

unsafe extern "system" fn dispatch_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_RUN_TASKS {
        drain_tasks();
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn drain_tasks() {
    let Some(rt) = RUNTIME.get() else {
        return;
    };
    loop {
        let next = rt
            .queue
            .lock()
            .ok()
            .and_then(|mut queue| queue.pop_front());
        let Some(task) = next else {
            break;
        };
        task();
    }
}

fn tick_all(now: Instant) -> bool {
    let tickers: Vec<TickFn> = TICKERS
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default();
    let mut any_active = false;
    for ticker in tickers {
        if ticker(now) {
            any_active = true;
        }
    }
    any_active
}

unsafe fn run_loop() {
    let mut msg = MSG::default();
    loop {
        let animating = ANIMATING.with(|flag| *flag.borrow());
        if animating {
            // Сначала без задержки обрабатываем все входные события (мышь, клавиши, задачи).
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            drain_tasks();
            let still_active = tick_all(Instant::now());
            ANIMATING.with(|flag| *flag.borrow_mut() = still_active);
            if still_active {
                // Ждём точно следующий VSync композитора Windows (60/120/144/240 Гц).
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
        } else {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                return;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            drain_tasks();
        }
    }
}

/// Информация о мониторе (физические пиксели + DPI-масштаб), полученная напрямую через Win32.
#[derive(Clone, Copy, Debug)]
pub struct MonitorMetrics {
    pub work: RECT,
    pub scale: f32,
}

pub fn primary_monitor() -> MonitorMetrics {
    monitor_metrics(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
}

pub fn monitor_at_cursor() -> (POINT, MonitorMetrics) {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    (pt, monitor_metrics(pt, MONITOR_DEFAULTTONEAREST))
}

fn monitor_metrics(
    pt: POINT,
    flags: windows::Win32::Graphics::Gdi::MONITOR_FROM_FLAGS,
) -> MonitorMetrics {
    unsafe {
        let hmon = MonitorFromPoint(pt, flags);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if !hmon.is_invalid() && GetMonitorInfoW(hmon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        };
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if !hmon.is_invalid()
            && GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x >= 48
        {
            dpi_x as f32 / 96.0
        } else {
            1.0
        };
        MonitorMetrics { work, scale }
    }
}
