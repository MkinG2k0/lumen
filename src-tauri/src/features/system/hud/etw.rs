use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HWND};
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
    CONTROLTRACE_HANDLE, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
    EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0,
    EVENT_TRACE_LOGFILEW_1, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
    PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME,
    TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Performance::QueryPerformanceFrequency;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetForegroundWindow, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SW_SHOWNORMAL,
};

use super::fps::{is_process_ignored, normalize_process_name, GraphicsApi};

const SESSION_NAME: &str = "LumenHudFpsSession";

/// Microsoft-Windows-DXGI {CA11C036-0102-4A2D-A6AD-F03CFED5D3C9}
const DXGI_PROVIDER: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
/// Microsoft-Windows-D3D9 {783ACA0A-790E-4D7F-8451-AA850511C6B9}
const D3D9_PROVIDER: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
/// Microsoft-Windows-DxgKrnl {802EC45A-1E99-4B83-9920-87C98277BA9D}
const DXGKRNL_PROVIDER: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudProcessInfo {
    pub pid: u32,
    pub name: String,
    pub title: String,
    pub ignored: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PresentEvent {
    pub pid: u32,
    pub ts_ms: f64,
    pub api: GraphicsApi,
}

pub type PresentCallback = Arc<dyn Fn(PresentEvent) + Send + Sync + 'static>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtwStatus {
    Stopped,
    Running,
    AccessDenied,
    Error,
}

fn qpc_freq_hz() -> f64 {
    static FREQ: OnceLock<f64> = OnceLock::new();
    *FREQ.get_or_init(|| unsafe {
        let mut freq: i64 = 0;
        if QueryPerformanceFrequency(&mut freq).is_ok() && freq > 0 {
            freq as f64
        } else {
            10_000_000.0
        }
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn query_process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let name = full
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full)
            .to_string();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }
}

pub fn foreground_process() -> Option<(u32, String)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let name = query_process_name(pid)?;
        Some((pid, name))
    }
}

pub fn list_windowed_processes(custom_ignored: &[String]) -> Vec<HudProcessInfo> {
    struct Ctx {
        by_pid: HashMap<u32, String>,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: windows::Win32::Foundation::LPARAM) -> windows::core::BOOL {
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return true.into();
        }
        let title_len = unsafe { GetWindowTextLengthW(hwnd) };
        if title_len <= 0 {
            return true.into();
        }
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 {
            return true.into();
        }
        let mut buf = vec![0u16; (title_len + 1) as usize];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if copied <= 0 {
            return true.into();
        }
        let title = String::from_utf16_lossy(&buf[..copied as usize]).trim().to_string();
        if title.is_empty() {
            return true.into();
        }
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
        ctx.by_pid.entry(pid).or_insert(title);
        true.into()
    }

    let mut ctx = Ctx {
        by_pid: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            windows::Win32::Foundation::LPARAM(&mut ctx as *mut Ctx as isize),
        );
    }

    let mut out = Vec::new();
    for (pid, title) in ctx.by_pid {
        let Some(name) = query_process_name(pid) else {
            continue;
        };
        let ignored = is_process_ignored(&name, custom_ignored);
        out.push(HudProcessInfo {
            pid,
            name,
            title,
            ignored,
        });
    }
    out.sort_by(|a, b| {
        a.ignored
            .cmp(&b.ignored)
            .then_with(|| normalize_process_name(&a.name).cmp(&normalize_process_name(&b.name)))
    });
    out
}

fn alloc_trace_properties_buf(total_bytes: usize) -> Vec<u64> {
    let word = std::mem::size_of::<u64>();
    vec![0u64; total_bytes.div_ceil(word)]
}

/// Останавливает зависшую или активную ETW-сессию `LumenHudFpsSession`.
pub fn stop_session() {
    let mut name_wide = to_wide(SESSION_NAME);
    let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let total_size = props_size + name_wide.len() * 2 + 64;
    let mut buf = alloc_trace_properties_buf(total_size);
    let buf_bytes = (buf.len() * std::mem::size_of::<u64>()) as u32;
    unsafe {
        let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
        props.Wnode.BufferSize = buf_bytes;
        props.LoggerNameOffset = props_size as u32;
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE { Value: 0 },
            PCWSTR(name_wide.as_mut_ptr()),
            props,
            EVENT_TRACE_CONTROL_STOP,
        );
    }
}

