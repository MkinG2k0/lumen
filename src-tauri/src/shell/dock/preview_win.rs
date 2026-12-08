use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWMWA_BORDER_COLOR,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
    DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_NULL, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, DrawIconEx,
    GetClassLongPtrW, GetClientRect, GetCursorPos, GetMessageW, GetWindowThreadProcessId,
    IsIconic, IsWindow, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SendMessageTimeoutW, SetCursor, SetTimer, SetWindowPos, ShowWindow, ShowWindowAsync,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, DI_NORMAL, GCLP_HICON, GCLP_HICONSM, HCURSOR,
    HICON, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MSG, SMTO_ABORTIFHUNG, SMTO_BLOCK,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, WM_CLOSE, WM_DESTROY, WM_GETICON,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::layout::{edge_from, DockEdge};
use super::win32::{focus_window, parse_hwnd, process_path};
use super::{placed_get, APPS_LABEL, SHOWN};
use crate::core::models::{DockPrefs, DockThemeColors};
use crate::core::state::{guard, AppState};

const CARD_W: f64 = 232.0;
const MIN_CARD_W: f64 = 120.0;
const OUTER_PAD: f64 = 8.0;
const CARD_GAP: f64 = 8.0;
const CARD_PAD: f64 = 4.0;
const HEADER_H: f64 = 34.0;
const CARD_H: f64 = 162.0;
const GAP: f64 = 10.0;
const MAX_PREVIEW_CARDS: usize = 8;

const WM_APP_WAKE: u32 = 0x8001;
const WM_MOUSELEAVE: u32 = 0x02A3;
const HIDE_TIMER_ID: usize = 1;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewWindowInput {
    pub hwnd: String,
    pub title: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug)]
struct PreviewTargetSpec {
    target_hwnd: isize,
    title: String,
    active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewPalette {
    pub(crate) bg: u32,
    pub(crate) ink: u32,
    pub(crate) border: u32,
    pub(crate) well: u32,
    pub(crate) is_dark: bool,
}

enum PreviewCmd {
    Show {
        windows: Vec<PreviewTargetSpec>,
        slot_rect: (i32, i32, i32, i32),
        mon_rect: (i32, i32, i32, i32),
        edge: DockEdge,
        anchor: (f64, f64),
        scale: f64,
        palette: PreviewPalette,
    },
    ScheduleHide {
        delay_ms: u32,
    },
    HideNow,
    Shutdown,
}

struct PreviewCard {
    target_hwnd: isize,
    title: String,
    active: bool,
    thumb: isize,
    icon_raw: isize,
    icon_owned: bool,
    card_rect: RECT,
    box_rect: RECT,
    thumb_rect: RECT,
    close_rect: RECT,
}

struct PreviewState {
    hwnd_raw: isize,
    cards: Vec<PreviewCard>,
    slot_rect: (i32, i32, i32, i32),
    mon_rect: (i32, i32, i32, i32),
    edge: DockEdge,
    anchor: (f64, f64),
    scale: f64,
    palette: PreviewPalette,
    hovered_card: Option<usize>,
    hovered_close: Option<usize>,
    tracking_leave: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            hwnd_raw: 0,
            cards: Vec::new(),
            slot_rect: (0, 0, 0, 0),
            mon_rect: (0, 0, 1920, 1080),
            edge: DockEdge::Bottom,
            anchor: (0.0, 0.0),
            scale: 1.0,
            palette: theme_palette("windows", None),
            hovered_card: None,
            hovered_close: None,
            tracking_leave: false,
        }
    }
}

fn as_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut std::ffi::c_void)
}

fn as_hicon(raw: isize) -> HICON {
    HICON(raw as *mut std::ffi::c_void)
}

unsafe fn load_preview_cursor() -> Option<HCURSOR> {
    LoadCursorW(None, IDC_HAND)
        .or_else(|_| LoadCursorW(None, IDC_ARROW))
        .ok()
}

static PREVIEW_HOVERED: AtomicBool = AtomicBool::new(false);
static PREVIEW_VISIBLE: AtomicBool = AtomicBool::new(false);
static PREVIEW_HWND: AtomicIsize = AtomicIsize::new(0);
static GATE: Mutex<()> = Mutex::new(());

fn current_hwnds_cell() -> &'static Mutex<Vec<isize>> {
    static CELL: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(Vec::new()))
}

fn set_tracked_preview(visible: bool, hwnds: Vec<isize>) {
    PREVIEW_VISIBLE.store(visible, Ordering::SeqCst);
    *current_hwnds_cell()
        .lock()
        .unwrap_or_else(|err| err.into_inner()) = hwnds;
}

fn matches_tracked_preview(hwnds: &[isize]) -> bool {
    PREVIEW_VISIBLE.load(Ordering::SeqCst)
        && *current_hwnds_cell()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            == hwnds
}

fn channel_slot() -> &'static Mutex<Option<mpsc::Sender<PreviewCmd>>> {
    static SLOT: OnceLock<Mutex<Option<mpsc::Sender<PreviewCmd>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn state_cell() -> &'static Mutex<PreviewState> {
    static CELL: OnceLock<Mutex<PreviewState>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(PreviewState::default()))
}

