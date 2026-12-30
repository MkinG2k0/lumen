use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, GUID, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationElement3,
    IUIAutomationInvokePattern, IUIAutomationTreeWalker, UIA_ButtonControlTypeId,
    UIA_InvokePatternId,
};
use windows::Win32::UI::Shell::{
    SHGetKnownFolderPath, Shell_NotifyIconGetRect, KNOWN_FOLDER_FLAG, NOTIFYICONIDENTIFIER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EnumChildWindows, EnumWindows, FindWindowExW, FindWindowW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    KillTimer, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SendMessageTimeoutW, SendNotifyMessageW, SetTimer, SetWindowPos, ShowWindowAsync,
    TranslateMessage, GWL_EXSTYLE, GWL_STYLE, HWND_BROADCAST, HWND_MESSAGE, HWND_TOPMOST, MSG,
    MSGFLT_ALLOW, SMTO_ABORTIFHUNG, SMTO_NORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOW,
    WM_CLOSE, WM_COPYDATA, WM_DESTROY, WM_TIMER, WM_USER, WNDCLASSEXW, WS_CAPTION,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU,
};

use super::icons::{
    bgra_png, disc_icon, file_icon_cached, png_data_url, sharp_tray_icon, tray_hicon_png,
};
use super::win32::{com_init, hwnd_key, process_path, restore_and_focus_window, send_timeout};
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

#[derive(Clone, Debug)]
pub(crate) struct RegistryTrayMeta {
    pub(crate) subkey: String,
    pub(crate) tip: String,
    pub(crate) exe_path: Option<String>,
    pub(crate) guid: Option<String>,
    pub(crate) uid: Option<u32>,
    pub(crate) promoted: Option<bool>,
    pub(crate) snapshot_png: Option<String>,
}

#[derive(Default, Debug)]
pub(crate) struct PromotionTable {
    by_guid: HashMap<String, bool>,
    by_exe_uid: HashMap<(String, u32), bool>,
    entries: Vec<RegistryTrayMeta>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UiaTrayIcon {
    pub(crate) tip: String,
    pub(crate) in_overflow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActiveRegistryTray {
    pub(crate) subkey: String,
    pub(crate) hwnd: usize,
    pub(crate) uid: u32,
    pub(crate) guid: Option<String>,
    pub(crate) exe_path: Option<String>,
    pub(crate) tip: String,
    pub(crate) promoted: bool,
    pub(crate) snapshot_png: Option<String>,
}

impl PromotionTable {
    pub(crate) fn find_meta_by_identity(
        &self,
        guid: Option<&str>,
        exe_path: Option<&str>,
        uid: u32,
    ) -> Option<&RegistryTrayMeta> {
        if let Some(g) = guid.map(str::trim).filter(|g| !g.is_empty()) {
            if let Some(found) = self.entries.iter().find(|meta| {
                meta.guid
                    .as_deref()
                    .is_some_and(|mg| mg.trim().eq_ignore_ascii_case(g))
            }) {
                return Some(found);
            }
        }
        let norm_exe = exe_path
            .map(normalize_path)
            .filter(|path| !path.is_empty())?;
        let mut best: Option<(i32, &RegistryTrayMeta)> = None;
        for meta in &self.entries {
            let Some(meta_exe) = meta.exe_path.as_deref() else {
                continue;
            };
            if normalize_path(meta_exe) != norm_exe {
                continue;
            }
            let mut score = if meta.uid == Some(uid) { 100 } else { 40 };
            if meta.snapshot_png.is_some() {
                score += 20;
            }
            if !meta.tip.trim().is_empty() {
                score += 10;
            }
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, meta));
            }
        }
        best.map(|(_, meta)| meta)
    }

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

    pub(crate) fn match_meta(&self, tip: &str, in_overflow: bool) -> Option<&RegistryTrayMeta> {
        self.match_meta_with_active(tip, in_overflow, None)
    }

    pub(crate) fn match_meta_with_active(
        &self,
        tip: &str,
        in_overflow: bool,
        active_subkeys: Option<&HashSet<&str>>,
    ) -> Option<&RegistryTrayMeta> {
        let norm_tip = normalize_tip(tip);
        if norm_tip.is_empty() {
            return None;
        }
        let tip_first_line = tip.lines().next().map(normalize_tip).unwrap_or_default();
        let tip_compact = compact_alnum(&norm_tip);
        let tip_words: Vec<&str> = norm_tip
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 3)
            .collect();
        let tip_first_word = tip_words.first().copied().unwrap_or("");

        let mut best: Option<(i32, &RegistryTrayMeta)> = None;
        for meta in &self.entries {
            let mut base = 0i32;
            let meta_tip = normalize_tip(&meta.tip);
            if !meta_tip.is_empty() {
                if meta_tip == norm_tip {
                    base = base.max(220);
                } else if (!tip_first_line.is_empty()
                    && (meta_tip == tip_first_line
                        || meta_tip.starts_with(&tip_first_line)
                        || tip_first_line.starts_with(&meta_tip)))
                    || (meta_tip.chars().count() >= 4
                        && (norm_tip.starts_with(&meta_tip) || meta_tip.starts_with(&norm_tip)))
                {
                    base = base.max(160);
                } else if meta_tip.chars().count() >= 4
                    && contains_word_phrase(&norm_tip, &meta_tip)
                {
                    base = base.max(150);
                }
            }
            if let Some(exe) = meta.exe_path.as_deref() {
                let path = std::path::Path::new(exe);
                let raw_stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let stem = raw_stem
                    .strip_suffix(".root")
                    .unwrap_or(&raw_stem)
                    .to_string();
                let parent = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let stem_compact = compact_alnum(&stem);
                let parent_compact = compact_alnum(&parent);
                let stem_len_bonus = (stem.len().min(20)) as i32;
                let parent_len_bonus = (parent.len().min(20)) as i32;

                if stem.len() >= 3 && contains_word_phrase(&norm_tip, &stem) {
                    base = base.max(150 + stem_len_bonus);
                } else if stem.len() >= 3
                    && (norm_tip.contains(&stem)
                        || (!stem_compact.is_empty() && tip_compact.contains(&stem_compact)))
                {
                    base = base.max(105 + stem_len_bonus);
                } else if parent.len() >= 3
                    && !is_generic_parent_dir(&parent)
                    && contains_word_phrase(&norm_tip, &parent)
                {
                    base = base.max(130 + parent_len_bonus);
                } else if parent.len() >= 3
                    && !is_generic_parent_dir(&parent)
                    && (norm_tip.contains(&parent)
                        || (!parent_compact.is_empty() && tip_compact.contains(&parent_compact)))
                {
                    base = base.max(95 + parent_len_bonus);
                } else if !tip_first_word.is_empty()
                    && (stem.contains(tip_first_word)
                        || (!is_generic_parent_dir(&parent) && parent.contains(tip_first_word)))
                {
                    base = base.max(80);
                }
            }
            if base == 0 {
                continue;
            }
            if active_subkeys.is_some_and(|set| set.contains(meta.subkey.as_str())) {
                base += 45;
            }
            if meta.snapshot_png.is_some() {
                base += 15;
            }
            if meta.promoted.unwrap_or_default() != in_overflow {
                base += 10;
            }
            if meta
                .exe_path
                .as_deref()
                .is_some_and(|p| std::path::Path::new(p).exists())
            {
                base += 20;
            }
            if best.is_none_or(|(score, _)| base > score) {
                best = Some((base, meta));
            }
        }
        best.map(|(_, meta)| meta)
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

fn uia_tray_cache() -> &'static Mutex<Option<(Instant, Vec<UiaTrayIcon>)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<UiaTrayIcon>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn active_registry_cache() -> &'static Mutex<Option<(Instant, bool, Vec<ActiveRegistryTray>)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, bool, Vec<ActiveRegistryTray>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn nudged_hwnds() -> &'static Mutex<HashSet<usize>> {
    static SET: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn invalidate_uia_cache() {
    if let Ok(mut guard) = uia_tray_cache().lock() {
        *guard = None;
    }
    if let Ok(mut guard) = active_registry_cache().lock() {
        *guard = None;
    }
}

fn last_broadcast_slot() -> &'static Mutex<Option<Instant>> {
    static SLOT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn record_broadcast() {
    if let Ok(mut guard) = last_broadcast_slot().lock() {
        *guard = Some(Instant::now());
    }
}

