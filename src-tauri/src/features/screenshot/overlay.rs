//! Нативный GPU-оверлей скриншота (DirectComposition + Direct2D + DirectWrite).
//!
//! Одно полноэкранное окно `Lumen.NativeScreenshotOverlay` рисует сразу замороженный кадр,
//! затемнение, smart-выделение (окна/блоки/экран), аннотации (ручка, прямоугольник, эллипс, стрелка, блюр)
//! и плавающий тулбар — без WebView2, без GDI-бэкдропа и без base64 PNG IPC.

mod paint;

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use tauri::AppHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, CreateWindowExW, DefWindowProcW,
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, LoadCursorW,
    RegisterClassW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, ASFW_ANY, HWND_TOPMOST, IDC_ARROW,
    IDC_CROSS, IDC_HAND, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_CAPTURECHANGED,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_SETCURSOR, WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::detect::DetectTarget;
use crate::core::debug;
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime;

use paint::{
    blur_region_bgra, build_toolbar_layout, paint, Annotation, Hit, PaintState, PxRect, SizePreset,
    ToolKind, ToolbarLayout, COLOR_PALETTE,
};

pub use paint::{rasterize_annotations_bgra, ExportAnnotation};

const CLASS_NAME: PCWSTR = w!("Lumen.NativeScreenshotOverlay");

static CLASS_REGISTERED: OnceLock<bool> = OnceLock::new();
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static STATE: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
}

pub struct OpenSession {
    pub app: AppHandle,
    pub seq: u64,
    pub started_at: Instant,
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub bgra: Arc<Vec<u8>>,
    pub targets: Vec<DetectTarget>,
}

enum DragMode {
    Select { start_x: f32, start_y: f32, moved: bool },
    Draw { tool: ToolKind, start_x: f32, start_y: f32 },
}

enum PointerOutcome {
    None,
    Capture,
    Release,
    CommitSave {
        app: AppHandle,
        seq: u64,
        region: PxRect,
        annotations: Vec<ExportAnnotation>,
    },
    CommitCopy {
        app: AppHandle,
        seq: u64,
        region: PxRect,
        annotations: Vec<ExportAnnotation>,
    },
    Cancel(AppHandle),
}

struct OverlayState {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    seq: u64,
    visible: bool,
    width_px: u32,
    height_px: u32,
    scale: f32,
    bgra: Arc<Vec<u8>>,
    base_bitmap: Option<ID2D1Bitmap1>,
    targets: Vec<DetectTarget>,
    selection: Option<PxRect>,
    hovered_target: Option<DetectTarget>,
    pointer_px: Option<(f32, f32)>,
    depth_offset: usize,
    last_wheel_px: Option<(f32, f32)>,
    tool: ToolKind,
    color_idx: usize,
    size_preset: SizePreset,
    annotations: Vec<Annotation>,
    redo: Vec<Annotation>,
    draft: Option<Annotation>,
    drag: Option<DragMode>,
    hover_hit: Option<Hit>,
    toolbar: ToolbarLayout,
}

pub fn hwnd_raw() -> Option<isize> {
    let raw = OVERLAY_HWND.load(Ordering::Acquire);
    (raw != 0).then_some(raw)
}

pub fn is_visible_fast() -> bool {
    let raw = OVERLAY_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(raw as *mut std::ffi::c_void)).as_bool() }
}

pub fn open(session: OpenSession) {
    runtime::post(move || open_on_ui(session));
}

