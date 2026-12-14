use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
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
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_NULL, PS_SOLID, SRCCOPY,
    TRANSPARENT,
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

use super::icons::{hosted_pid, is_frame_host};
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
const FOOTER_H: f64 = 28.0;
const CARD_H: f64 = 162.0;
const GAP: f64 = 10.0;
const MAX_PREVIEW_CARDS: usize = 8;

const WM_APP_WAKE: u32 = 0x8001;
const WM_MOUSELEAVE: u32 = 0x02A3;
const HIDE_TIMER_ID: usize = 1;
const STATS_TIMER_ID: usize = 2;
const STATS_REFRESH_MS: u32 = 1200;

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
        show_ram: bool,
    },
    ScheduleHide {
        delay_ms: u32,
    },
    HideNow,
    Shutdown,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct CardStats {
    cpu_pct: f32,
    ram_bytes: u64,
    cpu_label: String,
    ram_label: String,
}

struct PreviewCard {
    target_hwnd: isize,
    title: String,
    active: bool,
    stats: CardStats,
    thumb: isize,
    icon_raw: isize,
    icon_owned: bool,
    card_rect: RECT,
    box_rect: RECT,
    thumb_rect: RECT,
    close_rect: RECT,
    footer_rect: RECT,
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
    show_ram: bool,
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
            show_ram: true,
            hovered_card: None,
            hovered_close: None,
            tracking_leave: false,
        }
    }
}

struct ProcessStatsSampler {
    system: System,
    last_refresh: Option<Instant>,
    cpu_count: f32,
}

impl ProcessStatsSampler {
    fn new() -> Self {
        let cpu_count = std::thread::available_parallelism()
            .map(|n| n.get() as f32)
            .unwrap_or(1.0)
            .max(1.0);
        Self {
            system: System::new(),
            last_refresh: None,
            cpu_count,
        }
    }

    fn refresh_if_stale(&mut self, max_age: Duration) {
        let stale = self
            .last_refresh
            .map(|t| t.elapsed() >= max_age)
            .unwrap_or(true);
        if stale {
            let kind = ProcessRefreshKind::nothing()
                .with_memory()
                .with_cpu()
                .with_exe(UpdateKind::OnlyIfNotSet);
            self.system
                .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            self.last_refresh = Some(Instant::now());
        }
    }

    fn measure_window_stats(&self, target: HWND) -> CardStats {
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(target, Some(&mut pid));
        }
        if pid == 0 {
            return CardStats::default();
        }
        let mut target_exe = process_path(pid).unwrap_or_default();
        if is_frame_host(&target_exe) {
            if let Some(child_pid) = hosted_pid(target, pid) {
                pid = child_pid;
                target_exe = process_path(pid).unwrap_or_default();
            }
        }
        let norm_exe = target_exe.trim().to_ascii_lowercase();
        let target_pid = Pid::from_u32(pid);
        let (ram_bytes, raw_cpu) = if !norm_exe.is_empty() && !is_frame_host(&norm_exe) {
            let mut total_mem = 0u64;
            let mut total_cpu = 0.0f32;
            let mut saw_target = false;
            for (proc_pid, proc_info) in self.system.processes() {
                let matches_exe = proc_info
                    .exe()
                    .map(|p| p.to_string_lossy().trim().to_ascii_lowercase() == norm_exe)
                    .unwrap_or(false);
                if matches_exe {
                    total_mem = total_mem.saturating_add(proc_info.memory());
                    total_cpu += proc_info.cpu_usage();
                    if *proc_pid == target_pid {
                        saw_target = true;
                    }
                }
            }
            if !saw_target {
                if let Some(proc_info) = self.system.process(target_pid) {
                    total_mem = total_mem.saturating_add(proc_info.memory());
                    total_cpu += proc_info.cpu_usage();
                }
            }
            if total_mem > 0 || total_cpu > 0.0 {
                (total_mem, total_cpu)
            } else {
                self.system
                    .process(target_pid)
                    .map(|p| (p.memory(), p.cpu_usage()))
                    .unwrap_or((0, 0.0))
            }
        } else {
            self.system
                .process(target_pid)
                .map(|p| (p.memory(), p.cpu_usage()))
                .unwrap_or((0, 0.0))
        };