fn can_rebroadcast() -> bool {
    last_broadcast_slot()
        .lock()
        .ok()
        .is_some_and(|guard| guard.is_none_or(|at| at.elapsed() >= Duration::from_secs(10)))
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
    if let Ok(mut nudged) = nudged_hwnds().lock() {
        nudged.clear();
    }
    invalidate_uia_cache();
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
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        PROXY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = SetTimer(Some(hwnd), 1, 2000, None);
        let _ = ready_tx.send(hwnd.0 as isize);

        if taskbar_created != 0 {
            record_broadcast();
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
                    let tc = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
                    if tc != 0 && can_rebroadcast() {
                        record_broadcast();
                        let _ = SendNotifyMessageW(HWND_BROADCAST, tc, WPARAM(0), LPARAM(0));
                    }
                }
                let current_real = crate::shell::taskbar::find_real_shell_tray_wnd()
                    .map(|h| h.0 as isize)
                    .unwrap_or(0);
                if current_real != 0 {
                    let prev = LAST_REAL_TRAY.swap(current_real, Ordering::SeqCst);
                    if prev != current_real {
                        let tc = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
                        if tc != 0 {
                            record_broadcast();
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
            drop(store);
            if matches!(parsed_msg, Some(NIM_ADD | NIM_DELETE)) {
                invalidate_uia_cache();
            }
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

pub(crate) fn normalize_tip(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn compact_alnum(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_generic_parent_dir(name: &str) -> bool {
    matches!(
        name,
        "app"
            | "apps"
            | "application"
            | "bin"
            | "client"
            | "desktop"
            | "dist"
            | "exe"
            | "local"
            | "pro"
            | "program files"
            | "program files (x86)"
            | "release"
            | "roaming"
            | "system32"
            | "system_tray"
            | "temp"
            | "tray"
            | "win"
            | "windows"
            | "windowsapps"
            | "32bit"
            | "64bit"
            | "x64"
            | "x86"
    )
}

fn contains_word_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(needle) {
        let idx = start + rel;
        let end = idx + needle.len();
        let before_ok = haystack[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        let step = haystack[idx..].chars().next().map_or(1, char::len_utf8);
        start = idx + step;
    }
    false
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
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

fn resolve_known_folder_path_display(raw: &str) -> String {
    let trimmed = raw.trim().replace('/', "\\");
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
                                base.trim().to_string()
                            } else {
                                format!("{}\\{tail}", base.trim())
                            };
                        }
                    }
                }
            }
        }
    }
    trimmed
}

fn resolve_known_folder_path(raw: &str) -> String {
    normalize_path(&resolve_known_folder_path_display(raw))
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

fn reg_read_binary_png(hkey: HKEY, name: &str) -> Option<String> {
    let value_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut kind = REG_VALUE_TYPE(0);
    let mut size = 0u32;
    let probe = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
        .is_ok()
    };
    if !probe || kind != REG_BINARY || !(8..=131_072).contains(&size) {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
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
    if !ok || kind != REG_BINARY {
        return None;
    }
    let len = (size as usize).min(buf.len());
    png_data_url(&buf[..len])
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
            let subkey = String::from_utf16_lossy(subkey_name);
            let mut sub_z = Vec::with_capacity(subkey_name.len() + 1);
            sub_z.extend_from_slice(subkey_name);
            sub_z.push(0);
            let mut sub = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_z.as_ptr()), Some(0), KEY_READ, &mut sub).is_ok() {
                let promoted = reg_read_dword(sub, "IsPromoted").map(|v| v != 0);
                let guid = reg_read_string(sub, "IconGuid");
                let exe_raw = reg_read_string(sub, "ExecutablePath");
                let exe_path = exe_raw.as_deref().map(resolve_known_folder_path_display);
                let uid = reg_read_dword(sub, "UID");
                let tip = reg_read_string(sub, "InitialTooltip").unwrap_or_default();
                let snapshot_png = reg_read_binary_png(sub, "IconSnapshot");
                if let Some(ref g) = guid {
                    table
                        .by_guid
                        .insert(g.to_ascii_lowercase(), promoted.unwrap_or_default());
                }
                if let (Some(resolved), Some(u)) = (exe_path.as_deref(), uid) {
                    table
                        .by_exe_uid
                        .insert((normalize_path(resolved), u), promoted.unwrap_or_default());
                }
                table.entries.push(RegistryTrayMeta {
                    subkey,
                    tip,
                    exe_path,
                    guid,
                    uid,
                    promoted,
                    snapshot_png,
                });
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

const MAX_TRAY_ITEMS: usize = 64;

fn walk_uia_tray_container(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    in_overflow: bool,
    depth: u32,
    max_depth: u32,
    budget: &mut usize,
    out: &mut Vec<UiaTrayIcon>,
) {
    if depth > max_depth || *budget == 0 || out.len() >= MAX_TRAY_ITEMS {
        return;
    }
    unsafe {
        let mut child = walker.GetFirstChildElement(element).ok();
        let mut seen = 0u32;
        while let Some(node) = child {
            if *budget == 0 || out.len() >= MAX_TRAY_ITEMS {
                break;
            }
            *budget -= 1;
            seen += 1;
            if seen > 128 {
                break;
            }
            let class = node
                .CurrentClassName()
                .map(|v| v.to_string())
                .unwrap_or_default();
            if !in_overflow && class == "Taskbar.TaskListButtonAutomationPeer" {
                child = walker.GetNextSiblingElement(&node).ok();
                continue;
            }
            let auto_id = node
                .CurrentAutomationId()
                .map(|v| v.to_string())
                .unwrap_or_default();
            let ctrl_type = node.CurrentControlType().map(|v| v.0).unwrap_or(0);
            let is_notify = auto_id == "NotifyItemIcon"
                || (in_overflow
                    && ctrl_type == UIA_ButtonControlTypeId.0
                    && matches!(class.as_str(), "SystemTray.NormalButton" | "Button"));
            if is_notify {
                if let Ok(name) = node.CurrentName() {
                    let tip = name.to_string().trim().to_string();
                    if !tip.is_empty() {
                        out.push(UiaTrayIcon { tip, in_overflow });
                    }
                }
            } else {
                walk_uia_tray_container(
                    walker,
                    &node,
                    in_overflow,
                    depth + 1,
                    max_depth,
                    budget,
                    out,
                );
            }
            child = walker.GetNextSiblingElement(&node).ok();
        }
    }
}

fn collect_uia_from_hwnd(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    root_hwnd: HWND,
    in_overflow: bool,
    max_depth: u32,
    max_budget: usize,
    out: &mut Vec<UiaTrayIcon>,
) {
    let start_len = out.len();
    let mut budget = max_budget;
    unsafe {
        if let Ok(root) = uia.ElementFromHandle(root_hwnd) {
            walk_uia_tray_container(walker, &root, in_overflow, 0, max_depth, &mut budget, out);
        }
        if out.len() == start_len {
            if let Ok(bridge) = FindWindowExW(
                Some(root_hwnd),
                None,
                w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                None,
            ) {
                if !bridge.0.is_null() {
                    if let Ok(root) = uia.ElementFromHandle(bridge) {
                        let mut bridge_budget = max_budget;
                        walk_uia_tray_container(
                            walker,
                            &root,
                            in_overflow,
                            0,
                            max_depth,
                            &mut bridge_budget,
                            out,
                        );
                    }
                }
            }
        }
    }
}

fn collect_uia_tray_icons_live() -> Vec<UiaTrayIcon> {
    com_init();
    let mut raw = Vec::new();
    unsafe {
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_ALL) else {
            return raw;
        };
        let Ok(walker) = uia.RawViewWalker() else {
            return raw;
        };
        if let Ok(overflow) = FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), None) {
            if !overflow.0.is_null() {
                collect_uia_from_hwnd(&uia, &walker, overflow, true, 14, 1000, &mut raw);
            }
        }
        if let Some(tray) = crate::shell::taskbar::find_real_shell_tray_wnd() {
            collect_uia_from_hwnd(&uia, &walker, tray, false, 16, 1500, &mut raw);
        }
    }
    let mut seen = HashSet::new();
    let mut deduped = Vec::with_capacity(raw.len());
    for item in raw {
        let key = normalize_tip(&item.tip);
        if !key.is_empty() && seen.insert(key) {
            deduped.push(item);
        }
    }
    deduped
}