pub fn update_targets(seq: u64, targets: Vec<DetectTarget>) {
    runtime::post(move || {
        STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return;
            };
            let Some(st) = guard.as_mut() else {
                return;
            };
            if !st.visible || st.seq != seq {
                return;
            }
            st.targets = targets;
            if st.tool == ToolKind::Select && st.selection.is_none() && st.hover_hit.is_none() {
                if let Some((px, py)) = st.pointer_px {
                    let stack = target_stack_at(
                        &st.targets,
                        px,
                        py,
                        st.width_px as f32,
                        st.height_px as f32,
                    );
                    st.depth_offset = st
                        .hovered_target
                        .as_ref()
                        .and_then(|current| stack.iter().position(|target| target == current))
                        .unwrap_or(0);
                    st.hovered_target = Some(stack[st.depth_offset].clone());
                }
            }
            st.render();
        });
    });
}

pub fn hide() {
    runtime::post(|| {
        let hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            let st = guard.as_mut()?;
            st.visible = false;
            st.base_bitmap = None;
            st.bgra = Arc::new(Vec::new());
            st.targets.clear();
            st.annotations.clear();
            st.redo.clear();
            st.draft = None;
            st.drag = None;
            st.selection = None;
            st.hovered_target = None;
            let _ = with_gpu(|gpu| {
                st.surface.shrink_idle(gpu);
                gpu.trim_gpu();
                Ok(())
            });
            Some(st.hwnd)
        });
        if let Some(hwnd) = hwnd {
            unsafe {
                let _ = ReleaseCapture();
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            crate::core::debug::trim_working_set();
        }
    });
}

fn open_on_ui(session: OpenSession) {
    let t_ui = Instant::now();
    let scale = session.scale.max(0.5);
    let w_px = session.width.max(1);
    let h_px = session.height.max(1);

    let hwnd_opt = with_gpu(|gpu| {
        let base_bitmap = gpu.create_bgra_bitmap(w_px, h_px, &session.bgra);
        let hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            if guard.is_none() {
                let hwnd = create_window(
                    session.origin_x,
                    session.origin_y,
                    w_px as i32,
                    h_px as i32,
                )?;
                let surface = Surface::new(gpu, hwnd, w_px, h_px, scale).ok()?;
                OVERLAY_HWND.store(hwnd.0 as isize, Ordering::Release);
                *guard = Some(OverlayState {
                    hwnd,
                    surface,
                    app: session.app.clone(),
                    seq: session.seq,
                    visible: false,
                    width_px: w_px,
                    height_px: h_px,
                    scale,
                    bgra: Arc::clone(&session.bgra),
                    base_bitmap: None,
                    targets: Vec::new(),
                    selection: None,
                    hovered_target: None,
                    pointer_px: None,
                    depth_offset: 0,
                    last_wheel_px: None,
                    tool: ToolKind::Select,
                    color_idx: 0,
                    size_preset: SizePreset::M,
                    annotations: Vec::new(),
                    redo: Vec::new(),
                    draft: None,
                    drag: None,
                    hover_hit: None,
                    toolbar: build_toolbar_layout(w_px as f32 / scale, ToolKind::Select),
                });
            }
            let st = guard.as_mut()?;
            st.app = session.app.clone();
            st.seq = session.seq;
            st.width_px = w_px;
            st.height_px = h_px;
            st.scale = scale;
            st.bgra = session.bgra;
            st.base_bitmap = base_bitmap;
            st.targets = session.targets;
            st.selection = None;
            st.hovered_target = None;
            st.pointer_px = None;
            st.depth_offset = 0;
            st.last_wheel_px = None;
            st.tool = ToolKind::Select;
            st.color_idx = 0;
            st.size_preset = SizePreset::M;
            st.annotations.clear();
            st.redo.clear();
            st.draft = None;
            st.drag = None;
            st.hover_hit = None;
            st.toolbar = build_toolbar_layout(w_px as f32 / scale, ToolKind::Select);
            let mut cursor = POINT::default();
            if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                let x = (cursor.x - session.origin_x) as f32;
                let y = (cursor.y - session.origin_y) as f32;
                if x >= 0.0 && x < w_px as f32 && y >= 0.0 && y < h_px as f32 {
                    st.pointer_px = Some((x, y));
                    st.hover_hit = st.toolbar.hit_test(x / scale, y / scale);
                    if st.hover_hit.is_none() {
                        st.hovered_target =
                            Some(find_target_at(&st.targets, x, y, w_px as f32, h_px as f32, 0));
                    }
                }
            }
            let _ = st.surface.resize(gpu, w_px, h_px, scale);
            st.visible = true;
            st.render_with(gpu);
            Some(st.hwnd)
        });
        Ok(hwnd)
    })
    .ok()
    .flatten();

    if hwnd_opt.is_none() {
        debug::note("error", "native screenshot: GPU недоступен");
        super::cancel_overlay(&session.app);
        return;
    }

    if let Some(hwnd) = hwnd_opt {
        force_foreground_focus(hwnd);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                session.origin_x,
                session.origin_y,
                w_px as i32,
                h_px as i32,
                SWP_SHOWWINDOW,
            );
        }
        debug::note(
            "info",
            format!(
                "[perf:shot] seq={} native_open={:.1}ms TOTAL_OPEN={:.1}ms {}x{}",
                session.seq,
                t_ui.elapsed().as_secs_f64() * 1000.0,
                session.started_at.elapsed().as_secs_f64() * 1000.0,
                w_px,
                h_px,
            ),
        );
    }
}

