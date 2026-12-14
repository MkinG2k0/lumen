//! Перехват системных уведомлений Windows и показ их через оверлей Lumen.
//!
//! При включённой опции `notifications.replace_system` (и `notifications.enabled`):
//! 1. `SetWinEventHook` отслеживает появление/раскрытие системных баннеров уведомлений
//!    (`Windows.UI.Core.CoreWindow` внутри `ShellExperienceHost.exe` / `ShellHost.exe`)
//!    и мгновенно скрывает их, не затрагивая Центр уведомлений и Быстрые настройки.
//! 2. Фоновый наблюдатель следит за `wpndatabase.db` / `wpndatabase.db-wal` (и сразу
//!    пробуждается при срабатывании хука), читает новые `toast`-записи и отправляет их
//!    в единую систему уведомлений Lumen (`shell::notify::show`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use tauri::AppHandle;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, GetClassNameW, GetMessageW, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PeekMessageW, PostThreadMessageW,
    SetWindowPos, ShowWindowAsync, TranslateMessage, EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW,
    GWL_EXSTYLE, HWND_BOTTOM, HWND_TOPMOST, MSG, OBJID_WINDOW, PM_NOREMOVE, SWP_ASYNCWINDOWPOS,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
};

use crate::shell::dock::notifications::parse_toast_xml;
use crate::shell::notify::{self, NoticeRequest};

const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const WM_WAKE: u32 = WM_APP + 3;
const PID_CACHE_TTL_MS: u64 = 5_000;
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(300);

const CORE_WINDOW_CLASS_UTF16: &[u16] = &[
    b'W' as u16, b'i' as u16, b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16, b's' as u16,
    b'.' as u16, b'U' as u16, b'I' as u16, b'.' as u16, b'C' as u16, b'o' as u16, b'r' as u16,
    b'e' as u16, b'.' as u16, b'C' as u16, b'o' as u16, b'r' as u16, b'e' as u16, b'W' as u16,
    b'i' as u16, b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16,
];

const TOAST_HOST_EXES: &[&str] = &["ShellExperienceHost.exe", "ShellHost.exe"];

const KNOWN_TOAST_TITLES: &[&str] = &[
    "new notification",
    "новое уведомление",
    "neue benachrichtigung",
    "nouvelle notification",
    "nueva notificación",
    "nova notificação",
    "nuova notifica",
    "nowe powiadomienie",
    "нове сповіщення",
    "新通知",
    "新しい通知",
    "새 알림",
];

const EXCLUDED_SHELL_TITLES: &[&str] = &[
    "notification center",
    "центр уведомлений",
    "action center",
    "quick settings",
    "быстрые настройки",
    "control center",
    "jump list",
    "список переходов",
    "clock",
    "часы",
    "calendar",
    "календарь",
    "network",
    "сеть",
    "volume",
    "громкость",
    "sound",
    "звук",
    "audio",
    "аудио",
    "brightness",
    "яркость",
    "hardware",
    "confirmator",
    "osd",
    "flyout",
    "media",
    "медиа",
    "shell host",
    "shell experience",
    "xaml",
    "start",
    "пуск",
    "search",
    "поиск",
];

enum HookCmd {
    Sync { ack: Sender<()> },
    Stop { ack: Sender<()> },
}