pub(crate) fn is_hovered() -> bool {
    PREVIEW_HOVERED.load(Ordering::SeqCst)
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

fn shift_color(color: u32, delta: i16) -> u32 {
    let r = (i16::from((color & 0xFF) as u8) + delta).clamp(0, 255) as u8;
    let g = (i16::from(((color >> 8) & 0xFF) as u8) + delta).clamp(0, 255) as u8;
    let b = (i16::from(((color >> 16) & 0xFF) as u8) + delta).clamp(0, 255) as u8;
    rgb(r, g, b)
}

fn point_in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let raw = hex.trim().strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some((r, g, b))
}

pub(crate) fn theme_palette(theme: &str, custom: Option<&DockThemeColors>) -> PreviewPalette {
    if let Some(c) = custom {
        if let (Some((br, bg, bb)), Some((ir, ig, ib))) =
            (parse_hex_rgb(&c.bg), parse_hex_rgb(&c.ink))
        {
            let luma = 0.2126 * f64::from(br) + 0.7152 * f64::from(bg) + 0.0722 * f64::from(bb);
            let is_dark = luma < 128.0;
            let shift = |v: u8, delta: i16| -> u8 {
                (i16::from(v) + delta).clamp(0, 255) as u8
            };
            let well = if is_dark {
                rgb(shift(br, -10), shift(bg, -10), shift(bb, -10))
            } else {
                rgb(shift(br, -14), shift(bg, -14), shift(bb, -14))
            };
            let border = if is_dark {
                rgb(shift(br, 24), shift(bg, 24), shift(bb, 24))
            } else {
                rgb(shift(br, -32), shift(bg, -32), shift(bb, -32))
            };
            return PreviewPalette {
                bg: rgb(br, bg, bb),
                ink: rgb(ir, ig, ib),
                border,
                well,
                is_dark,
            };
        }
    }
    match theme {
        "windows-light" => PreviewPalette {
            bg: rgb(0xF3, 0xF3, 0xF3),
            ink: rgb(0x1A, 0x1A, 0x1A),
            border: rgb(0xD0, 0xD0, 0xD0),
            well: rgb(0xE6, 0xE6, 0xE6),
            is_dark: false,
        },
        "lumen" => PreviewPalette {
            bg: rgb(0x18, 0x18, 0x1B),
            ink: rgb(0xF4, 0xF4, 0xF5),
            border: rgb(0x32, 0x32, 0x38),
            well: rgb(0x10, 0x10, 0x13),
            is_dark: true,
        },
        "midnight" => PreviewPalette {
            bg: rgb(0x10, 0x16, 0x22),
            ink: rgb(0xED, 0xF2, 0xFF),
            border: rgb(0x28, 0x34, 0x4A),
            well: rgb(0x0B, 0x10, 0x19),
            is_dark: true,
        },
        _ => PreviewPalette {
            bg: rgb(0x24, 0x24, 0x24),
            ink: rgb(0xF3, 0xF3, 0xF3),
            border: rgb(0x3E, 0x3E, 0x42),
            well: rgb(0x1A, 0x1A, 0x1A),
            is_dark: true,
        },
    }
}

pub(crate) fn preview_strip_rect(
    slot_rect: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    anchor_x: f64,
    anchor_y: f64,
    count: usize,
) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let count = count.clamp(1, MAX_PREVIEW_CARDS);
    let (ax, ay, aw, ah) = slot_rect;
    let (mx, my, mw, mh) = mon;
    let gap = (GAP * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let natural_w = OUTER_PAD * 2.0 + (count as f64) * CARD_W + ((count - 1) as f64) * CARD_GAP;
    let natural_h = OUTER_PAD * 2.0 + CARD_H;
    let max_w = (mw - 2 * margin).max((MIN_CARD_W * scale).round() as i32).max(1);
    let w = ((natural_w * scale).round() as i32).min(max_w).max(1);
    let h = (natural_h * scale).round().max(1.0) as i32;

    let min_x = mx + margin;
    let max_x = mx + mw - margin - w;
    let min_y = my + margin;
    let max_y = my + mh - margin - h;
    let clamp_x = |x: i32| if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x };
    let clamp_y = |y: i32| if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y };

    let cx = ax + (anchor_x * scale).round() as i32;
    let cy = ay + (anchor_y * scale).round() as i32;

    let (x, y) = match edge {
        DockEdge::Bottom => (clamp_x(cx - w / 2), clamp_y(ay - gap - h)),
        DockEdge::Top => (clamp_x(cx - w / 2), clamp_y(ay + ah + gap)),
        DockEdge::Left => (clamp_x(ax + aw + gap), clamp_y(cy - h / 2)),
        DockEdge::Right => (clamp_x(ax - gap - w), clamp_y(cy - h / 2)),
    };
    (x, y, w, h)
}

#[cfg(test)]
pub(crate) fn preview_rect(
    slot_rect: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    anchor_x: f64,
    anchor_y: f64,
) -> (i32, i32, i32, i32) {
    preview_strip_rect(slot_rect, mon, scale, edge, anchor_x, anchor_y, 1)
}