fn collect_uia_tray_icons_cached() -> Vec<UiaTrayIcon> {
    {
        let guard = uia_tray_cache()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Some((at, ref list)) = *guard {
            if at.elapsed() < Duration::from_millis(1500) {
                return list.clone();
            }
        }
    }
    let fresh = collect_uia_tray_icons_live();
    let mut guard = uia_tray_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    *guard = Some((Instant::now(), fresh.clone()));
    fresh
}

fn friendly_tip_from_exe(exe_path: Option<&str>) -> String {
    let Some(raw) = exe_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    let stem = std::path::Path::new(raw)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();
    if stem.is_empty() {
        return String::new();
    }
    let cleaned = stem
        .strip_suffix(".Root")
        .or_else(|| stem.strip_suffix(".root"))
        .unwrap_or(stem)
        .trim();
    cleaned.to_string()
}

pub(crate) fn is_meaningful_tray_title(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "default ime"
        || lower == "msctfime ui"
        || lower == "qtrayiconmessagewindow"
        || lower == "notificationiconwindow"
        || lower == "olemainthreadwndname"
        || lower == "olechannelwnd"
        || lower.starts_with("h.notifyicon_")
        || lower.starts_with(".net-broadcasteventwindow")
        || lower.starts_with("gdi+ window")
    {
        return false;
    }
    true
}

fn read_window_title(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
            .trim()
            .to_string()
    }
}

fn window_title_if_meaningful(hwnd: HWND) -> Option<String> {
    if hwnd.0.is_null() {
        return None;
    }
    let title = read_window_title(hwnd);
    is_meaningful_tray_title(&title).then_some(title)
}

fn is_skippable_helper_class(class: &str) -> bool {
    matches!(
        class,
        "IME" | "MSCTFIME UI" | "CicMarshalWndClass" | "OleMainThreadWndClass"
    )
}

fn probe_notify_icon_rect(hwnd: HWND, uid: u32, guid: Option<GUID>) -> Option<RECT> {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: uid,
        guidItem: guid.unwrap_or_default(),
    };
    unsafe { Shell_NotifyIconGetRect(&id).ok() }
}

struct EnumPidWindowsCtx<'a> {
    wanted_pids: &'a HashSet<u32>,
    out: HashMap<u32, Vec<HWND>>,
}

unsafe extern "system" fn enum_windows_for_pids(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumPidWindowsCtx<'_>);
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 && ctx.wanted_pids.contains(&pid) {
        ctx.out.entry(pid).or_default().push(hwnd);
    }
    BOOL(1)
}

fn collect_windows_for_pids(wanted_pids: &HashSet<u32>) -> HashMap<u32, Vec<HWND>> {
    if wanted_pids.is_empty() {
        return HashMap::new();
    }
    let mut ctx = EnumPidWindowsCtx {
        wanted_pids,
        out: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_for_pids),
            LPARAM(&mut ctx as *mut EnumPidWindowsCtx<'_> as isize),
        );
        let mut cur: Option<HWND> = None;
        for _ in 0..10_000 {
            let Ok(next) = FindWindowExW(Some(HWND_MESSAGE), cur, None, None) else {
                break;
            };
            if next.0.is_null() {
                break;
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(next, Some(&mut pid));
            if pid != 0 && wanted_pids.contains(&pid) {
                ctx.out.entry(pid).or_default().push(next);
            }
            cur = Some(next);
        }
    }
    for list in ctx.out.values_mut() {
        list.retain(|hwnd| !is_skippable_helper_class(&class_name(*hwnd)));
    }
    ctx.out
}

fn nudge_hwnd_taskbar_created(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    let tc = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
    if tc == 0 {
        return;
    }
    let should_nudge = {
        let mut set = nudged_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if set.len() > 256 {
            set.retain(|&h| unsafe { IsWindow(Some(HWND(h as *mut std::ffi::c_void))).as_bool() });
        }
        set.insert(hwnd)
    };
    if should_nudge {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd as *mut std::ffi::c_void)),
                tc,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn collect_active_registry_tray_icons_live(
    entries: &[RegistryTrayMeta],
    known_guids: &HashSet<String>,
    known_hwnd_uids: &HashSet<(usize, u32)>,
    known_exe_uids: &HashSet<(String, u32)>,
    overflow_unavailable: bool,
) -> Vec<ActiveRegistryTray> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    let mut pids_by_path: HashMap<String, Vec<u32>> = HashMap::new();
    let mut pids_by_name: HashMap<String, Vec<u32>> = HashMap::new();
    let mut path_by_pid: HashMap<u32, String> = HashMap::new();
    for (pid, proc_info) in sys.processes() {
        let pid_u32 = pid.as_u32();
        let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
        if !name.is_empty() {
            pids_by_name.entry(name).or_default().push(pid_u32);
        }
        if let Some(full) = process_path(pid_u32) {
            let norm = normalize_path(&full);
            if !norm.is_empty() {
                pids_by_path.entry(norm).or_default().push(pid_u32);
                path_by_pid.insert(pid_u32, full);
            }
        }
    }

    let mut wanted_pids: HashSet<u32> = HashSet::new();
    for meta in entries {
        if meta.guid.is_some() {
            continue;
        }
        let (Some(uid), Some(exe)) = (meta.uid, meta.exe_path.as_deref()) else {
            continue;
        };
        let norm_exe = normalize_path(exe);
        if known_exe_uids.contains(&(norm_exe.clone(), uid)) {
            continue;
        }
        if let Some(pids) = pids_by_path.get(&norm_exe) {
            wanted_pids.extend(pids.iter().copied());
        }
        if let Some(fname) = std::path::Path::new(&norm_exe)
            .file_name()
            .and_then(|s| s.to_str())
        {
            if let Some(pids) = pids_by_name.get(fname) {
                wanted_pids.extend(pids.iter().copied());
            }
        }
    }

    let windows_by_pid = collect_windows_for_pids(&wanted_pids);

    let mut out = Vec::new();
    let mut seen_guids = known_guids.clone();
    let mut probed_hwnd_uid: HashSet<(usize, u32)> = HashSet::new();
    let mut hit_hwnd_uid: HashSet<(usize, u32)> = known_hwnd_uids.clone();
    let mut hit_pid_uid: HashSet<(u32, u32)> = HashSet::new();

    // 1. GUID-based icons (Explorer confirms active ones directly via Shell_NotifyIconGetRect).
    for meta in entries {
        if out.len() >= MAX_TRAY_ITEMS {
            break;
        }
        let Some(ref guid_str) = meta.guid else {
            continue;
        };
        if is_system_duplicate_tray_icon(Some(guid_str)) {
            continue;
        }
        let guid_low = guid_str.trim().to_ascii_lowercase();
        if guid_low.is_empty() || seen_guids.contains(&guid_low) {
            continue;
        }
        let Some(parsed) = parse_braced_guid(guid_str) else {
            continue;
        };
        if probe_notify_icon_rect(HWND::default(), 0, Some(parsed)).is_some() {
            seen_guids.insert(guid_low);
            let tip = if !meta.tip.trim().is_empty() {
                meta.tip.trim().to_string()
            } else {
                friendly_tip_from_exe(meta.exe_path.as_deref())
            };
            out.push(ActiveRegistryTray {
                subkey: meta.subkey.clone(),
                hwnd: 0,
                uid: meta.uid.unwrap_or(0),
                guid: Some(guid_str.clone()),
                exe_path: meta.exe_path.clone(),
                tip,
                promoted: meta.promoted.unwrap_or_default(),
                snapshot_png: meta.snapshot_png.clone(),
            });
        }
    }

    // 2. (HWND, uID) icons: Pass A matches exact running executable path first;
    //    Pass B falls back to filename matching (needed for SYSTEM/elevated processes like nvcontainer.exe
    //    whose full path cannot be read via OpenProcess, and for relocated apps).
    for pass in [0u8, 1u8] {
        for meta in entries {
            if out.len() >= MAX_TRAY_ITEMS {
                break;
            }
            if meta.guid.is_some() {
                continue;
            }
            let (Some(uid), Some(exe)) = (meta.uid, meta.exe_path.as_deref()) else {
                continue;
            };
            let norm_exe = normalize_path(exe);
            if known_exe_uids.contains(&(norm_exe.clone(), uid)) {
                continue;
            }
            let candidate_pids: Vec<u32> = if pass == 0 {
                pids_by_path.get(&norm_exe).cloned().unwrap_or_default()
            } else {
                let Some(fname) = std::path::Path::new(&norm_exe)
                    .file_name()
                    .and_then(|s| s.to_str())
                else {
                    continue;
                };
                pids_by_name
                    .get(fname)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|pid| {
                        // In fallback pass, skip PIDs whose exact path already differs from this entry
                        // unless the entry's path does not exist on disk or the PID path is inaccessible.
                        match path_by_pid.get(pid) {
                            None => true,
                            Some(actual) => {
                                normalize_path(actual) == norm_exe
                                    || !std::path::Path::new(exe).exists()
                            }
                        }
                    })
                    .collect()
            };
            for pid in candidate_pids {
                if hit_pid_uid.contains(&(pid, uid)) {
                    continue;
                }
                let Some(hwnds) = windows_by_pid.get(&pid) else {
                    continue;
                };
                for &hwnd in hwnds {
                    let raw = hwnd.0 as usize;
                    if raw == 0 || hit_hwnd_uid.contains(&(raw, uid)) || !probed_hwnd_uid.insert((raw, uid)) {
                        continue;
                    }
                    if probe_notify_icon_rect(hwnd, uid, None).is_some() {
                        hit_hwnd_uid.insert((raw, uid));
                        hit_pid_uid.insert((pid, uid));
                        nudge_hwnd_taskbar_created(raw);
                        let actual_exe = path_by_pid
                            .get(&pid)
                            .cloned()
                            .or_else(|| meta.exe_path.clone());
                        let tip = if !meta.tip.trim().is_empty() {
                            meta.tip.trim().to_string()
                        } else if let Some(title) = window_title_if_meaningful(hwnd) {
                            title
                        } else {
                            friendly_tip_from_exe(actual_exe.as_deref())
                        };
                        out.push(ActiveRegistryTray {
                            subkey: meta.subkey.clone(),
                            hwnd: raw,
                            uid,
                            guid: None,
                            exe_path: actual_exe,
                            tip,
                            promoted: meta.promoted.unwrap_or_default(),
                            snapshot_png: meta.snapshot_png.clone(),
                        });
                        break;
                    }
                }
            }
        }
    }

    if overflow_unavailable {
        // Explorer can save a UID that differs from the ID registered by the app.
        // Use the saved icon while the overflow UIA tree is unavailable, provided
        // the executable is running and has a single record with a saved placement.
        let observed_paths: HashSet<String> = known_exe_uids
            .iter()
            .map(|(exe, _)| exe.clone())
            .chain(
                out.iter()
                    .filter_map(|reg| reg.exe_path.as_deref().map(normalize_path)),
            )
            .collect();
        out.extend(registry_overflow_fallback(
            entries,
            &pids_by_path,
            &observed_paths,
            MAX_TRAY_ITEMS.saturating_sub(out.len()),
        ));
    }

    out
}