impl OverlayState {
    fn render(&self) {
        let _ = with_gpu(|gpu| {
            self.render_with(gpu);
            Ok(())
        });
    }

    fn render_with(&self, gpu: &crate::shell::native_ui::gpu::GpuContext) {
        let ps = PaintState {
            width_px: self.width_px,
            height_px: self.height_px,
            scale: self.scale,
            base_bitmap: self.base_bitmap.as_ref(),
            selection: self.selection,
            hovered_target: self.hovered_target.as_ref(),
            annotations: &self.annotations,
            draft: self.draft.as_ref(),
            tool: self.tool,
            color_idx: self.color_idx,
            size_preset: self.size_preset,
            can_undo: !self.annotations.is_empty(),
            can_redo: !self.redo.is_empty(),
            hover_hit: self.hover_hit,
        };
        let _ = self.surface.draw(gpu, |ctx| paint(ctx, &ps, &self.toolbar));
    }

    fn switch_tool(&mut self, tool: ToolKind) {
        self.tool = tool;
        self.toolbar = build_toolbar_layout(self.width_px as f32 / self.scale, tool);
        if tool != ToolKind::Select {
            self.hovered_target = None;
            self.selection = None;
        }
        self.render();
    }

    fn export_bounds(&self) -> PxRect {
        if let Some(sel) = self.selection.filter(|r| r.w >= 4.0 && r.h >= 4.0) {
            return sel.clamp(self.width_px as f32, self.height_px as f32);
        }
        PxRect {
            x: 0.0,
            y: 0.0,
            w: self.width_px as f32,
            h: self.height_px as f32,
        }
    }

    fn export_annotations(&self) -> Vec<ExportAnnotation> {
        self.annotations.iter().map(ExportAnnotation::from).collect()
    }

    fn make_blur_bitmap(&self, rect: PxRect, strength: f32) -> Option<ID2D1Bitmap1> {
        let (buf, bw, bh) = blur_region_bgra(&self.bgra, self.width_px, self.height_px, rect, strength)?;
        with_gpu(|gpu| Ok(gpu.create_bgra_bitmap(bw, bh, &buf)))
            .ok()
            .flatten()
    }

