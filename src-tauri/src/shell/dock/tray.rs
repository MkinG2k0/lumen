use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EnumChildWindows, FindWindowExW, FindWindowW, GetClientRect, GetMessageW,
    GetWindowThreadProcessId, IsWindow, KillTimer, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SendMessageTimeoutW, SendNotifyMessageW, SetTimer, SetWindowPos,
    TranslateMessage, HWND_BROADCAST, HWND_TOPMOST, MSG, MSGFLT_ALLOW, SMTO_ABORTIFHUNG,
    SMTO_NORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_CLOSE, WM_COPYDATA, WM_DESTROY,
    WM_TIMER, WM_USER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::icons::{bgra_png, disc_icon, sharp_tray_icon, tray_hicon_png};
use super::win32::{hwnd_key, process_path, send_timeout};
use super::windows::class_name;
use super::{DockTray, TrayTarget};

const SHELLTRAY_MAGIC: u32 = 0x3475_3423;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;

const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_STATE: u32 = 0x08;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 0x01;

const TB_BUTTONCOUNT: u32 = 0x0418;
const TB_GETBUTTON: u32 = 0x0417;
const TB_GETITEMRECT: u32 = 0x041D;
const TB_GETBUTTONTEXTW: u32 = 0x044B;
const TBSTATE_HIDDEN: u8 = 0x08;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedTrayPacket {
    pub(crate) dw_message: u32,
    pub(crate) hwnd: usize,
    pub(crate) uid: u32,
    pub(crate) flags: u32,
    pub(crate) callback: u32,
    pub(crate) hicon_raw: usize,
    pub(crate) tip: String,
    pub(crate) state: Option<u32>,
    pub(crate) state_mask: Option<u32>,
    pub(crate) version: Option<u32>,
    pub(crate) guid: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct TrayEntry {
    pub(crate) hwnd: usize,
    pub(crate) uid: u32,
    pub(crate) callback: u32,
    pub(crate) tip: String,
    pub(crate) icon: Option<String>,
    pub(crate) state: u32,
    pub(crate) version: u32,
    pub(crate) guid: Option<String>,
    pub(crate) exe_path: Option<String>,
}

#[derive(Default, Debug)]
pub(crate) struct PromotionTable {
    by_guid: HashMap<String, bool>,
    by_exe_uid: HashMap<(String, u32), bool>,
}

impl PromotionTable {
    pub(crate) fn is_promoted(&self, guid: Option<&str>, exe: Option<&str>, uid: u32) -> bool {
        if let Some(g) = guid {
            if let Some(&promoted) = self.by_guid.get(&g.to_ascii_lowercase()) {
                return promoted;
            }
        }
        if let Some(path) = exe {
            if let Some(&promoted) = self.by_exe_uid.get(&(normalize_path(path), uid)) {
                return promoted;
            }
        }
        false
    }
}

static PROXY_GATE: Mutex<()> = Mutex::new(());
static PROXY_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_REAL_TRAY: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

fn tray_store() -> &'static Mutex<Vec<TrayEntry>> {
    static STORE: OnceLock<Mutex<Vec<TrayEntry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Vec::new()))
}

fn promotion_cache() -> &'static Mutex<Option<(Instant, PromotionTable)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, PromotionTable)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn ensure_started() {
    let _gate = PROXY_GATE.lock().unwrap_or_else(|err| err.into_inner());
    let existing = PROXY_HWND.load(Ordering::SeqCst);
    if existing != 0 {
        let hwnd = HWND(existing as *mut std::ffi::c_void);
        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return;
        }
        PROXY_HWND.store(0, Ordering::SeqCst);
    }

    let (tx, rx) = mpsc::sync_channel::<isize>(1);
    let spawned = std::thread::Builder::new()
        .name("lumen-tray-proxy".into())
        .spawn(move || run_proxy_loop(tx));
    if spawned.is_ok() {
        let _ = rx.recv_timeout(Duration::from_secs(2));
    }
}