struct CallbackBox {
    cb: PresentCallback,
    freq_hz: f64,
    start_qpc: Mutex<Option<i64>>,
}

unsafe extern "system" fn event_record_callback(record: *mut EVENT_RECORD) {
    if record.is_null() {
        return;
    }
    let rec = unsafe { &*record };
    if rec.UserContext.is_null() {
        return;
    }
    let ctx = unsafe { &*(rec.UserContext as *const CallbackBox) };

    let provider = rec.EventHeader.ProviderId;
    let event_id = rec.EventHeader.EventDescriptor.Id;

    // Фильтруем только Present-события без оверхеда на лишние ETW-пакеты:
    // - DXGI: Present_Start (42), PresentMultiplaneOverlay_Start (55), Present1_Start (64)
    // - D3D9: Present_Start (1)
    // - DxgKrnl: Present_Info / PresentHistory_Start (184, 171, 215) — покрывает Vulkan / OpenGL / DX12
    let api = if provider == DXGI_PROVIDER {
        match event_id {
            42 | 55 | 64 => GraphicsApi::Dxgi,
            _ => return,
        }
    } else if provider == D3D9_PROVIDER {
        match event_id {
            1 => GraphicsApi::D3d9,
            _ => return,
        }
    } else if provider == DXGKRNL_PROVIDER {
        match event_id {
            184 | 171 | 215 => GraphicsApi::DxgKrnl,
            _ => return,
        }
    } else {
        return;
    };

    let pid = rec.EventHeader.ProcessId;
    if pid == 0 {
        return;
    }

    let raw_ts = rec.EventHeader.TimeStamp;
    let base = {
        let mut slot = ctx.start_qpc.lock().unwrap_or_else(|e| e.into_inner());
        *slot.get_or_insert(raw_ts)
    };
    let delta_ticks = raw_ts.saturating_sub(base);
    let ts_ms = (delta_ticks as f64) * 1000.0 / ctx.freq_hz;

    (ctx.cb)(PresentEvent { pid, ts_ms, api });
}