    fn on_mouse_down(&mut self, x_px: f32, y_px: f32) -> PointerOutcome {
        let x_dip = x_px / self.scale;
        let y_dip = y_px / self.scale;
        if let Some(hit) = self.toolbar.hit_test(x_dip, y_dip) {
            match hit {
                Hit::Tool(t) => self.switch_tool(t),
                Hit::Color(idx) => {
                    self.color_idx = idx.min(COLOR_PALETTE.len() - 1);
                    self.render();
                }
                Hit::Size(sz) => {
                    self.size_preset = sz;
                    self.render();
                }
                Hit::Undo => {
                    if let Some(last) = self.annotations.pop() {
                        self.redo.push(last);
                        self.render();
                    }
                }
                Hit::Redo => {
                    if let Some(next) = self.redo.pop() {
                        self.annotations.push(next);
                        self.render();
                    }
                }
                Hit::Confirm => {
                    return PointerOutcome::CommitSave {
                        app: self.app.clone(),
                        seq: self.seq,
                        region: self.export_bounds(),
                        annotations: self.export_annotations(),
                    };
                }
                Hit::Cancel => return PointerOutcome::Cancel(self.app.clone()),
                Hit::ToolbarBg => {}
            }
            return PointerOutcome::None;
        }

        if self.tool == ToolKind::Select {
            self.selection = None;
            self.drag = Some(DragMode::Select {
                start_x: x_px,
                start_y: y_px,
                moved: false,
            });
            return PointerOutcome::Capture;
        }

        let color = COLOR_PALETTE[self.color_idx];
        let stroke = self.size_preset.stroke_px() * self.scale;
        let blur = self.size_preset.blur_px() * self.scale;
        self.drag = Some(DragMode::Draw {
            tool: self.tool,
            start_x: x_px,
            start_y: y_px,
        });
        self.draft = Some(match self.tool {
            ToolKind::Pen => Annotation::Pen {
                color,
                width: stroke,
                points: vec![(x_px, y_px)],
            },
            ToolKind::Rect => Annotation::Rect {
                color,
                width: stroke,
                rect: PxRect {
                    x: x_px,
                    y: y_px,
                    w: 1.0,
                    h: 1.0,
                },
            },
            ToolKind::Ellipse => Annotation::Ellipse {
                color,
                width: stroke,
                rect: PxRect {
                    x: x_px,
                    y: y_px,
                    w: 0.0,
                    h: 0.0,
                },
            },
            ToolKind::Arrow => Annotation::Arrow {
                color,
                width: stroke,
                from: (x_px, y_px),
                to: (x_px, y_px),
            },
            ToolKind::Blur => Annotation::Blur {
                strength: blur,
                rect: PxRect {
                    x: x_px,
                    y: y_px,
                    w: 1.0,
                    h: 1.0,
                },
                bitmap: None,
            },
            ToolKind::Select => unreachable!(),
        });
        self.render();
        PointerOutcome::Capture
    }

