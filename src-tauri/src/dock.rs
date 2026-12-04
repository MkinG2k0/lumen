//! Свой тулбар на месте панели Windows.
//! Окно `dock` показывается только когда панель Windows скрыта и тулбар включён.
//! Это не окно: без подписи, не в панели задач и не сворачивается по Win+D.
//! Календарь, сеть и звук здесь только значки: выезжающие панели не делаем.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use image::ImageEncoder;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetColorizationColor, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMNCRP_DISABLED,
    DWMWA_CLOAKED, DWMWA_NCRENDERING_POLICY, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_MENU,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SHDefExtractIconW, SHGetFileInfoW, SetWindowSubclass,
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, DestroyIcon, DrawIconEx, EnumChildWindows, EnumWindows, FindWindowExW,
    FindWindowW, GetAncestor, GetClassLongPtrW, GetClassNameW, GetClientRect, GetCursorPos,
    GetWindow, GW_OWNER,
    GetForegroundWindow, GetLastActivePopup, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    SendMessageTimeoutW, SendNotifyMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, ShowWindowAsync, DI_NORMAL, GA_ROOT, GA_ROOTOWNER, GCLP_HICON,
    GCLP_HICONSM, GWL_EXSTYLE, GWL_STYLE, HICON, HWND_TOPMOST, SC_MINIMIZE, SIZE_MINIMIZED,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, WINDOWPOS, WINDOW_EX_STYLE, WM_CLOSE, WM_GETICON, WM_NCDESTROY, WM_SIZE, WM_SYSCOMMAND,
    WM_WINDOWPOSCHANGING, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_NOACTIVATE,
    WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZE,
    WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use crate::models::{DockPrefs, WindowPrefs};
use crate::state::{guard, AppState};

const ICON_PX: i32 = 128;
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
    /// Ярлык закреплённой кнопки без открытого окна.
    #[serde(default)]
    pub launch: String,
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
static SHOWN: AtomicBool = AtomicBool::new(false);
static EPOCH: AtomicU64 = AtomicU64::new(0);
static REVEALED: AtomicBool = AtomicBool::new(true);
static SLIDE_GEN: AtomicU64 = AtomicU64::new(0);
static ARMED: AtomicBool = AtomicBool::new(false);
static DOCK_HWND: AtomicIsize = AtomicIsize::new(0);
static RESTORING: AtomicBool = AtomicBool::new(false);
const DOCK_BAR_SUBCLASS: usize = 0x4C55_4D44;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_NCACTIVATE: u32 = 0x0086;
const MA_NOACTIVATE: isize = 3;

#[derive(Clone, Copy)]
struct Bounds {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy)]
struct Placed {
    logical_w: f64,
    logical_h: f64,
    rest_x: i32,
    rest_y: i32,
    rest_w: i32,
    rest_h: i32,
    margin_px: i32,
    peek_px: i32,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    zone_px: i32,
    /// 0 низ, 1 верх, 2 лево, 3 право.
    edge: u8,
    bounds: Bounds,
}

const APPS_LABEL: &str = "dock";
const TOOLS_LABEL: &str = "dock-tools";

fn placed_map() -> &'static Mutex<HashMap<String, Placed>> {
    static MAP: OnceLock<Mutex<HashMap<String, Placed>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn place_seqs() -> &'static Mutex<HashMap<String, u64>> {
    static MAP: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hwnd_labels() -> &'static Mutex<HashMap<isize, String>> {
    static MAP: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn placed_get(label: &str) -> Option<Placed> {
    placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .get(label)
        .copied()
}

fn placed_set(label: &str, slot: Placed) {
    placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert(label.to_string(), slot);
}

fn icon_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tray_slot() -> &'static Mutex<HashMap<String, (usize, u32, usize)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (usize, u32, usize)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sync(app: &AppHandle, prefs: &WindowPrefs) {
    if !ARMED.swap(true, Ordering::SeqCst) && prefs.dock.auto_hide {
        REVEALED.store(false, Ordering::SeqCst);
    }
    let show = dock_visible(prefs.taskbar_shown, prefs.dock.enabled);
    let fresh = show && !SHOWN.swap(true, Ordering::SeqCst);
    if !show && SHOWN.swap(false, Ordering::SeqCst) {
        EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    for label in [APPS_LABEL, TOOLS_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if show {
            let (width, _) = remembered_size(label, prefs.dock.height);
            let height = prefs.dock.height as f64;
            if place_dock(&window, &prefs.dock, width, height).is_some() {
                show_placed(app, &window);
            }
        } else {
            let _ = window.hide();
        }
    }
    if fresh {
        let epoch = EPOCH.fetch_add(1, Ordering::SeqCst) + 1;
        settle(app.clone(), epoch);
    }
    arm_hotzone(app);
    let live = DockLive {
        taskbar_shown: prefs.taskbar_shown,
        dock: prefs.dock.clone(),
    };
    let _ = app.emit("dock-prefs", &live);
    for label in [APPS_LABEL, TOOLS_LABEL] {
        if let Some(dock) = app.get_webview_window(label) {
            let _ = dock.emit("dock-prefs", &live);
        }
    }
}

#[tauri::command]
pub fn dock_place(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    width: f64,
    height: f64,
    seq: u64,
) -> f64 {
    let label = window.label().to_string();
    if !claim_place_seq(&label, seq) {
        return remembered_logical(&label);
    }
    let prefs = guard(&state.prefs).dock.clone();
    let Some(window) = app.get_webview_window(&label) else {
        return 0.0;
    };
    // Высоту берём из сохранённых настроек: замер окна часто ещё старый и откатывал ползунок.
    let height = prefer_saved_height(prefs.height, height);
    let Some(logical) = place_dock(&window, &prefs, width, height) else {
        return 0.0;
    };
    if SHOWN.load(Ordering::SeqCst) {
        show_placed(&app, &window);
    }
    logical
}

fn claim_place_seq(label: &str, seq: u64) -> bool {
    let mut map = place_seqs().lock().unwrap_or_else(|err| err.into_inner());
    let current = map.get(label).copied().unwrap_or(0);
    if seq < current {
        return false;
    }
    map.insert(label.to_string(), seq);
    true
}

pub(crate) fn prefer_saved_height(saved: u32, measured: f64) -> f64 {
    let saved = saved as f64;
    if saved.is_finite() && saved >= 1.0 {
        saved
    } else if measured.is_finite() && measured >= 1.0 {
        measured
    } else {
        1.0
    }
}

fn remembered_logical(label: &str) -> f64 {
    placed_get(label).map(|slot| slot.logical_w).unwrap_or(0.0)
}

fn remembered_size(label: &str, fallback_h: u32) -> (f64, f64) {
    placed_get(label)
        .map(|slot| (slot.logical_w, slot.logical_h))
        .unwrap_or(if label == TOOLS_LABEL {
            (280.0, fallback_h as f64)
        } else {
            (720.0, fallback_h as f64)
        })
}