enum WatchCmd {
    Enable,
    Disable,
    Poke,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SystemToast {
    id: i64,
    app: String,
    title: String,
    body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct FileSig {
    db_mtime: Option<SystemTime>,
    db_len: u64,
    wal_mtime: Option<SystemTime>,
    wal_len: u64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static CACHED_HOST_PID: AtomicU32 = AtomicU32::new(0);
static CACHED_HOST_PID_MS: AtomicU64 = AtomicU64::new(0);

static START_LOCK: Mutex<()> = Mutex::new(());
static HOOK_TX: OnceLock<Sender<HookCmd>> = OnceLock::new();
static WATCH_TX: OnceLock<Sender<WatchCmd>> = OnceLock::new();
static HIDDEN_HWNDS: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();

fn hidden_hwnds() -> &'static Mutex<Vec<isize>> {
    HIDDEN_HWNDS.get_or_init(|| Mutex::new(Vec::new()))
}

fn remember_hidden_window(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    if raw == 0 {
        return;
    }
    let mut list = hidden_hwnds().lock().unwrap_or_else(|e| e.into_inner());
    if !list.contains(&raw) {
        list.push(raw);
    }
}

fn restore_hidden_windows() {
    let hwnds: Vec<isize> = {
        let mut list = hidden_hwnds().lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *list)
    };
    unsafe {
        for raw in hwnds {
            if raw == 0 {
                continue;
            }
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            if !IsWindow(Some(hwnd)).as_bool() || IsWindowVisible(hwnd).as_bool() {
                continue;
            }
            let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub fn init(app: AppHandle) {
    let _ = APP.set(app);
}

pub fn sync(app: &AppHandle, enabled: bool) {
    let _ = APP.set(app.clone());
    let prev = ENABLED.swap(enabled, Ordering::SeqCst);

    if enabled {
        if let Err(err) = ensure_workers() {
            crate::core::debug::note("error", format!("системные уведы: {err}"));
            return;
        }
        if !prev {
            if let Some(tx) = WATCH_TX.get() {
                let _ = tx.send(WatchCmd::Enable);
            }
        }
        if let Some(tx) = HOOK_TX.get() {
            let (ack_tx, ack_rx) = mpsc::channel();
            if tx.send(HookCmd::Sync { ack: ack_tx }).is_ok() {
                wake_hook_thread();
                let _ = ack_rx.recv_timeout(Duration::from_secs(2));
            }
        }
        return;
    }

    if let Some(tx) = WATCH_TX.get() {
        let _ = tx.send(WatchCmd::Disable);
    }
    if let Some(tx) = HOOK_TX.get() {
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(HookCmd::Sync { ack: ack_tx }).is_ok() {
            wake_hook_thread();
            let _ = ack_rx.recv_timeout(Duration::from_secs(2));
        }
    }
    restore_hidden_windows();
}

pub fn restore_on_exit() {
    ENABLED.store(false, Ordering::SeqCst);
    restore_hidden_windows();
}

pub fn shutdown() {
    ENABLED.store(false, Ordering::SeqCst);
    if let Some(tx) = WATCH_TX.get() {
        let _ = tx.send(WatchCmd::Stop);
    }
    if let Some(tx) = HOOK_TX.get() {
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(HookCmd::Stop { ack: ack_tx }).is_ok() {
            wake_hook_thread();
            let _ = ack_rx.recv_timeout(Duration::from_millis(300));
        }
    }
    restore_hidden_windows();
}

fn ensure_workers() -> Result<(), String> {
    let _guard = START_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    if WATCH_TX.get().is_none() {
        let (watch_tx, watch_rx) = mpsc::channel();
        thread::Builder::new()
            .name("lumen-sys-notify-watch".into())
            .spawn(move || watch_loop(watch_rx))
            .map_err(|err| format!("Поток чтения уведомлений не запустился: {err}"))?;
        let _ = WATCH_TX.set(watch_tx);
    }
    if HOOK_TX.get().is_none() {
        let (hook_tx, hook_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::Builder::new()
            .name("lumen-sys-notify-hook".into())
            .spawn(move || hook_pump(hook_rx, ready_tx))
            .map_err(|err| format!("Поток перехвата баннеров не запустился: {err}"))?;
        let tid = ready_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "Поток перехвата баннеров не инициализировался".to_string())?;
        HOOK_TID.store(tid, Ordering::Release);
        let _ = HOOK_TX.set(hook_tx);
    }
    Ok(())
}

fn wake_hook_thread() {
    let tid = HOOK_TID.load(Ordering::Acquire);
    if tid == 0 {
        return;
    }
    unsafe {
        let _ = PostThreadMessageW(tid, WM_WAKE, WPARAM(0), LPARAM(0));
    }
}

fn poke_watcher() {
    if let Some(tx) = WATCH_TX.get() {
        let _ = tx.send(WatchCmd::Poke);
    }
}

fn is_toast_host_exe(path_or_name: &str) -> bool {
    let file = path_or_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path_or_name)
        .trim();
    TOAST_HOST_EXES
        .iter()
        .any(|exe| file.eq_ignore_ascii_case(exe))
}

fn classify_toast_candidate(exe_path: &str, class_name: &str, title: &str, ex_style: u32) -> bool {
    if class_name != "Windows.UI.Core.CoreWindow" {
        return false;
    }
    if !is_toast_host_exe(exe_path) {
        return false;
    }
    let normalized = title.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }
    if KNOWN_TOAST_TITLES.iter().any(|t| normalized == *t) {
        return true;
    }
    if EXCLUDED_SHELL_TITLES
        .iter()
        .any(|t| normalized == *t || normalized.contains(t))
    {
        return false;
    }
    let has_noactivate = (ex_style & WS_EX_NOACTIVATE.0) != 0;
    let has_topmost = (ex_style & WS_EX_TOPMOST.0) != 0;
    has_noactivate && has_topmost
}

fn is_core_window_hwnd(hwnd: HWND) -> bool {
    let mut buf = [0u16; 40];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    &buf[..len as usize] == CORE_WINDOW_CLASS_UTF16
}

fn query_process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn is_toast_host_pid(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let now = crate::shell::winkey::monotonic_ms();
    let cached_pid = CACHED_HOST_PID.load(Ordering::Acquire);
    let cached_ms = CACHED_HOST_PID_MS.load(Ordering::Acquire);
    if cached_pid == pid && cached_ms > 0 && now.saturating_sub(cached_ms) < PID_CACHE_TTL_MS {
        return true;
    }
    let Some(path) = query_process_image_path(pid) else {
        return false;
    };
    if is_toast_host_exe(&path) {
        CACHED_HOST_PID.store(pid, Ordering::Release);
        CACHED_HOST_PID_MS.store(now, Ordering::Release);
        true
    } else {
        if cached_pid == pid {
            CACHED_HOST_PID.store(0, Ordering::Release);
        }
        false
    }
}

fn read_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn is_windows_toast_hwnd(hwnd: HWND) -> bool {
    if hwnd.0.is_null() || unsafe { !IsWindow(Some(hwnd)).as_bool() } {
        return false;
    }
    if !is_core_window_hwnd(hwnd) {
        return false;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if !is_toast_host_pid(pid) {
        return false;
    }
    let title = read_window_title(hwnd);
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    classify_toast_candidate("ShellExperienceHost.exe", "Windows.UI.Core.CoreWindow", &title, ex_style)
}

fn hide_toast_window(hwnd: HWND) {
    remember_hidden_window(hwnd);
    unsafe {
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );
    }
}

fn hide_visible_toast_windows() {
    let mut after: Option<HWND> = None;
    unsafe {
        for _ in 0..64 {
            let Ok(hwnd) = FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None)
            else {
                break;
            };
            if hwnd.0.is_null() {
                break;
            }
            if IsWindowVisible(hwnd).as_bool() && is_windows_toast_hwnd(hwnd) {
                hide_toast_window(hwnd);
            }
            after = Some(hwnd);
        }
    }
}

struct ToastHooks {
    show: HWINEVENTHOOK,
    uncloaked: HWINEVENTHOOK,
    create: HWINEVENTHOOK,
}

impl ToastHooks {
    const fn empty() -> Self {
        Self {
            show: HWINEVENTHOOK(std::ptr::null_mut()),
            uncloaked: HWINEVENTHOOK(std::ptr::null_mut()),
            create: HWINEVENTHOOK(std::ptr::null_mut()),
        }
    }

