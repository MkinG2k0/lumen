//! Свой тулбар на месте панели Windows.
//! Окно `dock` показывается только когда панель Windows скрыта и тулбар включён.
//! Календарь, сеть и звук здесь только значки: выезжающие панели не делаем.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use image::ImageEncoder;
use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetColorizationColor, DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Memory::{VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_MENU,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, DestroyIcon, DrawIconEx, EnumChildWindows, EnumWindows, FindWindowExW,
    FindWindowW, GetClassLongPtrW, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SendMessageTimeoutW, SendNotifyMessageW,
    SetForegroundWindow, ShowWindow, ShowWindowAsync, DI_NORMAL, GCLP_HICON, GCLP_HICONSM,
    GWL_EXSTYLE, GW_OWNER, HICON, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_MINIMIZE, SW_RESTORE,
    WINDOW_EX_STYLE, WM_CLOSE, WM_GETICON, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::models::{DockPrefs, WindowPrefs};
use crate::state::{guard, AppState};

const ICON_PX: i32 = 32;
const TB_BUTTONCOUNT: u32 = 0x0418;
const TB_GETBUTTON: u32 = 0x0417;
const TB_GETITEMRECT: u32 = 0x041D;
const TB_GETBUTTONTEXTW: u32 = 0x044B;
const TBSTATE_HIDDEN: u8 = 0x08;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockApp {
    pub hwnd: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockTray {
    pub id: String,
    pub tip: String,
    pub icon: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockSnapshot {
    pub apps: Vec<DockApp>,
    pub tray: Vec<DockTray>,
    pub lang: String,
    pub online: bool,
    pub volume: u8,
    pub muted: bool,
    pub accent: String,
    pub fullscreen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockLive {
    taskbar_shown: bool,
    dock: DockPrefs,
}

static ORDER: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn icon_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tray_slot() -> &'static Mutex<HashMap<String, (usize, u32, usize)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (usize, u32, usize)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sync(app: &AppHandle, prefs: &WindowPrefs) {
    let show = dock_visible(prefs.taskbar_shown, prefs.dock.enabled);
    if let Some(window) = app.get_webview_window("dock") {
        if show {
            rough_place(&window, prefs.dock.margin, prefs.dock.height);
            let _ = window.show();
            let _ = window.set_always_on_top(true);
        } else {
            let _ = window.hide();
        }
    }
    let _ = app.emit(
        "dock-prefs",
        &DockLive {
            taskbar_shown: prefs.taskbar_shown,
            dock: prefs.dock.clone(),
        },
    );
}

fn rough_place(window: &tauri::WebviewWindow, margin: u32, height: u32) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let scale = monitor.scale_factor().max(0.5);
    let size = monitor.size();
    let pos = monitor.position();
    let width = 720.0_f64.min(size.width as f64 / scale - 16.0).max(280.0);
    let bar = height as f64;
    let x = pos.x as f64 / scale + (size.width as f64 / scale - width) / 2.0;
    let y = pos.y as f64 / scale + size.height as f64 / scale - bar - margin as f64;
    let _ = window.set_size(LogicalSize::new(width, bar));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

#[tauri::command]
pub fn dock_boot(state: State<'_, AppState>) -> DockLive {
    let prefs = guard(&state.prefs);
    DockLive {
        taskbar_shown: prefs.taskbar_shown,
        dock: prefs.dock.clone(),
    }
}

#[tauri::command]
pub fn set_dock(
    app: AppHandle,
    state: State<'_, AppState>,
    value: DockPrefs,
) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        prefs.dock = value.clamped();
        prefs.clone()
    };
    crate::window::write_prefs(&state.root, &snapshot)?;
    sync(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn dock_snapshot() -> DockSnapshot {
    com_init();
    let mut apps = list_windows();
    {
        let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
        apps = apply_order(&mut order, apps);
    }
    let (tray, targets) = list_tray();
    {
        let mut slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
        *slot = targets;
    }
    let (volume, muted) = volume_state();
    DockSnapshot {
        apps,
        tray,
        lang: current_lang(),
        online: net_online(),
        volume,
        muted,
        accent: system_accent(),
        fullscreen: foreground_covers(),
    }
}

#[tauri::command]
pub fn dock_activate(hwnd: String, minimize: bool) -> Result<(), String> {
    let hwnd = parse_hwnd(&hwnd).ok_or("Окно уже закрыто")?;
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return Err("Окно уже закрыто".into());
        }
        if minimize && GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
            return Ok(());
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        focus_window(hwnd);
    }
    Ok(())
}

#[tauri::command]
pub fn dock_close(hwnd: String) -> Result<(), String> {
    let hwnd = parse_hwnd(&hwnd).ok_or("Окно уже закрыто")?;
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn dock_start() {
    let down = win_key(false);
    let up = win_key(true);
    unsafe {
        let _ = SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
    }
}

#[tauri::command]
pub fn dock_tray_click(id: String) -> Result<(), String> {
    let slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
    let Some((hwnd_bits, callback, uid)) = slot.get(&id).copied() else {
        return Ok(());
    };
    drop(slot);
    let hwnd = HWND(hwnd_bits as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !(0x400..=0xBFFF).contains(&callback) {
            return Ok(());
        }
        let _ = SendNotifyMessageW(hwnd, callback, WPARAM(uid), LPARAM(0x0201));
        let _ = SendNotifyMessageW(hwnd, callback, WPARAM(uid), LPARAM(0x0202));
    }
    Ok(())
}

fn com_init() {
    use std::cell::Cell;
    thread_local! {
        static READY: Cell<bool> = const { Cell::new(false) };
    }
    READY.with(|flag| {
        if flag.get() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        flag.set(true);
    });
}

fn parse_hwnd(value: &str) -> Option<HWND> {
    let bits: usize = value.parse().ok()?;
    let hwnd = HWND(bits as *mut std::ffi::c_void);
    (!hwnd.0.is_null()).then_some(hwnd)
}

fn hwnd_key(hwnd: HWND) -> String {
    format!("{}", hwnd.0 as usize)
}

pub(crate) fn dock_visible(taskbar_shown: bool, enabled: bool) -> bool {
    !taskbar_shown && enabled
}

pub(crate) fn lang_name(lang_id: u32) -> &'static str {
    match lang_id & 0x3ff {
        0x19 => "РУС",
        0x09 => "ENG",
        0x22 => "УКР",
        0x07 => "DEU",
        0x0c => "FRA",
        0x0a => "ESP",
        0x10 => "ITA",
        0x15 => "POL",
        0x04 => "中文",
        0x11 => "日本",
        0x12 => "한글",
        _ => "—",
    }
}

pub(crate) fn apply_order(order: &mut Vec<String>, mut apps: Vec<DockApp>) -> Vec<DockApp> {
    let live: Vec<String> = apps.iter().map(|app| app.hwnd.clone()).collect();
    order.retain(|id| live.iter().any(|item| item == id));
    for id in &live {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    apps.sort_by_key(|app| {
        order
            .iter()
            .position(|id| id == &app.hwnd)
            .unwrap_or(usize::MAX)
    });
    apps
}

fn list_windows() -> Vec<DockApp> {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_window), LPARAM(&mut found as *mut Vec<HWND> as isize));
    }
    let foreground = unsafe { GetForegroundWindow() };
    let mine = std::process::id();
    let mut apps = Vec::new();
    for hwnd in found {
        if apps.len() >= 36 {
            break;
        }
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == mine || !is_task_window(hwnd) {
            continue;
        }
        let title = window_text(hwnd);
        if title.trim().is_empty() {
            continue;
        }
        let icon = cached_icon(&hwnd_key(hwnd), || window_icon(hwnd, pid));
        apps.push(DockApp {
            hwnd: hwnd_key(hwnd),
            title,
            icon,
            active: hwnd == foreground,
        });
    }
    apps
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if found.len() < 80 {
        found.push(hwnd);
    }
    BOOL(1)
}