fn registry_overflow_fallback(
    entries: &[RegistryTrayMeta],
    pids_by_path: &HashMap<String, Vec<u32>>,
    observed_paths: &HashSet<String>,
    limit: usize,
) -> Vec<ActiveRegistryTray> {
    let mut records_by_path = HashMap::new();
    for meta in entries {
        if let Some(exe) = meta.exe_path.as_deref() {
            let path = normalize_path(exe);
            *records_by_path.entry(path).or_insert(0) += 1;
        }
    }
    let mut out = Vec::new();
    for meta in entries {
        if out.len() >= limit {
            break;
        }
        let (Some(exe), Some(uid), Some(icon), Some(promoted)) =
            (&meta.exe_path, meta.uid, &meta.snapshot_png, meta.promoted)
        else {
            continue;
        };
        let path = normalize_path(exe);
        if meta.guid.is_some()
            || !pids_by_path.contains_key(&path)
            || records_by_path.get(&path) != Some(&1)
            || observed_paths.contains(&path)
        {
            continue;
        }
        let tip = if meta.tip.trim().is_empty() {
            friendly_tip_from_exe(Some(exe))
        } else {
            meta.tip.trim().to_string()
        };
        out.push(ActiveRegistryTray {
            subkey: meta.subkey.clone(),
            hwnd: 0,
            uid,
            guid: None,
            exe_path: Some(exe.clone()),
            tip,
            promoted,
            snapshot_png: Some(icon.clone()),
        });
    }
    out
}

fn collect_active_registry_tray_icons_cached(
    proxy_entries: &[TrayEntry],
    registry_entries: &[RegistryTrayMeta],
    overflow_unavailable: bool,
) -> Vec<ActiveRegistryTray> {
    {
        let guard = active_registry_cache()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Some((at, cached_overflow_unavailable, ref list)) = *guard {
            if cached_overflow_unavailable == overflow_unavailable
                && at.elapsed() < Duration::from_millis(1500)
            {
                return list.clone();
            }
        }
    }
    let mut known_guids = HashSet::new();
    let mut known_hwnd_uids = HashSet::new();
    let mut known_exe_uids = HashSet::new();
    for entry in proxy_entries {
        if let Some(ref g) = entry.guid {
            known_guids.insert(g.trim().to_ascii_lowercase());
        }
        if entry.hwnd != 0 {
            known_hwnd_uids.insert((entry.hwnd, entry.uid));
        }
        if let Some(ref exe) = entry.exe_path {
            known_exe_uids.insert((normalize_path(exe), entry.uid));
        }
    }
    let fresh = collect_active_registry_tray_icons_live(
        registry_entries,
        &known_guids,
        &known_hwnd_uids,
        &known_exe_uids,
        overflow_unavailable,
    );
    let mut guard = active_registry_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    *guard = Some((Instant::now(), overflow_unavailable, fresh.clone()));
    fresh
}

fn uia_name_matches_target(
    name: &str,
    in_overflow: bool,
    target: &TrayTarget,
    target_tip: &str,
    promotions: &PromotionTable,
) -> bool {
    let norm = normalize_tip(name);
    if norm.is_empty() {
        return false;
    }
    if !target_tip.is_empty() && norm == target_tip {
        return true;
    }
    let Some(meta) = promotions.match_meta(name, in_overflow) else {
        return false;
    };
    if let (Some(tg), Some(mg)) = (target.guid.as_deref(), meta.guid.as_deref()) {
        if tg.trim().eq_ignore_ascii_case(mg.trim()) {
            return true;
        }
    }
    if let (Some(te), Some(me)) = (target.exe_path.as_deref(), meta.exe_path.as_deref()) {
        if normalize_path(te) == normalize_path(me) {
            if meta.uid.is_none() || meta.uid == Some(target.uid) {
                return true;
            }
        }
    }
    false
}

fn find_uia_tray_element_in_hwnd(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    root_hwnd: HWND,
    in_overflow: bool,
    target: &TrayTarget,
    target_tip: &str,
    promotions: &PromotionTable,
) -> Option<IUIAutomationElement> {
    let max_depth = if in_overflow { 14 } else { 16 };
    let max_budget = if in_overflow { 1000 } else { 1500 };
    unsafe {
        if let Ok(root) = uia.ElementFromHandle(root_hwnd) {
            let mut budget = max_budget;
            if let Some(found) = search_uia_tray_element(
                walker,
                &root,
                in_overflow,
                0,
                max_depth,
                &mut budget,
                target,
                target_tip,
                promotions,
            ) {
                return Some(found);
            }
        }
        if let Ok(bridge) = FindWindowExW(
            Some(root_hwnd),
            None,
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            None,
        ) {
            if !bridge.0.is_null() {
                if let Ok(root) = uia.ElementFromHandle(bridge) {
                    let mut budget = max_budget;
                    return search_uia_tray_element(
                        walker,
                        &root,
                        in_overflow,
                        0,
                        max_depth,
                        &mut budget,
                        target,
                        target_tip,
                        promotions,
                    );
                }
            }
        }
    }
    None
}