/// Панель у выбранного края. Приложения по центру, значки у конца края.
/// LogicalPosition до первого show берёт scale 1 и поднимает окно вверх,
/// а WebView2 после show иногда возвращает позицию по умолчанию.
fn place_dock(
    window: &tauri::WebviewWindow,
    prefs: &DockPrefs,
    width: f64,
    height: f64,
) -> Option<f64> {
    if !width.is_finite() || !height.is_finite() || width < 8.0 || height < 8.0 {
        return None;
    }
    let Some(monitor) = dock_monitor(window, &prefs.monitor) else {
        return None;
    };
    SLIDE_GEN.fetch_add(1, Ordering::SeqCst);
    let label = window.label().to_string();
    let (edge, end) = bar_place(&label, prefs);
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let (mut x, mut y, w, h, logical) = dock_bounds(
        pos.x,
        pos.y,
        size.width,
        size.height,
        scale,
        width,
        height,
        prefs.margin,
        edge,
        end,
    );
    let apps_slot = placed_get(APPS_LABEL);
    let mut edge = edge;
    if label == TOOLS_LABEL {
        if let Some(apps) = apps_slot {
            let gap = (8.0 * scale).round().max(4.0) as i32;
            let (bx, by) = dock_beside(
                (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
                (w, h),
                parse_place(&prefs.tools_place),
                gap,
            );
            x = bx;
            y = by;
            edge = edge_from(apps.edge);
        }
    }
    let margin_px = dock_margin_px(prefs.margin, scale, edge, size.width, size.height, w, h);
    let peek_px = dock_peek_px(prefs.peek, scale);
    let revealed = !prefs.auto_hide || REVEALED.load(Ordering::SeqCst);
    let (applied_x, applied_y, applied_w, applied_h) = if label == TOOLS_LABEL {
        if let Some(apps) = placed_get(APPS_LABEL) {
            follow_apps(&apps, (x, y, w, h), prefs.auto_hide, revealed)
        } else {
            dock_applied_rect(x, y, w, h, edge, margin_px, peek_px, prefs.auto_hide, revealed)
        }
    } else {
        dock_applied_rect(x, y, w, h, edge, margin_px, peek_px, prefs.auto_hide, revealed)
    };
    let span = size.height.max(size.width).max(1) as f64;
    let zone_px = (prefs.reveal_zone as f64 * scale)
        .round()
        .clamp(1.0, span) as i32;
    let placed = Placed {
        logical_w: width,
        logical_h: height,
        rest_x: x,
        rest_y: y,
        rest_w: w,
        rest_h: h,
        margin_px,
        peek_px,
        mon_x: pos.x,
        mon_y: pos.y,
        mon_w: size.width.max(1) as i32,
        mon_h: size.height.max(1) as i32,
        zone_px,
        edge: edge as u8,
        bounds: Bounds {
            x: applied_x,
            y: applied_y,
            w: applied_w,
            h: applied_h,
        },
    };
    placed_set(&label, placed);
    if let Ok(foreign) = window.hwnd() {
        hwnd_labels()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(foreign.0 as isize, label.clone());
        DOCK_HWND.store(foreign.0 as isize, Ordering::SeqCst);
    }
    apply_bounds(window, placed.bounds);
    if label == APPS_LABEL {
        stick_tools(window, &placed, prefs, scale);
    }
    Some(logical)
}

fn stick_tools(window: &tauri::WebviewWindow, apps: &Placed, prefs: &DockPrefs, scale: f64) {
    let Some(mut tools) = placed_get(TOOLS_LABEL) else {
        return;
    };
    let gap = (8.0 * scale).round().max(4.0) as i32;
    let (x, y) = dock_beside(
        (apps.rest_x, apps.rest_y, apps.rest_w, apps.rest_h),
        (tools.rest_w, tools.rest_h),
        parse_place(&prefs.tools_place),
        gap,
    );
    tools.rest_x = x;
    tools.rest_y = y;
    tools.edge = apps.edge;
    let revealed = !prefs.auto_hide || REVEALED.load(Ordering::SeqCst);
    let (ax, ay, aw, ah) = follow_apps(
        apps,
        (x, y, tools.rest_w, tools.rest_h),
        prefs.auto_hide,
        revealed,
    );
    tools.bounds = Bounds {
        x: ax,
        y: ay,
        w: aw,
        h: ah,
    };
    placed_set(TOOLS_LABEL, tools);
    if let Some(tools_window) = window.app_handle().get_webview_window(TOOLS_LABEL) {
        apply_bounds(&tools_window, tools.bounds);
    }
}

fn bar_place(_label: &str, prefs: &DockPrefs) -> (DockEdge, bool) {
    (parse_edge(&prefs.apps_edge), false)
}

/// Верх спрятанного окна. `peek == 0` — верх совпадает с нижним краем экрана.
pub(crate) fn dock_peek_y(rest_y: i32, height: i32, margin_px: i32, peek: i32) -> i32 {
    let peek = peek.clamp(0, height.max(0));
    rest_y + height + margin_px - peek
}

fn dock_peek_px(logical: u32, scale: f64) -> i32 {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    (logical as f64 * scale).round().max(0.0) as i32
}

/// Высота и верх окна. Свёрнутый тулбар — полоска `peek` или целиком за краем.
pub(crate) fn dock_applied_box(
    rest_y: i32,
    rest_h: i32,
    margin_px: i32,
    peek_px: i32,
    auto_hide: bool,
    revealed: bool,
) -> (i32, i32) {
    if auto_hide && !revealed {
        let peek = peek_px.clamp(0, rest_h.max(0));
        if peek == 0 {
            // Ниже края с запасом: окно в 1px на самой границе иногда рисует волосок.
            (
                rest_y
                    .saturating_add(rest_h)
                    .saturating_add(margin_px.max(0))
                    .saturating_add(8),
                1,
            )
        } else {
            (dock_peek_y(rest_y, rest_h, margin_px, peek), peek)
        }
    } else if auto_hide {
        (rest_y, rest_h.saturating_add(margin_px.max(0)))
    } else {
        (rest_y, rest_h.max(1))
    }
}

pub(crate) fn dock_ease(t: f64) -> f64 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    1.0 - (1.0 - t).powi(3)
}

/// Show Desktop увозит обычное окно в (-32000, -32000). Тулбар там не стоит.
pub(crate) fn dock_iconic_park(x: i32, y: i32) -> bool {
    x <= -32000 || y <= -32000
}

/// Курсор в полосе у нижнего края монитора или уже над самим тулбаром.
pub(crate) fn dock_wants_open(
    x: i32,
    y: i32,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    zone_px: i32,
    dock: (i32, i32, i32, i32),
) -> bool {
    let bottom = mon_y.saturating_add(mon_h);
    let zone = zone_px.max(1);
    let in_zone = x >= mon_x
        && x < mon_x.saturating_add(mon_w.max(0))
        && y >= bottom.saturating_sub(zone)
        && y < bottom;
    let (dx, dy, dw, dh) = dock;
    let over = dw > 0
        && dh > 0
        && x >= dx
        && x < dx.saturating_add(dw)
        && y >= dy
        && y < dy.saturating_add(dh);
    in_zone || over
}

fn arm_hotzone(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut hide_at: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(40));
            if !SHOWN.load(Ordering::SeqCst) {
                hide_at = None;
                continue;
            }
            if dock_hwnd_needs_restore() {
                let _ = app.clone().run_on_main_thread(|| {
                    if SHOWN.load(Ordering::SeqCst) {
                        pull_dock_back();
                    }
                });
            }
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            let (auto, shown, enabled) = {
                let prefs = guard(&state.prefs);
                (
                    prefs.dock.auto_hide,
                    prefs.taskbar_shown,
                    prefs.dock.enabled,
                )
            };
            if !auto || !dock_visible(shown, enabled) {
                hide_at = None;
                continue;
            }
            let Some(hot) = cursor_wants_dock() else {
                continue;
            };
            if hot {
                hide_at = None;
                if !REVEALED.load(Ordering::SeqCst) {
                    REVEALED.store(true, Ordering::SeqCst);
                    post_slide(&app, true);
                }
            } else if REVEALED.load(Ordering::SeqCst) {
                let due =
                    hide_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(300));
                if Instant::now() >= *due {
                    hide_at = None;
                    REVEALED.store(false, Ordering::SeqCst);
                    post_slide(&app, false);
                }
            } else {
                hide_at = None;
            }
        }
    });
}