fn is_task_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let owner = GetWindow(hwnd, GW_OWNER).unwrap_or(HWND::default());
        if ex.contains(WS_EX_TOOLWINDOW) && !ex.contains(WS_EX_APPWINDOW) {
            return false;
        }
        if !owner.0.is_null() && !ex.contains(WS_EX_APPWINDOW) {
            return false;
        }
        let class = class_name(hwnd);
        !matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow"
        )
    }
}

fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string()
    }
}

fn class_name(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

fn cached_icon(key: &str, build: impl FnOnce() -> String) -> String {
    let mut cache = icon_cache().lock().unwrap_or_else(|err| err.into_inner());
    if let Some(hit) = cache.get(key) {
        return hit.clone();
    }
    if cache.len() > 180 {
        cache.clear();
    }
    let icon = build();
    cache.insert(key.to_string(), icon.clone());
    icon
}

fn window_icon(hwnd: HWND, pid: u32) -> String {
    unsafe {
        for kind in [2usize, 0, 1] {
            if let Some(icon) = send_icon(hwnd, kind) {
                if let Some(png) = hicon_png(icon, false) {
                    return png;
                }
            }
        }
        for index in [GCLP_HICONSM, GCLP_HICON] {
            let bits = GetClassLongPtrW(hwnd, index);
            if bits != 0 {
                let icon = HICON(bits as *mut _);
                if let Some(png) = hicon_png(icon, false) {
                    return png;
                }
            }
        }
    }
    if let Some(path) = process_path(pid) {
        if let Some(png) = file_icon(&path) {
            return png;
        }
    }
    disc_icon(&hwnd_key(hwnd))
}

fn send_icon(hwnd: HWND, kind: usize) -> Option<HICON> {
    let mut result = 0usize;
    let code = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(kind),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            80,
            Some(&mut result),
        )
    };
    if result == 0 || code == LRESULT(0) {
        return None;
    }
    Some(HICON(result as *mut _))
}