/// Запускает реальную ETW-сессию и блокируется в `ProcessTrace` до остановки `stop_flag`.
/// Возвращает `Err((EtwStatus, String))` если не хватило прав или произошла ошибка.
pub fn run_etw_loop(
    stop_flag: Arc<AtomicBool>,
    on_present: PresentCallback,
    on_status: impl Fn(EtwStatus, Option<String>) + Send + Sync + 'static,
) {
    stop_session();

    let name_wide = to_wide(SESSION_NAME);
    let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let total_size = props_size + name_wide.len() * 2 + 64;
    let mut buf = alloc_trace_properties_buf(total_size);
    let buf_bytes = (buf.len() * std::mem::size_of::<u64>()) as u32;

    let mut session_handle = CONTROLTRACE_HANDLE { Value: 0 };
    let start_err = unsafe {
        let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
        props.Wnode.BufferSize = buf_bytes;
        props.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        props.Wnode.ClientContext = 1; // QPC high-resolution timestamps
        props.BufferSize = 64; // 64 KB buffers
        props.MinimumBuffers = 4;
        props.MaximumBuffers = 16;
        props.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        props.FlushTimer = 1;
        props.LoggerNameOffset = props_size as u32;

        StartTraceW(
            &mut session_handle,
            PCWSTR(name_wide.as_ptr()),
            props,
        )
    };

    if start_err == ERROR_ACCESS_DENIED {
        on_status(
            EtwStatus::AccessDenied,
            Some(
                "Для захвата FPS через Windows ETW требуются права администратора или группа Performance Log Users."
                    .into(),
            ),
        );
        return;
    }

    if start_err != ERROR_SUCCESS && start_err != ERROR_ALREADY_EXISTS {
        on_status(
            EtwStatus::Error,
            Some(format!("StartTraceW не запустился (код {})", start_err.0)),
        );
        return;
    }

    // Включаем провайдеры Present (DXGI, D3D9, DxgKrnl)
    unsafe {
        let _ = EnableTraceEx2(
            session_handle,
            &DXGI_PROVIDER,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            TRACE_LEVEL_INFORMATION as u8,
            0,
            0,
            0,
            None,
        );
        let _ = EnableTraceEx2(
            session_handle,
            &D3D9_PROVIDER,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            TRACE_LEVEL_INFORMATION as u8,
            0,
            0,
            0,
            None,
        );
        // DxgKrnl keyword 0x40 (Present) — минимизирует нагрузку на CPU
        let _ = EnableTraceEx2(
            session_handle,
            &DXGKRNL_PROVIDER,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            TRACE_LEVEL_INFORMATION as u8,
            0x40,
            0,
            0,
            None,
        );
    }

    let cb_box = Box::new(CallbackBox {
        cb: on_present,
        freq_hz: qpc_freq_hz(),
        start_qpc: Mutex::new(None),
    });
    let cb_ptr = Box::into_raw(cb_box);

    let mut logger_name = to_wide(SESSION_NAME);
    let mut logfile = EVENT_TRACE_LOGFILEW {
        LoggerName: PWSTR(logger_name.as_mut_ptr()),
        Anonymous1: EVENT_TRACE_LOGFILEW_0 {
            ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD,
        },
        Anonymous2: EVENT_TRACE_LOGFILEW_1 {
            EventRecordCallback: Some(event_record_callback),
        },
        Context: cb_ptr as *mut c_void,
        ..Default::default()
    };

    let trace_handle: PROCESSTRACE_HANDLE = unsafe { OpenTraceW(&mut logfile) };
    if trace_handle.Value == u64::MAX {
        stop_session();
        unsafe {
            drop(Box::from_raw(cb_ptr));
        }
        on_status(
            EtwStatus::Error,
            Some("Не удалось открыть ETW-поток (OpenTraceW)".into()),
        );
        return;
    }

    on_status(EtwStatus::Running, None);

    // Сторожевой поток останавливает ETW-сессию, как только выставлен stop_flag
    let stop_watcher = stop_flag.clone();
    let watcher_done = Arc::new(AtomicBool::new(false));
    let watcher_done_bg = watcher_done.clone();
    thread::spawn(move || {
        while !watcher_done_bg.load(Ordering::Relaxed) {
            if stop_watcher.load(Ordering::Relaxed) {
                stop_session();
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
    });

    let handles = [trace_handle];
    let _ = unsafe { ProcessTrace(&handles, None, None) };
    watcher_done.store(true, Ordering::Relaxed);

    unsafe {
        let _ = CloseTrace(trace_handle);
        drop(Box::from_raw(cb_ptr));
    }
    if !stop_flag.load(Ordering::Relaxed) {
        stop_session();
    }
    on_status(EtwStatus::Stopped, None);
}

/// Перезапускает Lumen с правами администратора через UAC, чтобы ETW-сессия и hwmon работали без ограничений.
pub fn relaunch_elevated(parent_hwnd: Option<HWND>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let dir_str = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".into());
    let dir = to_wide(&dir_str);

    let res = unsafe {
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
        ShellExecuteW(
            parent_hwnd,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR(dir.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    let code = res.0 as isize;
    if code <= 32 {
        return Err(if code == 5 {
            "Запрос UAC отклонён пользователем".into()
        } else {
            format!("Не удалось запросить права администратора (код {code})")
        });
    }
    Ok(())
}

/// Монотонный таймер в миллисекундах для сверки свежести кадров.
pub fn mono_now_ms() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let start = EPOCH.get_or_init(Instant::now);
    start.elapsed().as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::alloc_trace_properties_buf;
    use windows::Win32::System::Diagnostics::Etw::EVENT_TRACE_PROPERTIES;

    #[test]
    fn trace_properties_buffer_is_properly_aligned_and_sized() {
        let requested = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + 13;
        let buf = alloc_trace_properties_buf(requested);
        let align = std::mem::align_of::<EVENT_TRACE_PROPERTIES>();
        assert_eq!((buf.as_ptr() as usize) % align, 0);
        assert!(buf.len() * std::mem::size_of::<u64>() >= requested);
    }
}