pub(crate) fn layout_cards(
    count: usize,
    total_w: i32,
    total_h: i32,
    scale: f64,
) -> Vec<(RECT, RECT, RECT)> {
    if count == 0 {
        return Vec::new();
    }
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let outer = (OUTER_PAD * scale).round() as i32;
    let gap = (CARD_GAP * scale).round() as i32;
    let in_pad = (CARD_PAD * scale).round() as i32;
    let header_h = (HEADER_H * scale).round() as i32;
    let close_sz = (22.0 * scale).round() as i32;
    let count_i = count as i32;
    let avail_w = (total_w - outer * 2 - gap * (count_i - 1)).max(count_i);
    let base_w = avail_w / count_i;
    let extra = avail_w % count_i;
    let card_top = outer;
    let card_bottom = (total_h - outer).max(card_top + header_h + in_pad + 2);

    let mut out = Vec::with_capacity(count);
    let mut x = outer;
    for i in 0..count {
        let cw = base_w + if (i as i32) < extra { 1 } else { 0 };
        let card_rect = RECT {
            left: x,
            top: card_top,
            right: x + cw,
            bottom: card_bottom,
        };
        let close_right = (card_rect.right - in_pad).max(card_rect.left + close_sz + 2);
        let close_top = card_rect.top + (header_h - close_sz) / 2;
        let close_rect = RECT {
            left: close_right - close_sz,
            top: close_top,
            right: close_right,
            bottom: close_top + close_sz,
        };
        let box_rect = RECT {
            left: card_rect.left + in_pad,
            top: card_rect.top + header_h,
            right: (card_rect.right - in_pad).max(card_rect.left + in_pad + 1),
            bottom: (card_rect.bottom - in_pad).max(card_rect.top + header_h + 1),
        };
        out.push((card_rect, box_rect, close_rect));
        x += cw + gap;
    }
    out
}

pub(crate) fn fit_thumbnail_rect(src_w: i32, src_h: i32, box_rect: RECT) -> RECT {
    let bw = (box_rect.right - box_rect.left).max(1);
    let bh = (box_rect.bottom - box_rect.top).max(1);
    if src_w <= 0 || src_h <= 0 {
        return box_rect;
    }
    let scale_x = f64::from(bw) / f64::from(src_w);
    let scale_y = f64::from(bh) / f64::from(src_h);
    let s = scale_x.min(scale_y);
    let rw = ((f64::from(src_w) * s).round() as i32).clamp(1, bw);
    let rh = ((f64::from(src_h) * s).round() as i32).clamp(1, bh);
    let left = box_rect.left + (bw - rw) / 2;
    let top = box_rect.top + (bh - rh) / 2;
    RECT {
        left,
        top,
        right: left + rw,
        bottom: top + rh,
    }
}

fn ensure_thread() -> Option<mpsc::Sender<PreviewCmd>> {
    let _gate = GATE.lock().unwrap_or_else(|err| err.into_inner());
    {
        let slot = channel_slot().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(tx) = slot.as_ref() {
            let raw = PREVIEW_HWND.load(Ordering::SeqCst);
            if raw != 0 && unsafe { IsWindow(Some(HWND(raw as *mut _))).as_bool() } {
                return Some(tx.clone());
            }
        }
    }

    let (tx, rx) = mpsc::channel::<PreviewCmd>();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<isize>(1);
    let tx_clone = tx.clone();
    if std::thread::Builder::new()
        .name("lumen-dock-preview".into())
        .spawn(move || run_preview_loop(rx, ready_tx))
        .is_err()
    {
        return None;
    }
    let raw = ready_rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0);
    if raw == 0 {
        return None;
    }
    let mut slot = channel_slot().lock().unwrap_or_else(|err| err.into_inner());
    *slot = Some(tx_clone);
    Some(tx)
}