    fn on_mouse_move(&mut self, x_px: f32, y_px: f32, shift: bool) {
        self.pointer_px = Some((x_px, y_px));
        let x_dip = x_px / self.scale;
        let y_dip = y_px / self.scale;

        if self.drag.is_none() {
            let new_hit = self.toolbar.hit_test(x_dip, y_dip);
            let hit_changed = new_hit != self.hover_hit;
            self.hover_hit = new_hit;

            if new_hit.is_some() {
                if self.hovered_target.is_some() || hit_changed {
                    self.hovered_target = None;
                    self.render();
                }
                return;
            }

            if self.tool == ToolKind::Select && self.selection.is_none() {
                if let Some((lx, ly)) = self.last_wheel_px {
                    if (x_px - lx).hypot(y_px - ly) > 24.0 {
                        self.depth_offset = 0;
                        self.last_wheel_px = None;
                    }
                }
                let next = find_target_at(
                    &self.targets,
                    x_px,
                    y_px,
                    self.width_px as f32,
                    self.height_px as f32,
                    self.depth_offset,
                );
                let changed = self.hovered_target.as_ref() != Some(&next);
                if changed || hit_changed {
                    self.hovered_target = Some(next);
                    self.render();
                }
            } else if hit_changed {
                self.render();
            }
            return;
        }

        let drag_kind = match self.drag.as_mut() {
            Some(DragMode::Select {
                start_x,
                start_y,
                moved,
            }) => {
                if (x_px - *start_x).abs() >= 6.0 || (y_px - *start_y).abs() >= 6.0 {
                    *moved = true;
                }
                let sx = *start_x;
                let sy = *start_y;
                let is_moved = *moved;
                if is_moved {
                    let rect = if shift {
                        constrain_square(sx, sy, x_px, y_px)
                    } else {
                        normalize_rect(sx, sy, x_px, y_px)
                    }
                    .clamp(self.width_px as f32, self.height_px as f32);
                    self.selection = Some(rect);
                    self.hovered_target = None;
                    self.render();
                }
                return;
            }
            Some(DragMode::Draw {
                tool,
                start_x,
                start_y,
            }) => (*tool, *start_x, *start_y),
            None => return,
        };

        let (tool, sx, sy) = drag_kind;
        match tool {
            ToolKind::Pen => {
                if let Some(Annotation::Pen { points, .. }) = self.draft.as_mut() {
                    if let Some(&(lx, ly)) = points.last() {
                        if (x_px - lx).hypot(y_px - ly) >= 2.0 {
                            points.push((x_px, y_px));
                        }
                    }
                }
            }
            ToolKind::Rect | ToolKind::Ellipse => {
                if let Some(Annotation::Rect { rect, .. } | Annotation::Ellipse { rect, .. }) =
                    self.draft.as_mut()
                {
                    *rect = if shift {
                        constrain_square(sx, sy, x_px, y_px)
                    } else {
                        normalize_rect(sx, sy, x_px, y_px)
                    };
                }
            }
            ToolKind::Arrow => {
                if let Some(Annotation::Arrow { to, .. }) = self.draft.as_mut() {
                    *to = if shift {
                        snap_arrow(sx, sy, x_px, y_px)
                    } else {
                        (x_px, y_px)
                    };
                }
            }
            ToolKind::Blur => {
                let next_rect = if shift {
                    constrain_square(sx, sy, x_px, y_px)
                } else {
                    normalize_rect(sx, sy, x_px, y_px)
                }
                .clamp(self.width_px as f32, self.height_px as f32);
                let strength = self.size_preset.blur_px() * self.scale;
                let bmp = if next_rect.w >= 4.0 && next_rect.h >= 4.0 {
                    self.make_blur_bitmap(next_rect, strength)
                } else {
                    None
                };
                if let Some(Annotation::Blur { rect, bitmap, .. }) = self.draft.as_mut() {
                    *rect = next_rect;
                    *bitmap = bmp;
                }
            }
            ToolKind::Select => {}
        }
        self.render();
    }