fn cursor_wants_dock() -> Option<bool> {
    let slots: Vec<Placed> = placed_map()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .values()
        .copied()
        .collect();
    if slots.is_empty() {
        return None;
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some(slots.iter().any(|slot| {
        dock_hot(
            point.x,
            point.y,
            slot.mon_x,
            slot.mon_y,
            slot.mon_w,
            slot.mon_h,
            slot.zone_px,
            edge_from(slot.edge),
            (slot.bounds.x, slot.bounds.y, slot.bounds.w, slot.bounds.h),
        )
    }))
}

fn post_slide(app: &AppHandle, open: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let (auto, ms, shown, enabled) = {
            let prefs = guard(&state.prefs);
            let ms = if open {
                prefs.dock.show_ms
            } else {
                prefs.dock.hide_ms
            };
            (
                prefs.dock.auto_hide,
                ms,
                prefs.taskbar_shown,
                prefs.dock.enabled,
            )
        };
        if !SHOWN.load(Ordering::SeqCst) || !auto || !dock_visible(shown, enabled) {
            return;
        }
        slide_dock(&app, open, ms.min(1500), true);
    });
}

fn dock_monitor(window: &tauri::WebviewWindow, which: &str) -> Option<tauri::Monitor> {
    let Ok(monitors) = window.available_monitors() else {
        return None;
    };
    if which == "cursor" {
        if let Ok(cursor) = window.cursor_position() {
            if let Some(hit) = monitors.iter().find(|monitor| {
                let pos = monitor.position();
                let size = monitor.size();
                cursor.x >= pos.x as f64
                    && cursor.x < pos.x as f64 + size.width as f64
                    && cursor.y >= pos.y as f64
                    && cursor.y < pos.y as f64 + size.height as f64
            }) {
                return Some(hit.clone());
            }
        }
    }
    window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DockEdge {
    Bottom = 0,
    Top = 1,
    Left = 2,
    Right = 3,
}

pub(crate) fn parse_edge(value: &str) -> DockEdge {
    match value {
        "top" => DockEdge::Top,
        "left" => DockEdge::Left,
        "right" => DockEdge::Right,
        _ => DockEdge::Bottom,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolsPlace {
    Right,
    Left,
    Above,
    Below,
}

pub(crate) fn parse_place(value: &str) -> ToolsPlace {
    match value {
        "left" => ToolsPlace::Left,
        "above" => ToolsPlace::Above,
        "below" => ToolsPlace::Below,
        _ => ToolsPlace::Right,
    }
}

/// Значки рядом с панелью приложений, не у края экрана.
pub(crate) fn dock_beside(
    apps: (i32, i32, i32, i32),
    tools: (i32, i32),
    place: ToolsPlace,
    gap: i32,
) -> (i32, i32) {
    let (ax, ay, aw, ah) = apps;
    let (tw, th) = tools;
    let gap = gap.max(0);
    match place {
        ToolsPlace::Right => (ax.saturating_add(aw).saturating_add(gap), ay + (ah - th) / 2),
        ToolsPlace::Left => (ax.saturating_sub(tw).saturating_sub(gap), ay + (ah - th) / 2),
        ToolsPlace::Above => (ax + (aw - tw) / 2, ay.saturating_sub(th).saturating_sub(gap)),
        ToolsPlace::Below => (ax + (aw - tw) / 2, ay.saturating_add(ah).saturating_add(gap)),
    }
}

fn follow_apps(apps: &Placed, tools: (i32, i32, i32, i32), auto_hide: bool, revealed: bool) -> (i32, i32, i32, i32) {
    let (ax, ay, _, _) = dock_applied_rect(
        apps.rest_x,
        apps.rest_y,
        apps.rest_w,
        apps.rest_h,
        edge_from(apps.edge),
        apps.margin_px,
        apps.peek_px,
        auto_hide,
        revealed,
    );
    let (x, y, w, h) = tools;
    (x + ax - apps.rest_x, y + ay - apps.rest_y, w, h)
}

fn edge_from(code: u8) -> DockEdge {
    match code {
        1 => DockEdge::Top,
        2 => DockEdge::Left,
        3 => DockEdge::Right,
        _ => DockEdge::Bottom,
    }
}

fn dock_margin_px(margin: u32, scale: f64, edge: DockEdge, mon_w: u32, mon_h: u32, w: i32, h: i32) -> i32 {
    let scale = if scale.is_finite() { scale.max(0.5) } else { 1.0 };
    let cross = match edge {
        DockEdge::Left | DockEdge::Right => mon_w.max(1) as f64,
        _ => mon_h.max(1) as f64,
    };
    let thick = match edge {
        DockEdge::Left | DockEdge::Right => w.max(1) as f64,
        _ => h.max(1) as f64,
    };
    (margin as f64 * scale)
        .round()
        .clamp(0.0, (cross - thick).max(0.0)) as i32
}

pub(crate) fn dock_bounds(
    origin_x: i32,
    origin_y: i32,
    mon_w: u32,
    mon_h: u32,
    scale: f64,
    logical_w: f64,
    logical_h: f64,
    margin: u32,
    edge: DockEdge,
    end: bool,
) -> (i32, i32, i32, i32, f64) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let logical_w = if logical_w.is_finite() {
        logical_w.max(1.0)
    } else {
        1.0
    };
    let logical_h = if logical_h.is_finite() {
        logical_h.max(1.0)
    } else {
        1.0
    };
    let mon_w = mon_w.max(1) as f64;
    let mon_h = mon_h.max(1) as f64;
    let vertical = matches!(edge, DockEdge::Left | DockEdge::Right);
    let span = if vertical { mon_h } else { mon_w };
    let cross = if vertical { mon_w } else { mon_h };
    let pad = (8.0 * scale).min((span - 1.0).max(0.0));
    let long = (logical_w * scale).round().clamp(1.0, (span - pad).max(1.0));
    let thick = (logical_h * scale).round().clamp(1.0, cross.max(1.0));
    let (width, height) = if vertical { (thick, long) } else { (long, thick) };
    let margin_px = (margin as f64 * scale)
        .round()
        .clamp(0.0, (cross - thick).max(0.0));
    let along = if end {
        span - long - margin_px
    } else {
        (span - long) / 2.0
    };
    let (x, y) = match edge {
        DockEdge::Bottom => (origin_x as f64 + along, origin_y as f64 + mon_h - thick - margin_px),
        DockEdge::Top => (origin_x as f64 + along, origin_y as f64 + margin_px),
        DockEdge::Left => (origin_x as f64 + margin_px, origin_y as f64 + along),
        DockEdge::Right => (
            origin_x as f64 + mon_w - thick - margin_px,
            origin_y as f64 + along,
        ),
    };
    (
        x.round() as i32,
        y.round() as i32,
        width.round() as i32,
        height.round() as i32,
        long / scale,
    )
}

pub(crate) fn dock_applied_rect(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    edge: DockEdge,
    margin_px: i32,
    peek_px: i32,
    auto_hide: bool,
    revealed: bool,
) -> (i32, i32, i32, i32) {
    if edge == DockEdge::Bottom {
        let (ay, ah) = dock_applied_box(y, h, margin_px, peek_px, auto_hide, revealed);
        return (x, ay, w, ah.max(1));
    }
    let margin = margin_px.max(0);
    if auto_hide && !revealed {
        let peek = peek_px.clamp(0, match edge {
            DockEdge::Left | DockEdge::Right => w.max(0),
            _ => h.max(0),
        });
        if peek == 0 {
            return match edge {
                DockEdge::Top => (x, y.saturating_sub(margin).saturating_sub(h).saturating_sub(8), w, 1),
                DockEdge::Left => (x.saturating_sub(margin).saturating_sub(w).saturating_sub(8), y, 1, h),
                DockEdge::Right => (x.saturating_add(w).saturating_add(margin).saturating_add(8), y, 1, h),
                DockEdge::Bottom => (x, y, w, h.max(1)),
            };
        }
        return match edge {
            DockEdge::Top => (x, y.saturating_sub(margin), w, peek),
            DockEdge::Left => (x.saturating_sub(margin), y, peek, h),
            DockEdge::Right => (x.saturating_add(w).saturating_add(margin).saturating_sub(peek), y, peek, h),
            DockEdge::Bottom => (x, y, w, h.max(1)),
        };
    }
    if auto_hide {
        return match edge {
            DockEdge::Top => (x, y.saturating_sub(margin), w, h.saturating_add(margin).max(1)),
            DockEdge::Left => (x.saturating_sub(margin), y, w.saturating_add(margin).max(1), h),
            DockEdge::Right => (x, y, w.saturating_add(margin).max(1), h),
            DockEdge::Bottom => (x, y, w, h.max(1)),
        };
    }
    (x, y, w.max(1), h.max(1))
}

/// Сдвигает панель приложений, если она наехала на значки у того же края.
pub(crate) fn dock_unoverlap(
    edge: DockEdge,
    apps: (i32, i32, i32, i32),
    tools: (i32, i32, i32, i32),
) -> (i32, i32) {
    let (ax, ay, aw, ah) = apps;
    let (tx, ty, tw, th) = tools;
    let gap = 8;
    if ax.saturating_add(aw) <= tx || tx.saturating_add(tw) <= ax || ay.saturating_add(ah) <= ty || ty.saturating_add(th) <= ay {
        return (ax, ay);
    }
    match edge {
        DockEdge::Bottom | DockEdge::Top => {
            if tx >= ax {
                (tx.saturating_sub(aw).saturating_sub(gap), ay)
            } else {
                (tx.saturating_add(tw).saturating_add(gap), ay)
            }
        }
        DockEdge::Left | DockEdge::Right => {
            if ty >= ay {
                (ax, ty.saturating_sub(ah).saturating_sub(gap))
            } else {
                (ax, ty.saturating_add(th).saturating_add(gap))
            }
        }
    }
}

pub(crate) fn dock_hot(
    x: i32,
    y: i32,
    mon_x: i32,
    mon_y: i32,
    mon_w: i32,
    mon_h: i32,
    zone_px: i32,
    edge: DockEdge,
    dock: (i32, i32, i32, i32),
) -> bool {
    if edge == DockEdge::Bottom {
        return dock_wants_open(x, y, mon_x, mon_y, mon_w, mon_h, zone_px, dock);
    }
    let zone = zone_px.max(1);
    let in_zone = match edge {
        DockEdge::Top => {
            x >= mon_x && x < mon_x.saturating_add(mon_w.max(0)) && y >= mon_y && y < mon_y.saturating_add(zone)
        }
        DockEdge::Left => {
            y >= mon_y && y < mon_y.saturating_add(mon_h.max(0)) && x >= mon_x && x < mon_x.saturating_add(zone)
        }
        DockEdge::Right => {
            let right = mon_x.saturating_add(mon_w);
            y >= mon_y && y < mon_y.saturating_add(mon_h.max(0)) && x >= right.saturating_sub(zone) && x < right
        }
        DockEdge::Bottom => false,
    };
    let (dx, dy, dw, dh) = dock;
    let over = dw > 0 && dh > 0 && x >= dx && x < dx.saturating_add(dw) && y >= dy && y < dy.saturating_add(dh);
    in_zone || over
}

fn apply_bounds(window: &tauri::WebviewWindow, bounds: Bounds) {
    if !bounds_match(window, bounds) {
        let _ = window.set_size(PhysicalSize::new(
            bounds.w.max(1) as u32,
            bounds.h.max(1) as u32,
        ));
        let _ = window.set_position(PhysicalPosition::new(bounds.x, bounds.y));
        if let Ok(foreign) = window.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(foreign.0),
                    None,
                    bounds.x,
                    bounds.y,
                    bounds.w.max(1),
                    bounds.h.max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    if let Ok(foreign) = window.hwnd() {
        strip_chrome(HWND(foreign.0));
    }
}

fn bounds_match(window: &tauri::WebviewWindow, bounds: Bounds) -> bool {
    let Ok(foreign) = window.hwnd() else {
        return false;
    };
    let mut rect = RECT::default();
    if window_rect(HWND(foreign.0), &mut rect).is_err() {
        return false;
    }
    (rect.left - bounds.x).abs() <= 1
        && (rect.top - bounds.y).abs() <= 1
        && ((rect.right - rect.left) - bounds.w).abs() <= 1
        && ((rect.bottom - rect.top) - bounds.h).abs() <= 1
}

fn reveal(app: &AppHandle, window: &tauri::WebviewWindow) {
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    present_without_focus(window);
    let app = app.clone();
    let window = window.clone();
    let focus = app.clone();
    let _ = app.run_on_main_thread(move || {
        present_without_focus(&window);
        let Some(main) = focus.get_webview_window("main") else {
            return;
        };
        if main.is_visible().unwrap_or(false) {
            let _ = main.set_focus();
        }
    });
}

#[link(name = "uxtheme")]
extern "system" {
    fn SetWindowTheme(hwnd: HWND, sub_app: *const u16, sub_id: *const u16) -> i32;
}

/// Win11 рисует свернуть / развернуть / закрыть под полупрозрачным webview.
fn strip_chrome(hwnd: HWND) {
    unsafe {
        let root = GetAncestor(hwnd, GA_ROOT);
        apply_strip(if root.0.is_null() { hwnd } else { root });
    }
}

fn apply_strip(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let stripped = (style
            & !(WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0
                | WS_MINIMIZE.0))
            | WS_POPUP.0;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        // Панель, не приложение: Win+D перебирает окна без WS_EX_TOOLWINDOW.
        let ex_stripped = (ex
            & !(WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0 | WS_EX_APPWINDOW.0))
            | WS_EX_TOOLWINDOW.0
            | WS_EX_NOACTIVATE.0;
        let blanked = blank_caption(hwnd);
        if stripped != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, stripped as isize);
        }
        if ex_stripped != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_stripped as isize);
        }
        let policy = DWMNCRP_DISABLED.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const _ as *const _,
            std::mem::size_of_val(&policy) as u32,
        );
        // Угол и цвет рамки: иначе DWM оставляет кнопки заливки за прозрачным фоном.
        dwm_i32(hwnd, 33, 1);
        dwm_u32(hwnd, 34, 0xFFFF_FFFE);
        dwm_u32(hwnd, 35, 0xFFFF_FFFE);
        dwm_u32(hwnd, 36, 0);
        let changed = blanked || stripped != style || ex_stripped != ex;
        if changed || chrome_unflushed(hwnd) {
            let empty = [0u16];
            let _ = SetWindowTheme(hwnd, empty.as_ptr(), empty.as_ptr());
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
    install_dock_subclass(hwnd);
}