pub(crate) fn stop() {
    let _gate = PROXY_GATE.lock().unwrap_or_else(|err| err.into_inner());
    let raw = PROXY_HWND.swap(0, Ordering::SeqCst);
    if raw != 0 {
        let hwnd = HWND(raw as *mut std::ffi::c_void);
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
    tray_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clear();
}

fn run_proxy_loop(ready_tx: mpsc::SyncSender<isize>) {
    unsafe {
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_CREATED_MSG.store(taskbar_created, Ordering::SeqCst);
        let initial_real = crate::shell::taskbar::find_real_shell_tray_wnd()
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        LAST_REAL_TRAY.store(initial_real, Ordering::SeqCst);

        let Ok(instance) = GetModuleHandleW(None) else {
            let _ = ready_tx.send(0);
            return;
        };

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proxy_wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            let _ = ready_tx.send(0);
            return;
        }

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("Shell_TrayWnd"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            let _ = ready_tx.send(0);
            return;
        };

        if hwnd.0.is_null() {
            let _ = ready_tx.send(0);
            return;
        }

        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        PROXY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = SetTimer(Some(hwnd), 1, 2000, None);
        let _ = ready_tx.send(hwnd.0 as isize);

        if taskbar_created != 0 {
            let _ = SendNotifyMessageW(HWND_BROADCAST, taskbar_created, WPARAM(0), LPARAM(0));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        PROXY_HWND.compare_exchange(hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst).ok();
    }
}

unsafe extern "system" fn proxy_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COPYDATA => handle_copydata(hwnd, wparam, lparam),
        WM_TIMER => {
            if wparam.0 == 1 {
                if FindWindowW(w!("Shell_TrayWnd"), None).ok() != Some(hwnd) {
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                let current_real = crate::shell::taskbar::find_real_shell_tray_wnd()
                    .map(|h| h.0 as isize)
                    .unwrap_or(0);
                if current_real != 0 {
                    let prev = LAST_REAL_TRAY.swap(current_real, Ordering::SeqCst);
                    if prev != current_real {
                        let tc = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
                        if tc != 0 {
                            let _ = SendNotifyMessageW(HWND_BROADCAST, tc, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = KillTimer(Some(hwnd), 1);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let tc = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
            if msg >= WM_USER && msg <= 0xFFFF && msg != tc {
                if let Some(real) = crate::shell::taskbar::find_real_shell_tray_wnd() {
                    if real != hwnd && IsWindow(Some(real)).as_bool() {
                        let mut forwarded = 0usize;
                        let _ = SendMessageTimeoutW(
                            real,
                            msg,
                            wparam,
                            lparam,
                            SMTO_ABORTIFHUNG | SMTO_NORMAL,
                            250,
                            Some(&mut forwarded),
                        );
                        return LRESULT(forwarded as isize);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn handle_copydata(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if lparam.0 == 0 {
        return LRESULT(0);
    }
    let cds = &*(lparam.0 as *const COPYDATASTRUCT);
    let mut parsed_msg = None;

    if cds.dwData == 1 && !cds.lpData.is_null() && cds.cbData > 0 {
        let len = (cds.cbData as usize).min(4096);
        let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, len);
        if let Some(pkt) = parse_shell_tray_data(bytes) {
            parsed_msg = Some(pkt.dw_message);
            let icon = if matches!(pkt.dw_message, NIM_ADD | NIM_MODIFY)
                && (pkt.flags & NIF_ICON) != 0
                && pkt.hicon_raw != 0
            {
                tray_hicon_png(windows::Win32::UI::WindowsAndMessaging::HICON(
                    pkt.hicon_raw as *mut std::ffi::c_void,
                ))
            } else {
                None
            };
            let exe_path = if matches!(pkt.dw_message, NIM_ADD | NIM_MODIFY) && pkt.hwnd != 0 {
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(
                    HWND(pkt.hwnd as *mut std::ffi::c_void),
                    Some(&mut pid),
                );
                if pid != 0 {
                    process_path(pid)
                } else {
                    None
                }
            } else {
                None
            };
            let mut store = tray_store().lock().unwrap_or_else(|err| err.into_inner());
            apply_packet(&mut store, pkt, icon, exe_path);
        }
    }

    let timeout_ms = if cds.dwData == 1 { 500 } else { 1000 };
    let mut forwarded = 0usize;
    if let Some(real) = crate::shell::taskbar::find_real_shell_tray_wnd() {
        if real != hwnd && IsWindow(Some(real)).as_bool() {
            let _ = SendMessageTimeoutW(
                real,
                WM_COPYDATA,
                wparam,
                lparam,
                SMTO_ABORTIFHUNG | SMTO_NORMAL,
                timeout_ms,
                Some(&mut forwarded),
            );
        }
    }

    if matches!(parsed_msg, Some(NIM_ADD | NIM_MODIFY | NIM_SETVERSION)) && forwarded == 0 {
        return LRESULT(1);
    }
    LRESULT(forwarded as isize)
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes(slice.try_into().ok()?))
}

fn parse_guid_le(bytes: &[u8], offset: usize) -> Option<String> {
    let d1 = read_u32_le(bytes, offset)?;
    let d2 = read_u16_le(bytes, offset + 4)?;
    let d3 = read_u16_le(bytes, offset + 6)?;
    let d4 = bytes.get(offset + 8..offset + 16)?;
    if d1 == 0 && d2 == 0 && d3 == 0 && d4.iter().all(|&b| b == 0) {
        return None;
    }
    Some(format!(
        "{{{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
        d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
    ))
}

pub(crate) fn parse_shell_tray_data(bytes: &[u8]) -> Option<ParsedTrayPacket> {
    if bytes.len() < 32 {
        return None;
    }
    let signature = read_u32_le(bytes, 0)?;
    if signature != SHELLTRAY_MAGIC {
        return None;
    }
    let dw_message = read_u32_le(bytes, 4)?;
    let cb_size = read_u32_le(bytes, 8)?;
    if cb_size < 24 {
        return None;
    }
    let hwnd_raw = read_u32_le(bytes, 12)?;
    let hwnd = (hwnd_raw as i32 as isize) as usize;
    let uid = read_u32_le(bytes, 16)?;
    let flags = read_u32_le(bytes, 20)?;
    let callback = read_u32_le(bytes, 24)?;
    let hicon_raw = (read_u32_le(bytes, 28)? as i32 as isize) as usize;

    let struct_end = (8usize.saturating_add(cb_size as usize)).min(bytes.len());
    let tip_end = (32 + 256).min(struct_end);
    let tip = if tip_end > 32 {
        let mut units = Vec::with_capacity((tip_end - 32) / 2);
        for chunk in bytes[32..tip_end].chunks_exact(2) {
            let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        String::from_utf16_lossy(&units).trim().to_string()
    } else {
        String::new()
    };

    let (state, state_mask) = if bytes.len() >= 296 && cb_size >= 288 {
        (read_u32_le(bytes, 288), read_u32_le(bytes, 292))
    } else {
        (None, None)
    };
    let version = if bytes.len() >= 812 && cb_size >= 804 {
        read_u32_le(bytes, 808)
    } else {
        None
    };
    let guid = if (flags & NIF_GUID) != 0 && bytes.len() >= 960 && cb_size >= 952 {
        parse_guid_le(bytes, 944)
    } else {
        None
    };

    Some(ParsedTrayPacket {
        dw_message,
        hwnd,
        uid,
        flags,
        callback,
        hicon_raw,
        tip,
        state,
        state_mask,
        version,
        guid,
    })
}

pub(crate) fn apply_packet(
    entries: &mut Vec<TrayEntry>,
    pkt: ParsedTrayPacket,
    icon: Option<String>,
    exe_path: Option<String>,
) {
    let idx = entries.iter().position(|entry| {
        if let (Some(eg), Some(pg)) = (entry.guid.as_deref(), pkt.guid.as_deref()) {
            if eg.eq_ignore_ascii_case(pg) {
                return true;
            }
        }
        entry.hwnd == pkt.hwnd && entry.uid == pkt.uid
    });

    match pkt.dw_message {
        NIM_DELETE => {
            if let Some(i) = idx {
                entries.remove(i);
            }
        }
        NIM_SETVERSION => {
            if let (Some(i), Some(ver)) = (idx, pkt.version) {
                entries[i].version = ver;
            }
        }
        NIM_ADD | NIM_MODIFY => {
            if let Some(i) = idx {
                let entry = &mut entries[i];
                if pkt.hwnd != 0 {
                    entry.hwnd = pkt.hwnd;
                }
                if (pkt.flags & NIF_MESSAGE) != 0 {
                    entry.callback = pkt.callback;
                }
                if (pkt.flags & NIF_TIP) != 0 {
                    entry.tip = pkt.tip;
                }
                if (pkt.flags & NIF_ICON) != 0 && icon.is_some() {
                    entry.icon = icon;
                }
                if (pkt.flags & NIF_STATE) != 0 {
                    if let (Some(st), Some(mask)) = (pkt.state, pkt.state_mask) {
                        entry.state = (entry.state & !mask) | (st & mask);
                    }
                }
                if (pkt.flags & NIF_GUID) != 0 && pkt.guid.is_some() {
                    entry.guid = pkt.guid;
                }
                if entry.exe_path.is_none() && exe_path.is_some() {
                    entry.exe_path = exe_path;
                }
            } else if pkt.hwnd != 0 {
                let state = if (pkt.flags & NIF_STATE) != 0 {
                    match (pkt.state, pkt.state_mask) {
                        (Some(st), Some(mask)) => st & mask,
                        _ => 0,
                    }
                } else {
                    0
                };
                entries.push(TrayEntry {
                    hwnd: pkt.hwnd,
                    uid: pkt.uid,
                    callback: if (pkt.flags & NIF_MESSAGE) != 0 {
                        pkt.callback
                    } else {
                        0
                    },
                    tip: if (pkt.flags & NIF_TIP) != 0 {
                        pkt.tip
                    } else {
                        String::new()
                    },
                    icon,
                    state,
                    version: 0,
                    guid: pkt.guid,
                    exe_path,
                });
            }
        }
        _ => {}
    }
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('/', "\\").to_ascii_lowercase()
}

pub(crate) fn parse_braced_guid(raw: &str) -> Option<GUID> {
    let trimmed = raw.trim().trim_start_matches('{').trim_end_matches('}');
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    if parts[0].len() != 8
        || parts[1].len() != 4
        || parts[2].len() != 4
        || parts[3].len() != 4
        || parts[4].len() != 12
    {
        return None;
    }
    let data1 = u32::from_str_radix(parts[0], 16).ok()?;
    let data2 = u16::from_str_radix(parts[1], 16).ok()?;
    let data3 = u16::from_str_radix(parts[2], 16).ok()?;
    let d34 = u16::from_str_radix(parts[3], 16).ok()?;
    let mut data4 = [0u8; 8];
    data4[0] = (d34 >> 8) as u8;
    data4[1] = (d34 & 0xFF) as u8;
    for (idx, chunk) in parts[4].as_bytes().chunks_exact(2).enumerate() {
        let hex = std::str::from_utf8(chunk).ok()?;
        data4[2 + idx] = u8::from_str_radix(hex, 16).ok()?;
    }
    Some(GUID {
        data1,
        data2,
        data3,
        data4,
    })
}

fn resolve_known_folder_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('{') {
        if let Some(close) = rest.find('}') {
            let guid_str = &rest[..close];
            if let Some(guid) = parse_braced_guid(guid_str) {
                unsafe {
                    if let Ok(pwstr) = SHGetKnownFolderPath(&guid, KNOWN_FOLDER_FLAG(0), None) {
                        let base = pwstr_to_string(pwstr);
                        CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
                        let tail = rest[close + 1..].trim_start_matches(['\\', '/']);
                        if !base.is_empty() {
                            return if tail.is_empty() {
                                normalize_path(&base)
                            } else {
                                normalize_path(&format!("{base}\\{tail}"))
                            };
                        }
                    }
                }
            }
        }
    }
    normalize_path(trimmed)
}

unsafe fn pwstr_to_string(pwstr: PWSTR) -> String {
    if pwstr.0.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *pwstr.0.add(len) != 0 {
        len += 1;
        if len > 1024 {
            break;
        }
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(pwstr.0, len))
}

fn reg_read_string(hkey: HKEY, name: &str) -> Option<String> {
    let value_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut kind = REG_VALUE_TYPE(0);
    let mut buf = [0u8; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok()
    };
    if !ok || kind != REG_SZ || size < 2 {
        return None;
    }
    let units: Vec<u16> = buf[..(size as usize).min(buf.len())]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|u| *u != 0)
        .collect();
    let text = String::from_utf16_lossy(&units).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn reg_read_dword(hkey: HKEY, name: &str) -> Option<u32> {
    let value_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut kind = REG_VALUE_TYPE(0);
    let mut buf = [0u8; 4];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok()
    };
    if !ok || kind != REG_DWORD || size != 4 {
        return None;
    }
    Some(u32::from_le_bytes(buf))
}

fn load_promotion_table() -> PromotionTable {
    let mut table = PromotionTable::default();
    let root_name: Vec<u16> = "Control Panel\\NotifyIconSettings\0".encode_utf16().collect();
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(root_name.as_ptr()),
            Some(0),
            KEY_READ,
            &mut root,
        )
        .is_err()
        {
            return table;
        }
        let mut index = 0u32;
        let mut name_buf = [0u16; 256];
        loop {
            let mut name_len = name_buf.len() as u32;
            let res = RegEnumKeyExW(
                root,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            );
            index += 1;
            if res.is_err() {
                break;
            }
            let subkey_name = &name_buf[..(name_len as usize).min(name_buf.len() - 1)];
            let mut sub_z = Vec::with_capacity(subkey_name.len() + 1);
            sub_z.extend_from_slice(subkey_name);
            sub_z.push(0);
            let mut sub = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_z.as_ptr()), Some(0), KEY_READ, &mut sub).is_ok() {
                let promoted = reg_read_dword(sub, "IsPromoted").is_some_and(|v| v != 0);
                if let Some(guid) = reg_read_string(sub, "IconGuid") {
                    table
                        .by_guid
                        .insert(guid.to_ascii_lowercase(), promoted);
                }
                if let (Some(exe), Some(uid)) = (
                    reg_read_string(sub, "ExecutablePath"),
                    reg_read_dword(sub, "UID"),
                ) {
                    let resolved = resolve_known_folder_path(&exe);
                    table.by_exe_uid.insert((resolved, uid), promoted);
                }
                let _ = RegCloseKey(sub);
            }
        }
        let _ = RegCloseKey(root);
    }
    table
}

fn with_promotions<R>(f: impl FnOnce(&PromotionTable) -> R) -> R {
    let mut guard = promotion_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    let refresh = match guard.as_ref() {
        Some((at, _)) => at.elapsed() >= Duration::from_secs(5),
        None => true,
    };
    if refresh {
        *guard = Some((Instant::now(), load_promotion_table()));
    }
    let (_, ref table) = guard.as_ref().expect("promotion table populated");
    f(table)
}

const SYSTEM_DUPLICATE_TRAY_GUIDS: &[&str] = &[
    "7820ae72-23e3-4229-82c1-e41cb67d5b9c", // Clock
    "7820ae73-23e3-4229-82c1-e41cb67d5b9c", // Volume (SndVolSSO)
    "7820ae74-23e3-4229-82c1-e41cb67d5b9c", // Network (pnidui)
    "7820ae75-23e3-4229-82c1-e41cb67d5b9c", // Power / Battery (batmeter)
    "7820ae76-23e3-4229-82c1-e41cb67d5b9c", // Action Center
    "7820ae83-23e3-4229-82c1-e41cb67d5b9c", // Volume (Windows 11)
];

/// Встроенные системные значки Windows (`explorer.exe`), которые дублируют
/// собственные элементы панели Lumen (часы, звук, сеть, питание, уведомления)
/// и на Windows 11 не открывают системный флайаут при клике.
pub(crate) fn is_system_duplicate_tray_icon(guid: Option<&str>) -> bool {
    let Some(raw) = guid else {
        return false;
    };
    let normalized = raw.trim().trim_start_matches('{').trim_end_matches('}');
    if normalized.is_empty() {
        return false;
    }
    SYSTEM_DUPLICATE_TRAY_GUIDS
        .iter()
        .any(|blocked| normalized.eq_ignore_ascii_case(blocked))
}

pub(crate) fn tray_pref_key(
    guid: Option<&str>,
    exe_path: Option<&str>,
    uid: u32,
    fallback_id: &str,
) -> String {
    if let Some(g) = guid.map(str::trim).filter(|g| !g.is_empty()) {
        return format!("guid:{}", g.to_ascii_lowercase());
    }
    if let Some(path) = exe_path.map(str::trim).filter(|p| !p.is_empty()) {
        return format!("exe:{}:{uid}", normalize_path(path));
    }
    fallback_id.to_string()
}

pub(crate) fn apply_tray_order(
    mut items: Vec<(DockTray, String)>,
    order: &[String],
) -> Vec<DockTray> {
    if order.is_empty() {
        return items.into_iter().map(|(tray, _)| tray).collect();
    }
    let pos: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, key)| (key.as_str(), i))
        .collect();
    items.sort_by_key(|(_, key)| pos.get(key.as_str()).copied().unwrap_or(usize::MAX));
    items.into_iter().map(|(tray, _)| tray).collect()
}

pub(crate) fn compute_tray_move_order(
    current: &[(String, String, bool)],
    prev_order: &[String],
    moved_id: &str,
    target_hidden: bool,
    target_index: Option<usize>,
) -> Vec<String> {
    let Some((_, moved_key, _)) = current.iter().find(|(id, _, _)| id == moved_id) else {
        return prev_order.to_vec();
    };
    let moved_key = moved_key.clone();
    let mut seen = std::collections::HashSet::new();
    seen.insert(moved_key.clone());

    let mut visible_keys = Vec::new();
    let mut hidden_keys = Vec::new();
    for (id, key, hidden) in current {
        if id == moved_id || !seen.insert(key.clone()) {
            continue;
        }
        if *hidden {
            hidden_keys.push(key.clone());
        } else {
            visible_keys.push(key.clone());
        }
    }

    let dest = if target_hidden {
        &mut hidden_keys
    } else {
        &mut visible_keys
    };
    let at = target_index.unwrap_or(dest.len()).min(dest.len());
    dest.insert(at, moved_key);

    let mut out = Vec::with_capacity(visible_keys.len() + hidden_keys.len() + prev_order.len());
    out.extend(visible_keys);
    out.extend(hidden_keys);
    for key in prev_order {
        if seen.insert(key.clone()) {
            out.push(key.clone());
        }
    }
    out
}

pub(crate) fn sync_registry_promotion(
    guid: Option<&str>,
    exe_path: Option<&str>,
    uid: u32,
    promoted: bool,
) {
    let target_guid = guid.map(|g| g.trim().to_ascii_lowercase());
    let target_exe = exe_path.map(normalize_path);
    if target_guid.is_none() && target_exe.is_none() {
        return;
    }
    let root_name: Vec<u16> = "Control Panel\\NotifyIconSettings\0".encode_utf16().collect();
    let val_name: Vec<u16> = "IsPromoted\0".encode_utf16().collect();
    let dword = if promoted { 1u32 } else { 0u32 }.to_le_bytes();
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(root_name.as_ptr()),
            Some(0),
            KEY_READ,
            &mut root,
        )
        .is_err()
        {
            return;
        }
        let mut index = 0u32;
        let mut name_buf = [0u16; 256];
        loop {
            let mut name_len = name_buf.len() as u32;
            let res = RegEnumKeyExW(
                root,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            );
            index += 1;
            if res.is_err() {
                break;
            }
            let subkey_name = &name_buf[..(name_len as usize).min(name_buf.len() - 1)];
            let mut sub_z = Vec::with_capacity(subkey_name.len() + 1);
            sub_z.extend_from_slice(subkey_name);
            sub_z.push(0);
            let mut sub = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_z.as_ptr()), Some(0), KEY_READ, &mut sub).is_ok() {
                let matches_guid = target_guid.as_deref().is_some_and(|tg| {
                    reg_read_string(sub, "IconGuid")
                        .is_some_and(|g| g.trim().to_ascii_lowercase() == tg)
                });
                let matches_exe = !matches_guid
                    && target_exe.as_deref().is_some_and(|te| {
                        reg_read_string(sub, "ExecutablePath")
                            .is_some_and(|e| resolve_known_folder_path(&e) == te)
                            && reg_read_dword(sub, "UID") == Some(uid)
                    });
                let _ = RegCloseKey(sub);
                if matches_guid || matches_exe {
                    let mut write_sub = HKEY::default();
                    if RegOpenKeyExW(
                        root,
                        PCWSTR(sub_z.as_ptr()),
                        Some(0),
                        KEY_SET_VALUE,
                        &mut write_sub,
                    )
                    .is_ok()
                    {
                        let _ = RegSetValueExW(
                            write_sub,
                            PCWSTR(val_name.as_ptr()),
                            Some(0),
                            REG_DWORD,
                            Some(&dword),
                        );
                        let _ = RegCloseKey(write_sub);
                    }
                    break;
                }
            }
        }
        let _ = RegCloseKey(root);
    }
    if let Ok(mut guard) = promotion_cache().lock() {
        *guard = None;
    }
}