        let cpu_pct = if raw_cpu.is_finite() {
            (raw_cpu / self.cpu_count).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let ram_label = format_ram_bytes(ram_bytes);
        let cpu_label = if ram_bytes > 0 || cpu_pct > 0.0 {
            format_cpu_pct(cpu_pct)
        } else {
            String::new()
        };
        CardStats {
            cpu_pct,
            ram_bytes,
            cpu_label,
            ram_label,
        }
    }
}

fn stats_sampler_cell() -> &'static Mutex<ProcessStatsSampler> {
    static CELL: OnceLock<Mutex<ProcessStatsSampler>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(ProcessStatsSampler::new()))
}

pub(crate) fn format_cpu_pct(pct: f32) -> String {
    let clamped = if pct.is_finite() {
        pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    if clamped < 0.05 {
        return "0%".into();
    }
    if clamped < 10.0 {
        return format!("{clamped:.1}%");
    }
    format!("{}%", clamped.round() as u32)
}

pub(crate) fn format_ram_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes < 1024 * 1024 {
        let kb = ((bytes as f64) / KIB).round().max(1.0) as u64;
        return format!("{kb} КБ");
    }
    let mb = (bytes as f64) / MIB;
    if mb.round() < 1024.0 {
        return format!("{} МБ", mb.round().max(1.0) as u64);
    }
    let gb = (bytes as f64) / GIB;
    format!("{gb:.1} ГБ")
}

fn measure_cards_stats(hwnds: &[isize], max_age: Duration) -> Vec<CardStats> {
    let mut sampler = stats_sampler_cell()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    sampler.refresh_if_stale(max_age);
    hwnds
        .iter()
        .map(|&raw| {
            if raw == 0 {
                CardStats::default()
            } else {
                sampler.measure_window_stats(as_hwnd(raw))
            }
        })
        .collect()
}