    fn is_installed(&self) -> bool {
        !self.show.0.is_null() || !self.uncloaked.0.is_null() || !self.create.0.is_null()
    }

    fn install(&mut self) {
        if self.is_installed() {
            return;
        }
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        unsafe {
            self.show = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
            self.uncloaked = SetWinEventHook(
                EVENT_OBJECT_UNCLOAKED,
                EVENT_OBJECT_UNCLOAKED,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
            self.create = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_CREATE,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            );
        }
    }

    fn uninstall(&mut self) {
        unsafe {
            if !self.show.0.is_null() {
                let _ = UnhookWinEvent(self.show);
                self.show = HWINEVENTHOOK(std::ptr::null_mut());
            }
            if !self.uncloaked.0.is_null() {
                let _ = UnhookWinEvent(self.uncloaked);
                self.uncloaked = HWINEVENTHOOK(std::ptr::null_mut());
            }
            if !self.create.0.is_null() {
                let _ = UnhookWinEvent(self.create);
                self.create = HWINEVENTHOOK(std::ptr::null_mut());
            }
        }
    }
}

fn drain_hook_cmds(rx: &Receiver<HookCmd>, hooks: &mut ToastHooks) -> bool {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            HookCmd::Sync { ack } => {
                if ENABLED.load(Ordering::SeqCst) {
                    hooks.install();
                    hide_visible_toast_windows();
                } else {
                    hooks.uninstall();
                }
                let _ = ack.send(());
            }
            HookCmd::Stop { ack } => {
                hooks.uninstall();
                let _ = ack.send(());
                return true;
            }
        }
    }
    false
}