pub(crate) fn list_tray(
    visibility: &HashMap<String, bool>,
    order: &[String],
) -> (Vec<DockTray>, HashMap<String, TrayTarget>) {
    if super::SHOWN.load(Ordering::SeqCst) {
        ensure_started();
    }

    let entries = {
        let mut store = tray_store().lock().unwrap_or_else(|err| err.into_inner());
        store.retain(|entry| {
            let hwnd = HWND(entry.hwnd as *mut std::ffi::c_void);
            !hwnd.0.is_null() && unsafe { IsWindow(Some(hwnd)).as_bool() }
        });
        store.clone()
    };

    if !entries.is_empty() {
        return with_promotions(|promotions| {
            let mut pairs = Vec::new();
            let mut targets = HashMap::new();
            for entry in entries {
                if pairs.len() >= 48 {
                    break;
                }
                if (entry.state & NIS_HIDDEN) != 0 {
                    continue;
                }
                if is_system_duplicate_tray_icon(entry.guid.as_deref()) {
                    continue;
                }
                let hwnd = HWND(entry.hwnd as *mut std::ffi::c_void);
                let id = match entry.guid.as_deref() {
                    Some(g) => format!("guid:{g}"),
                    None => format!("hwnd:{:x}:{}", entry.hwnd, entry.uid),
                };
                let pref_key = tray_pref_key(
                    entry.guid.as_deref(),
                    entry.exe_path.as_deref(),
                    entry.uid,
                    &id,
                );
                let promoted = visibility
                    .get(&pref_key)
                    .copied()
                    .or_else(|| visibility.get(&id).copied())
                    .unwrap_or_else(|| {
                        promotions.is_promoted(
                            entry.guid.as_deref(),
                            entry.exe_path.as_deref(),
                            entry.uid,
                        )
                    });
                let icon = entry
                    .icon
                    .or_else(|| sharp_tray_icon(hwnd))
                    .unwrap_or_else(|| disc_icon(&format!("{}:{}", entry.tip, entry.uid)));
                targets.insert(
                    id.clone(),
                    TrayTarget {
                        hwnd: entry.hwnd,
                        callback: entry.callback,
                        uid: entry.uid,
                        version: entry.version,
                        pref_key: pref_key.clone(),
                        guid: entry.guid,
                        exe_path: entry.exe_path,
                    },
                );
                pairs.push((
                    DockTray {
                        id,
                        tip: entry.tip,
                        icon,
                        hidden: !promoted,
                    },
                    pref_key,
                ));
            }
            (apply_tray_order(pairs, order), targets)
        });
    }

    list_legacy_tray(visibility, order)
}

