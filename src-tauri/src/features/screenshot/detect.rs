use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongPtrW,
    GetWindowRect, IsIconic, IsWindowVisible, GWL_EXSTYLE, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
    LWA_ALPHA, LWA_COLORKEY, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectTarget {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub kind: String,
    pub z_index: u32,
}

#[derive(Clone, Copy)]
struct WindowInfo {
    hwnd: HWND,
    z_index: u32,
    screen_rect: RectI,
    local_rect: RectI,
}

#[derive(Clone, Copy)]
pub struct WindowSnapshot {
    hwnd_raw: isize,
    z_index: u32,
    screen_rect: RectI,
    local_rect: RectI,
}

pub struct FastDetectResult {
    pub targets: Vec<DetectTarget>,
    pub bounds: RectI,
    pub windows: Vec<WindowSnapshot>,
}

const MAX_CHILDREN_PER_WIN: usize = 32;
const CHILD_WINDOW_LIMIT: usize = 10;
const UIA_BUDGET_MS: u64 = 75;
const UIA_MAX_DEPTH: u32 = 5;
const UIA_MAX_VISITED_PER_WIN: usize = 120;
const UIA_MAX_CHILDREN_PER_NODE: usize = 24;
const MAX_TOTAL_TARGETS: usize = 320;

pub fn clip_rect(rect: RectI, bounds: RectI) -> Option<RectI> {
    let left = rect.x.max(bounds.x);
    let top = rect.y.max(bounds.y);
    let right = rect.x.saturating_add(rect.width).min(bounds.x.saturating_add(bounds.width));
    let bottom = rect.y.saturating_add(rect.height).min(bounds.y.saturating_add(bounds.height));
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(RectI {
        x: left - bounds.x,
        y: top - bounds.y,
        width,
        height,
    })
}

pub fn is_occluded(rect: RectI, earlier: &[RectI]) -> bool {
    let r_right = rect.x.saturating_add(rect.width);
    let r_bottom = rect.y.saturating_add(rect.height);
    earlier.iter().any(|front| {
        let f_right = front.x.saturating_add(front.width);
        let f_bottom = front.y.saturating_add(front.height);
        rect.x >= front.x && rect.y >= front.y && r_right <= f_right && r_bottom <= f_bottom
    })
}

fn near_same(a: &DetectTarget, b: &DetectTarget, tol: i32) -> bool {
    (a.x - b.x).abs() <= tol
        && (a.y - b.y).abs() <= tol
        && (a.width - b.width).abs() <= tol
        && (a.height - b.height).abs() <= tol
}

pub fn dedup_targets(mut targets: Vec<DetectTarget>) -> Vec<DetectTarget> {
    // Reserve room for every window before adding optional blocks.
    targets.sort_by_key(|target| {
        (
            target.kind != "window",
            target.z_index,
            i64::from(target.width) * i64::from(target.height),
        )
    });

    let mut out: Vec<DetectTarget> = Vec::with_capacity(targets.len().min(MAX_TOTAL_TARGETS));
    for item in targets {
        if out.len() >= MAX_TOTAL_TARGETS && item.kind != "window" {
            break;
        }
        if out
            .iter()
            .any(|existing| existing.z_index == item.z_index && near_same(existing, &item, 4))
        {
            continue;
        }
        out.push(item);
    }
    out
}