fn file_icon(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        );
        if got == 0 || info.hIcon.0.is_null() {
            return None;
        }
        hicon_png(info.hIcon, true)
    }
}

fn hicon_png(icon: HICON, owned: bool) -> Option<String> {
    let png = unsafe { draw_icon(icon) };
    if owned {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
    png
}

unsafe fn draw_icon(icon: HICON) -> Option<String> {
    let size = ICON_PX;
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(mem, bitmap.into());
        std::ptr::write_bytes(bits as *mut u8, 0, (size * size * 4) as usize);
        let _ = DrawIconEx(mem, 0, 0, icon, size, size, 0, None, DI_NORMAL);
        let bytes = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize);
        let png = bgra_png(bytes, size as u32, size as u32);
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);
        png.filter(|image| !image.is_empty())
    }
}

fn bgra_png(bgra: &[u8], width: u32, height: u32) -> Option<String> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for chunk in bgra.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        rgba.extend_from_slice(&[chunk[2], chunk[1], chunk[0], chunk[3]]);
    }
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    ))
}

fn disc_icon(seed: &str) -> String {
    const COLORS: [[u8; 3]; 8] = [
        [0, 120, 215],
        [16, 137, 62],
        [216, 59, 1],
        [135, 100, 184],
        [0, 153, 188],
        [227, 162, 26],
        [232, 17, 35],
        [92, 107, 192],
    ];
    let mut hash = 0xcbf29ce484222325u64;
    for byte in seed.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let [r, g, b] = COLORS[(hash as usize) % COLORS.len()];
    let mut raw = vec![0u8; 32 * 32 * 4];
    for y in 0..32 {
        for x in 0..32 {
            let dx = x as i32 - 15;
            let dy = y as i32 - 15;
            if dx * dx + dy * dy <= 196 {
                let i = (y * 32 + x) * 4;
                raw[i] = r;
                raw[i + 1] = g;
                raw[i + 2] = b;
                raw[i + 3] = 255;
            }
        }
    }
    let mut buf = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut buf).write_image(
        &raw,
        32,
        32,
        image::ExtendedColorType::Rgba8,
    );
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    )
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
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

fn current_lang() -> String {
    unsafe {
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, None);
        let layout = GetKeyboardLayout(thread);
        lang_name(layout.0 as usize as u32).to_string()
    }
}