fn hook_pump(rx: Receiver<HookCmd>, ready_tx: Sender<u32>) {
    let tid = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    HOOK_TID.store(tid, Ordering::Release);
    let _ = ready_tx.send(tid);

    let mut hooks = ToastHooks::empty();
    if drain_hook_cmds(&rx, &mut hooks) {
        HOOK_TID.store(0, Ordering::Release);
        return;
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_WAKE {
                if drain_hook_cmds(&rx, &mut hooks) {
                    break;
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    hooks.uninstall();
    HOOK_TID.store(0, Ordering::Release);
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if !ENABLED.load(Ordering::Acquire) {
        return;
    }
    if id_object != OBJID_WINDOW.0 || id_child != 0 {
        return;
    }
    if is_windows_toast_hwnd(hwnd) {
        hide_toast_window(hwnd);
        poke_watcher();
    }
}

fn wpndatabase_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications")
            .join("wpndatabase.db"),
    )
}

fn read_wpn_file_sig(db_path: &Path) -> FileSig {
    let mut sig = FileSig::default();
    if let Ok(meta) = std::fs::metadata(db_path) {
        sig.db_mtime = meta.modified().ok();
        sig.db_len = meta.len();
    }
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push("-wal");
    let wal_path = PathBuf::from(wal_os);
    if let Ok(meta) = std::fs::metadata(&wal_path) {
        sig.wal_mtime = meta.modified().ok();
        sig.wal_len = meta.len();
    }
    sig
}

fn open_wpn_ro(path: &Path) -> Option<Connection> {
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(80));
    Some(conn)
}

fn read_max_toast_id(path: &Path) -> i64 {
    let Some(conn) = open_wpn_ro(path) else {
        return 0;
    };
    conn.query_row(
        "SELECT COALESCE(MAX(Id), 0) FROM Notification WHERE Type = 'toast'",
        [],
        |row| row.get::<_, i64>(0),
    )
    .unwrap_or(0)
}