fn blank_caption(hwnd: HWND) -> bool {
    unsafe {
        if GetWindowTextLengthW(hwnd) <= 0 {
            return false;
        }
        SetWindowTextW(hwnd, windows::core::w!("")).is_ok()
    }
}

fn subclassed_hwnds() -> &'static Mutex<HashSet<isize>> {
    static SET: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn install_dock_subclass(hwnd: HWND) {
    let key = hwnd.0 as isize;
    if key == 0 {
        return;
    }
    {
        let mut set = subclassed_hwnds().lock().unwrap_or_else(|err| err.into_inner());
        if !set.insert(key) {
            return;
        }
    }
    let ok = unsafe { SetWindowSubclass(hwnd, Some(dock_bar_proc), DOCK_BAR_SUBCLASS, 0) };
    if !ok.as_bool() {
        subclassed_hwnds()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&key);
    }
}

unsafe extern "system" fn dock_bar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        // Клик не должен включать рамку окна: сверху вспыхивает полоса заголовка.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE),
        WM_NCACTIVATE => return LRESULT(1),
        WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0),
        WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_MINIMIZE as usize => return LRESULT(0),
        WM_WINDOWPOSCHANGING => {
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            if dock_iconic_park(pos.x, pos.y) {
                pos.flags |= SWP_NOMOVE | SWP_NOSIZE;
                pos.flags &= !SWP_HIDEWINDOW;
            }
        }
        WM_SIZE if wparam.0 == SIZE_MINIMIZED as usize => pull_dock_hwnd(hwnd),
        WM_NCDESTROY => {
            subclassed_hwnds()
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .remove(&(hwnd.0 as isize));
            if DOCK_HWND.load(Ordering::SeqCst) == hwnd.0 as isize {
                DOCK_HWND.store(0, Ordering::SeqCst);
            }
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(dock_bar_proc), DOCK_BAR_SUBCLASS);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn dock_hwnd_needs_restore() -> bool {
    if RESTORING.load(Ordering::SeqCst) {
        return false;
    }
    let raws: Vec<isize> = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .keys()
        .copied()
        .collect();
    raws.into_iter().any(|raw| hwnd_needs_restore(raw))
}