fn net_online() -> bool {
    unsafe {
        let mut flags = windows::Win32::Networking::WinInet::INTERNET_CONNECTION(0);
        windows::Win32::Networking::WinInet::InternetGetConnectedState(&mut flags, Some(0)).is_ok()
    }
}

fn volume_state() -> (u8, bool) {
    com_init();
    unsafe {
        let enumerator: windows::Win32::Media::Audio::IMMDeviceEnumerator =
            match CoCreateInstance(&windows::Win32::Media::Audio::MMDeviceEnumerator, None, CLSCTX_ALL)
            {
                Ok(value) => value,
                Err(_) => return (0, false),
            };
        let device = match enumerator.GetDefaultAudioEndpoint(
            windows::Win32::Media::Audio::eRender,
            windows::Win32::Media::Audio::eConsole,
        ) {
            Ok(value) => value,
            Err(_) => return (0, false),
        };
        let volume =
            match device.Activate::<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None) {
                Ok(value) => value,
                Err(_) => return (0, false),
            };
        let level = volume.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        let muted = volume.GetMute().map(|flag| flag.as_bool()).unwrap_or(false);
        ((level.clamp(0.0, 1.0) * 100.0).round() as u8, muted)
    }
}


fn system_accent() -> String {
    unsafe {
        let mut color = 0u32;
        let mut opaque = BOOL(0);
        if DwmGetColorizationColor(&mut color, &mut opaque).is_err() {
            return "#EABB39".into();
        }
        let r = (color >> 16) & 0xff;
        let g = (color >> 8) & 0xff;
        let b = color & 0xff;
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

fn foreground_covers() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return false;
        }
        let mut window = RECT::default();
        if window_rect(hwnd, &mut window).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let mon = info.rcMonitor;
        (window.right - window.left) >= (mon.right - mon.left) - 2
            && (window.bottom - window.top) >= (mon.bottom - mon.top) - 2
    }
}

fn window_rect(hwnd: HWND, rect: &mut RECT) -> windows::core::Result<()> {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, rect) }
}

fn focus_window(target: HWND) {
    unsafe {
        let current = GetCurrentThreadId();
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let target_thread = GetWindowThreadProcessId(target, None);
        let _ = AttachThreadInput(current, target_thread, true);
        let _ = AttachThreadInput(foreground_thread, target_thread, true);
        let alt_down = alt_key(false);
        let _ = SendInput(&[alt_down], std::mem::size_of::<INPUT>() as i32);
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        let alt_up = alt_key(true);
        let _ = SendInput(&[alt_up], std::mem::size_of::<INPUT>() as i32);
        let _ = AttachThreadInput(current, target_thread, false);
        let _ = AttachThreadInput(foreground_thread, target_thread, false);
    }
}

fn alt_key(up: bool) -> INPUT {
    key(VK_MENU, up)
}