fn list_legacy_tray(
    visibility: &HashMap<String, bool>,
    order: &[String],
) -> (Vec<DockTray>, HashMap<String, TrayTarget>) {
    let mut icons = Vec::new();
    let mut targets = HashMap::new();
    unsafe {
        if let Some(tray) = crate::shell::taskbar::find_real_shell_tray_wnd() {
            if let Ok(notify) =
                FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), None)
            {
                read_toolbars(notify, false, &mut icons, &mut targets);
            }
        }
        if let Ok(overflow) = FindWindowW(w!("NotifyIconOverflowWindow"), None) {
            read_toolbars(overflow, true, &mut icons, &mut targets);
        }
    }
    let pairs: Vec<(DockTray, String)> = icons
        .into_iter()
        .map(|mut icon| {
            let key = targets
                .get(&icon.id)
                .map(|t| t.pref_key.clone())
                .unwrap_or_else(|| icon.id.clone());
            if let Some(&promoted) = visibility.get(&key).or_else(|| visibility.get(&icon.id)) {
                icon.hidden = !promoted;
            }
            (icon, key)
        })
        .collect();
    (apply_tray_order(pairs, order), targets)
}

#[repr(C)]
struct TbButton {
    bitmap: i32,
    command: i32,
    state: u8,
    style: u8,
    _pad: [u8; 6],
    data: u64,
    string: i64,
}