fn search_uia_tray_element(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    in_overflow: bool,
    depth: u32,
    max_depth: u32,
    budget: &mut usize,
    target: &TrayTarget,
    target_tip: &str,
    promotions: &PromotionTable,
) -> Option<IUIAutomationElement> {
    if depth > max_depth || *budget == 0 {
        return None;
    }
    unsafe {
        let mut child = walker.GetFirstChildElement(element).ok();
        let mut seen = 0u32;
        while let Some(node) = child {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            seen += 1;
            if seen > 128 {
                break;
            }
            let class = node
                .CurrentClassName()
                .map(|v| v.to_string())
                .unwrap_or_default();
            if !in_overflow && class == "Taskbar.TaskListButtonAutomationPeer" {
                child = walker.GetNextSiblingElement(&node).ok();
                continue;
            }
            let auto_id = node
                .CurrentAutomationId()
                .map(|v| v.to_string())
                .unwrap_or_default();
            let ctrl_type = node.CurrentControlType().map(|v| v.0).unwrap_or(0);
            let is_notify = auto_id == "NotifyItemIcon"
                || (in_overflow
                    && ctrl_type == UIA_ButtonControlTypeId.0
                    && matches!(class.as_str(), "SystemTray.NormalButton" | "Button"));
            if is_notify {
                if let Ok(name) = node.CurrentName() {
                    if uia_name_matches_target(
                        &name.to_string(),
                        in_overflow,
                        target,
                        target_tip,
                        promotions,
                    ) {
                        return Some(node);
                    }
                }
            } else if let Some(found) = search_uia_tray_element(
                walker,
                &node,
                in_overflow,
                depth + 1,
                max_depth,
                budget,
                target,
                target_tip,
                promotions,
            ) {
                return Some(found);
            }
            child = walker.GetNextSiblingElement(&node).ok();
        }
    }
    None
}

pub(crate) fn invoke_uia_tray_target(target: &TrayTarget, action: &str) -> bool {
    let target_tip = target
        .uia_tip
        .as_deref()
        .map(normalize_tip)
        .unwrap_or_default();
    if target_tip.is_empty() && target.guid.is_none() && target.exe_path.is_none() {
        return false;
    }
    com_init();
    with_promotions(|promotions| unsafe {
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_ALL) else {
            return false;
        };
        let Ok(walker) = uia.RawViewWalker() else {
            return false;
        };
        let order = if target.uia_overflow {
            [true, false]
        } else {
            [false, true]
        };
        let mut found = None;
        for in_overflow in order {
            let root_hwnd = if in_overflow {
                FindWindowW(w!("TopLevelWindowForOverflowXamlIsland"), None)
                    .ok()
                    .filter(|h| !h.0.is_null())
            } else {
                crate::shell::taskbar::find_real_shell_tray_wnd()
            };
            if let Some(hwnd) = root_hwnd {
                if let Some(elem) = find_uia_tray_element_in_hwnd(
                    &uia,
                    &walker,
                    hwnd,
                    in_overflow,
                    target,
                    &target_tip,
                    promotions,
                ) {
                    found = Some(elem);
                    break;
                }
            }
        }
        let Some(elem) = found else {
            return false;
        };
        let invoked = if action == "right" {
            let shown = elem
                .cast::<IUIAutomationElement3>()
                .ok()
                .is_some_and(|e3| e3.ShowContextMenu().is_ok());
            if shown {
                true
            } else if let Ok(invoke) =
                elem.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                invoke.Invoke().is_ok()
            } else {
                false
            }
        } else if let Ok(invoke) =
            elem.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        {
            invoke.Invoke().is_ok()
        } else {
            false
        };
        if invoked {
            invalidate_uia_cache();
        }
        invoked
    })
}

fn is_restorable_app_window(hwnd: HWND) -> bool {
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_SYSMENU.0) == 0 || (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        if (style & WS_CAPTION.0) == 0 {
            return false;
        }
        window_title_if_meaningful(hwnd).is_some()
    }
}

struct FindMainWinCtx<'a> {
    pids: &'a HashSet<u32>,
    visible_hit: Option<HWND>,
    hidden_hit: Option<HWND>,
}

unsafe extern "system" fn enum_main_window_for_pids(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut FindMainWinCtx<'_>);
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || !ctx.pids.contains(&pid) {
        return BOOL(1);
    }
    if !is_restorable_app_window(hwnd) {
        return BOOL(1);
    }
    if IsWindowVisible(hwnd).as_bool() {
        if ctx.visible_hit.is_none() {
            ctx.visible_hit = Some(hwnd);
        }
    } else if ctx.hidden_hit.is_none() {
        ctx.hidden_hit = Some(hwnd);
    }
    BOOL(1)
}

pub(crate) fn activate_tray_target_window(target: &TrayTarget) -> bool {
    let direct = HWND(target.hwnd as *mut std::ffi::c_void);
    if is_restorable_app_window(direct) {
        unsafe {
            if !IsWindowVisible(direct).as_bool() {
                let _ = ShowWindowAsync(direct, SW_SHOW);
            }
        }
        restore_and_focus_window(direct);
        return true;
    }

    let mut pids = HashSet::new();
    if !direct.0.is_null() && unsafe { IsWindow(Some(direct)).as_bool() } {
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(direct, Some(&mut pid));
        }
        if pid != 0 {
            pids.insert(pid);
        }
    }
    if let Some(ref exe) = target.exe_path {
        let norm_exe = normalize_path(exe);
        let mut sys = sysinfo::System::new();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        for pid in sys.processes().keys() {
            let pid_u32 = pid.as_u32();
            if process_path(pid_u32).is_some_and(|p| normalize_path(&p) == norm_exe) {
                pids.insert(pid_u32);
            }
        }
    }
    if pids.is_empty() {
        return false;
    }

    let mut ctx = FindMainWinCtx {
        pids: &pids,
        visible_hit: None,
        hidden_hit: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_main_window_for_pids),
            LPARAM(&mut ctx as *mut FindMainWinCtx<'_> as isize),
        );
    }
    let Some(main_hwnd) = ctx.visible_hit.or(ctx.hidden_hit) else {
        return false;
    };
    unsafe {
        if !IsWindowVisible(main_hwnd).as_bool() {
            let _ = ShowWindowAsync(main_hwnd, SW_SHOW);
        }
    }
    restore_and_focus_window(main_hwnd);
    true
}