fn rect_to_i(r: RECT) -> RectI {
    RectI {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

fn window_visual_rect(hwnd: HWND) -> Option<RectI> {
    let mut rect = RECT::default();
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if dwm_ok && rect.right > rect.left && rect.bottom > rect.top {
        return Some(rect_to_i(rect));
    }
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    let out = rect_to_i(rect);
    (out.width > 0 && out.height > 0).then_some(out)
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok();
    ok && cloaked != 0
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn should_skip_class(class: &str) -> bool {
    matches!(
        class,
        "Progman" | "WorkerW" | "EdgeUiInputTopWndClass" | "Shell_Dim"
    )
}

struct EnumWindowsCtx<'a> {
    bounds: RectI,
    skip_hwnds: &'a [isize],
    windows: Vec<WindowInfo>,
    occluders: Vec<RectI>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumWindowsCtx<'_>);
    let raw = hwnd.0 as isize;
    if ctx.skip_hwnds.contains(&raw) {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    if is_cloaked(hwnd) {
        return BOOL(1);
    }
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let opaque = if (ex & WS_EX_LAYERED.0) != 0 {
        if (ex & WS_EX_TRANSPARENT.0) != 0 {
            return BOOL(1);
        }
        let mut alpha = 255;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
        let known =
            GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_ok();
        let uses_alpha = (flags.0 & LWA_ALPHA.0) != 0;
        if known && uses_alpha && alpha == 0 {
            return BOOL(1);
        }
        known && (!uses_alpha || alpha == 255) && (flags.0 & LWA_COLORKEY.0) == 0
    } else {
        true
    };
    let class = window_class(hwnd);
    if should_skip_class(&class) {
        return BOOL(1);
    }
    let Some(screen_rect) = window_visual_rect(hwnd) else {
        return BOOL(1);
    };
    let Some(local_rect) = clip_rect(screen_rect, ctx.bounds) else {
        return BOOL(1);
    };
    if local_rect.width < 16 || local_rect.height < 16 {
        return BOOL(1);
    }
    if is_occluded(local_rect, &ctx.occluders) {
        return BOOL(1);
    }
    let z_index = ctx.windows.len() as u32;
    if opaque {
        ctx.occluders.push(local_rect);
    }
    ctx.windows.push(WindowInfo {
        hwnd,
        z_index,
        screen_rect,
        local_rect,
    });
    BOOL(1)
}

struct EnumChildCtx {
    bounds: RectI,
    parent_local: RectI,
    z_index: u32,
    out: Vec<DetectTarget>,
}

unsafe extern "system" fn enum_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumChildCtx);
    if ctx.out.len() >= MAX_CHILDREN_PER_WIN {
        return BOOL(0);
    }
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL(1);
    }
    let Some(local) = clip_rect(rect_to_i(rect), ctx.bounds) else {
        return BOOL(1);
    };
    let Some(clipped) = clip_into_parent(local, ctx.parent_local) else {
        return BOOL(1);
    };
    if clipped.width < 16 || clipped.height < 16 {
        return BOOL(1);
    }
    if (clipped.width - ctx.parent_local.width).abs() <= 6
        && (clipped.height - ctx.parent_local.height).abs() <= 6
    {
        return BOOL(1);
    }
    ctx.out.push(DetectTarget {
        x: clipped.x,
        y: clipped.y,
        width: clipped.width,
        height: clipped.height,
        kind: "block".into(),
        z_index: ctx.z_index,
    });
    BOOL(1)
}

fn clip_into_parent(child: RectI, parent: RectI) -> Option<RectI> {
    let left = child.x.max(parent.x);
    let top = child.y.max(parent.y);
    let right = child
        .x
        .saturating_add(child.width)
        .min(parent.x.saturating_add(parent.width));
    let bottom = child
        .y
        .saturating_add(child.height)
        .min(parent.y.saturating_add(parent.height));
    let width = right - left;
    let height = bottom - top;
    (width > 0 && height > 0).then_some(RectI {
        x: left,
        y: top,
        width,
        height,
    })
}

fn contains_point(rect: RectI, px: i32, py: i32) -> bool {
    px >= rect.x
        && py >= rect.y
        && px < rect.x.saturating_add(rect.width)
        && py < rect.y.saturating_add(rect.height)
}