struct Remote {
    process: windows::Win32::Foundation::HANDLE,
    mem: *mut std::ffi::c_void,
}

impl Drop for Remote {
    fn drop(&mut self) {
        unsafe {
            if !self.mem.is_null() {
                let _ = VirtualFreeEx(self.process, self.mem, 0, MEM_RELEASE);
            }
            let _ = CloseHandle(self.process);
        }
    }
}

pub(crate) fn read_toolbars(
    root: HWND,
    hidden: bool,
    icons: &mut Vec<DockTray>,
    targets: &mut HashMap<String, TrayTarget>,
) {
    let mut bars = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            Some(root),
            Some(enum_toolbar),
            LPARAM(&mut bars as *mut Vec<HWND> as isize),
        );
    }
    for hwnd in bars {
        read_toolbar(hwnd, hidden, icons, targets);
    }
}

unsafe extern "system" fn enum_toolbar(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let bars = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if class_name(hwnd) == "ToolbarWindow32" {
        bars.push(hwnd);
    }
    BOOL(1)
}

pub(crate) fn read_toolbar(
    toolbar: HWND,
    force_hidden: bool,
    icons: &mut Vec<DockTray>,
    targets: &mut HashMap<String, TrayTarget>,
) {
    let count = send_timeout(toolbar, TB_BUTTONCOUNT, WPARAM(0), LPARAM(0)).unwrap_or(0);
    if count == 0 || count > 64 {
        return;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(toolbar, Some(&mut pid));
    }
    let Some(remote) = Remote::open(pid) else {
        return;
    };
    let shot = toolbar_bitmap(toolbar);
    for index in 0..count {
        if icons.len() >= 48 {
            break;
        }
        let button = match remote.button(toolbar, index) {
            Some(value) => value,
            None => continue,
        };
        let hidden = force_hidden || (button.state & TBSTATE_HIDDEN) != 0;
        let tip = remote.text(toolbar, button.command).unwrap_or_default();
        if tip.trim().is_empty() && button.command == 0 {
            continue;
        }
        let target = remote.target(button.data);
        let cropped = remote.rect(toolbar, index).and_then(|rect| {
            let span = (rect.right - rect.left).max(rect.bottom - rect.top);
            shot.as_ref()
                .and_then(|image| crop_png(image, rect))
                .map(|png| (span, png))
        });
        let icon = match cropped {
            Some((span, png)) if span >= 28 => png,
            fallback => target
                .and_then(|(hwnd, _, _)| sharp_tray_icon(hwnd))
                .or_else(|| fallback.map(|(_, png)| png))
                .unwrap_or_else(|| disc_icon(&format!("{tip}:{}", button.command))),
        };
        let id = format!("{}:{}:{}", hwnd_key(toolbar), index, button.command);
        if let Some((hwnd, callback, uid)) = target {
            let mut target_pid = 0u32;
            unsafe {
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut target_pid));
            }
            let exe_path = (target_pid != 0).then(|| process_path(target_pid)).flatten();
            let pref_key = tray_pref_key(None, exe_path.as_deref(), uid as u32, &id);
            targets.insert(
                id.clone(),
                TrayTarget {
                    hwnd: hwnd.0 as usize,
                    callback,
                    uid: uid as u32,
                    version: 0,
                    pref_key,
                    guid: None,
                    exe_path,
                },
            );
        }
        icons.push(DockTray {
            id,
            tip,
            icon,
            hidden,
        });
    }
}