pub(crate) fn merge_tray_items(
    proxy_entries: Vec<TrayEntry>,
    legacy_raw: Vec<(DockTray, Option<TrayTarget>)>,
    uia_icons: &[UiaTrayIcon],
    active_registry: &[ActiveRegistryTray],
    promotions: &PromotionTable,
    visibility: &HashMap<String, bool>,
    order: &[String],
) -> (Vec<DockTray>, HashMap<String, TrayTarget>) {
    let mut pairs = Vec::new();
    let mut targets = HashMap::new();
    let mut seen_tips: HashSet<String> = HashSet::new();
    let mut seen_guids: HashSet<String> = HashSet::new();
    let mut seen_exe_uids: HashSet<(String, u32)> = HashSet::new();
    let mut seen_hwnd_uids: HashSet<(usize, u32)> = HashSet::new();
    let mut proxy_exe_counts: HashMap<String, usize> = HashMap::new();

    for entry in proxy_entries {
        if pairs.len() >= MAX_TRAY_ITEMS {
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
        let meta = promotions.find_meta_by_identity(
            entry.guid.as_deref(),
            entry.exe_path.as_deref(),
            entry.uid,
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
        let tip = if !entry.tip.trim().is_empty() {
            entry.tip
        } else if let Some(meta_tip) = meta.map(|m| m.tip.trim()).filter(|t| !t.is_empty()) {
            meta_tip.to_string()
        } else {
            friendly_tip_from_exe(entry.exe_path.as_deref())
        };
        let icon = entry
            .icon
            .or_else(|| meta.and_then(|m| m.snapshot_png.clone()))
            .or_else(|| sharp_tray_icon(hwnd))
            .or_else(|| entry.exe_path.as_deref().and_then(file_icon_cached))
            .unwrap_or_else(|| disc_icon(&format!("{}:{}", tip, entry.uid)));

        let norm_tip = normalize_tip(&tip);
        if !norm_tip.is_empty() {
            seen_tips.insert(norm_tip);
        }
        if let Some(ref g) = entry.guid {
            seen_guids.insert(g.to_ascii_lowercase());
        }
        if let Some(ref exe) = entry.exe_path {
            let norm_exe = normalize_path(exe);
            seen_exe_uids.insert((norm_exe.clone(), entry.uid));
            *proxy_exe_counts.entry(norm_exe).or_insert(0) += 1;
        }
        if entry.hwnd != 0 {
            seen_hwnd_uids.insert((entry.hwnd, entry.uid));
        }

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
                uia_tip: None,
                uia_overflow: false,
            },
        );
        pairs.push((
            DockTray {
                id,
                tip,
                icon,
                hidden: !promoted,
            },
            pref_key,
        ));
    }

    for (mut icon, target_opt) in legacy_raw {
        if pairs.len() >= MAX_TRAY_ITEMS {
            break;
        }
        let norm_tip = normalize_tip(&icon.tip);
        if !norm_tip.is_empty() && seen_tips.contains(&norm_tip) {
            continue;
        }
        if let Some(ref target) = target_opt {
            if target.hwnd != 0 && seen_hwnd_uids.contains(&(target.hwnd, target.uid)) {
                continue;
            }
            if let Some(ref exe) = target.exe_path {
                if seen_exe_uids.contains(&(normalize_path(exe), target.uid)) {
                    continue;
                }
            }
        }
        let key = target_opt
            .as_ref()
            .map(|t| t.pref_key.clone())
            .unwrap_or_else(|| icon.id.clone());
        if let Some(&promoted) = visibility.get(&key).or_else(|| visibility.get(&icon.id)) {
            icon.hidden = !promoted;
        }
        if !norm_tip.is_empty() {
            seen_tips.insert(norm_tip);
        }
        if let Some(target) = target_opt {
            if target.hwnd != 0 {
                seen_hwnd_uids.insert((target.hwnd, target.uid));
            }
            if let Some(ref exe) = target.exe_path {
                let norm_exe = normalize_path(exe);
                seen_exe_uids.insert((norm_exe.clone(), target.uid));
                *proxy_exe_counts.entry(norm_exe).or_insert(0) += 1;
            }
            targets.insert(icon.id.clone(), target);
        }
        pairs.push((icon, key));
    }

    let active_subkeys: HashSet<&str> = active_registry
        .iter()
        .map(|reg| reg.subkey.as_str())
        .collect();
    let active_subkeys_opt = (!active_subkeys.is_empty()).then_some(&active_subkeys);
    let uia_matches: Vec<(&UiaTrayIcon, Option<&RegistryTrayMeta>)> = uia_icons
        .iter()
        .map(|item| {
            (
                item,
                promotions.match_meta_with_active(&item.tip, item.in_overflow, active_subkeys_opt),
            )
        })
        .collect();
    let mut uia_exe_counts: HashMap<String, usize> = HashMap::new();
    for (_, meta) in &uia_matches {
        if let Some(exe) = meta.and_then(|m| m.exe_path.as_deref()) {
            *uia_exe_counts.entry(normalize_path(exe)).or_insert(0) += 1;
        }
    }

    for (uia, meta) in uia_matches {
        if pairs.len() >= MAX_TRAY_ITEMS {
            break;
        }
        let norm_tip = normalize_tip(&uia.tip);
        if norm_tip.is_empty() || seen_tips.contains(&norm_tip) {
            continue;
        }
        if let Some(m) = meta {
            if is_system_duplicate_tray_icon(m.guid.as_deref()) {
                continue;
            }
            if let Some(ref g) = m.guid {
                if seen_guids.contains(&g.to_ascii_lowercase()) {
                    continue;
                }
            }
            if let (Some(ref exe), Some(uid)) = (m.exe_path.as_ref(), m.uid) {
                if seen_exe_uids.contains(&(normalize_path(exe), uid)) {
                    continue;
                }
            }
            if let Some(ref exe) = m.exe_path {
                let norm_exe = normalize_path(exe);
                if proxy_exe_counts.get(&norm_exe).copied().unwrap_or(0) == 1
                    && uia_exe_counts.get(&norm_exe).copied().unwrap_or(0) == 1
                {
                    continue;
                }
            }
        }

        let guid = meta.and_then(|m| m.guid.clone());
        let exe_path = meta.and_then(|m| m.exe_path.clone());
        let uid = meta.and_then(|m| m.uid);
        let matched_reg = active_registry.iter().find(|reg| {
            if let (Some(g1), Some(g2)) = (guid.as_deref(), reg.guid.as_deref()) {
                if g1.eq_ignore_ascii_case(g2) {
                    return true;
                }
            }
            if let (Some(e1), Some(e2)) = (exe_path.as_deref(), reg.exe_path.as_deref()) {
                if normalize_path(e1) == normalize_path(e2)
                    && (uid.is_none() || uid == Some(reg.uid))
                {
                    return true;
                }
            }
            false
        });
        let hwnd = matched_reg.map(|r| r.hwnd).unwrap_or(0);

        seen_tips.insert(norm_tip.clone());
        if let Some(ref g) = guid {
            seen_guids.insert(g.to_ascii_lowercase());
        }
        if let (Some(ref exe), Some(u)) = (exe_path.as_ref(), uid) {
            let norm_exe = normalize_path(exe);
            seen_exe_uids.insert((norm_exe.clone(), u));
            *proxy_exe_counts.entry(norm_exe).or_insert(0) += 1;
        }
        if hwnd != 0 {
            seen_hwnd_uids.insert((hwnd, uid.unwrap_or(0)));
        }

        let id = if let Some(ref g) = guid {
            format!("guid:{g}")
        } else if let Some(m) = meta {
            format!("uia:{}", m.subkey)
        } else {
            format!("uia-tip:{:016x}", fnv1a_64(norm_tip.as_bytes()))
        };
        let pref_key = tray_pref_key(guid.as_deref(), exe_path.as_deref(), uid.unwrap_or(0), &id);
        let promoted = visibility
            .get(&pref_key)
            .copied()
            .or_else(|| visibility.get(&id).copied())
            .unwrap_or(!uia.in_overflow);
        let icon = meta
            .and_then(|m| m.snapshot_png.clone())
            .or_else(|| exe_path.as_deref().and_then(file_icon_cached))
            .unwrap_or_else(|| disc_icon(&uia.tip));

        targets.insert(
            id.clone(),
            TrayTarget {
                hwnd,
                callback: 0,
                uid: uid.unwrap_or(0),
                version: 0,
                pref_key: pref_key.clone(),
                guid,
                exe_path,
                uia_tip: Some(uia.tip.clone()),
                uia_overflow: uia.in_overflow,
            },
        );
        pairs.push((
            DockTray {
                id,
                tip: uia.tip.clone(),
                icon,
                hidden: !promoted,
            },
            pref_key,
        ));
    }

    let mut reg_exe_counts: HashMap<String, usize> = HashMap::new();
    for reg in active_registry {
        if let Some(ref exe) = reg.exe_path {
            *reg_exe_counts.entry(normalize_path(exe)).or_insert(0) += 1;
        }
    }

    for reg in active_registry {
        if pairs.len() >= MAX_TRAY_ITEMS {
            break;
        }
        if is_system_duplicate_tray_icon(reg.guid.as_deref()) {
            continue;
        }
        if let Some(ref g) = reg.guid {
            if seen_guids.contains(&g.to_ascii_lowercase()) {
                continue;
            }
        }
        if reg.hwnd != 0 && seen_hwnd_uids.contains(&(reg.hwnd, reg.uid)) {
            continue;
        }
        if let Some(ref exe) = reg.exe_path {
            let norm_exe = normalize_path(exe);
            if seen_exe_uids.contains(&(norm_exe.clone(), reg.uid)) {
                continue;
            }
            if proxy_exe_counts.get(&norm_exe).copied().unwrap_or(0) == 1
                && reg_exe_counts.get(&norm_exe).copied().unwrap_or(0) == 1
            {
                continue;
            }
        }
        let norm_tip = normalize_tip(&reg.tip);
        if !norm_tip.is_empty() && seen_tips.contains(&norm_tip) {
            continue;
        }

        if !norm_tip.is_empty() {
            seen_tips.insert(norm_tip);
        }
        if let Some(ref g) = reg.guid {
            seen_guids.insert(g.to_ascii_lowercase());
        }
        if reg.hwnd != 0 {
            seen_hwnd_uids.insert((reg.hwnd, reg.uid));
        }
        if let Some(ref exe) = reg.exe_path {
            seen_exe_uids.insert((normalize_path(exe), reg.uid));
        }

        let id = if let Some(ref g) = reg.guid {
            format!("guid:{g}")
        } else if reg.hwnd != 0 {
            format!("hwnd:{:x}:{}", reg.hwnd, reg.uid)
        } else {
            format!("uia:{}", reg.subkey)
        };
        let pref_key = tray_pref_key(reg.guid.as_deref(), reg.exe_path.as_deref(), reg.uid, &id);
        let promoted = visibility
            .get(&pref_key)
            .copied()
            .or_else(|| visibility.get(&id).copied())
            .unwrap_or(reg.promoted);
        let hwnd_obj = HWND(reg.hwnd as *mut std::ffi::c_void);
        let icon = reg
            .snapshot_png
            .clone()
            .or_else(|| (reg.hwnd != 0).then(|| sharp_tray_icon(hwnd_obj)).flatten())
            .or_else(|| reg.exe_path.as_deref().and_then(file_icon_cached))
            .unwrap_or_else(|| disc_icon(&format!("{}:{}", reg.tip, reg.uid)));

        targets.insert(
            id.clone(),
            TrayTarget {
                hwnd: reg.hwnd,
                callback: 0,
                uid: reg.uid,
                version: 0,
                pref_key: pref_key.clone(),
                guid: reg.guid.clone(),
                exe_path: reg.exe_path.clone(),
                uia_tip: (!reg.tip.trim().is_empty()).then(|| reg.tip.clone()),
                uia_overflow: !reg.promoted,
            },
        );
        pairs.push((
            DockTray {
                id,
                tip: reg.tip.clone(),
                icon,
                hidden: !promoted,
            },
            pref_key,
        ));
    }

    (apply_tray_order(pairs, order), targets)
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

    let legacy_raw = collect_legacy_tray_raw();
    let uia_icons = collect_uia_tray_icons_cached();
    let registry_entries = with_promotions(|promotions| promotions.entries.clone());
    let active_registry = collect_active_registry_tray_icons_cached(
        &entries,
        &registry_entries,
        !uia_icons.iter().any(|icon| icon.in_overflow),
    );
    with_promotions(|promotions| {
        merge_tray_items(
            entries,
            legacy_raw,
            &uia_icons,
            &active_registry,
            promotions,
            visibility,
            order,
        )
    })
}