fn send_cmd(cmd: PreviewCmd) {
    let tx = {
        let slot = channel_slot().lock().unwrap_or_else(|err| err.into_inner());
        slot.clone()
    };
    let Some(tx) = tx else {
        return;
    };
    if tx.send(cmd).is_ok() {
        let raw = PREVIEW_HWND.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(raw as *mut std::ffi::c_void)),
                    WM_APP_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

pub(crate) fn hide_now() {
    PREVIEW_HOVERED.store(false, Ordering::SeqCst);
    set_tracked_preview(false, Vec::new());
    send_cmd(PreviewCmd::HideNow);
}

pub(crate) fn schedule_hide(delay_ms: u32) {
    if delay_ms == 0 {
        hide_now();
    } else {
        send_cmd(PreviewCmd::ScheduleHide { delay_ms });
    }
}

pub(crate) fn shutdown() {
    PREVIEW_HOVERED.store(false, Ordering::SeqCst);
    set_tracked_preview(false, Vec::new());
    let _gate = GATE.lock().unwrap_or_else(|err| err.into_inner());
    let tx = {
        channel_slot()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take()
    };
    if let Some(tx) = tx {
        let _ = tx.send(PreviewCmd::Shutdown);
        let raw = PREVIEW_HWND.swap(0, Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(raw as *mut std::ffi::c_void)),
                    WM_APP_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

fn run_preview_loop(rx: mpsc::Receiver<PreviewCmd>, ready_tx: mpsc::SyncSender<isize>) {
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            let _ = ready_tx.send(0);
            return;
        };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(preview_wnd_proc),
            hInstance: instance.into(),
            hCursor: load_preview_cursor().unwrap_or_default(),
            lpszClassName: w!("LumenDockPreview"),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("LumenDockPreview"),
            w!(""),
            WS_POPUP,
            0,
            0,
            248,
            178,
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

        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as *const _,
            std::mem::size_of_val(&round) as u32,
        );

        {
            let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
            st.hwnd_raw = hwnd.0 as isize;
        }
        PREVIEW_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = ready_tx.send(hwnd.0 as isize);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_APP_WAKE {
                drain_commands(&rx);
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        cleanup_resources();
        PREVIEW_HWND.store(0, Ordering::SeqCst);
    }
}

unsafe fn drain_commands(rx: &mpsc::Receiver<PreviewCmd>) {
    while let Ok(cmd) = rx.try_recv() {
        match cmd {
            PreviewCmd::Show {
                windows,
                slot_rect,
                mon_rect,
                edge,
                anchor,
                scale,
                palette,
            } => handle_show(windows, slot_rect, mon_rect, edge, anchor, scale, palette),
            PreviewCmd::ScheduleHide { delay_ms } => handle_schedule_hide(delay_ms),
            PreviewCmd::HideNow => hide_internal(),
            PreviewCmd::Shutdown => {
                hide_internal();
                let hwnd_raw = state_cell()
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .hwnd_raw;
                if hwnd_raw != 0 {
                    let _ = DestroyWindow(as_hwnd(hwnd_raw));
                }
                return;
            }
        }
    }
}

unsafe fn drop_card_resources(card: &mut PreviewCard) {
    if card.thumb != 0 {
        let _ = DwmUnregisterThumbnail(card.thumb);
        card.thumb = 0;
    }
    if card.icon_owned && card.icon_raw != 0 {
        let _ = DestroyIcon(as_hicon(card.icon_raw));
    }
    card.icon_raw = 0;
    card.icon_owned = false;
}

unsafe fn cleanup_resources() {
    let mut cards = {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        std::mem::take(&mut st.cards)
    };
    for card in &mut cards {
        drop_card_resources(card);
    }
    set_tracked_preview(false, Vec::new());
}

unsafe fn hide_internal() {
    PREVIEW_HOVERED.store(false, Ordering::SeqCst);
    set_tracked_preview(false, Vec::new());
    let (hwnd_raw, mut cards) = {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        st.hovered_card = None;
        st.hovered_close = None;
        st.tracking_leave = false;
        (st.hwnd_raw, std::mem::take(&mut st.cards))
    };
    if hwnd_raw != 0 {
        let hwnd = as_hwnd(hwnd_raw);
        let _ = KillTimer(Some(hwnd), HIDE_TIMER_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    for card in &mut cards {
        drop_card_resources(card);
    }
}

unsafe fn handle_schedule_hide(delay_ms: u32) {
    let hwnd_raw = state_cell()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .hwnd_raw;
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = as_hwnd(hwnd_raw);
    if cursor_in_window(hwnd) {
        return;
    }
    let _ = SetTimer(Some(hwnd), HIDE_TIMER_ID, delay_ms.max(30), None);
}

unsafe fn cursor_in_window(hwnd: HWND) -> bool {
    let mut pt = POINT::default();
    if GetCursorPos(&mut pt).is_err() {
        return false;
    }
    let mut rc = RECT::default();
    if windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc).is_err() {
        return false;
    }
    pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom
}

unsafe fn resolve_small_icon(target: HWND) -> (HICON, bool) {
    for kind in [2usize, 0, 1] {
        let mut res = 0usize;
        let code = SendMessageTimeoutW(
            target,
            WM_GETICON,
            WPARAM(kind),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            40,
            Some(&mut res),
        );
        if code != LRESULT(0) && res != 0 {
            return (HICON(res as *mut _), false);
        }
    }
    for index in [GCLP_HICONSM, GCLP_HICON] {
        let bits = GetClassLongPtrW(target, index);
        if bits != 0 {
            return (HICON(bits as *mut _), false);
        }
    }
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(target, Some(&mut pid));
    if pid != 0 {
        if let Some(path) = process_path(pid) {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut info = SHFILEINFOW::default();
            let got = SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_SMALLICON,
            );
            if got != 0 && !info.hIcon.0.is_null() {
                return (info.hIcon, true);
            }
        }
    }
    (HICON::default(), false)
}

unsafe fn update_card_thumbnails(cards: &mut [PreviewCard]) {
    for card in cards.iter_mut() {
        if card.thumb != 0 {
            let (sw, sh) = DwmQueryThumbnailSourceSize(card.thumb)
                .map(|sz| (sz.cx, sz.cy))
                .unwrap_or((0, 0));
            let dest = fit_thumbnail_rect(sw, sh, card.box_rect);
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION
                    | DWM_TNP_VISIBLE
                    | DWM_TNP_OPACITY
                    | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: dest,
                rcSource: RECT::default(),
                opacity: 255,
                fVisible: BOOL(1),
                fSourceClientAreaOnly: BOOL(0),
            };
            let _ = DwmUpdateThumbnailProperties(card.thumb, &props);
            card.thumb_rect = dest;
        } else {
            card.thumb_rect = card.box_rect;
        }
    }
}