fn prime_stats_sampler() {
    let mut sampler = stats_sampler_cell()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    sampler.refresh_if_stale(Duration::from_millis(0));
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

fn blend_color(base: u32, accent: u32, weight: f32) -> u32 {
    let w = weight.clamp(0.0, 1.0);
    let inv = 1.0 - w;
    let r = (f32::from((base & 0xFF) as u8) * inv + f32::from((accent & 0xFF) as u8) * w)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (f32::from(((base >> 8) & 0xFF) as u8) * inv
        + f32::from(((accent >> 8) & 0xFF) as u8) * w)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = (f32::from(((base >> 16) & 0xFF) as u8) * inv
        + f32::from(((accent >> 16) & 0xFF) as u8) * w)
        .round()
        .clamp(0.0, 255.0) as u8;
    rgb(r, g, b)
}

pub(crate) fn cpu_accent_color(cpu_pct: f32) -> u32 {
    if cpu_pct >= 50.0 {
        rgb(0xF4, 0x3F, 0x5E)
    } else if cpu_pct >= 15.0 {
        rgb(0xF5, 0x9E, 0x0B)
    } else {
        rgb(0x22, 0xD3, 0xEE)
    }
}

pub(crate) fn ram_accent_color(ram_bytes: u64) -> u32 {
    const GIB: u64 = 1024 * 1024 * 1024;
    if ram_bytes >= 3 * GIB {
        rgb(0xF4, 0x3F, 0x5E)
    } else if ram_bytes >= GIB {
        rgb(0xF5, 0x9E, 0x0B)
    } else {
        rgb(0xA7, 0x8B, 0xFA)
    }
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

pub(crate) fn preview_strip_rect_ex(
    slot_rect: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    anchor_x: f64,
    anchor_y: f64,
    count: usize,
    show_ram: bool,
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
    let extra_h = if show_ram { FOOTER_H } else { 0.0 };
    let natural_h = OUTER_PAD * 2.0 + CARD_H + extra_h;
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
pub(crate) fn preview_strip_rect(
    slot_rect: (i32, i32, i32, i32),
    mon: (i32, i32, i32, i32),
    scale: f64,
    edge: DockEdge,
    anchor_x: f64,
    anchor_y: f64,
    count: usize,
) -> (i32, i32, i32, i32) {
    preview_strip_rect_ex(slot_rect, mon, scale, edge, anchor_x, anchor_y, count, false)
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
    preview_strip_rect_ex(slot_rect, mon, scale, edge, anchor_x, anchor_y, 1, false)
}

pub(crate) fn layout_cards_ex(
    count: usize,
    total_w: i32,
    total_h: i32,
    scale: f64,
    show_ram: bool,
) -> Vec<(RECT, RECT, RECT, RECT)> {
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
    let footer_h = if show_ram {
        (FOOTER_H * scale).round() as i32
    } else {
        0
    };
    let close_sz = (22.0 * scale).round() as i32;
    let count_i = count as i32;
    let avail_w = (total_w - outer * 2 - gap * (count_i - 1)).max(count_i);
    let base_w = avail_w / count_i;
    let extra = avail_w % count_i;
    let card_top = outer;
    let card_bottom = (total_h - outer).max(card_top + header_h + footer_h + in_pad + 2);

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
        let box_bottom = (card_rect.bottom - in_pad - footer_h).max(card_rect.top + header_h + 1);
        let box_rect = RECT {
            left: card_rect.left + in_pad,
            top: card_rect.top + header_h,
            right: (card_rect.right - in_pad).max(card_rect.left + in_pad + 1),
            bottom: box_bottom,
        };
        let footer_rect = if footer_h > 0 {
            RECT {
                left: card_rect.left + in_pad,
                top: box_bottom + (4.0 * scale).round() as i32,
                right: (card_rect.right - in_pad).max(card_rect.left + in_pad + 1),
                bottom: card_rect.bottom - (2.0 * scale).round() as i32,
            }
        } else {
            RECT::default()
        };
        out.push((card_rect, box_rect, close_rect, footer_rect));
        x += cw + gap;
    }
    out
}

#[cfg(test)]
pub(crate) fn layout_cards(
    count: usize,
    total_w: i32,
    total_h: i32,
    scale: f64,
) -> Vec<(RECT, RECT, RECT)> {
    layout_cards_ex(count, total_w, total_h, scale, false)
        .into_iter()
        .map(|(card, box_rc, close, _)| (card, box_rc, close))
        .collect()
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
        prime_stats_sampler();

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
                show_ram,
            } => handle_show(
                windows, slot_rect, mon_rect, edge, anchor, scale, palette, show_ram,
            ),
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
        let _ = KillTimer(Some(hwnd), STATS_TIMER_ID);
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
    show_ram: bool,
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

    let card_stats: Vec<CardStats> = if show_ram {
        let target_hwnds: Vec<isize> = live_specs.iter().map(|s| s.target_hwnd).collect();
        measure_cards_stats(&target_hwnds, Duration::from_millis(250))
    } else {
        vec![CardStats::default(); live_specs.len()]
    };

    let (x, y, w, h) = preview_strip_rect_ex(
        slot_rect,
        mon_rect,
        scale,
        edge,
        anchor.0,
        anchor.1,
        live_specs.len(),
        show_ram,
    );
    let rects = layout_cards_ex(live_specs.len(), w, h, scale, show_ram);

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
        st.show_ram = show_ram;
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
    for ((spec, stats), (card_rect, box_rect, close_rect, footer_rect)) in live_specs
        .iter()
        .zip(card_stats)
        .zip(rects)
    {
        let reused = recycled
            .iter()
            .position(|c| c.target_hwnd == spec.target_hwnd)
            .map(|idx| recycled.swap_remove(idx));
        let mut card = match reused {
            Some(mut c) => {
                c.title = spec.title.clone();
                c.active = spec.active;
                c.stats = stats;
                c.card_rect = card_rect;
                c.box_rect = box_rect;
                c.close_rect = close_rect;
                c.footer_rect = footer_rect;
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
                    stats,
                    thumb,
                    icon_raw: icon.0 as isize,
                    icon_owned: owned,
                    card_rect,
                    box_rect,
                    thumb_rect: box_rect,
                    close_rect,
                    footer_rect,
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

    if show_ram {
        let _ = SetTimer(Some(hwnd), STATS_TIMER_ID, STATS_REFRESH_MS, None);
    } else {
        let _ = KillTimer(Some(hwnd), STATS_TIMER_ID);
    }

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
            let show_ram = st.show_ram;
            let (x, y, w, h) = preview_strip_rect_ex(
                st.slot_rect,
                st.mon_rect,
                st.scale,
                st.edge,
                st.anchor.0,
                st.anchor.1,
                count,
                show_ram,
            );
            let rects = layout_cards_ex(count, w, h, st.scale, show_ram);
            for (card, (card_rect, box_rect, close_rect, footer_rect)) in
                st.cards.iter_mut().zip(rects)
            {
                card.card_rect = card_rect;
                card.box_rect = box_rect;
                card.close_rect = close_rect;
                card.footer_rect = footer_rect;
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
            } else if wparam.0 == STATS_TIMER_ID {
                let target_hwnds: Vec<isize> = {
                    let st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
                    if st.show_ram && PREVIEW_VISIBLE.load(Ordering::SeqCst) {
                        st.cards.iter().map(|c| c.target_hwnd).collect()
                    } else {
                        Vec::new()
                    }
                };
                if target_hwnds.is_empty() {
                    let _ = KillTimer(Some(hwnd), STATS_TIMER_ID);
                } else {
                    let next_stats =
                        measure_cards_stats(&target_hwnds, Duration::from_millis(700));
                    let mut changed = false;
                    {
                        let mut st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
                        for (card, next) in st.cards.iter_mut().zip(next_stats) {
                            if card.stats.cpu_label != next.cpu_label
                                || card.stats.ram_label != next.ram_label
                                || cpu_accent_color(card.stats.cpu_pct)
                                    != cpu_accent_color(next.cpu_pct)
                                || ram_accent_color(card.stats.ram_bytes)
                                    != ram_accent_color(next.ram_bytes)
                            {
                                card.stats = next;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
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

unsafe fn draw_metric_pill(
    mem: windows::Win32::Graphics::Gdi::HDC,
    rc: RECT,
    label: &str,
    value: &str,
    accent: u32,
    palette: PreviewPalette,
    scale: f64,
    label_font: windows::Win32::Graphics::Gdi::HFONT,
    val_font: windows::Win32::Graphics::Gdi::HFONT,
) {
    let pw = rc.right - rc.left;
    let ph = rc.bottom - rc.top;
    if pw < 16 || ph < 10 || value.is_empty() {
        return;
    }

    let fill_col = blend_color(palette.well, accent, if palette.is_dark { 0.09 } else { 0.11 });
    let border_col = blend_color(
        palette.border,
        accent,
        if palette.is_dark { 0.28 } else { 0.34 },
    );
    let label_col = if palette.is_dark {
        shift_color(palette.ink, -88)
    } else {
        shift_color(palette.ink, 78)
    };

    let pill_rad = (6.0 * scale).round() as i32;
    let brush = CreateSolidBrush(COLORREF(fill_col));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(border_col));
    let old_b = SelectObject(mem, brush.into());
    let old_p = SelectObject(mem, pen.into());
    let _ = RoundRect(mem, rc.left, rc.top, rc.right, rc.bottom, pill_rad, pill_rad);
    let _ = SelectObject(mem, old_b);
    let _ = SelectObject(mem, old_p);
    let _ = DeleteObject(brush.into());
    let _ = DeleteObject(pen.into());

    // Crisp vertical accent bar on the left side of the pill
    let bar_w = (2.5 * scale).round().max(2.0) as i32;
    let bar_h = (10.0 * scale).round().max(6.0).min((ph - 6).max(4) as f64) as i32;
    let bar_x = rc.left + (6.0 * scale).round() as i32;
    let bar_y = rc.top + (ph - bar_h) / 2;
    let bar_brush = CreateSolidBrush(COLORREF(accent));
    let null_pen = CreatePen(PS_NULL, 0, COLORREF(0));
    let old_b2 = SelectObject(mem, bar_brush.into());
    let old_p2 = SelectObject(mem, null_pen.into());
    let _ = RoundRect(
        mem,
        bar_x,
        bar_y,
        bar_x + bar_w + 1,
        bar_y + bar_h + 1,
        bar_w,
        bar_w,
    );
    let _ = SelectObject(mem, old_b2);
    let _ = SelectObject(mem, old_p2);
    let _ = DeleteObject(bar_brush.into());
    let _ = DeleteObject(null_pen.into());

    let pad_x = (6.0 * scale).round() as i32;
    let text_left = bar_x + bar_w + (5.0 * scale).round() as i32;
    let text_right = (rc.right - pad_x).max(text_left + 1);
    let show_label = pw >= (84.0 * scale).round() as i32 && !label.is_empty();

    if show_label {
        let prev_f = SelectObject(mem, label_font.into());
        let _ = SetTextColor(mem, COLORREF(label_col));
        let mut label_rc = RECT {
            left: text_left,
            top: rc.top,
            right: text_right,
            bottom: rc.bottom,
        };
        let mut label_wide: Vec<u16> = label.encode_utf16().collect();
        let _ = DrawTextW(
            mem,
            &mut label_wide,
            &mut label_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let _ = SelectObject(mem, prev_f);
    }

    let prev_f = SelectObject(mem, val_font.into());
    let _ = SetTextColor(mem, COLORREF(palette.ink));
    let mut val_rc = RECT {
        left: text_left,
        top: rc.top,
        right: text_right,
        bottom: rc.bottom,
    };
    let mut val_wide: Vec<u16> = value.encode_utf16().collect();
    let _ = DrawTextW(
        mem,
        &mut val_wide,
        &mut val_rc,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    let _ = SelectObject(mem, prev_f);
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
        stats: CardStats,
        icon_raw: isize,
        card_rect: RECT,
        thumb_rect: RECT,
        close_rect: RECT,
        footer_rect: RECT,
    }

    let (cards, scale, palette, show_ram, hovered_card, hovered_close) = {
        let st = state_cell().lock().unwrap_or_else(|err| err.into_inner());
        let cards: Vec<CardDraw> = st
            .cards
            .iter()
            .map(|c| CardDraw {
                title: c.title.clone(),
                active: c.active,
                stats: c.stats.clone(),
                icon_raw: c.icon_raw,
                card_rect: c.card_rect,
                thumb_rect: c.thumb_rect,
                close_rect: c.close_rect,
                footer_rect: c.footer_rect,
            })
            .collect();
        (
            cards,
            st.scale,
            st.palette,
            st.show_ram,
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
    let pill_label_h = -((10.5 * scale).round() as i32);
    let pill_label_font = CreateFontW(
        pill_label_h,
        0,
        0,
        0,
        500,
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
    let pill_val_h = -((11.0 * scale).round() as i32);
    let pill_val_font = CreateFontW(
        pill_val_h,
        0,
        0,
        0,
        600,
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

        if show_ram
            && (!card.stats.cpu_label.is_empty() || !card.stats.ram_label.is_empty())
            && card.footer_rect.right > card.footer_rect.left
            && card.footer_rect.bottom > card.footer_rect.top
        {
            let pill_gap = (6.0 * scale).round() as i32;
            let total_w = card.footer_rect.right - card.footer_rect.left;
            let cpu_w = ((total_w - pill_gap) as f64 * 0.45).round() as i32;
            let cpu_rc = RECT {
                left: card.footer_rect.left,
                top: card.footer_rect.top,
                right: (card.footer_rect.left + cpu_w).min(card.footer_rect.right),
                bottom: card.footer_rect.bottom,
            };
            let ram_rc = RECT {
                left: (cpu_rc.right + pill_gap).min(card.footer_rect.right),
                top: card.footer_rect.top,
                right: card.footer_rect.right,
                bottom: card.footer_rect.bottom,
            };
            draw_metric_pill(
                mem,
                cpu_rc,
                "CPU",
                &card.stats.cpu_label,
                cpu_accent_color(card.stats.cpu_pct),
                palette,
                scale,
                pill_label_font,
                pill_val_font,
            );
            draw_metric_pill(
                mem,
                ram_rc,
                "ОЗУ",
                &card.stats.ram_label,
                ram_accent_color(card.stats.ram_bytes),
                palette,
                scale,
                pill_label_font,
                pill_val_font,
            );
        }
    }

    let _ = SelectObject(mem, old_font);
    let _ = DeleteObject(font.into());
    let _ = DeleteObject(pill_label_font.into());
    let _ = DeleteObject(pill_val_font.into());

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
            show_ram: prefs.preview_ram,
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

    #[test]
    fn format_ram_bytes_formats_kb_mb_and_gb_cleanly() {
        assert_eq!(format_ram_bytes(0), "");
        assert_eq!(format_ram_bytes(512 * 1024), "512 КБ");
        assert_eq!(format_ram_bytes(128 * 1024 * 1024), "128 МБ");
        assert_eq!(format_ram_bytes(1023 * 1024 * 1024), "1023 МБ");
        assert_eq!(format_ram_bytes(1024 * 1024 * 1024), "1.0 ГБ");
        assert_eq!(format_ram_bytes(1536 * 1024 * 1024), "1.5 ГБ");
    }

    #[test]
    fn format_cpu_pct_and_accent_thresholds_work_as_expected() {
        assert_eq!(format_cpu_pct(0.0), "0%");
        assert_eq!(format_cpu_pct(0.02), "0%");
        assert_eq!(format_cpu_pct(4.24), "4.2%");
        assert_eq!(format_cpu_pct(14.6), "15%");
        assert_eq!(format_cpu_pct(150.0), "100%");
        assert_eq!(format_cpu_pct(f32::NAN), "0%");

        assert_eq!(cpu_accent_color(5.0), rgb(0x22, 0xD3, 0xEE));
        assert_eq!(cpu_accent_color(25.0), rgb(0xF5, 0x9E, 0x0B));
        assert_eq!(cpu_accent_color(60.0), rgb(0xF4, 0x3F, 0x5E));

        let gib = 1024 * 1024 * 1024;
        assert_eq!(ram_accent_color(400 * 1024 * 1024), rgb(0xA7, 0x8B, 0xFA));
        assert_eq!(ram_accent_color(2 * gib), rgb(0xF5, 0x9E, 0x0B));
        assert_eq!(ram_accent_color(4 * gib), rgb(0xF4, 0x3F, 0x5E));
    }

    #[test]
    fn preview_strip_and_layout_reserve_footer_when_show_ram_enabled() {
        let mon = (0, 0, 1920, 1080);
        let (_, _, w_off, h_off) = preview_strip_rect_ex(
            (400, 1020, 800, 52),
            mon,
            1.0,
            DockEdge::Bottom,
            100.0,
            26.0,
            1,
            false,
        );
        let (_, _, w_on, h_on) = preview_strip_rect_ex(
            (400, 1020, 800, 52),
            mon,
            1.0,
            DockEdge::Bottom,
            100.0,
            26.0,
            1,
            true,
        );
        assert_eq!(w_off, w_on);
        assert_eq!(h_on, h_off + FOOTER_H as i32);

        let rects = layout_cards_ex(2, 488, h_on, 1.0, true);
        assert_eq!(rects.len(), 2);
        for &(card, box_rc, _close, footer) in &rects {
            assert!(footer.bottom > footer.top);
            assert!(footer.top >= box_rc.bottom);
            assert!(footer.bottom <= card.bottom);
        }
    }
}