pub(crate) struct Shot {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) bgra: Vec<u8>,
}

pub(crate) fn toolbar_bitmap(hwnd: HWND) -> Option<Shot> {
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).ok()?;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < 4 || height < 4 || width > 2000 || height > 800 {
            return None;
        }
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let Some(bitmap) = bitmap else {
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            return None;
        };
        let old = SelectObject(mem, bitmap.into());
        let ok = print_window(hwnd, mem, 2) || print_window(hwnd, mem, 0);
        let bgra = if ok {
            std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec()
        } else {
            Vec::new()
        };
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);
        if bgra.is_empty() {
            return None;
        }
        Some(Shot {
            width,
            height,
            bgra,
        })
    }
}

pub(crate) fn crop_png(shot: &Shot, rect: RECT) -> Option<String> {
    let left = rect.left.clamp(0, shot.width - 1);
    let top = rect.top.clamp(0, shot.height - 1);
    let right = rect.right.clamp(left + 1, shot.width);
    let bottom = rect.bottom.clamp(top + 1, shot.height);
    let width = right - left;
    let height = bottom - top;
    if width < 2 || height < 2 {
        return None;
    }
    let mut raw = Vec::with_capacity((width * height * 4) as usize);
    for y in top..bottom {
        let row = (y * shot.width * 4) as usize;
        let start = row + (left * 4) as usize;
        let end = start + (width * 4) as usize;
        raw.extend_from_slice(&shot.bgra[start..end]);
    }
    let luma = raw
        .chunks(4)
        .map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32)
        .sum::<u32>()
        / (raw.len() as u32 / 4).max(1);
    if luma < 12 {
        return None;
    }
    bgra_png(&raw, width as u32, height as u32)
}

fn print_window(hwnd: HWND, hdc: windows::Win32::Graphics::Gdi::HDC, flags: u32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    unsafe { PrintWindow(hwnd.0, hdc.0, flags) != 0 }
}

impl Remote {
    fn open(pid: u32) -> Option<Self> {
        unsafe {
            let process = OpenProcess(
                PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_QUERY_INFORMATION,
                false,
                pid,
            )
            .ok()?;
            let mem = VirtualAllocEx(
                process,
                None,
                4096,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            );
            if mem.is_null() {
                let _ = CloseHandle(process);
                return None;
            }
            Some(Self { process, mem })
        }
    }

    fn button(&self, toolbar: HWND, index: usize) -> Option<TbButton> {
        self.reset(std::mem::size_of::<TbButton>());
        let code = send_timeout(
            toolbar,
            TB_GETBUTTON,
            WPARAM(index),
            LPARAM(self.mem as isize),
        )?;
        if code == 0 {
            return None;
        }
        let mut button = TbButton {
            bitmap: 0,
            command: 0,
            state: 0,
            style: 0,
            _pad: [0; 6],
            data: 0,
            string: 0,
        };
        self.read(
            self.mem,
            std::slice::from_mut(&mut button).as_mut_ptr() as *mut _,
            std::mem::size_of::<TbButton>(),
        )?;
        Some(button)
    }

    fn rect(&self, toolbar: HWND, index: usize) -> Option<RECT> {
        self.reset(std::mem::size_of::<RECT>());
        let code = send_timeout(
            toolbar,
            TB_GETITEMRECT,
            WPARAM(index),
            LPARAM(self.mem as isize),
        )?;
        if code == 0 {
            return None;
        }
        let mut rect = RECT::default();
        self.read(
            self.mem,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>(),
        )?;
        Some(rect)
    }