fn collect_uia_blocks(
    windows: &[WindowInfo],
    bounds: RectI,
    cursor_x: i32,
    cursor_y: i32,
    out: &mut Vec<DetectTarget>,
) {
    if windows.is_empty() {
        return;
    }
    let started = Instant::now();
    let budget = Duration::from_millis(UIA_BUDGET_MS);

    let mut order: Vec<&WindowInfo> = Vec::new();
    if let Some(under_cursor) = windows
        .iter()
        .find(|w| contains_point(w.screen_rect, cursor_x, cursor_y))
    {
        order.push(under_cursor);
    }
    for win in windows {
        if order.len() >= 4 {
            break;
        }
        if order.iter().any(|added| added.hwnd == win.hwnd) {
            continue;
        }
        order.push(win);
    }

    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let com_init = com_hr.is_ok();
        let uia_res = (|| -> Option<()> {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let walker: IUIAutomationTreeWalker = uia.ControlViewWalker().ok()?;

            for win in order {
                if started.elapsed() >= budget {
                    break;
                }
                let Ok(root) = uia.ElementFromHandle(win.hwnd) else {
                    continue;
                };
                let mut queue: VecDeque<(IUIAutomationElement, u32)> = VecDeque::new();
                queue.push_back((root, 0));
                let mut visited = 0usize;

                while let Some((node, depth)) = queue.pop_front() {
                    if started.elapsed() >= budget || visited >= UIA_MAX_VISITED_PER_WIN {
                        break;
                    }
                    visited += 1;

                    let Ok(mut child) = walker.GetFirstChildElement(&node) else {
                        continue;
                    };
                    let mut sibling_count = 0usize;
                    while sibling_count < UIA_MAX_CHILDREN_PER_NODE {
                        if started.elapsed() >= budget || visited >= UIA_MAX_VISITED_PER_WIN {
                            break;
                        }
                        sibling_count += 1;
                        if let Ok(raw_rect) = child.CurrentBoundingRectangle() {
                            if let Some(local) = clip_rect(rect_to_i(raw_rect), bounds) {
                                if let Some(clipped) = clip_into_parent(local, win.local_rect) {
                                    if clipped.width >= 20 && clipped.height >= 20 {
                                        let same_as_parent = clipped.width
                                            >= win.local_rect.width - 6
                                            && clipped.height >= win.local_rect.height - 6;
                                        if !same_as_parent {
                                            out.push(DetectTarget {
                                                x: clipped.x,
                                                y: clipped.y,
                                                width: clipped.width,
                                                height: clipped.height,
                                                kind: "block".into(),
                                                z_index: win.z_index,
                                            });
                                        }
                                        if depth + 1 < UIA_MAX_DEPTH
                                            && clipped.width >= 64
                                            && clipped.height >= 48
                                        {
                                            queue.push_back((child.clone(), depth + 1));
                                        }
                                    }
                                }
                            }
                        }
                        match walker.GetNextSiblingElement(&child) {
                            Ok(next) => child = next,
                            Err(_) => break,
                        }
                    }
                }
            }
            Some(())
        })();
        let _ = uia_res;
        if com_init {
            CoUninitialize();
        }
    }
}