    fn on_mouse_up(&mut self, x_px: f32, y_px: f32, shift: bool) -> PointerOutcome {
        let Some(drag) = self.drag.take() else {
            return PointerOutcome::None;
        };
        match drag {
            DragMode::Select {
                start_x,
                start_y,
                moved,
            } => {
                if !moved {
                    let target = find_target_at(
                        &self.targets,
                        x_px,
                        y_px,
                        self.width_px as f32,
                        self.height_px as f32,
                        self.depth_offset,
                    );
                    let region = PxRect {
                        x: target.x as f32,
                        y: target.y as f32,
                        w: target.width as f32,
                        h: target.height as f32,
                    }
                    .clamp(self.width_px as f32, self.height_px as f32);
                    return PointerOutcome::CommitSave {
                        app: self.app.clone(),
                        seq: self.seq,
                        region,
                        annotations: self.export_annotations(),
                    };
                }
                let rect = if shift {
                    constrain_square(start_x, start_y, x_px, y_px)
                } else {
                    normalize_rect(start_x, start_y, x_px, y_px)
                }
                .clamp(self.width_px as f32, self.height_px as f32);
                if rect.w >= 8.0 && rect.h >= 8.0 {
                    return PointerOutcome::CommitSave {
                        app: self.app.clone(),
                        seq: self.seq,
                        region: rect,
                        annotations: self.export_annotations(),
                    };
                }
                self.selection = None;
                self.render();
                PointerOutcome::Release
            }
            DragMode::Draw {
                start_x, start_y, ..
            } => {
                if let Some(mut draft) = self.draft.take() {
                    if let Annotation::Ellipse { rect, .. } = &mut draft {
                        *rect = if shift {
                            constrain_square(start_x, start_y, x_px, y_px)
                        } else {
                            normalize_rect(start_x, start_y, x_px, y_px)
                        };
                    }
                    let keep = match &draft {
                        Annotation::Pen { points, .. } => !points.is_empty(),
                        Annotation::Rect { rect, .. }
                        | Annotation::Ellipse { rect, .. }
                        | Annotation::Blur { rect, .. } => rect.w >= 4.0 && rect.h >= 4.0,
                        Annotation::Arrow { from, to, .. } => {
                            (to.0 - from.0).hypot(to.1 - from.1) >= 6.0
                        }
                    };
                    if keep {
                        self.annotations.push(draft);
                        self.redo.clear();
                    }
                }
                self.render();
                PointerOutcome::Release
            }
        }
    }

    fn on_wheel(&mut self, delta: i16) {
        if self.tool != ToolKind::Select
            || self.selection.is_some()
            || self.hover_hit.is_some()
            || self.drag.is_some()
        {
            return;
        }
        let Some((px, py)) = self.pointer_px else {
            return;
        };
        let stack = target_stack_at(
            &self.targets,
            px,
            py,
            self.width_px as f32,
            self.height_px as f32,
        );
        if stack.len() <= 1 {
            return;
        }
        let step: isize = if delta < 0 { 1 } else { -1 };
        let next = (self.depth_offset as isize + step).clamp(0, stack.len() as isize - 1) as usize;
        if next != self.depth_offset {
            self.depth_offset = next;
            self.last_wheel_px = Some((px, py));
            self.hovered_target = Some(stack[next].clone());
            self.render();
        }
    }

    fn on_key_down(&mut self, vk: u32, ctrl: bool, shift: bool) -> PointerOutcome {
        if vk == VK_ESCAPE.0 as u32 {
            return PointerOutcome::Cancel(self.app.clone());
        }
        if vk == VK_RETURN.0 as u32 || (ctrl && vk == b'S' as u32) {
            return PointerOutcome::CommitSave {
                app: self.app.clone(),
                seq: self.seq,
                region: self.export_bounds(),
                annotations: self.export_annotations(),
            };
        }
        if ctrl && vk == b'C' as u32 {
            return PointerOutcome::CommitCopy {
                app: self.app.clone(),
                seq: self.seq,
                region: self.export_bounds(),
                annotations: self.export_annotations(),
            };
        }
        if ctrl && vk == b'Z' as u32 {
            if shift {
                if let Some(next) = self.redo.pop() {
                    self.annotations.push(next);
                    self.render();
                }
            } else if let Some(last) = self.annotations.pop() {
                self.redo.push(last);
                self.render();
            }
            return PointerOutcome::None;
        }
        if ctrl && vk == b'Y' as u32 {
            if let Some(next) = self.redo.pop() {
                self.annotations.push(next);
                self.render();
            }
            return PointerOutcome::None;
        }
        if !ctrl {
            match vk {
                0x31 => self.switch_tool(ToolKind::Select),
                0x32 => self.switch_tool(ToolKind::Pen),
                0x33 => self.switch_tool(ToolKind::Rect),
                0x34 => self.switch_tool(ToolKind::Arrow),
                0x35 => self.switch_tool(ToolKind::Blur),
                0x36 => self.switch_tool(ToolKind::Ellipse),
                _ => {}
            }
        }
        PointerOutcome::None
    }
}