    fn text(&self, toolbar: HWND, command: i32) -> Option<String> {
        self.reset(512);
        let chars = send_timeout(
            toolbar,
            TB_GETBUTTONTEXTW,
            WPARAM(command as usize),
            LPARAM(self.mem as isize),
        )?;
        if chars == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; chars.min(200)];
        self.read(self.mem, buf.as_mut_ptr() as *mut _, buf.len() * 2)?;
        Some(
            String::from_utf16_lossy(&buf)
                .trim_end_matches('\0')
                .trim()
                .to_string(),
        )
    }

    fn target(&self, data: u64) -> Option<(HWND, u32, usize)> {
        if data < 0x10000 {
            return None;
        }
        let mut buf = [0u8; 24];
        self.read(data as *const _, buf.as_mut_ptr(), buf.len())?;
        let hwnd_bits = usize::from_ne_bytes(buf[0..8].try_into().ok()?);
        let uid = u32::from_ne_bytes(buf[8..12].try_into().ok()?) as usize;
        let callback = u32::from_ne_bytes(buf[12..16].try_into().ok()?);
        let hwnd = HWND(hwnd_bits as *mut _);
        unsafe {
            if hwnd.0.is_null()
                || !IsWindow(Some(hwnd)).as_bool()
                || !(0x400..=0xFFFF).contains(&callback)
            {
                return None;
            }
        }
        Some((hwnd, callback, uid))
    }

    fn reset(&self, size: usize) {
        let zeros = vec![0u8; size.min(4096)];
        unsafe {
            let _ = WriteProcessMemory(
                self.process,
                self.mem,
                zeros.as_ptr() as *const _,
                zeros.len(),
                None,
            );
        }
    }

    fn read(&self, src: *const std::ffi::c_void, dst: *mut u8, size: usize) -> Option<()> {
        unsafe { ReadProcessMemory(self.process, src, dst as *mut _, size, None).ok() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_u32(buf: &mut [u8], offset: usize, val: u32) {
        buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    }

    fn write_utf16(buf: &mut [u8], offset: usize, text: &str) {
        for (idx, unit) in text.encode_utf16().enumerate() {
            let at = offset + idx * 2;
            buf[at..at + 2].copy_from_slice(&unit.to_le_bytes());
        }
    }

    #[test]
    fn button_struct_matches_64bit_toolbar() {
        assert_eq!(std::mem::size_of::<super::TbButton>(), 32);
    }

    #[test]
    fn parse_shell_tray_data_parses_full_and_short_packets_and_rejects_bad_headers() {
        let mut full = vec![0u8; 1484];
        write_u32(&mut full, 0, SHELLTRAY_MAGIC);
        write_u32(&mut full, 4, NIM_ADD);
        write_u32(&mut full, 8, 956);
        write_u32(&mut full, 12, 0x00C4_0E7E);
        write_u32(&mut full, 16, 0x1234_5678);
        write_u32(&mut full, 20, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_STATE | NIF_GUID);
        write_u32(&mut full, 24, 0x0405);
        write_u32(&mut full, 28, 0x00AB_CDEF);
        write_utf16(&mut full, 32, "  Telegram Desktop  ");
        write_u32(&mut full, 288, NIS_HIDDEN);
        write_u32(&mut full, 292, NIS_HIDDEN);
        write_u32(&mut full, 808, 4);
        // GUID 11223344-5566-7788-99aa-bbccddeeff00
        full[944..960].copy_from_slice(&[
            0x44, 0x33, 0x22, 0x11, 0x66, 0x55, 0x88, 0x77, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE,
            0xFF, 0x00,
        ]);

        let pkt = parse_shell_tray_data(&full).expect("valid full packet");
        assert_eq!(pkt.dw_message, NIM_ADD);
        assert_eq!(pkt.hwnd, 0x00C4_0E7E);
        assert_eq!(pkt.uid, 0x1234_5678);
        assert_eq!(pkt.callback, 0x0405);
        assert_eq!(pkt.hicon_raw, 0x00AB_CDEF);
        assert_eq!(pkt.tip, "Telegram Desktop");
        assert_eq!(pkt.state, Some(NIS_HIDDEN));
        assert_eq!(pkt.state_mask, Some(NIS_HIDDEN));
        assert_eq!(pkt.version, Some(4));
        assert_eq!(
            pkt.guid.as_deref(),
            Some("{11223344-5566-7788-99aa-bbccddeeff00}")
        );

        let mut short = vec![0u8; 160];
        write_u32(&mut short, 0, SHELLTRAY_MAGIC);
        write_u32(&mut short, 4, NIM_MODIFY);
        write_u32(&mut short, 8, 152);
        write_u32(&mut short, 12, 0x1020);
        write_u32(&mut short, 16, 1);
        write_u32(&mut short, 20, NIF_TIP);
        write_utf16(&mut short, 32, "V1Tip");
        let short_pkt = parse_shell_tray_data(&short).expect("valid v1 packet");
        assert_eq!(short_pkt.tip, "V1Tip");
        assert_eq!(short_pkt.state, None);
        assert_eq!(short_pkt.version, None);
        assert_eq!(short_pkt.guid, None);

        let mut bad_magic = full.clone();
        write_u32(&mut bad_magic, 0, 0xDEAD_BEEF);
        assert!(parse_shell_tray_data(&bad_magic).is_none());

        assert!(parse_shell_tray_data(&full[..20]).is_none());
    }

    #[test]
    fn apply_packet_handles_add_modify_upsert_version_state_guid_and_delete() {
        let mut entries = Vec::new();
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_ADD,
                hwnd: 0x100,
                uid: 1,
                flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                callback: 0x0401,
                hicon_raw: 0x1,
                tip: "App One".into(),
                state: None,
                state_mask: None,
                version: None,
                guid: None,
            },
            Some("icon-1".into()),
            Some(r"C:\app.exe".into()),
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tip, "App One");
        assert_eq!(entries[0].icon.as_deref(), Some("icon-1"));

        // Partial NIM_MODIFY preserves icon and callback
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_MODIFY,
                hwnd: 0x100,
                uid: 1,
                flags: NIF_TIP | NIF_STATE,
                callback: 0,
                hicon_raw: 0,
                tip: "App One Updated".into(),
                state: Some(NIS_HIDDEN),
                state_mask: Some(NIS_HIDDEN),
                version: None,
                guid: None,
            },
            None,
            None,
        );
        assert_eq!(entries[0].tip, "App One Updated");
        assert_eq!(entries[0].icon.as_deref(), Some("icon-1"));
        assert_eq!(entries[0].callback, 0x0401);
        assert_eq!(entries[0].state, NIS_HIDDEN);

        // Clear NIS_HIDDEN via mask
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_MODIFY,
                hwnd: 0x100,
                uid: 1,
                flags: NIF_STATE,
                callback: 0,
                hicon_raw: 0,
                tip: String::new(),
                state: Some(0),
                state_mask: Some(NIS_HIDDEN),
                version: None,
                guid: None,
            },
            None,
            None,
        );
        assert_eq!(entries[0].state, 0);

        // NIM_SETVERSION
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_SETVERSION,
                hwnd: 0x100,
                uid: 1,
                flags: 0,
                callback: 0,
                hicon_raw: 0,
                tip: String::new(),
                state: None,
                state_mask: None,
                version: Some(4),
                guid: None,
            },
            None,
            None,
        );
        assert_eq!(entries[0].version, 4);

        // Upsert on unseen NIM_MODIFY with GUID
        let guid = Some("{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}".to_string());
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_MODIFY,
                hwnd: 0x200,
                uid: 9,
                flags: NIF_TIP | NIF_GUID,
                callback: 0,
                hicon_raw: 0,
                tip: "ByGuid".into(),
                state: None,
                state_mask: None,
                version: None,
                guid: guid.clone(),
            },
            Some("icon-guid".into()),
            None,
        );
        assert_eq!(entries.len(), 2);

        // Update matching by GUID even if hwnd/uid differ
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_MODIFY,
                hwnd: 0x201,
                uid: 10,
                flags: NIF_TIP | NIF_GUID,
                callback: 0,
                hicon_raw: 0,
                tip: "ByGuid2".into(),
                state: None,
                state_mask: None,
                version: None,
                guid: guid.clone(),
            },
            None,
            None,
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].tip, "ByGuid2");

        // NIM_DELETE removes matching entry
        apply_packet(
            &mut entries,
            ParsedTrayPacket {
                dw_message: NIM_DELETE,
                hwnd: 0x100,
                uid: 1,
                flags: 0,
                callback: 0,
                hicon_raw: 0,
                tip: String::new(),
                state: None,
                state_mask: None,
                version: None,
                guid: None,
            },
            None,
            None,
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tip, "ByGuid2");
    }

    #[test]
    fn promotion_table_matches_guid_and_exe_uid_and_parses_guid() {
        let mut table = PromotionTable::default();
        table
            .by_guid
            .insert("{11223344-5566-7788-99aa-bbccddeeff00}".into(), true);
        table
            .by_exe_uid
            .insert((r"c:\program files\app\app.exe".into(), 7), true);
        table
            .by_exe_uid
            .insert((r"c:\program files\app\hidden.exe".into(), 0), false);

        assert!(table.is_promoted(
            Some("{11223344-5566-7788-99AA-BBCCDDEEFF00}"),
            None,
            0
        ));
        assert!(table.is_promoted(None, Some(r"C:\Program Files\App\App.exe"), 7));
        assert!(!table.is_promoted(None, Some(r"C:\Program Files\App\hidden.exe"), 0));
        assert!(!table.is_promoted(None, Some(r"C:\Unknown\foo.exe"), 1));

        let g = parse_braced_guid("{6D809377-6AF0-444B-8957-A3773F02200E}").expect("guid");
        assert_eq!(g.data1, 0x6D80_9377);
        assert_eq!(g.data2, 0x6AF0);
        assert_eq!(g.data3, 0x444B);
        assert_eq!(g.data4, [0x89, 0x57, 0xA3, 0x77, 0x3F, 0x02, 0x20, 0x0E]);
        assert!(parse_braced_guid("not-a-guid").is_none());
    }

    #[test]
    fn tray_pref_key_prefers_guid_then_exe_uid_then_fallback() {
        assert_eq!(
            tray_pref_key(
                Some("{ABCD-1234}"),
                Some(r"C:\App\app.exe"),
                9,
                "hwnd:1:9"
            ),
            "guid:{abcd-1234}"
        );
        assert_eq!(
            tray_pref_key(None, Some("C:/App/App.exe"), 7, "hwnd:1:7"),
            r"exe:c:\app\app.exe:7"
        );
        assert_eq!(tray_pref_key(None, None, 0, "hwnd:1:0"), "hwnd:1:0");
    }

    #[test]
    fn apply_tray_order_keeps_known_order_and_appends_new_items() {
        let item = |id: &str, hidden: bool| DockTray {
            id: id.to_string(),
            tip: id.to_string(),
            icon: String::new(),
            hidden,
        };
        let ordered = apply_tray_order(
            vec![
                (item("a", false), "k-a".into()),
                (item("b", false), "k-b".into()),
                (item("c", false), "k-c".into()),
                (item("d", false), "k-d".into()),
            ],
            &["k-c".into(), "k-a".into()],
        );
        let ids: Vec<&str> = ordered.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["c", "a", "b", "d"]);
    }

    #[test]
    fn compute_tray_move_order_handles_cross_zone_reorder_and_preserves_offline_keys() {
        let current = vec![
            ("v1".into(), "kv1".into(), false),
            ("v2".into(), "kv2".into(), false),
            ("h1".into(), "kh1".into(), true),
            ("h2".into(), "kh2".into(), true),
        ];
        let prev = vec!["kv1".into(), "k-offline".into(), "kv2".into()];

        // Move h1 from hidden to visible at start (index 0)
        assert_eq!(
            compute_tray_move_order(&current, &prev, "h1", false, Some(0)),
            vec!["kh1", "kv1", "kv2", "kh2", "k-offline"]
        );

        // Move h1 from hidden to visible in middle (index 1)
        assert_eq!(
            compute_tray_move_order(&current, &prev, "h1", false, Some(1)),
            vec!["kv1", "kh1", "kv2", "kh2", "k-offline"]
        );

        // Move h1 from hidden to visible at end (None)
        assert_eq!(
            compute_tray_move_order(&current, &prev, "h1", false, None),
            vec!["kv1", "kv2", "kh1", "kh2", "k-offline"]
        );

        // Move v1 from visible to hidden at index 1
        assert_eq!(
            compute_tray_move_order(&current, &prev, "v1", true, Some(1)),
            vec!["kv2", "kh1", "kv1", "kh2", "k-offline"]
        );

        // Reorder within visible (v1 moved to index 1)
        assert_eq!(
            compute_tray_move_order(&current, &prev, "v1", false, Some(1)),
            vec!["kv2", "kv1", "kh1", "kh2", "k-offline"]
        );

        // Reorder within hidden (h2 moved to index 0)
        assert_eq!(
            compute_tray_move_order(&current, &prev, "h2", true, Some(0)),
            vec!["kv1", "kv2", "kh2", "kh1", "k-offline"]
        );
    }

    #[test]
    fn system_duplicate_tray_icons_are_filtered_while_usb_and_apps_remain() {
        assert!(is_system_duplicate_tray_icon(Some(
            "{7820ae83-23e3-4229-82c1-e41cb67d5b9c}"
        )));
        assert!(is_system_duplicate_tray_icon(Some(
            "{7820AE73-23E3-4229-82C1-E41CB67D5B9C}"
        )));
        assert!(is_system_duplicate_tray_icon(Some(
            "7820ae74-23e3-4229-82c1-e41cb67d5b9c"
        )));
        assert!(is_system_duplicate_tray_icon(Some(
            "{7820ae75-23e3-4229-82c1-e41cb67d5b9c}"
        )));
        assert!(is_system_duplicate_tray_icon(Some(
            "{7820ae76-23e3-4229-82c1-e41cb67d5b9c}"
        )));
        assert!(is_system_duplicate_tray_icon(Some(
            "{7820ae72-23e3-4229-82c1-e41cb67d5b9c}"
        )));

        assert!(!is_system_duplicate_tray_icon(None));
        assert!(!is_system_duplicate_tray_icon(Some("")));
        // Safely Remove Hardware (USB)
        assert!(!is_system_duplicate_tray_icon(Some(
            "{7820ae78-23e3-4229-82c1-e41cb67d5b9c}"
        )));
        // Windows Update
        assert!(!is_system_duplicate_tray_icon(Some(
            "{7820ae81-23e3-4229-82c1-e41cb67d5b9c}"
        )));
        // Arbitrary app GUID
        assert!(!is_system_duplicate_tray_icon(Some(
            "{11223344-5566-7788-99aa-bbccddeeff00}"
        )));
    }
}