fn format_system_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Windows".into();
    }
    // Если это путь к .exe — берём имя файла без расширения.
    if trimmed.contains('\\') || trimmed.contains('/') {
        let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(file)
            .trim();
        if !stem.is_empty() {
            return stem.to_string();
        }
    }
    // Убираем !App / !SecHealthUI и хэш пакета _8wekyb3d8bbwe
    let head = trimmed.split('!').next().unwrap_or(trimmed);
    let no_pfn = head.split('_').next().unwrap_or(head);
    let segments: Vec<&str> = no_pfn
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return "Windows".into();
    }
    // Для "Telegram.Desktop" возвращаем "Telegram", а не "Desktop".
    let last = *segments.last().unwrap_or(&"Windows");
    let picked = if segments.len() >= 2
        && (last.eq_ignore_ascii_case("desktop")
            || last.eq_ignore_ascii_case("app")
            || last.eq_ignore_ascii_case("client"))
    {
        segments[segments.len() - 2]
    } else {
        last
    };
    let clean = picked
        .strip_suffix("Desktop")
        .filter(|rest| rest.len() >= 3)
        .unwrap_or(picked)
        .trim();
    if clean.is_empty() {
        "Windows".into()
    } else {
        clean.to_string()
    }
}

fn is_self_handler(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("lumen")
}

fn read_new_toasts(path: &Path, after_id: i64) -> Vec<SystemToast> {
    let Some(conn) = open_wpn_ro(path) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT n.Id, COALESCE(h.PrimaryId, ''), n.Payload
         FROM Notification n
         LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId
         WHERE n.Type = 'toast' AND n.Id > ?1
         ORDER BY n.Id ASC
         LIMIT 20",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([after_id], |row| {
        let id = row.get::<_, i64>(0)?;
        let handler = row.get::<_, String>(1)?;
        let payload = match row.get_ref(2)? {
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                String::from_utf8_lossy(bytes).into_owned()
            }
            _ => String::new(),
        };
        Ok((id, handler, payload))
    }) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (id, handler, payload) = row;
        if is_self_handler(&handler) {
            continue;
        }
        let (title, body) = parse_toast_xml(&payload);
        if title.is_empty() && body.is_empty() {
            continue;
        }
        out.push(SystemToast {
            id,
            app: format_system_app_name(&handler),
            title,
            body,
        });
    }
    out
}

fn forward_toasts(toasts: &[SystemToast]) {
    let Some(app) = APP.get() else {
        return;
    };
    let start = toasts.len().saturating_sub(notify::MAX_STACK_ITEMS);
    for toast in &toasts[start..] {
        let req = NoticeRequest::info(&toast.title, &toast.body).with_source(&toast.app);
        notify::show(app, req);
    }
}