fn execute_outcome(hwnd: HWND, outcome: PointerOutcome) {
    match outcome {
        PointerOutcome::None => {}
        PointerOutcome::Capture => unsafe {
            let _ = SetCapture(hwnd);
        },
        PointerOutcome::Release => unsafe {
            let _ = ReleaseCapture();
        },
        PointerOutcome::Cancel(app) => {
            unsafe {
                let _ = ReleaseCapture();
            }
            super::finish_from_native_cancel(&app);
        }
        PointerOutcome::CommitSave {
            app,
            seq,
            region,
            annotations,
        } => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let r = super::ScreenshotRegion {
                x: region.x.round().max(0.0) as u32,
                y: region.y.round().max(0.0) as u32,
                width: region.w.round().max(1.0) as u32,
                height: region.h.round().max(1.0) as u32,
            };
            super::commit_from_native(&app, seq, r, annotations, true, true);
        }
        PointerOutcome::CommitCopy {
            app,
            seq,
            region,
            annotations,
        } => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let r = super::ScreenshotRegion {
                x: region.x.round().max(0.0) as u32,
                y: region.y.round().max(0.0) as u32,
                width: region.w.round().max(1.0) as u32,
                height: region.h.round().max(1.0) as u32,
            };
            super::commit_from_native(&app, seq, r, annotations, false, true);
        }
    }
}

fn key_down(vk: u16) -> bool {
    unsafe { (GetKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

fn normalize_rect(ax: f32, ay: f32, bx: f32, by: f32) -> PxRect {
    PxRect {
        x: ax.min(bx).round(),
        y: ay.min(by).round(),
        w: (bx - ax).abs().round(),
        h: (by - ay).abs().round(),
    }
}

fn constrain_square(ax: f32, ay: f32, bx: f32, by: f32) -> PxRect {
    let dx = bx - ax;
    let dy = by - ay;
    let side = dx.abs().max(dy.abs());
    let ex = ax + if dx >= 0.0 { side } else { -side };
    let ey = ay + if dy >= 0.0 { side } else { -side };
    normalize_rect(ax, ay, ex, ey)
}

fn snap_arrow(ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return (bx, by);
    }
    let step = std::f32::consts::PI / 12.0;
    let snapped = (dy.atan2(dx) / step).round() * step;
    ((ax + snapped.cos() * len).round(), (ay + snapped.sin() * len).round())
}

fn target_contains(t: &DetectTarget, x: f32, y: f32) -> bool {
    x >= t.x as f32
        && y >= t.y as f32
        && x < (t.x + t.width) as f32
        && y < (t.y + t.height) as f32
}

fn target_stack_at(
    targets: &[DetectTarget],
    x: f32,
    y: f32,
    screen_w: f32,
    screen_h: f32,
) -> Vec<DetectTarget> {
    let full = DetectTarget {
        x: 0,
        y: 0,
        width: screen_w.round().max(1.0) as i32,
        height: screen_h.round().max(1.0) as i32,
        kind: "screen".into(),
        z_index: 9999,
    };

    let Some(front) = targets
        .iter()
        .filter(|item| item.kind == "window" && target_contains(item, x, y))
        .min_by_key(|item| item.z_index)
    else {
        return vec![full];
    };

    let mut blocks: Vec<_> = targets
        .iter()
        .filter(|item| {
            item.kind == "block" && item.z_index == front.z_index && target_contains(item, x, y)
        })
        .cloned()
        .collect();
    blocks.sort_by_key(|item| i64::from(item.width) * i64::from(item.height));
    let mut stack = Vec::with_capacity(blocks.len() + 2);
    stack.push(front.clone());
    stack.extend(blocks);
    let covers_screen =
        front.x == 0 && front.y == 0 && front.width == full.width && front.height == full.height;
    if !covers_screen {
        stack.push(full);
    }
    stack
}

fn find_target_at(
    targets: &[DetectTarget],
    x: f32,
    y: f32,
    screen_w: f32,
    screen_h: f32,
    depth_offset: usize,
) -> DetectTarget {
    let stack = target_stack_at(targets, x, y, screen_w, screen_h);
    let idx = depth_offset.min(stack.len().saturating_sub(1));
    stack[idx].clone()
}

#[cfg(test)]
mod tests {
    use super::{target_stack_at, DetectTarget};

    #[test]
    fn selects_front_window_before_its_blocks() {
        let front = DetectTarget {
            x: 20,
            y: 20,
            width: 100,
            height: 100,
            kind: "window".into(),
            z_index: 0,
        };
        let front_block = DetectTarget {
            x: 40,
            y: 40,
            width: 25,
            height: 25,
            kind: "block".into(),
            z_index: 0,
        };
        let back = DetectTarget {
            x: 0,
            y: 0,
            width: 200,
            height: 200,
            z_index: 1,
            ..front.clone()
        };
        let back_block = DetectTarget {
            z_index: 1,
            ..front_block.clone()
        };
        let targets = [back.clone(), back_block, front.clone(), front_block.clone()];

        let overlap = target_stack_at(&targets, 50.0, 50.0, 250.0, 250.0);
        assert_eq!(&overlap[..2], &[front, front_block]);
        assert_eq!(overlap.len(), 3);
        assert_eq!(overlap[2].kind, "screen");
        assert_eq!(
            target_stack_at(&targets, 120.0, 50.0, 250.0, 250.0)[0],
            back
        );
    }
}

fn create_window(x: i32, y: i32, w: i32, h: i32) -> Option<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None).ok()? };
    CLASS_REGISTERED.get_or_init(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_CROSS).unwrap_or_default() },
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) != 0 }
    });
    unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Lumen Screenshot"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()
    }
}