pub fn collect_fast_targets(
    origin_x: i32,
    origin_y: i32,
    cap_w: i32,
    cap_h: i32,
    skip_hwnds: &[isize],
) -> FastDetectResult {
    let bounds = RectI {
        x: origin_x,
        y: origin_y,
        width: cap_w,
        height: cap_h,
    };
    if cap_w <= 0 || cap_h <= 0 {
        return FastDetectResult {
            targets: Vec::new(),
            bounds,
            windows: Vec::new(),
        };
    }
    let mut enum_ctx = EnumWindowsCtx {
        bounds,
        skip_hwnds,
        windows: Vec::new(),
        occluders: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            LPARAM((&mut enum_ctx as *mut EnumWindowsCtx<'_>) as isize),
        );
    }

    let mut targets: Vec<DetectTarget> = enum_ctx
        .windows
        .iter()
        .map(|w| DetectTarget {
            x: w.local_rect.x,
            y: w.local_rect.y,
            width: w.local_rect.width,
            height: w.local_rect.height,
            kind: "window".into(),
            z_index: w.z_index,
        })
        .collect();

    for win in enum_ctx.windows.iter().take(CHILD_WINDOW_LIMIT) {
        let mut child_ctx = EnumChildCtx {
            bounds,
            parent_local: win.local_rect,
            z_index: win.z_index,
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumChildWindows(
                Some(win.hwnd),
                Some(enum_child_proc),
                LPARAM((&mut child_ctx as *mut EnumChildCtx) as isize),
            );
        }
        targets.extend(child_ctx.out);
    }

    let windows = enum_ctx
        .windows
        .into_iter()
        .map(|w| WindowSnapshot {
            hwnd_raw: w.hwnd.0 as isize,
            z_index: w.z_index,
            screen_rect: w.screen_rect,
            local_rect: w.local_rect,
        })
        .collect();

    FastDetectResult {
        targets: dedup_targets(targets),
        bounds,
        windows,
    }
}

pub fn collect_uia_targets(
    fast: FastDetectResult,
    cursor_x: i32,
    cursor_y: i32,
) -> Vec<DetectTarget> {
    if fast.windows.is_empty() {
        return fast.targets;
    }
    let windows: Vec<WindowInfo> = fast
        .windows
        .into_iter()
        .map(|w| WindowInfo {
            hwnd: HWND(w.hwnd_raw as *mut std::ffi::c_void),
            z_index: w.z_index,
            screen_rect: w.screen_rect,
            local_rect: w.local_rect,
        })
        .collect();
    let mut targets = fast.targets;
    collect_uia_blocks(&windows, fast.bounds, cursor_x, cursor_y, &mut targets);
    dedup_targets(targets)
}

#[allow(dead_code)]
pub fn collect_targets(
    origin_x: i32,
    origin_y: i32,
    cap_w: i32,
    cap_h: i32,
    skip_hwnds: &[isize],
    cursor_x: i32,
    cursor_y: i32,
) -> Vec<DetectTarget> {
    let fast = collect_fast_targets(origin_x, origin_y, cap_w, cap_h, skip_hwnds);
    collect_uia_targets(fast, cursor_x, cursor_y)
}

#[cfg(test)]
mod tests {
    use super::{clip_rect, dedup_targets, is_occluded, DetectTarget, RectI};

    #[test]
    fn clip_rect_translates_and_clips_to_capture_bounds() {
        let bounds = RectI {
            x: 100,
            y: 50,
            width: 1920,
            height: 1080,
        };
        let clipped = clip_rect(
            RectI {
                x: 60,
                y: 20,
                width: 400,
                height: 300,
            },
            bounds,
        )
        .expect("clipped");
        assert_eq!(
            clipped,
            RectI {
                x: 0,
                y: 0,
                width: 360,
                height: 270,
            }
        );

        assert!(clip_rect(
            RectI {
                x: 2100,
                y: 50,
                width: 100,
                height: 100,
            },
            bounds
        )
        .is_none());
    }

    #[test]
    fn occlusion_detects_fully_covered_windows_only() {
        let front = [RectI {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        }];
        assert!(is_occluded(
            RectI {
                x: 150,
                y: 150,
                width: 400,
                height: 300,
            },
            &front
        ));
        assert!(!is_occluded(
            RectI {
                x: 50,
                y: 150,
                width: 400,
                height: 300,
            },
            &front
        ));
    }

    #[test]
    fn dedup_preserves_window_over_block_within_tolerance() {
        let targets = vec![
            DetectTarget {
                x: 10,
                y: 20,
                width: 400,
                height: 300,
                kind: "block".into(),
                z_index: 0,
            },
            DetectTarget {
                x: 12,
                y: 21,
                width: 398,
                height: 299,
                kind: "window".into(),
                z_index: 0,
            },
            DetectTarget {
                x: 12,
                y: 21,
                width: 398,
                height: 299,
                kind: "block".into(),
                z_index: 1,
            },
        ];
        let deduped = dedup_targets(targets);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].kind, "window");
        assert_eq!(deduped[0].z_index, 0);
        assert_eq!(deduped[1].z_index, 1);
    }

    #[test]
    fn window_targets_survive_the_block_budget() {
        let mut targets: Vec<_> = (0..super::MAX_TOTAL_TARGETS as i32)
            .map(|x| DetectTarget {
                x: x * 10,
                y: 0,
                width: 20,
                height: 20,
                kind: "block".into(),
                z_index: 0,
            })
            .collect();
        targets.push(DetectTarget {
            x: 500,
            y: 500,
            width: 400,
            height: 300,
            kind: "window".into(),
            z_index: 1,
        });
        let deduped = dedup_targets(targets);
        assert_eq!(deduped.len(), super::MAX_TOTAL_TARGETS);
        assert!(deduped.iter().any(|target| target.kind == "window"));
    }
}