fn hwnd_needs_restore(raw: isize) -> bool {
    if raw == 0 {
        return false;
    }
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() {
            return true;
        }
        let mut rect = RECT::default();
        window_rect(hwnd, &mut rect).is_ok() && dock_iconic_park(rect.left, rect.top)
    }
}

fn pull_dock_back() {
    let raws: Vec<isize> = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .keys()
        .copied()
        .collect();
    for raw in raws {
        pull_dock_hwnd(HWND(raw as *mut std::ffi::c_void));
    }
}

fn pull_dock_hwnd(hwnd: HWND) {
    let iconic = unsafe { IsWindow(Some(hwnd)).as_bool() && IsIconic(hwnd).as_bool() };
    let mut rect = RECT::default();
    let parked = window_rect(hwnd, &mut rect).is_ok() && dock_iconic_park(rect.left, rect.top);
    if !iconic && !parked {
        return;
    }
    if RESTORING.swap(true, Ordering::SeqCst) {
        return;
    }
    let label = hwnd_labels()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .get(&(hwnd.0 as isize))
        .cloned()
        .unwrap_or_else(|| APPS_LABEL.to_string());
    let bounds = placed_get(&label).map(|slot| slot.bounds);
    if let Some(bounds) = bounds {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                bounds.w.max(1),
                bounds.h.max(1),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        strip_chrome(hwnd);
    }
    RESTORING.store(false, Ordering::SeqCst);
}

fn chrome_unflushed(hwnd: HWND) -> bool {
    static SEEN: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    seen.lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert(hwnd.0 as isize)
}

fn dwm_i32(hwnd: HWND, attr: i32, value: i32) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(attr),
            &value as *const _ as *const _,
            std::mem::size_of_val(&value) as u32,
        );
    }
}

fn dwm_u32(hwnd: HWND, attr: i32, value: u32) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(attr),
            &value as *const _ as *const _,
            std::mem::size_of_val(&value) as u32,
        );
    }
}

fn clear_native_shadow(hwnd: HWND) {
    strip_chrome(hwnd);
}