unsafe fn handle_show(
    windows: Vec<PreviewTargetSpec>,
    slot_rect: (i32, i32, i32, i32),
    mon_rect: (i32, i32, i32, i32),
    edge: DockEdge,
    anchor: (f64, f64),
    scale: f64,
    palette: PreviewPalette,
) {
    let live_specs: Vec<PreviewTargetSpec> = windows
        .into_iter()
        .filter(|spec| {
            spec.target_hwnd != 0 && IsWindow(Some(as_hwnd(spec.target_hwnd))).as_bool()
        })
        .take(MAX_PREVIEW_CARDS)
        .collect();
    if live_specs.is_empty() {
        hide_internal();
        return;
    }

    let (x, y, w, h) = preview_strip_rect(
        slot_rect,
        mon_rect,
        scale,
        edge,
        anchor.0,
        anchor.1,
        live_specs.len(),
    );
    let rects = layout_cards(live_specs.len(), w, h, scale);

    let (hwnd, border_changed, mut recycled, mut old_cards) = {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        if st.hwnd_raw == 0 {
            return;
        }
        let hwnd = as_hwnd(st.hwnd_raw);
        let _ = KillTimer(Some(hwnd), HIDE_TIMER_ID);
        let border_changed = st.palette.border != palette.border;
        st.scale = scale;
        st.palette = palette;
        st.slot_rect = slot_rect;
        st.mon_rect = mon_rect;
        st.edge = edge;
        st.anchor = anchor;
        st.hovered_card = None;
        st.hovered_close = None;
        let existing = std::mem::take(&mut st.cards);
        let mut by_hwnd = Vec::new();
        let mut dropped = Vec::new();
        for card in existing {
            if live_specs.iter().any(|s| s.target_hwnd == card.target_hwnd) {
                by_hwnd.push(card);
            } else {
                dropped.push(card);
            }
        }
        (hwnd, border_changed, by_hwnd, dropped)
    };

    for card in &mut old_cards {
        drop_card_resources(card);
    }

    if border_changed {
        let border = palette.border;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }

    let mut new_cards = Vec::with_capacity(live_specs.len());
    for (spec, (card_rect, box_rect, close_rect)) in live_specs.iter().zip(rects) {
        let reused = recycled
            .iter()
            .position(|c| c.target_hwnd == spec.target_hwnd)
            .map(|idx| recycled.swap_remove(idx));
        let mut card = match reused {
            Some(mut c) => {
                c.title = spec.title.clone();
                c.active = spec.active;
                c.card_rect = card_rect;
                c.box_rect = box_rect;
                c.close_rect = close_rect;
                c
            }
            None => {
                let target = as_hwnd(spec.target_hwnd);
                let (icon, owned) = resolve_small_icon(target);
                let thumb = DwmRegisterThumbnail(hwnd, target).unwrap_or(0);
                PreviewCard {
                    target_hwnd: spec.target_hwnd,
                    title: spec.title.clone(),
                    active: spec.active,
                    thumb,
                    icon_raw: icon.0 as isize,
                    icon_owned: owned,
                    card_rect,
                    box_rect,
                    thumb_rect: box_rect,
                    close_rect,
                }
            }
        };
        if card.thumb == 0 {
            if let Ok(new_thumb) = DwmRegisterThumbnail(hwnd, as_hwnd(spec.target_hwnd)) {
                card.thumb = new_thumb;
            }
        }
        new_cards.push(card);
    }

    for mut leftover in recycled {
        drop_card_resources(&mut leftover);
    }

    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOPMOST),
        x,
        y,
        w.max(1),
        h.max(1),
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );

    update_card_thumbnails(&mut new_cards);
    let tracked: Vec<isize> = new_cards.iter().map(|c| c.target_hwnd).collect();
    {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        st.cards = new_cards;
    }
    set_tracked_preview(true, tracked);
    let _ = InvalidateRect(Some(hwnd), None, false);
}