fn collect_legacy_tray_raw() -> Vec<(DockTray, Option<TrayTarget>)> {
    let mut icons = Vec::new();
    let mut targets = HashMap::new();
    unsafe {
        if let Some(tray) = crate::shell::taskbar::find_real_shell_tray_wnd() {
            if let Ok(notify) = FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), None) {
                read_toolbars(notify, false, &mut icons, &mut targets);
            }
        }
        if let Ok(overflow) = FindWindowW(w!("NotifyIconOverflowWindow"), None) {
            read_toolbars(overflow, true, &mut icons, &mut targets);
        }
    }
    icons
        .into_iter()
        .map(|icon| {
            let target = targets.remove(&icon.id);
            (icon, target)
        })
        .collect()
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
                    uia_tip: None,
                    uia_overflow: false,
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

    #[test]
    fn match_meta_matches_nvidia_by_tooltip_and_sotavpn_by_exe_and_parent() {
        let mut table = PromotionTable::default();
        table.entries.push(RegistryTrayMeta {
            subkey: "nv".into(),
            tip: "Настройки NVIDIA".into(),
            exe_path: Some(r"c:\windows\system32\driverstore\display.nvcontainer\nvdisplay.container.exe".into()),
            guid: None,
            uid: Some(1051),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,nv".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "sota".into(),
            tip: String::new(),
            exe_path: Some(r"c:\program files\sotaconnect\sotavpn.exe".into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,sota".into()),
        });

        let nv = table.match_meta("Настройки NVIDIA", true).expect("nvidia");
        assert_eq!(nv.subkey, "nv");
        assert_eq!(nv.snapshot_png.as_deref(), Some("data:image/png;base64,nv"));

        let sota = table.match_meta("SotaConnect", true).expect("sota");
        assert_eq!(sota.subkey, "sota");
        assert_eq!(
            sota.snapshot_png.as_deref(),
            Some("data:image/png;base64,sota")
        );

        let sota_vpn = table.match_meta("SotaVPN", false).expect("sota by stem");
        assert_eq!(sota_vpn.subkey, "sota");
    }

    #[test]
    fn merge_tray_items_adds_missing_uia_icons_and_deduplicates_proxy_entries() {
        let mut table = PromotionTable::default();
        table.by_exe_uid.insert((r"c:\apps\telegram.exe".into(), 1), true);
        table.entries.push(RegistryTrayMeta {
            subkey: "nv".into(),
            tip: "Настройки NVIDIA".into(),
            exe_path: Some(r"c:\windows\nvdisplay.container.exe".into()),
            guid: None,
            uid: Some(1051),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,nv".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "sota".into(),
            tip: String::new(),
            exe_path: Some(r"c:\program files\sotaconnect\sotavpn.exe".into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,sota".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "obs".into(),
            tip: "OBS".into(),
            exe_path: Some(r"c:\program files\obs-studio\bin\64bit\obs64.exe".into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,obs".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "vol".into(),
            tip: "Динамики".into(),
            exe_path: Some(r"c:\windows\explorer.exe".into()),
            guid: Some("{7820ae83-23e3-4229-82c1-e41cb67d5b9c}".into()),
            uid: None,
            promoted: Some(true),
            snapshot_png: Some("data:image/png;base64,vol".into()),
        });

        let proxy_entries = vec![
            TrayEntry {
                hwnd: 0x101,
                uid: 1,
                callback: 0x401,
                tip: "Telegram   Desktop".into(),
                icon: Some("data:image/png;base64,tg".into()),
                state: 0,
                version: 4,
                guid: None,
                exe_path: Some(r"C:\Apps\Telegram.exe".into()),
            },
            TrayEntry {
                hwnd: 0x102,
                uid: 0,
                callback: 0x402,
                tip: "OBS 31.0.0 - Recording".into(),
                icon: Some("data:image/png;base64,obs-proxy".into()),
                state: 0,
                version: 4,
                guid: None,
                exe_path: Some(r"C:\Program Files\obs-studio\bin\64bit\obs64.exe".into()),
            },
        ];

        let uia_icons = vec![
            UiaTrayIcon {
                tip: "Telegram Desktop".into(),
                in_overflow: false,
            },
            UiaTrayIcon {
                tip: "OBS".into(),
                in_overflow: true,
            },
            UiaTrayIcon {
                tip: "Настройки NVIDIA".into(),
                in_overflow: true,
            },
            UiaTrayIcon {
                tip: "SotaConnect".into(),
                in_overflow: true,
            },
            UiaTrayIcon {
                tip: "Динамики".into(),
                in_overflow: false,
            },
        ];

        let mut visibility = HashMap::new();
        visibility.insert("uia:nv".into(), true);
        let order = vec![
            r"exe:c:\windows\nvdisplay.container.exe:1051".into(),
            r"exe:c:\apps\telegram.exe:1".into(),
        ];

        let (items, targets) = merge_tray_items(
            proxy_entries,
            Vec::new(),
            &uia_icons,
            &[],
            &table,
            &visibility,
            &order,
        );

        let tips: Vec<&str> = items.iter().map(|i| i.tip.as_str()).collect();
        assert_eq!(
            tips,
            vec![
                "Настройки NVIDIA",
                "Telegram   Desktop",
                "OBS 31.0.0 - Recording",
                "SotaConnect"
            ]
        );
        assert!(!items[0].hidden); // overridden by visibility
        assert!(!items[1].hidden); // from PromotionTable by_exe_uid
        assert!(items[3].hidden); // in_overflow = true
        assert_eq!(items[0].icon, "data:image/png;base64,nv");
        assert_eq!(items[3].icon, "data:image/png;base64,sota");
        assert_eq!(
            targets["uia:nv"].uia_tip.as_deref(),
            Some("Настройки NVIDIA")
        );
        assert!(targets["uia:sota"].uia_overflow);
        assert!(targets[&format!("hwnd:{:x}:1", 0x101)].uia_tip.is_none());
    }

    #[test]
    fn merge_tray_items_includes_active_registry_icons_when_overflow_uia_is_absent() {
        let mut table = PromotionTable::default();
        table.entries.push(RegistryTrayMeta {
            subkey: "sota".into(),
            tip: String::new(),
            exe_path: Some(r"c:\program files\sotaconnect\sotavpn.exe".into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,sota".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "wa".into(),
            tip: String::new(),
            exe_path: Some(r"c:\program files\windowsapps\whatsapp\whatsapp.root.exe".into()),
            guid: Some("{0d84ab2f-a782-b785-fc54-2e0821fe10a6}".into()),
            uid: None,
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,wa".into()),
        });

        let active_registry = vec![
            ActiveRegistryTray {
                subkey: "sota".into(),
                hwnd: 0x10496,
                uid: 0,
                guid: None,
                exe_path: Some(r"c:\program files\sotaconnect\sotavpn.exe".into()),
                tip: "Sota Connect".into(),
                promoted: false,
                snapshot_png: Some("data:image/png;base64,sota".into()),
            },
            ActiveRegistryTray {
                subkey: "wa".into(),
                hwnd: 0,
                uid: 0,
                guid: Some("{0d84ab2f-a782-b785-fc54-2e0821fe10a6}".into()),
                exe_path: Some(r"c:\program files\windowsapps\whatsapp\whatsapp.root.exe".into()),
                tip: "WhatsApp".into(),
                promoted: false,
                snapshot_png: Some("data:image/png;base64,wa".into()),
            },
            // System duplicate must be ignored even if confirmed by Explorer
            ActiveRegistryTray {
                subkey: "vol".into(),
                hwnd: 0,
                uid: 0,
                guid: Some("{7820ae83-23e3-4229-82c1-e41cb67d5b9c}".into()),
                exe_path: Some(r"c:\windows\explorer.exe".into()),
                tip: "Динамики".into(),
                promoted: true,
                snapshot_png: Some("data:image/png;base64,vol".into()),
            },
        ];

        // Overflow UIA is empty (Windows 11 TopLevelWindowForOverflowXamlIsland not created yet)
        let (items, targets) = merge_tray_items(
            Vec::new(),
            Vec::new(),
            &[],
            &active_registry,
            &table,
            &HashMap::new(),
            &[],
        );

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "hwnd:10496:0");
        assert_eq!(items[0].tip, "Sota Connect");
        assert_eq!(items[0].icon, "data:image/png;base64,sota");
        assert!(items[0].hidden);
        assert_eq!(targets["hwnd:10496:0"].hwnd, 0x10496);
        assert_eq!(
            targets["hwnd:10496:0"].pref_key,
            r"exe:c:\program files\sotaconnect\sotavpn.exe:0"
        );

        assert_eq!(items[1].id, "guid:{0d84ab2f-a782-b785-fc54-2e0821fe10a6}");
        assert_eq!(items[1].tip, "WhatsApp");
        assert!(items[1].hidden);

        // Once SotaVPN sends a proxy packet (e.g. user opened it), it must not duplicate
        // and must preserve the exact same id and pref_key, while enriching missing icon/tip.
        let proxy_entries = vec![TrayEntry {
            hwnd: 0x10496,
            uid: 0,
            callback: 0x0401,
            tip: String::new(),
            icon: None,
            state: 0,
            version: 0,
            guid: None,
            exe_path: Some(r"C:\Program Files\SotaConnect\SotaVPN.exe".into()),
        }];
        let (items_after, targets_after) = merge_tray_items(
            proxy_entries,
            Vec::new(),
            &[],
            &active_registry,
            &table,
            &HashMap::new(),
            &[],
        );
        assert_eq!(items_after.len(), 2);
        assert_eq!(items_after[0].id, "hwnd:10496:0");
        assert_eq!(items_after[0].icon, "data:image/png;base64,sota");
        assert_eq!(items_after[0].tip, "SotaVPN");
        assert_eq!(targets_after["hwnd:10496:0"].callback, 0x0401);
        assert_eq!(
            targets_after["hwnd:10496:0"].pref_key,
            targets["hwnd:10496:0"].pref_key
        );
    }

    #[test]
    fn registry_overflow_fallback_restores_a_hidden_icon_until_uia_is_available() {
        let exe = r"C:\Program Files\SotaConnect\SotaVPN.exe";
        let meta = RegistryTrayMeta {
            subkey: "sota".into(),
            tip: String::new(),
            exe_path: Some(exe.into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,sota".into()),
        };
        let running = HashMap::from([(normalize_path(exe), vec![42])]);
        let table = PromotionTable {
            entries: vec![meta.clone()],
            ..Default::default()
        };
        let active = registry_overflow_fallback(&table.entries, &running, &HashSet::new(), 64);
        let (cold, _) = merge_tray_items(
            Vec::new(), Vec::new(), &[], &active, &table, &HashMap::new(), &[],
        );
        let uia = [UiaTrayIcon {
            tip: "Sota Connect — Connected".into(),
            in_overflow: true,
        }];
        let (warm, _) = merge_tray_items(
            Vec::new(), Vec::new(), &uia, &[], &table, &HashMap::new(), &[],
        );
        assert_eq!(cold.len(), 1);
        assert_eq!(warm.len(), 1);
        assert_eq!(cold[0].id, warm[0].id);
        assert_eq!(cold[0].icon, warm[0].icon);
        assert!(cold[0].hidden);

        let promoted = [RegistryTrayMeta {
            promoted: Some(true),
            ..meta.clone()
        }];
        let promoted = registry_overflow_fallback(&promoted, &running, &HashSet::new(), 64);
        assert!(promoted[0].promoted);

        let observed = HashSet::from([normalize_path(exe)]);
        assert!(registry_overflow_fallback(&table.entries, &running, &observed, 64).is_empty());
        assert!(registry_overflow_fallback(
            &table.entries, &HashMap::new(), &HashSet::new(), 64,
        ).is_empty());
        let ambiguous = [
            meta.clone(),
            RegistryTrayMeta {
                uid: Some(1),
                ..meta
            },
        ];
        assert!(registry_overflow_fallback(&ambiguous, &running, &HashSet::new(), 64).is_empty());
    }

    #[test]
    fn friendly_tip_and_meaningful_title_helpers_handle_real_apps() {
        assert_eq!(
            friendly_tip_from_exe(Some(r"C:\Program Files\SotaConnect\SotaVPN.exe")),
            "SotaVPN"
        );
        assert_eq!(
            friendly_tip_from_exe(Some(
                r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop\WhatsApp.Root.exe"
            )),
            "WhatsApp"
        );
        assert_eq!(friendly_tip_from_exe(None), "");

        assert!(is_meaningful_tray_title("Sota Connect"));
        assert!(is_meaningful_tray_title("Logitech G HUB"));
        assert!(!is_meaningful_tray_title(""));
        assert!(!is_meaningful_tray_title("QTrayIconMessageWindow"));
        assert!(!is_meaningful_tray_title("NotificationIconWindow"));
        assert!(!is_meaningful_tray_title("Default IME"));
        assert!(!is_meaningful_tray_title(
            "H.NotifyIcon_260f619e-b04f-4658-827a-edfc401e7251"
        ));
    }

    #[test]
    fn match_meta_avoids_generic_parent_collisions_and_matches_phrase_and_whole_word() {
        let mut table = PromotionTable::default();
        table.entries.push(RegistryTrayMeta {
            subkey: "chatgpt".into(),
            tip: String::new(),
            exe_path: Some(r"C:\Program Files\WindowsApps\OpenAI.Codex\app\ChatGPT.exe".into()),
            guid: Some("{e5768d8b-6936-4f45-b1ad-4c5fb414cb35}".into()),
            uid: None,
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,gpt".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "whatsapp".into(),
            tip: String::new(),
            exe_path: Some(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop\WhatsApp.Root.exe".into()),
            guid: Some("{0d84ab2f-a782-b785-fc54-2e0821fe10a6}".into()),
            uid: None,
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,wa".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "ambibox".into(),
            tip: String::new(),
            exe_path: Some(r"C:\Program Files (x86)\AmbiBox\AmbiBox.exe".into()),
            guid: None,
            uid: Some(0),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,ambi".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "rambibox".into(),
            tip: String::new(),
            exe_path: Some(r"D:\Pro\RambiBox.exe".into()),
            guid: Some("{5faf2e2d-fffc-f2a7-a644-9ab7a5f5c05b}".into()),
            uid: None,
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,rambi".into()),
        });
        table.entries.push(RegistryTrayMeta {
            subkey: "ghub".into(),
            tip: "G HUB".into(),
            exe_path: Some(r"C:\Program Files\LGHUB\system_tray\lghub_system_tray.exe".into()),
            guid: None,
            uid: Some(532175291),
            promoted: Some(false),
            snapshot_png: Some("data:image/png;base64,ghub".into()),
        });

        let wa = table.match_meta("WhatsApp", true).expect("whatsapp");
        assert_eq!(wa.subkey, "whatsapp");

        let rambi = table
            .match_meta("RambiBox – Lights off", true)
            .expect("rambibox");
        assert_eq!(rambi.subkey, "rambibox");

        let ghub = table
            .match_meta("Logitech\u{a0}G\u{a0}HUB", true)
            .expect("ghub");
        assert_eq!(ghub.subkey, "ghub");
    }
}