fn watch_loop(rx: Receiver<WatchCmd>) {
    let mut active = false;
    let mut last_seen_id: i64 = 0;
    let mut last_sig = FileSig::default();
    let mut burst_until: Option<Instant> = None;
    let mut idle_ticks: u8 = 0;

    loop {
        let cmd = if !active {
            match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            }
        } else {
            let timeout = match burst_until {
                Some(deadline) if deadline > Instant::now() => Duration::from_millis(70),
                _ => {
                    burst_until = None;
                    WATCH_POLL_INTERVAL
                }
            };
            match rx.recv_timeout(timeout) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };

        let mut force_poll = burst_until.is_some();
        if let Some(cmd) = cmd {
            match cmd {
                WatchCmd::Enable => {
                    active = true;
                    burst_until = None;
                    idle_ticks = 0;
                    if let Some(path) = wpndatabase_path() {
                        last_seen_id = read_max_toast_id(&path);
                        last_sig = read_wpn_file_sig(&path);
                    }
                    continue;
                }
                WatchCmd::Disable => {
                    active = false;
                    burst_until = None;
                    idle_ticks = 0;
                    continue;
                }
                WatchCmd::Poke => {
                    if active {
                        force_poll = true;
                        burst_until = Some(Instant::now() + Duration::from_millis(400));
                    }
                }
                WatchCmd::Stop => break,
            }
        }

        if !active || !ENABLED.load(Ordering::Acquire) {
            continue;
        }

        let Some(path) = wpndatabase_path() else {
            continue;
        };
        let sig = read_wpn_file_sig(&path);
        // NTFS может задерживать обновление mtime у открытого WAL-файла, поэтому
        // раз в ~1.5 с (каждые 5 тиков) делаем лёгкую контрольную проверку БД.
        idle_ticks = idle_ticks.wrapping_add(1);
        let periodic_check = idle_ticks % 5 == 0;
        if !force_poll && !periodic_check && sig == last_sig {
            continue;
        }
        last_sig = sig;

        let fresh = read_new_toasts(&path, last_seen_id);
        if let Some(max_id) = fresh.iter().map(|t| t.id).max() {
            last_seen_id = last_seen_id.max(max_id);
            forward_toasts(&fresh);
            burst_until = None;
            idle_ticks = 0;
        } else if last_seen_id == 0 {
            last_seen_id = read_max_toast_id(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_toast_candidate, format_system_app_name, is_self_handler, is_toast_host_exe,
    };
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_NOACTIVATE, WS_EX_TOPMOST};

    #[test]
    fn recognizes_toast_host_executables() {
        assert!(is_toast_host_exe(
            r"C:\Windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe"
        ));
        assert!(is_toast_host_exe(r"C:\Windows\System32\ShellHost.exe"));
        assert!(!is_toast_host_exe(r"C:\Windows\explorer.exe"));
        assert!(!is_toast_host_exe(
            r"C:\Windows\SystemApps\StartMenuExperienceHost\StartMenuExperienceHost.exe"
        ));
    }

    #[test]
    fn classifies_toast_windows_and_protects_notification_center() {
        let toast_ex = WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;

        // Локализованные заголовки тостов
        assert!(classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "New notification",
            0,
        ));
        assert!(classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Новое уведомление",
            0,
        ));

        // Неизвестная локаль — спасают флаги WS_EX_NOACTIVATE + WS_EX_TOPMOST
        assert!(classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Ny avisering",
            toast_ex,
        ));

        // Центр уведомлений и Быстрые настройки никогда не скрываем
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Notification Center",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Центр уведомлений",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Quick settings",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Быстрые настройки",
            toast_ex,
        ));

        // Системные flyout-окна (громкость, яркость, HardwareConfirmator, пустой заголовок) не скрываем
        assert!(!classify_toast_candidate(
            "ShellHost.exe",
            "Windows.UI.Core.CoreWindow",
            "",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellHost.exe",
            "Windows.UI.Core.CoreWindow",
            "HardwareConfirmator",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "DesktopWindowXamlSource",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellHost.exe",
            "Windows.UI.Core.CoreWindow",
            "Звук",
            toast_ex,
        ));

        // Чужой процесс или класс
        assert!(!classify_toast_candidate(
            "chrome.exe",
            "Windows.UI.Core.CoreWindow",
            "New notification",
            toast_ex,
        ));
        assert!(!classify_toast_candidate(
            "ShellExperienceHost.exe",
            "ApplicationFrameWindow",
            "New notification",
            toast_ex,
        ));
    }

    #[test]
    fn formats_system_app_names_cleanly() {
        assert_eq!(format_system_app_name("Telegram.Desktop"), "Telegram");
        assert_eq!(
            format_system_app_name("Microsoft.WindowsStore_8wekyb3d8bbwe!App"),
            "WindowsStore"
        );
        assert_eq!(
            format_system_app_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"),
            "WhatsApp"
        );
        assert_eq!(
            format_system_app_name(r"C:\Users\mk\AppData\Local\Discord\Discord.exe"),
            "Discord"
        );
        assert_eq!(format_system_app_name("Chrome"), "Chrome");
        assert_eq!(format_system_app_name(""), "Windows");
    }

    #[test]
    fn skips_self_handler_notifications() {
        assert!(is_self_handler("com.lumen.app"));
        assert!(is_self_handler("Lumen"));
        assert!(!is_self_handler("Telegram.Desktop"));
    }
}