unsafe fn remove_card_and_reflow(hwnd: HWND, idx: usize) {
    let mut removed = {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        if idx >= st.cards.len() {
            return;
        }
        st.hovered_card = None;
        st.hovered_close = None;
        st.cards.remove(idx)
    };
    let target_raw = removed.target_hwnd;
    drop_card_resources(&mut removed);
    if target_raw != 0 {
        let target = as_hwnd(target_raw);
        if IsWindow(Some(target)).as_bool() {
            let _ = PostMessageW(Some(target), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    let reflow_rect = {
        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        if st.cards.is_empty() {
            None
        } else {
            let count = st.cards.len();
            let (x, y, w, h) = preview_strip_rect(
                st.slot_rect,
                st.mon_rect,
                st.scale,
                st.edge,
                st.anchor.0,
                st.anchor.1,
                count,
            );
            let rects = layout_cards(count, w, h, st.scale);
            for (card, (card_rect, box_rect, close_rect)) in st.cards.iter_mut().zip(rects) {
                card.card_rect = card_rect;
                card.box_rect = box_rect;
                card.close_rect = close_rect;
            }
            update_card_thumbnails(&mut st.cards);
            let tracked: Vec<isize> = st.cards.iter().map(|c| c.target_hwnd).collect();
            Some((x, y, w, h, tracked))
        }
    };

    if let Some((x, y, w, h, tracked)) = reflow_rect {
        set_tracked_preview(true, tracked);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
    } else {
        hide_internal();
    }
}

unsafe extern "system" fn preview_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                if let Some(cursor) = load_preview_cursor() {
                    let _ = SetCursor(Some(cursor));
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            PREVIEW_HOVERED.store(true, Ordering::SeqCst);
            let _ = KillTimer(Some(hwnd), HIDE_TIMER_ID);
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (need_track, hover_changed) = {
                let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
                let need_track = !st.tracking_leave;
                if need_track {
                    st.tracking_leave = true;
                }
                let next_card = st
                    .cards
                    .iter()
                    .position(|card| point_in_rect(card.card_rect, x, y));
                let next_close = next_card.filter(|&i| point_in_rect(st.cards[i].close_rect, x, y));
                let changed = next_card != st.hovered_card || next_close != st.hovered_close;
                st.hovered_card = next_card;
                st.hovered_close = next_close;
                (need_track, changed)
            };
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            if hover_changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            PREVIEW_HOVERED.store(false, Ordering::SeqCst);
            let changed = {
                let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
                st.tracking_leave = false;
                let had = st.hovered_card.is_some() || st.hovered_close.is_some();
                st.hovered_card = None;
                st.hovered_close = None;
                had
            };
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            let _ = SetTimer(Some(hwnd), HIDE_TIMER_ID, 220, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == HIDE_TIMER_ID {
                let _ = KillTimer(Some(hwnd), HIDE_TIMER_ID);
                if !cursor_in_window(hwnd) {
                    hide_internal();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            enum ClickHit {
                Close(usize),
                Focus(isize),
                None,
            }
            let hit = {
                let st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
                if let Some(idx) = st
                    .cards
                    .iter()
                    .position(|card| point_in_rect(card.card_rect, x, y))
                {
                    if point_in_rect(st.cards[idx].close_rect, x, y) {
                        ClickHit::Close(idx)
                    } else {
                        ClickHit::Focus(st.cards[idx].target_hwnd)
                    }
                } else {
                    ClickHit::None
                }
            };
            match hit {
                ClickHit::Close(idx) => {
                    remove_card_and_reflow(hwnd, idx);
                }
                ClickHit::Focus(target_raw) => {
                    hide_internal();
                    if target_raw != 0 {
                        let target = as_hwnd(target_raw);
                        if IsWindow(Some(target)).as_bool() {
                            if IsIconic(target).as_bool() {
                                let _ = ShowWindowAsync(target, SW_RESTORE);
                            }
                            focus_window(target);
                        }
                    }
                }
                ClickHit::None => {}
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let idx = state_cell()
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .cards
                .iter()
                .position(|card| point_in_rect(card.card_rect, x, y));
            if let Some(i) = idx {
                remove_card_and_reflow(hwnd, i);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_preview(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_preview(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let w = (client.right - client.left).max(1);
    let h = (client.bottom - client.top).max(1);

    let mem = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem, bmp.into());

    #[derive(Clone)]
    struct CardDraw {
        title: String,
        active: bool,
        icon_raw: isize,
        card_rect: RECT,
        thumb_rect: RECT,
        close_rect: RECT,
    }

    let (cards, scale, palette, hovered_card, hovered_close) = {
        let st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        let cards: Vec<CardDraw> = st
            .cards
            .iter()
            .map(|c| CardDraw {
                title: c.title.clone(),
                active: c.active,
                icon_raw: c.icon_raw,
                card_rect: c.card_rect,
                thumb_rect: c.thumb_rect,
                close_rect: c.close_rect,
            })
            .collect();
        (
            cards,
            st.scale,
            st.palette,
            st.hovered_card,
            st.hovered_close,
        )
    };

    let bg_brush = CreateSolidBrush(COLORREF(palette.bg));
    let _ = FillRect(mem, &client, bg_brush);
    let _ = DeleteObject(bg_brush.into());

    let hover_bg = shift_color(palette.bg, if palette.is_dark { 18 } else { -12 });
    let active_bg = shift_color(palette.bg, if palette.is_dark { 10 } else { -6 });
    let header_h = (HEADER_H * scale).round() as i32;
    let in_pad = (CARD_PAD * scale).round() as i32;
    let icon_sz = (16.0 * scale).round() as i32;
    let card_rad = (8.0 * scale).round() as i32;
    let font_h = -((12.5 * scale).round() as i32);
    let font = CreateFontW(
        font_h,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        w!("Segoe UI"),
    );
    let old_font = SelectObject(mem, font.into());
    let _ = SetBkMode(mem, TRANSPARENT);
    let _ = SetTextColor(mem, COLORREF(palette.ink));

    let multi = cards.len() > 1;
    for (idx, card) in cards.iter().enumerate() {
        let is_hovered = hovered_card == Some(idx);
        let is_close_hovered = hovered_close == Some(idx);

        if is_hovered || (multi && card.active) {
            let fill = if is_hovered { hover_bg } else { active_bg };
            let brush = CreateSolidBrush(COLORREF(fill));
            let pen = if multi && card.active && !is_hovered {
                CreatePen(PS_SOLID, 1, COLORREF(palette.border))
            } else {
                CreatePen(PS_NULL, 0, COLORREF(0))
            };
            let old_b = SelectObject(mem, brush.into());
            let old_p = SelectObject(mem, pen.into());
            let _ = RoundRect(
                mem,
                card.card_rect.left,
                card.card_rect.top,
                card.card_rect.right,
                card.card_rect.bottom,
                card_rad,
                card_rad,
            );
            let _ = SelectObject(mem, old_b);
            let _ = SelectObject(mem, old_p);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(pen.into());
        }

        if card.thumb_rect.right > card.thumb_rect.left
            && card.thumb_rect.bottom > card.thumb_rect.top
        {
            let well_brush = CreateSolidBrush(COLORREF(palette.well));
            let _ = FillRect(mem, &card.thumb_rect, well_brush);
            let _ = DeleteObject(well_brush.into());
        }

        let mut text_left = card.card_rect.left + in_pad;
        if card.icon_raw != 0 {
            let iy = card.card_rect.top + (header_h - icon_sz) / 2;
            let _ = DrawIconEx(
                mem,
                text_left,
                iy,
                as_hicon(card.icon_raw),
                icon_sz,
                icon_sz,
                0,
                None,
                DI_NORMAL,
            );
            text_left += icon_sz + (7.0 * scale).round() as i32;
        }

        let mut text_rc = RECT {
            left: text_left,
            top: card.card_rect.top,
            right: (card.close_rect.left - (4.0 * scale).round() as i32).max(text_left + 1),
            bottom: card.card_rect.top + header_h,
        };
        let mut wide: Vec<u16> = card.title.encode_utf16().collect();
        if !wide.is_empty() {
            let _ = DrawTextW(
                mem,
                &mut wide,
                &mut text_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        if is_close_hovered {
            let red = CreateSolidBrush(COLORREF(rgb(196, 43, 28)));
            let null_pen = CreatePen(PS_NULL, 0, COLORREF(0));
            let old_b = SelectObject(mem, red.into());
            let old_p = SelectObject(mem, null_pen.into());
            let rad = (6.0 * scale).round() as i32;
            let _ = RoundRect(
                mem,
                card.close_rect.left,
                card.close_rect.top,
                card.close_rect.right,
                card.close_rect.bottom,
                rad,
                rad,
            );
            let _ = SelectObject(mem, old_b);
            let _ = SelectObject(mem, old_p);
            let _ = DeleteObject(red.into());
            let _ = DeleteObject(null_pen.into());
        }

        let x_color = if is_close_hovered {
            rgb(255, 255, 255)
        } else if palette.is_dark {
            rgb(190, 190, 196)
        } else {
            rgb(96, 96, 102)
        };
        let x_pen = CreatePen(
            PS_SOLID,
            (1.25 * scale).round().max(1.0) as i32,
            COLORREF(x_color),
        );
        let old_p = SelectObject(mem, x_pen.into());
        let cx = (card.close_rect.left + card.close_rect.right) / 2;
        let cy = (card.close_rect.top + card.close_rect.bottom) / 2;
        let arm = (4.0 * scale).round().max(3.0) as i32;
        let _ = MoveToEx(mem, cx - arm, cy - arm, None);
        let _ = LineTo(mem, cx + arm + 1, cy + arm + 1);
        let _ = MoveToEx(mem, cx + arm, cy - arm, None);
        let _ = LineTo(mem, cx - arm - 1, cy + arm + 1);
        let _ = SelectObject(mem, old_p);
        let _ = DeleteObject(x_pen.into());
    }

    let _ = SelectObject(mem, old_font);
    let _ = DeleteObject(font.into());

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    let _ = SelectObject(mem, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}

#[tauri::command]
pub async fn dock_preview_show(
    app: AppHandle,
    hwnd: String,
    title: String,
    anchor_x: f64,
    anchor_y: f64,
    windows: Option<Vec<PreviewWindowInput>>,
    force: Option<bool>,
    toggle: Option<bool>,
) -> Result<bool, String> {
    let prefs: DockPrefs = {
        let state = app.state::<AppState>();
        let dock = guard(&state.prefs).dock.clone();
        dock
    };
    let allow = prefs.preview || force.unwrap_or(false);
    if !allow || !SHOWN.load(Ordering::SeqCst) || super::flyout::is_open() {
        hide_now();
        return Ok(false);
    }

    let mut specs = Vec::new();
    if let Some(list) = windows {
        for item in list {
            if specs.len() >= MAX_PREVIEW_CARDS {
                break;
            }
            if let Some(target) = parse_hwnd(&item.hwnd) {
                if unsafe { IsWindow(Some(target)).as_bool() } {
                    let raw = target.0 as isize;
                    if !specs.iter().any(|s: &PreviewTargetSpec| s.target_hwnd == raw) {
                        specs.push(PreviewTargetSpec {
                            target_hwnd: raw,
                            title: item.title,
                            active: item.active,
                        });
                    }
                }
            }
        }
    }
    if specs.is_empty() {
        if let Some(target) = parse_hwnd(&hwnd) {
            if unsafe { IsWindow(Some(target)).as_bool() } {
                specs.push(PreviewTargetSpec {
                    target_hwnd: target.0 as isize,
                    title,
                    active: true,
                });
            }
        }
    }
    if specs.is_empty() {
        hide_now();
        return Ok(false);
    }

    let hwnds: Vec<isize> = specs.iter().map(|s| s.target_hwnd).collect();
    if toggle.unwrap_or(false) && matches_tracked_preview(&hwnds) {
        hide_now();
        return Ok(false);
    }

    let Some(slot) = placed_get(APPS_LABEL) else {
        return Ok(false);
    };
    let scale = if slot.scale.is_finite() {
        slot.scale.max(0.5)
    } else {
        1.0
    };
    let palette = theme_palette(&prefs.theme, prefs.custom_theme.as_ref());
    if ensure_thread().is_some() {
        set_tracked_preview(true, hwnds);
        send_cmd(PreviewCmd::Show {
            windows: specs,
            slot_rect: (slot.rest_x, slot.rest_y, slot.rest_w, slot.rest_h),
            mon_rect: (slot.mon_x, slot.mon_y, slot.mon_w, slot.mon_h),
            edge: edge_from(slot.edge),
            anchor: (anchor_x, anchor_y),
            scale,
            palette,
        });
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
pub async fn dock_preview_hide(delay_ms: Option<u32>) -> Result<(), String> {
    schedule_hide(delay_ms.unwrap_or(0));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_rect_positions_beside_all_edges_and_clamps_to_monitor() {
        let mon = (0, 0, 1920, 1080);
        // Bottom dock: button near left edge should clamp to min_x = 8
        let (x, y, w, h) = preview_rect((400, 1020, 800, 52), mon, 1.0, DockEdge::Bottom, 10.0, 26.0);
        assert_eq!((w, h), (248, 178));
        // cx = 410, x = 410 - 124 = 286, y = 1020 - 10 - 178 = 832
        assert_eq!((x, y), (286, 832));

        // Clamp to left monitor margin when near edge
        let (lx, _, _, _) = preview_rect((8, 1020, 400, 52), mon, 1.0, DockEdge::Bottom, 20.0, 26.0);
        assert_eq!(lx, 8);

        // Top dock
        let (_, ty, _, _) = preview_rect((400, 8, 800, 52), mon, 1.0, DockEdge::Top, 100.0, 26.0);
        assert_eq!(ty, 8 + 52 + 10);

        // Left dock
        let (lx2, ly2, _, _) = preview_rect((8, 200, 52, 600), mon, 1.0, DockEdge::Left, 26.0, 100.0);
        assert_eq!((lx2, ly2), (8 + 52 + 10, 300 - 178 / 2));

        // Right dock
        let (rx, _, _, _) = preview_rect((1860, 200, 52, 600), mon, 1.0, DockEdge::Right, 26.0, 100.0);
        assert_eq!(rx, 1860 - 10 - 248);
    }

    #[test]
    fn fit_thumbnail_rect_preserves_aspect_ratio_for_wide_and_tall_windows() {
        let box_rc = RECT {
            left: 10,
            top: 36,
            right: 238,
            bottom: 168,
        };
        // Wide 1920x1080 -> fits width 228, height = round(228 * 1080 / 1920) = 128
        let wide = fit_thumbnail_rect(1920, 1080, box_rc);
        assert_eq!(wide.right - wide.left, 228);
        assert_eq!(wide.bottom - wide.top, 128);
        assert_eq!(wide.left, 10);
        assert_eq!(wide.top, 36 + (132 - 128) / 2);

        // Tall 400x800 -> fits height 132, width = round(132 * 400 / 800) = 66
        let tall = fit_thumbnail_rect(400, 800, box_rc);
        assert_eq!(tall.bottom - tall.top, 132);
        assert_eq!(tall.right - tall.left, 66);
        assert_eq!(tall.top, 36);
        assert_eq!(tall.left, 10 + (228 - 66) / 2);

        // Zero size falls back to box
        let fallback = fit_thumbnail_rect(0, 0, box_rc);
        assert_eq!(fallback, box_rc);
    }

    #[test]
    fn theme_palette_resolves_builtin_and_custom_themes() {
        assert!(theme_palette("windows", None).is_dark);
        assert!(!theme_palette("windows-light", None).is_dark);
        assert!(theme_palette("lumen", None).is_dark);
        assert!(theme_palette("midnight", None).is_dark);

        let custom = DockThemeColors {
            bg: "#fafafa".into(),
            ink: "#111111".into(),
            surface: "#eeeeee".into(),
            accent: "#0066cc".into(),
        };
        let p = theme_palette("windows", Some(&custom));
        assert!(!p.is_dark);
        assert_eq!(p.bg, rgb(0xFA, 0xFA, 0xFA));
        assert_eq!(p.ink, rgb(0x11, 0x11, 0x11));
    }

    #[test]
    fn preview_strip_rect_grows_for_multiple_cards_and_clamps_to_monitor() {
        let mon = (0, 0, 1920, 1080);
        let (x3, y3, w3, h3) =
            preview_strip_rect((400, 1020, 800, 52), mon, 1.0, DockEdge::Bottom, 400.0, 26.0, 3);
        assert_eq!((w3, h3), (728, 178));
        assert_eq!(x3, 800 - 728 / 2);
        assert_eq!(y3, 1020 - 10 - 178);

        let (x8, _, w8, _) =
            preview_strip_rect((400, 1020, 800, 52), mon, 1.0, DockEdge::Bottom, 400.0, 26.0, 8);
        assert_eq!(w8, 1904);
        assert_eq!(x8, 8);
    }

    #[test]
    fn layout_cards_produces_non_overlapping_card_box_and_close_rects() {
        let rects = layout_cards(3, 728, 178, 1.0);
        assert_eq!(rects.len(), 3);
        for (i, &(card, box_rc, close)) in rects.iter().enumerate() {
            assert!(card.right > card.left);
            assert!(box_rc.left >= card.left && box_rc.right <= card.right);
            assert!(box_rc.top >= card.top && box_rc.bottom <= card.bottom);
            assert!(close.left >= card.left && close.right <= card.right);
            assert!(close.top >= card.top && close.bottom <= box_rc.top);
            if i > 0 {
                assert!(card.left > rects[i - 1].0.right);
            }
        }
    }
}