fn force_foreground_focus(hwnd: HWND) {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg = GetForegroundWindow();
        if fg == hwnd {
            let _ = SetFocus(Some(hwnd));
            return;
        }
        let current_tid = GetCurrentThreadId();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = fg_tid != 0
            && fg_tid != current_tid
            && AttachThreadInput(current_tid, fg_tid, true).as_bool();
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if attached {
            let _ = AttachThreadInput(current_tid, fg_tid, false);
        }
    }
}

fn lparam_xy(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            let over_toolbar = STATE.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.hover_hit))
                    .flatten()
            });
            let cursor_id = match over_toolbar {
                Some(Hit::ToolbarBg) => IDC_ARROW,
                Some(_) => IDC_HAND,
                None => IDC_CROSS,
            };
            if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let outcome = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return PointerOutcome::None;
                };
                guard
                    .as_mut()
                    .map_or(PointerOutcome::None, |st| st.on_mouse_down(x, y))
            });
            execute_outcome(hwnd, outcome);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let shift = key_down(VK_SHIFT.0);
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.on_mouse_move(x, y, shift);
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            let shift = key_down(VK_SHIFT.0);
            let outcome = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return PointerOutcome::None;
                };
                guard
                    .as_mut()
                    .map_or(PointerOutcome::None, |st| st.on_mouse_up(x, y, shift))
            });
            execute_outcome(hwnd, outcome);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.drag = None;
                        st.draft = None;
                    }
                }
            });
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            let outcome = STATE.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|st| PointerOutcome::Cancel(st.app.clone())))
                    .unwrap_or(PointerOutcome::None)
            });
            execute_outcome(hwnd, outcome);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.on_wheel(delta);
                    }
                }
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let ctrl = key_down(VK_CONTROL.0);
            let shift = key_down(VK_SHIFT.0);
            let outcome = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return PointerOutcome::None;
                };
                guard
                    .as_mut()
                    .map_or(PointerOutcome::None, |st| st.on_key_down(vk, ctrl, shift))
            });
            execute_outcome(hwnd, outcome);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