fn present_without_focus(window: &tauri::WebviewWindow) {
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    unsafe {
        let hwnd = HWND(foreign.0);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        clear_native_shadow(hwnd);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

fn show_placed(app: &AppHandle, window: &tauri::WebviewWindow) {
    let Some(slot) = placed_get(window.label()) else {
        return;
    };
    apply_bounds(window, slot.bounds);
    if window.is_visible().unwrap_or(false) {
        return;
    }
    reveal(app, window);
    apply_bounds(window, slot.bounds);
}

fn settle(app: AppHandle, epoch: u64) {
    std::thread::spawn(move || {
        for delay_ms in [16u64, 64, 160, 320] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if EPOCH.load(Ordering::SeqCst) != epoch {
                return;
            }
            let app = app.clone();
            let snap = app.clone();
            let _ = app.run_on_main_thread(move || {
                if EPOCH.load(Ordering::SeqCst) != epoch || !SHOWN.load(Ordering::SeqCst) {
                    return;
                }
                snap_back(&snap);
            });
        }
    });
}

fn snap_back(app: &AppHandle) {
    for label in [APPS_LABEL, TOOLS_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if placed_get(label).is_some() {
            show_placed(app, &window);
            continue;
        }
        if let Some(state) = app.try_state::<AppState>() {
            let prefs = guard(&state.prefs).dock.clone();
            let (width, height) = remembered_size(label, prefs.height);
            if place_dock(&window, &prefs, width, height).is_some() {
                show_placed(app, &window);
            }
        }
    }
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
pub fn dock_reveal(app: AppHandle, state: State<'_, AppState>, open: bool, ms: u32) {
    let auto_hide = guard(&state.prefs).dock.auto_hide;
    let ms = ms.min(1500);
    if !auto_hide {
        REVEALED.store(true, Ordering::SeqCst);
        slide_dock(&app, true, 0, false);
        return;
    }
    REVEALED.store(open, Ordering::SeqCst);
    slide_dock(&app, open, ms, true);
}

fn slide_dock(app: &AppHandle, open: bool, ms: u32, auto_hide: bool) {
    let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let mut motions = Vec::new();
    for label in [APPS_LABEL, TOOLS_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        let Some(slot) = placed_get(label) else {
            continue;
        };
        let revealed = !auto_hide || open;
        let (to_x, to_y, to_w, to_h) = if label == TOOLS_LABEL {
            if let Some(apps) = placed_get(APPS_LABEL) {
                follow_apps(
                    &apps,
                    (slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h),
                    auto_hide,
                    revealed,
                )
            } else {
                dock_applied_rect(
                    slot.rest_x,
                    slot.rest_y,
                    slot.rest_w,
                    slot.rest_h,
                    edge_from(slot.edge),
                    slot.margin_px,
                    slot.peek_px,
                    auto_hide,
                    revealed,
                )
            }
        } else {
            dock_applied_rect(
                slot.rest_x,
                slot.rest_y,
                slot.rest_w,
                slot.rest_h,
                edge_from(slot.edge),
                slot.margin_px,
                slot.peek_px,
                auto_hide,
                revealed,
            )
        };
        let frame = window_frame(&window);
        let from = Bounds {
            x: frame.map(|rect| rect.left).unwrap_or(slot.bounds.x),
            y: frame.map(|rect| rect.top).unwrap_or(slot.bounds.y),
            w: frame.map(|rect| rect.right - rect.left).unwrap_or(slot.bounds.w),
            h: frame.map(|rect| rect.bottom - rect.top).unwrap_or(slot.bounds.h),
        };
        let to = Bounds {
            x: to_x,
            y: to_y,
            w: to_w,
            h: to_h,
        };
        motions.push((label.to_string(), from, to));
    }
    if motions.is_empty() {
        return;
    }
    let settled = motions.iter().all(|(_, from, to)| {
        (from.x - to.x).abs() <= 1
            && (from.y - to.y).abs() <= 1
            && (from.w - to.w).abs() <= 1
            && (from.h - to.h).abs() <= 1
    });
    if ms == 0 || settled {
        for (label, _, to) in motions {
            if let Some(window) = app.get_webview_window(&label) {
                move_dock_box(&window, to);
            }
        }
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let start = Instant::now();
        let dur = (ms as f64).max(1.0);
        loop {
            if SLIDE_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let t = (start.elapsed().as_secs_f64() * 1000.0 / dur).clamp(0.0, 1.0);
            let eased = dock_ease(t);
            let frame: Vec<(String, Bounds)> = motions
                .iter()
                .map(|(label, from, to)| {
                    (
                        label.clone(),
                        Bounds {
                            x: from.x + ((to.x - from.x) as f64 * eased).round() as i32,
                            y: from.y + ((to.y - from.y) as f64 * eased).round() as i32,
                            w: from.w + ((to.w - from.w) as f64 * eased).round() as i32,
                            h: from.h + ((to.h - from.h) as f64 * eased).round() as i32,
                        },
                    )
                })
                .collect();
            let step = app.clone();
            let _ = app.run_on_main_thread(move || {
                if SLIDE_GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                for (label, bounds) in frame {
                    if let Some(window) = step.get_webview_window(&label) {
                        move_dock_box(&window, bounds);
                    }
                }
            });
            if t >= 1.0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    });
}

fn window_frame(window: &tauri::WebviewWindow) -> Option<RECT> {
    let foreign = window.hwnd().ok()?;
    let mut rect = RECT::default();
    window_rect(HWND(foreign.0), &mut rect).ok()?;
    Some(rect)
}

fn move_dock_box(window: &tauri::WebviewWindow, bounds: Bounds) {
    let bounds = Bounds {
        x: bounds.x,
        y: bounds.y,
        w: bounds.w.max(1),
        h: bounds.h.max(1),
    };
    if let Some(mut slot) = placed_get(window.label()) {
        slot.bounds = bounds;
        placed_set(window.label(), slot);
    }
    let _ = window.set_size(PhysicalSize::new(
        bounds.w.max(1) as u32,
        bounds.h.max(1) as u32,
    ));
    let _ = window.set_position(PhysicalPosition::new(bounds.x, bounds.y));
    let Ok(foreign) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(foreign.0);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            bounds.x,
            bounds.y,
            bounds.w.max(1),
            bounds.h.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    strip_chrome(hwnd);
}

#[tauri::command]
pub fn set_dock(
    app: AppHandle,
    state: State<'_, AppState>,
    value: DockPrefs,
) -> Result<WindowPrefs, String> {
    let snapshot = {
        let mut prefs = guard(&state.prefs);
        let next = value.clamped();
        if !next.auto_hide {
            REVEALED.store(true, Ordering::SeqCst);
        } else if !prefs.dock.auto_hide {
            REVEALED.store(false, Ordering::SeqCst);
        }
        prefs.dock = next;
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
        *order = apps.iter().map(|app| app.hwnd.clone()).collect();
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
pub fn dock_launch(path: String) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() || path.contains('\0') {
        return Err("Ярлык не найден".into());
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let code = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::PCWSTR(op.as_ptr()),
            windows::core::PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (code.0 as isize) <= 32 {
        return Err("Не удалось открыть".into());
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
pub fn dock_search() {
    let _ = dock_launch("search-ms:".into());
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
        let _ = EnumWindows(
            Some(enum_window),
            LPARAM(&mut found as *mut Vec<HWND> as isize),
        );
    }
    let foreground = unsafe { GetForegroundWindow() };
    let mine = std::process::id();
    let mut open = Vec::new();
    for hwnd in found {
        if open.len() >= 64 {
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
        let path = process_path(pid).unwrap_or_default();
        let key = if path.is_empty() || is_frame_host(&path) {
            format!("{pid}:{}", hwnd_key(hwnd))
        } else {
            path.clone()
        };
        let base = cached_icon(&key, || window_icon(hwnd, pid));
        let icon = crate::task_apps::with_profile_badge(&base, &title);
        open.push(crate::task_apps::OpenWindow {
            hwnd: hwnd_key(hwnd),
            title,
            icon,
            active: hwnd == foreground,
            exe: path,
        });
    }
    crate::task_apps::arrange(open)
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if found.len() < 512 {
        found.push(hwnd);
    }
    BOOL(1)
}

/// Как кнопка панели задач: видимое или свёрнутое окно, не служебное.
pub(crate) fn task_window_flags(visible: bool, iconic: bool, tool: bool, appwindow: bool) -> bool {
    (visible || iconic) && (!tool || appwindow)
}

fn is_task_window(hwnd: HWND) -> bool {
    unsafe {
        let iconic = IsIconic(hwnd).as_bool();
        let visible = IsWindowVisible(hwnd).as_bool();
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if !task_window_flags(
            visible,
            iconic,
            ex.contains(WS_EX_TOOLWINDOW),
            ex.contains(WS_EX_APPWINDOW),
        ) {
            return false;
        }
        // Чужой рабочий стол прячет окно. Свёрнутое приложение панели всё равно показывает.
        let mut cloaked = 0u32;
        if !iconic
            && DwmGetWindowAttribute(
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
        // Панель задач не показывает чужое окно: у ClickMate есть владелец.
        let owned = GetWindow(hwnd, GW_OWNER)
            .ok()
            .is_some_and(|owner| !owner.0.is_null());
        if owned && !ex.contains(WS_EX_APPWINDOW) {
            return false;
        }
        if !is_listed_root(hwnd) {
            return false;
        }
        !is_shell_class(&class_name(hwnd))
    }
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "Dwm"
    )
}

/// Корень, который Alt+Tab и панель задач считают одним окном.
fn is_listed_root(hwnd: HWND) -> bool {
    unsafe {
        let mut walk = GetAncestor(hwnd, GA_ROOTOWNER);
        if walk.0.is_null() {
            walk = hwnd;
        }
        for _ in 0..8 {
            let popup = GetLastActivePopup(walk);
            if popup.0.is_null() || popup == walk {
                break;
            }
            if IsWindowVisible(popup).as_bool() {
                walk = popup;
                break;
            }
            walk = popup;
        }
        walk == hwnd
    }
}

pub(crate) fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
            .trim()
            .to_string()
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
    {
        let cache = icon_cache().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(hit) = cache.get(key) {
            return hit.clone();
        }
    }
    let icon = build();
    let mut cache = icon_cache().lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() > 180 {
        cache.clear();
    }
    cache.insert(key.to_string(), icon.clone());
    icon
}

fn window_icon(hwnd: HWND, pid: u32) -> String {
    let mut path = process_path(pid);
    if path.as_deref().is_some_and(is_frame_host) {
        if let Some(hosted) = hosted_exe(hwnd, pid) {
            path = Some(hosted);
        }
    }
    if let Some(item) = path.as_deref().filter(|item| !is_frame_host(item)) {
        if let Some(png) = file_icon_cached(item) {
            return png;
        }
    }
    if let Some(png) = painted_icon(hwnd) {
        return png;
    }
    if let Some(item) = path.as_deref() {
        if let Some(png) = file_icon_cached(item) {
            return png;
        }
    }
    disc_icon(&hwnd_key(hwnd))
}

struct HostPick {
    host: u32,
    pid: u32,
}

unsafe extern "system" fn pick_hosted(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let pick = unsafe { &mut *(lparam.0 as *mut HostPick) };
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid != 0 && pid != pick.host {
        pick.pid = pid;
        return BOOL(0);
    }
    BOOL(1)
}

fn hosted_exe(frame: HWND, host: u32) -> Option<String> {
    let mut pick = HostPick { host, pid: 0 };
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(pick_hosted),
            LPARAM(&mut pick as *mut HostPick as isize),
        );
    }
    if pick.pid == 0 {
        return None;
    }
    let path = process_path(pick.pid)?;
    (!is_frame_host(&path)).then_some(path)
}

fn is_frame_host(path: &str) -> bool {
    path.rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
}

fn painted_icon(hwnd: HWND) -> Option<String> {
    unsafe {
        for kind in [1usize, 0, 2] {
            if let Some(icon) = send_icon(hwnd, kind) {
                if let Some(png) = hicon_png(icon, false) {
                    return Some(png);
                }
            }
        }
        for index in [GCLP_HICON, GCLP_HICONSM] {
            let bits = GetClassLongPtrW(hwnd, index);
            if bits != 0 {
                let icon = HICON(bits as *mut _);
                if let Some(png) = hicon_png(icon, false) {
                    return Some(png);
                }
            }
        }
    }
    None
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

fn file_icon_cached(path: &str) -> Option<String> {
    let mut cache = path_icons().lock().unwrap_or_else(|err| err.into_inner());
    if let Some(hit) = cache.get(path) {
        return Some(hit.clone());
    }
    if cache.len() > 80 {
        cache.clear();
    }
    let icon = file_icon(path)?;
    cache.insert(path.to_string(), icon.clone());
    Some(icon)
}

fn path_icons() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn file_icon(path: &str) -> Option<String> {
    // У пакета Store знак в манифесте: у WhatsApp.Root.exe оболочка даёт чужую картинку.
    // Дальше оболочка, как у панели задач. Из exe часто вылезает не тот ресурс.
    package_icon(path).or_else(|| shell_icon(path)).or_else(|| extract_icon(path))
}

fn package_icon(path: &str) -> Option<String> {
    let root = package_root(path)?;
    let manifest = std::fs::read_to_string(format!("{root}\\AppxManifest.xml")).ok()?;
    let logo = square_logo(&manifest)?;
    for rel in asset_candidates(logo) {
        if rel.split(['\\', '/']).any(|part| part == "..") {
            continue;
        }
        let full = format!("{root}\\{}", rel.replace('/', "\\"));
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if let Some(icon) = png_data_url(&bytes) {
            return Some(icon);
        }
    }
    None
}

fn package_root(path: &str) -> Option<String> {
    let marker = "\\windowsapps\\";
    let lower = path.to_ascii_lowercase();
    let at = lower.find(marker)?;
    let rest = &path[at + marker.len()..];
    let slash = rest.find('\\').or_else(|| rest.find('/'))?;
    if slash == 0 {
        return None;
    }
    Some(path[..at + marker.len() + slash].to_string())
}

fn square_logo(manifest: &str) -> Option<&str> {
    let key = "Square44x44Logo=\"";
    let start = manifest.find(key)? + key.len();
    let rest = manifest.get(start..)?;
    let end = rest.find('"')?;
    let value = rest.get(..end)?.trim();
    if value.is_empty() { None } else { Some(value) }
}

fn asset_candidates(logo: &str) -> Vec<String> {
    let logo = logo.replace('/', "\\");
    let Some((stem, ext)) = logo.rsplit_once('.') else {
        return vec![logo];
    };
    let mut files = Vec::new();
    for qual in [
        "scale-200",
        "scale-400",
        "scale-150",
        "scale-125",
        "scale-100",
        "targetsize-256",
        "targetsize-48",
        "targetsize-32",
        "targetsize-24",
    ] {
        files.push(format!("{stem}.{qual}.{ext}"));
    }
    files.push(logo);
    files
}

fn png_data_url(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn extract_icon(path: &str) -> Option<String> {
    extract_icon_index(path, 0)
}

fn extract_icon_index(path: &str, index: i32) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut icon = HICON::default();
        let got = SHDefExtractIconW(
            windows::core::PCWSTR(wide.as_ptr()),
            index,
            0,
            Some(&mut icon),
            None,
            ICON_PX as u32,
        );
        if got.is_err() || icon.0.is_null() {
            return None;
        }
        hicon_png(icon, true)
    }
}

pub(crate) fn icon_at(path: &str, index: i32) -> Option<String> {
    if index == 0 {
        file_icon(path)
    } else {
        extract_icon_index(path, index).or_else(|| file_icon(path))
    }
}

pub(crate) fn shell_icon(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if got == 0 || info.hIcon.0.is_null() {
            return None;
        }
        hicon_png(info.hIcon, true)
    }
}

fn sharp_tray_icon(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    let path = process_path(pid)?;
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    if name.eq_ignore_ascii_case("explorer.exe")
        || name.eq_ignore_ascii_case("shellexperiencehost.exe")
        || name.eq_ignore_ascii_case("startmenuexperiencehost.exe")
        || name.eq_ignore_ascii_case("searchhost.exe")
    {
        return None;
    }
    file_icon_cached(&path)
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
    let size = ICON_PX as usize;
    let mut raw = vec![0u8; size * size * 4];
    let center = ICON_PX / 2;
    let radius = ICON_PX * 14 / 32;
    let limit = radius * radius;
    for y in 0..ICON_PX {
        for x in 0..ICON_PX {
            let dx = x - center;
            let dy = y - center;
            if dx * dx + dy * dy <= limit {
                let i = ((y as usize) * size + x as usize) * 4;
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
        size as u32,
        size as u32,
        image::ExtendedColorType::Rgba8,
    );
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    )
}

pub(crate) fn parent_pid(pid: u32) -> Option<u32> {
    #[repr(C)]
    #[allow(dead_code)]
    struct Basic {
        exit_status: i32,
        peb: *mut core::ffi::c_void,
        affinity: usize,
        base_priority: i32,
        unique: usize,
        parent: usize,
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(
            process: windows::Win32::Foundation::HANDLE,
            class: u32,
            info: *mut core::ffi::c_void,
            len: u32,
            ret_len: *mut u32,
        ) -> i32;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut info = std::mem::zeroed::<Basic>();
        let status = NtQueryInformationProcess(
            handle,
            0,
            &mut info as *mut Basic as *mut core::ffi::c_void,
            std::mem::size_of::<Basic>() as u32,
            std::ptr::null_mut(),
        );
        let _ = CloseHandle(handle);
        if status < 0 || info.parent == 0 {
            return None;
        }
        Some(info.parent as u32)
    }
}

pub(crate) fn process_path(pid: u32) -> Option<String> {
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
        let enumerator: windows::Win32::Media::Audio::IMMDeviceEnumerator = match CoCreateInstance(
            &windows::Win32::Media::Audio::MMDeviceEnumerator,
            None,
            CLSCTX_ALL,
        ) {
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
        let volume = match device
            .Activate::<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>(
                CLSCTX_ALL, None,
            ) {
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
            if let Ok(notify) =
                FindWindowExW(Some(tray), None, windows::core::w!("TrayNotifyWnd"), None)
            {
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
        Some(Shot {
            width,
            height,
            bgra,
        })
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
                || !(0x400..=0xBFFF).contains(&callback)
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
    use super::{
        apply_order, dock_applied_box, dock_beside, dock_bounds, dock_ease, dock_iconic_park,
        dock_peek_y, dock_unoverlap, dock_visible, dock_wants_open, lang_name, prefer_saved_height,
        task_window_flags, DockApp, DockEdge, ToolsPlace,
    };

    #[test]
    fn package_root_stops_at_the_store_folder() {
        let path = r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm\WhatsApp.Root.exe";
        assert_eq!(
            super::package_root(path).as_deref(),
            Some(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm")
        );
        assert!(super::package_root(r"C:\Program Files\Yandex\browser.exe").is_none());
    }

    #[test]
    fn store_logo_prefers_the_scaled_app_list() {
        let manifest = r#"<uap:VisualElements Square150x150Logo="Assets\MedTile.png" Square44x44Logo="Assets\AppList.png">"#;
        assert_eq!(super::square_logo(manifest), Some(r"Assets\AppList.png"));
        let files = super::asset_candidates(r"Assets\AppList.png");
        assert_eq!(files[0], r"Assets\AppList.scale-200.png");
        assert_eq!(files.last().map(String::as_str), Some(r"Assets\AppList.png"));
    }

    #[test]
    fn package_icon_reads_the_scaled_png() {
        use base64::Engine;
        use image::ImageEncoder;

        let dir = std::env::temp_dir().join(format!("lumen-pkg-{}", std::process::id()));
        let root = dir.join("WindowsApps").join("Pkg");
        let assets = root.join("Assets");
        std::fs::create_dir_all(&assets).expect("dir");
        std::fs::write(
            root.join("AppxManifest.xml"),
            r#"<Application><uap:VisualElements Square44x44Logo="Assets\AppList.png" /></Application>"#,
        )
        .expect("manifest");
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[37, 211, 102, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .expect("png");
        std::fs::write(assets.join("AppList.scale-200.png"), &png).expect("logo");
        let exe = root.join("WhatsApp.Root.exe");
        let icon = super::package_icon(exe.to_str().expect("utf8")).expect("icon");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(icon.starts_with("data:image/png;base64,"));
        assert!(icon.contains(&base64::engine::general_purpose::STANDARD.encode(&png)));
        assert!(super::package_icon(r"C:\Program Files\Yandex\browser.exe").is_none());
    }

    #[test]
    fn installed_whatsapp_logo_is_a_png() {
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "(Get-AppxPackage *WhatsAppDesktop).InstallLocation"])
            .output();
        let Ok(output) = output else {
            return;
        };
        let loc = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if loc.is_empty() {
            return;
        }
        let exe = format!("{loc}\\WhatsApp.Root.exe");
        if !std::path::Path::new(&exe).exists() {
            return;
        }
        let icon = super::package_icon(&exe).expect("логотип пакета");
        assert!(icon.starts_with("data:image/png;base64,"));
        assert!(icon.len() > 500);
    }

    fn app(hwnd: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: hwnd.into(),
            icon: String::new(),
            active: false,
            launch: String::new(),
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
            second
                .iter()
                .map(|item| item.hwnd.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn button_struct_matches_64bit_toolbar() {
        assert_eq!(std::mem::size_of::<super::TbButton>(), 32);
    }

    #[test]
    fn dock_sits_on_the_bottom_center() {
        let (x, y, w, h, logical) = dock_bounds(0, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (600, 1020, 720, 52));
        assert_eq!(logical, 720.0);
        assert_eq!(x + w / 2, 1920 / 2);
        assert_eq!(y + h + 8, 1080);
        assert!(y > 1080 / 2);
        assert_eq!(dock_peek_y(y, h, 8, 3), 1077);
        assert_eq!(dock_peek_y(y, h, 8, 3) + 3, 1080);
        assert_eq!(dock_peek_y(y, h, 8, 0), 1080);
    }

    #[test]
    fn tools_end_on_the_right_and_a_side_bar_stands_up() {
        let (x, y, w, h, _) = dock_bounds(0, 0, 1920, 1080, 1.0, 280.0, 52.0, 8, DockEdge::Bottom, true);
        assert_eq!((x, y, w, h), (1632, 1020, 280, 52));
        let (x, y, w, h, _) = dock_bounds(0, 0, 1920, 1080, 1.0, 400.0, 52.0, 8, DockEdge::Left, false);
        assert_eq!((x, w, h), (8, 52, 400));
        assert_eq!(y + h / 2, 540);
        let (x, y, _, _, _) = dock_bounds(0, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Top, false);
        assert_eq!(y, 8);
        assert_eq!(x + 720 / 2, 960);
        let (nx, ny) = dock_unoverlap(DockEdge::Bottom, (1400, 1020, 400, 52), (1600, 1020, 280, 52));
        assert_eq!((nx, ny), (1192, 1020));
        let apps = (600, 1020, 720, 52);
        assert_eq!(dock_beside(apps, (180, 52), ToolsPlace::Right, 8), (1328, 1020));
        assert_eq!(dock_beside(apps, (180, 52), ToolsPlace::Left, 8), (412, 1020));
        assert_eq!(dock_beside(apps, (180, 40), ToolsPlace::Above, 8), (870, 972));
        assert_eq!(dock_beside(apps, (180, 40), ToolsPlace::Below, 8), (870, 1080));
    }

    #[test]
    fn hidden_dock_is_a_strip_and_a_plain_dock_has_no_extra_band() {
        let (y, h) = dock_applied_box(1020, 52, 8, 4, true, false);
        assert_eq!((y, h), (1076, 4));
        assert_eq!(y + h, 1080);
        let (hidden_y, hidden_h) = dock_applied_box(1020, 52, 8, 0, true, false);
        assert_eq!((hidden_y, hidden_h), (1088, 1));
        assert!(hidden_y > 1080);
        assert_eq!(dock_applied_box(1020, 52, 8, 4, true, true), (1020, 60));
        assert_eq!(dock_applied_box(1020, 52, 8, 4, false, true), (1020, 52));
    }

    #[test]
    fn bottom_zone_opens_the_bar_and_the_bar_itself_keeps_it_open() {
        assert!(dock_wants_open(
            400,
            1070,
            0,
            0,
            1920,
            1080,
            32,
            (800, 1020, 400, 60)
        ));
        assert!(!dock_wants_open(
            400,
            1000,
            0,
            0,
            1920,
            1080,
            32,
            (800, 1020, 400, 60)
        ));
        assert!(dock_wants_open(
            900,
            1030,
            0,
            0,
            1920,
            1080,
            16,
            (800, 1020, 400, 60)
        ));
        assert!(dock_wants_open(
            -100,
            1060,
            -1920,
            0,
            1920,
            1080,
            32,
            (0, 0, 0, 0)
        ));
        assert!(!dock_wants_open(
            100,
            1060,
            -1920,
            0,
            1920,
            1080,
            32,
            (0, 0, 0, 0)
        ));
        assert!(!dock_wants_open(
            400,
            1080,
            0,
            0,
            1920,
            1080,
            32,
            (0, 0, 0, 0)
        ));
    }

    #[test]
    fn saved_height_wins_over_a_stale_measure() {
        assert_eq!(prefer_saved_height(70, 52.0), 70.0);
        assert_eq!(prefer_saved_height(0, 48.0), 48.0);
        assert_eq!(prefer_saved_height(0, f64::NAN), 1.0);
    }

    #[test]
    fn minimized_app_stays_on_the_bar_and_a_tool_does_not() {
        assert!(task_window_flags(true, false, false, false));
        assert!(task_window_flags(false, true, false, false));
        assert!(task_window_flags(true, false, true, true));
        assert!(!task_window_flags(true, false, true, false));
        assert!(!task_window_flags(false, false, false, false));
    }

    #[test]
    fn show_desktop_park_is_not_where_the_dock_sits() {
        assert!(dock_iconic_park(-32000, -32000));
        assert!(dock_iconic_park(-32000, 1020));
        assert!(!dock_iconic_park(600, 1020));
        assert!(!dock_iconic_park(0, 1076));
    }

    #[test]
    fn dock_slide_eases_out() {
        assert_eq!(dock_ease(0.0), 0.0);
        assert_eq!(dock_ease(1.0), 1.0);
        assert!(dock_ease(0.5) > 0.5);
        assert_eq!(dock_ease(f64::NAN), 1.0);
    }

    #[test]
    fn dock_uses_monitor_scale_not_window_scale() {
        let (x, y, w, h, _) = dock_bounds(0, 0, 2560, 1440, 1.5, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (740, 1350, 1080, 78));
    }

    #[test]
    fn dock_stays_on_a_monitor_left_of_the_origin() {
        let (x, y, w, h, _) = dock_bounds(-1920, 0, 1920, 1080, 1.0, 720.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (-1320, 1020, 720, 52));
    }

    #[test]
    fn wide_dock_is_capped_and_still_centered() {
        let (x, y, w, h, logical) = dock_bounds(0, 0, 800, 600, 1.0, 4000.0, 52.0, 8, DockEdge::Bottom, false);
        assert_eq!((x, y, w, h), (4, 540, 792, 52));
        assert!((logical - 792.0).abs() < 0.01);
    }
}