fn win_key(up: bool) -> INPUT {
    key(VK_LWIN, up)
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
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

fn list_tray() -> (Vec<DockTray>, HashMap<String, (usize, u32, usize)>) {
    let mut icons = Vec::new();
    let mut targets = HashMap::new();
    unsafe {
        if let Ok(tray) = FindWindowW(windows::core::w!("Shell_TrayWnd"), None) {
            if let Ok(notify) = FindWindowExW(Some(tray), None, windows::core::w!("TrayNotifyWnd"), None) {
                read_toolbars(notify, false, &mut icons, &mut targets);
            }
        }
        if let Ok(overflow) = FindWindowW(windows::core::w!("NotifyIconOverflowWindow"), None) {
            read_toolbars(overflow, true, &mut icons, &mut targets);
        }
    }
    (icons, targets)
}

fn read_toolbars(
    root: HWND,
    hidden: bool,
    icons: &mut Vec<DockTray>,
    targets: &mut HashMap<String, (usize, u32, usize)>,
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

fn read_toolbar(
    toolbar: HWND,
    force_hidden: bool,
    icons: &mut Vec<DockTray>,
    targets: &mut HashMap<String, (usize, u32, usize)>,
) {
    let count = send_timeout(toolbar, TB_BUTTONCOUNT, WPARAM(0), LPARAM(0)).unwrap_or(0);
    if count == 0 || count > 32 {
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
        if icons.len() >= 24 {
            break;
        }
        let button = match remote.button(toolbar, index) {
            Some(value) => value,
            None => continue,
        };
        let hidden = force_hidden || (button.state & TBSTATE_HIDDEN) != 0;
        let tip = remote
            .text(toolbar, button.command)
            .unwrap_or_default();
        if tip.trim().is_empty() && button.command == 0 {
            continue;
        }
        let icon = remote
            .rect(toolbar, index)
            .and_then(|rect| shot.as_ref().and_then(|image| crop_png(image, rect)))
            .filter(|image| !image.is_empty())
            .unwrap_or_else(|| disc_icon(&format!("{tip}:{}", button.command)));
        let id = format!("{}:{}:{}", hwnd_key(toolbar), index, button.command);
        if let Some((hwnd, callback, uid)) = remote.target(button.data) {
            targets.insert(id.clone(), (hwnd.0 as usize, callback, uid));
        }
        icons.push(DockTray {
            id,
            tip,
            icon,
            hidden,
        });
    }
}

struct Shot {
    width: i32,
    height: i32,
    bgra: Vec<u8>,
}

fn toolbar_bitmap(hwnd: HWND) -> Option<Shot> {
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
        Some(Shot { width, height, bgra })
    }
}

fn crop_png(shot: &Shot, rect: RECT) -> Option<String> {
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
    let luma = raw.chunks(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).sum::<u32>()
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

fn send_timeout(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<usize> {
    let mut result = 0usize;
    let code = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            150,
            Some(&mut result),
        )
    };
    (code != LRESULT(0)).then_some(result)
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
            let mem = VirtualAllocEx(process, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if mem.is_null() {
                let _ = CloseHandle(process);
                return None;
            }
            Some(Self { process, mem })
        }
    }

    fn button(&self, toolbar: HWND, index: usize) -> Option<TbButton> {
        self.reset(std::mem::size_of::<TbButton>());
        let code = send_timeout(toolbar, TB_GETBUTTON, WPARAM(index), LPARAM(self.mem as isize))?;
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
        self.read(self.mem, std::slice::from_mut(&mut button).as_mut_ptr() as *mut _, std::mem::size_of::<TbButton>())?;
        Some(button)
    }

    fn rect(&self, toolbar: HWND, index: usize) -> Option<RECT> {
        self.reset(std::mem::size_of::<RECT>());
        let code = send_timeout(toolbar, TB_GETITEMRECT, WPARAM(index), LPARAM(self.mem as isize))?;
        if code == 0 {
            return None;
        }
        let mut rect = RECT::default();
        self.read(self.mem, &mut rect as *mut RECT as *mut _, std::mem::size_of::<RECT>())?;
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
        Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').trim().to_string())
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
            if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() || !(0x400..=0xBFFF).contains(&callback) {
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
        unsafe {
            ReadProcessMemory(self.process, src, dst as *mut _, size, None).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_order, dock_visible, lang_name, DockApp};

    fn app(hwnd: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: hwnd.into(),
            icon: String::new(),
            active: false,
        }
    }

    #[test]
    fn custom_bar_waits_until_windows_bar_is_hidden() {
        assert!(!dock_visible(true, true));
        assert!(dock_visible(false, true));
        assert!(!dock_visible(false, false));
    }

    #[test]
    fn russian_layout_is_cyrillic_label() {
        assert_eq!(lang_name(0x0419), "РУС");
        assert_eq!(lang_name(0x0409), "ENG");
    }

    #[test]
    fn window_order_stays_put_when_focus_changes() {
        let mut order = Vec::new();
        let first = apply_order(&mut order, vec![app("a"), app("b")]);
        assert_eq!(first[0].hwnd, "a");
        let second = apply_order(&mut order, vec![app("b"), app("a"), app("c")]);
        assert_eq!(
            second.iter().map(|item| item.hwnd.as_str()).collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn button_struct_matches_64bit_toolbar() {
        assert_eq!(std::mem::size_of::<super::TbButton>(), 32);
    }
}
