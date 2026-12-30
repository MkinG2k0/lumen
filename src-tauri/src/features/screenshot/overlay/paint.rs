use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::features::screenshot::detect::DetectTarget;
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Select,
    Pen,
    Rect,
    Ellipse,
    Arrow,
    Blur,
}

impl ToolKind {
    pub const ALL: [Self; 6] = [
        Self::Select, Self::Pen, Self::Rect, Self::Ellipse, Self::Arrow, Self::Blur,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizePreset {
    S,
    M,
    L,
}

impl SizePreset {
    pub const ALL: [Self; 3] = [Self::S, Self::M, Self::L];

    pub fn label(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
        }
    }

    pub fn stroke_px(self) -> f32 {
        match self {
            Self::S => 2.0,
            Self::M => 4.0,
            Self::L => 7.0,
        }
    }

    pub fn blur_px(self) -> f32 {
        match self {
            Self::S => 7.0,
            Self::M => 14.0,
            Self::L => 22.0,
        }
    }
}

pub const COLOR_PALETTE: [Color; 7] = [
    Color::rgb(0xef, 0x44, 0x44),
    Color::rgb(0xf9, 0x73, 0x16),
    Color::rgb(0xfa, 0xcc, 0x15),
    Color::rgb(0x22, 0xc5, 0x5e),
    Color::rgb(0x3b, 0x82, 0xf6),
    Color::rgb(0xff, 0xff, 0xff),
    Color::rgb(0x11, 0x11, 0x11),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PxRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PxRect {
    pub fn clamp(self, max_w: f32, max_h: f32) -> Self {
        let x = self.x.clamp(0.0, (max_w - 1.0).max(0.0));
        let y = self.y.clamp(0.0, (max_h - 1.0).max(0.0));
        let w = self.w.clamp(1.0, (max_w - x).max(1.0));
        let h = self.h.clamp(1.0, (max_h - y).max(1.0));
        Self { x, y, w, h }
    }

    pub fn to_dip(self, scale: f32) -> Rect {
        Rect::new(self.x / scale, self.y / scale, self.w / scale, self.h / scale)
    }
}

pub enum Annotation {
    Pen {
        color: Color,
        width: f32,
        points: Vec<(f32, f32)>,
    },
    Rect {
        color: Color,
        width: f32,
        rect: PxRect,
    },
    Ellipse {
        color: Color,
        width: f32,
        rect: PxRect,
    },
    Arrow {
        color: Color,
        width: f32,
        from: (f32, f32),
        to: (f32, f32),
    },
    Blur {
        strength: f32,
        rect: PxRect,
        bitmap: Option<ID2D1Bitmap1>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tool(ToolKind),
    Color(usize),
    Size(SizePreset),
    Undo,
    Redo,
    Confirm,
    Cancel,
    ToolbarBg,
}

#[derive(Default)]
pub struct ToolbarLayout {
    pub bar_rect: Rect,
    pub hits: Vec<(Rect, Hit)>,
}

impl ToolbarLayout {
    pub fn hit_test(&self, x_dip: f32, y_dip: f32) -> Option<Hit> {
        for &(rect, hit) in &self.hits {
            if rect.contains(x_dip, y_dip) {
                return Some(hit);
            }
        }
        if self.bar_rect.contains(x_dip, y_dip) {
            return Some(Hit::ToolbarBg);
        }
        None
    }
}

pub struct PaintState<'a> {
    pub width_px: u32,
    pub height_px: u32,
    pub scale: f32,
    pub base_bitmap: Option<&'a ID2D1Bitmap1>,
    pub selection: Option<PxRect>,
    pub hovered_target: Option<&'a DetectTarget>,
    pub annotations: &'a [Annotation],
    pub draft: Option<&'a Annotation>,
    pub tool: ToolKind,
    pub color_idx: usize,
    pub size_preset: SizePreset,
    pub can_undo: bool,
    pub can_redo: bool,
    pub hover_hit: Option<Hit>,
}

pub fn build_toolbar_layout(
    dip_w: f32,
    tool: ToolKind,
) -> ToolbarLayout {
    let show_colors = matches!(
        tool,
        ToolKind::Pen | ToolKind::Rect | ToolKind::Ellipse | ToolKind::Arrow
    );
    let show_sizes = tool != ToolKind::Select;

    let btn = 26.0f32;
    let gap = 2.0f32;
    let sep_w = 9.0f32;
    let pad_x = 6.0f32;
    let bar_h = 36.0f32;

    let tool_count = ToolKind::ALL.len() as f32;
    let mut total_w = pad_x * 2.0 + tool_count * btn + (tool_count - 1.0) * gap;
    if show_colors {
        total_w += sep_w + 4.0 + 7.0 * 18.0 + 6.0 * 2.0;
    }
    if show_sizes {
        total_w += sep_w + 4.0 + 3.0 * 22.0 + 2.0 * 2.0;
    }
    total_w += sep_w + 2.0 * btn + gap; // undo + redo
    total_w += sep_w + 76.0 + 4.0 + btn; // confirm + cancel

    let bar_x = ((dip_w - total_w) * 0.5).max(8.0);
    let bar_y = 10.0;
    let bar_rect = Rect::new(bar_x, bar_y, total_w, bar_h);
    let cy = bar_y + (bar_h - btn) * 0.5;

    let mut hits = Vec::with_capacity(24);
    let mut x = bar_x + pad_x;

    for (idx, t) in ToolKind::ALL.iter().copied().enumerate() {
        hits.push((Rect::new(x, cy, btn, btn), Hit::Tool(t)));
        x += btn + if idx + 1 < ToolKind::ALL.len() { gap } else { 0.0 };
    }

    if show_colors {
        x += sep_w + 2.0;
        let sw_y = bar_y + (bar_h - 18.0) * 0.5;
        for idx in 0..COLOR_PALETTE.len() {
            hits.push((Rect::new(x, sw_y, 18.0, 18.0), Hit::Color(idx)));
            x += 18.0 + if idx + 1 < COLOR_PALETTE.len() { 2.0 } else { 0.0 };
        }
        x += 2.0;
    }

    if show_sizes {
        x += sep_w + 2.0;
        let sz_y = bar_y + (bar_h - 22.0) * 0.5;
        for (idx, sz) in SizePreset::ALL.iter().copied().enumerate() {
            hits.push((Rect::new(x, sz_y, 22.0, 22.0), Hit::Size(sz)));
            x += 22.0 + if idx + 1 < SizePreset::ALL.len() { 2.0 } else { 0.0 };
        }
        x += 2.0;
    }

    x += sep_w;
    hits.push((Rect::new(x, cy, btn, btn), Hit::Undo));
    x += btn + gap;
    hits.push((Rect::new(x, cy, btn, btn), Hit::Redo));
    x += btn;

    x += sep_w;
    hits.push((Rect::new(x, cy, 76.0, btn), Hit::Confirm));
    x += 76.0 + 4.0;
    hits.push((Rect::new(x, cy, btn, btn), Hit::Cancel));

    ToolbarLayout { bar_rect, hits }
}

pub fn paint(gpu: &GpuContext, state: &PaintState<'_>, toolbar: &ToolbarLayout) {
    let scale = state.scale.max(0.5);
    let dip_w = state.width_px as f32 / scale;
    let dip_h = state.height_px as f32 / scale;

    // 1. Замороженный кадр экрана.
    if let Some(bmp) = state.base_bitmap {
        gpu.draw_bitmap(bmp, Rect::new(0.0, 0.0, dip_w, dip_h), None, 1.0);
    } else {
        gpu.fill_rect(Rect::new(0.0, 0.0, dip_w, dip_h), Color::rgba(10, 10, 12, 0.85));
    }

    // 2. Аннотации и активный штрих.
    for ann in state.annotations {
        draw_annotation(gpu, ann, scale);
    }
    if let Some(draft) = state.draft {
        draw_annotation(gpu, draft, scale);
    }

    // 3. Затемнение вокруг выделения или подсвеченного объекта.
    let cutout: Option<PxRect> = state.selection.or_else(|| {
        state.hovered_target.map(|t| PxRect {
            x: t.x as f32,
            y: t.y as f32,
            w: t.width as f32,
            h: t.height as f32,
        })
    });

    if let Some(cut) = cutout {
        let cr = cut.to_dip(scale);
        let cx = cr.x.clamp(0.0, dip_w);
        let cy = cr.y.clamp(0.0, dip_h);
        let c_right = (cr.x + cr.w).clamp(cx, dip_w);
        let c_bottom = (cr.y + cr.h).clamp(cy, dip_h);
        let cw = c_right - cx;
        let ch = c_bottom - cy;

        let dim = Color::rgba(0, 0, 0, 0.42);
        if cy > 0.0 {
            gpu.fill_rect(Rect::new(0.0, 0.0, dip_w, cy), dim);
        }
        if c_bottom < dip_h {
            gpu.fill_rect(Rect::new(0.0, c_bottom, dip_w, dip_h - c_bottom), dim);
        }
        if cx > 0.0 && ch > 0.0 {
            gpu.fill_rect(Rect::new(0.0, cy, cx, ch), dim);
        }
        if c_right < dip_w && ch > 0.0 {
            gpu.fill_rect(Rect::new(c_right, cy, dip_w - c_right, ch), dim);
        }

        let box_rect = Rect::new(cx, cy, cw, ch);
        if state.selection.is_some() {
            gpu.stroke_rounded_rect(box_rect, 0.0, 3.5, Color::rgba(0, 0, 0, 0.65));
            gpu.stroke_rounded_rect(box_rect, 0.0, 1.5, Color::rgb(0xf4, 0xf4, 0xf5));
            // 8 хэндлов.
            let pts = [
                (cx, cy),
                (cx + cw * 0.5, cy),
                (c_right, cy),
                (c_right, cy + ch * 0.5),
                (c_right, c_bottom),
                (cx + cw * 0.5, c_bottom),
                (cx, c_bottom),
                (cx, cy + ch * 0.5),
            ];
            for (hx, hy) in pts {
                let hr = Rect::new(hx - 4.0, hy - 4.0, 8.0, 8.0);
                gpu.fill_rect(hr, Color::rgb(0xf4, 0xf4, 0xf5));
                gpu.stroke_rounded_rect(hr, 0.0, 1.2, Color::rgb(0x10, 0x10, 0x12));
            }
            let badge = format!("{} × {}", cut.w.round() as i32, cut.h.round() as i32);
            draw_badge(gpu, box_rect, &badge, dip_w, Color::rgba(244, 244, 245, 0.25));
        } else if let Some(target) = state.hovered_target {
            let accent = if target.kind == "block" {
                Color::rgb(0x38, 0xbd, 0xf8)
            } else {
                Color::rgb(0x60, 0xa5, 0xfa)
            };
            gpu.stroke_rounded_rect(box_rect, 0.0, 4.0, Color::rgba(0, 0, 0, 0.65));
            gpu.stroke_rounded_rect(box_rect, 0.0, 2.0, accent);
            let label = match target.kind.as_str() {
                "block" => "Блок",
                "window" => "Окно",
                _ => "Экран",
            };
            let badge = format!("{label} · {} × {}", target.width, target.height);
            draw_badge(gpu, box_rect, &badge, dip_w, accent);
        }
    }

    // 4. Плавающий верхний тулбар.
    draw_toolbar(gpu, state, toolbar);

    // 5. Нижняя подсказка.
    let hint = if state.tool == ToolKind::Select {
        "Клик — снимок · Потяни — область · Колесо — блоки и экран · Esc — отмена"
    } else if state.tool == ToolKind::Ellipse {
        "Потяни — эллипс · Shift — круг · Enter — сохранить · Ctrl+C — копировать"
    } else {
        "Потяни — нарисовать · Enter — сохранить · Ctrl+C — копировать · Ctrl+Z — отмена"
    };
    let text_w = gpu.measure_text_width(hint, FontFamily::Sans, 11.0, 400);
    let pill_w = (text_w + 22.0).min(dip_w - 24.0);
    let pill_h = 26.0;
    let pill_rect = Rect::new((dip_w - pill_w) * 0.5, dip_h - pill_h - 14.0, pill_w, pill_h);
    gpu.fill_rounded_rect(pill_rect, 13.0, Color::rgba(16, 16, 18, 0.85));
    gpu.stroke_rounded_rect(pill_rect, 13.0, 1.0, Color::rgba(255, 255, 255, 0.12));
    gpu.draw_text(
        hint,
        pill_rect,
        FontFamily::Sans,
        11.0,
        400,
        TextAlign::Center,
        true,
        true,
        Color::rgb(0xd4, 0xd4, 0xd8),
    );
}

fn draw_badge(gpu: &GpuContext, anchor: Rect, text: &str, dip_w: f32, accent: Color) {
    let pad_x = 8.0;
    let h = 22.0;
    let w = (gpu.measure_text_width(text, FontFamily::Sans, 12.0, 500) + pad_x * 2.0).ceil();
    let gap = 6.0;
    let mut x = anchor.x;
    if x + w > dip_w - gap {
        x = (dip_w - w - gap).max(gap);
    }
    let mut y = anchor.y - h - gap;
    if y < gap {
        y = anchor.y + gap;
    }
    let rect = Rect::new(x, y, w, h);
    gpu.fill_rounded_rect(rect, 6.0, Color::rgba(16, 16, 18, 0.88));
    gpu.stroke_rounded_rect(rect, 6.0, 1.0, accent);
    gpu.draw_text(
        text,
        rect,
        FontFamily::Sans,
        12.0,
        500,
        TextAlign::Center,
        true,
        false,
        Color::rgb(0xf4, 0xf4, 0xf5),
    );
}

fn draw_annotation(gpu: &GpuContext, ann: &Annotation, scale: f32) {
    match ann {
        Annotation::Blur { rect, bitmap, .. } => {
            let r = rect.to_dip(scale);
            if r.w < 1.0 || r.h < 1.0 {
                return;
            }
            if let Some(bmp) = bitmap {
                gpu.draw_bitmap(bmp, r, None, 1.0);
            } else {
                gpu.fill_rect(r, Color::rgba(24, 24, 27, 0.55));
            }
            gpu.stroke_rounded_rect(r, 0.0, 1.0, Color::rgba(255, 255, 255, 0.16));
        }
        Annotation::Pen {
            color,
            width,
            points,
        } => {
            if points.is_empty() {
                return;
            }
            let w_dip = (*width / scale).max(1.0);
            if points.len() == 1 {
                gpu.fill_circle(points[0].0 / scale, points[0].1 / scale, w_dip * 0.5, *color);
                return;
            }
            let pts: Vec<_> = points.iter().map(|&(x, y)| pt(x / scale, y / scale)).collect();
            gpu.draw_polyline(&pts, w_dip, false, *color);
        }
        Annotation::Rect { color, width, rect } => {
            let r = rect.to_dip(scale);
            if r.w < 0.5 || r.h < 0.5 {
                return;
            }
            gpu.stroke_rounded_rect(r, 0.0, (*width / scale).max(1.0), *color);
        }
        Annotation::Ellipse { color, width, rect } => {
            gpu.stroke_ellipse(rect.to_dip(scale), *width / scale, *color);
        }
        Annotation::Arrow {
            color,
            width,
            from,
            to,
        } => {
            let fx = from.0 / scale;
            let fy = from.1 / scale;
            let tx = to.0 / scale;
            let ty = to.1 / scale;
            let dx = tx - fx;
            let dy = ty - fy;
            let len = dx.hypot(dy);
            if len < 1.5 {
                return;
            }
            let w_dip = (*width / scale).max(1.2);
            let angle = dy.atan2(dx);
            let head_len = (len * 0.65).min((w_dip * 3.4).max(10.0));
            let head_half = head_len * 0.48;
            let shaft_end_x = tx - angle.cos() * (head_len * 0.68);
            let shaft_end_y = ty - angle.sin() * (head_len * 0.68);
            gpu.draw_line(fx, fy, shaft_end_x, shaft_end_y, w_dip, *color);

            let base_x = tx - angle.cos() * head_len;
            let base_y = ty - angle.sin() * head_len;
            let perp_x = -angle.sin() * head_half;
            let perp_y = angle.cos() * head_half;
            gpu.fill_polygon(
                &[
                    pt(tx, ty),
                    pt(base_x + perp_x, base_y + perp_y),
                    pt(base_x - perp_x, base_y - perp_y),
                ],
                *color,
            );
        }
    }
}

fn draw_toolbar(gpu: &GpuContext, state: &PaintState<'_>, layout: &ToolbarLayout) {
    gpu.draw_card_shadow(layout.bar_rect, 12.0, 1.0);
    gpu.fill_rounded_rect(layout.bar_rect, 12.0, Color::rgba(16, 16, 18, 0.94));
    gpu.stroke_rounded_rect(layout.bar_rect, 12.0, 1.0, Color::rgba(255, 255, 255, 0.15));

    let sep_y = layout.bar_rect.y + 10.0;
    let sep_h = layout.bar_rect.h - 20.0;
    let sep_color = Color::rgba(255, 255, 255, 0.12);

    // Рисуем разделители перед группами.
    let mut prev_group = 0u8;
    for &(rect, hit) in &layout.hits {
        let group = match hit {
            Hit::Tool(_) => 1,
            Hit::Color(_) => 2,
            Hit::Size(_) => 3,
            Hit::Undo | Hit::Redo => 4,
            Hit::Confirm | Hit::Cancel => 5,
            Hit::ToolbarBg => 0,
        };
        if prev_group != 0 && group != prev_group {
            let sx = rect.x - 5.0;
            gpu.fill_rect(Rect::new(sx, sep_y, 1.0, sep_h), sep_color);
        }
        prev_group = group;

        let hovered = state.hover_hit == Some(hit);
        match hit {
            Hit::Tool(kind) => {
                let active = state.tool == kind;
                if active {
                    gpu.fill_rounded_rect(rect, 7.0, Color::rgba(255, 255, 255, 0.16));
                    gpu.stroke_rounded_rect(rect, 7.0, 1.0, Color::rgba(255, 255, 255, 0.25));
                } else if hovered {
                    gpu.fill_rounded_rect(rect, 7.0, Color::rgba(255, 255, 255, 0.08));
                }
                let ic = if active || hovered {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0xa1, 0xa1, 0xaa)
                };
                draw_tool_icon(gpu, rect, kind, ic);
            }
            Hit::Color(idx) => {
                let active = state.color_idx == idx;
                let cx = rect.x + rect.w * 0.5;
                let cy = rect.y + rect.h * 0.5;
                let r = if active || hovered { 7.5 } else { 6.5 };
                gpu.fill_circle(cx, cy, r, COLOR_PALETTE[idx]);
                let border = if active {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgba(255, 255, 255, 0.28)
                };
                gpu.stroke_circle(cx, cy, r, if active { 1.6 } else { 1.0 }, border);
            }
            Hit::Size(sz) => {
                let active = state.size_preset == sz;
                if active {
                    gpu.fill_rounded_rect(rect, 6.0, Color::rgba(255, 255, 255, 0.18));
                } else if hovered {
                    gpu.fill_rounded_rect(rect, 6.0, Color::rgba(255, 255, 255, 0.08));
                }
                let fg = if active || hovered {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0xa1, 0xa1, 0xaa)
                };
                gpu.draw_text(sz.label(), rect, FontFamily::Sans, 11.0, 600, TextAlign::Center, true, false, fg);
            }
            Hit::Undo => {
                if state.can_undo && hovered {
                    gpu.fill_rounded_rect(rect, 7.0, Color::rgba(255, 255, 255, 0.10));
                }
                let fg = if !state.can_undo {
                    Color::rgba(161, 161, 170, 0.35)
                } else if hovered {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0xa1, 0xa1, 0xaa)
                };
                draw_undo_icon(gpu, rect, true, fg);
            }
            Hit::Redo => {
                if state.can_redo && hovered {
                    gpu.fill_rounded_rect(rect, 7.0, Color::rgba(255, 255, 255, 0.10));
                }
                let fg = if !state.can_redo {
                    Color::rgba(161, 161, 170, 0.35)
                } else if hovered {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0xa1, 0xa1, 0xaa)
                };
                draw_undo_icon(gpu, rect, false, fg);
            }
            Hit::Confirm => {
                let bg = if hovered {
                    Color::rgba(16, 185, 129, 0.32)
                } else {
                    Color::rgba(16, 185, 129, 0.20)
                };
                gpu.fill_rounded_rect(rect, 7.0, bg);
                gpu.stroke_rounded_rect(rect, 7.0, 1.0, Color::rgba(52, 211, 153, 0.38));
                gpu.draw_text(
                    "✓ Готово",
                    rect,
                    FontFamily::Sans,
                    11.0,
                    600,
                    TextAlign::Center,
                    true,
                    false,
                    Color::rgb(0xd1, 0xfa, 0xe5),
                );
            }
            Hit::Cancel => {
                if hovered {
                    gpu.fill_rounded_rect(rect, 7.0, Color::rgba(255, 255, 255, 0.10));
                }
                let fg = if hovered {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0xa1, 0xa1, 0xaa)
                };
                let cx = rect.x + rect.w * 0.5;
                let cy = rect.y + rect.h * 0.5;
                gpu.draw_line(cx - 4.0, cy - 4.0, cx + 4.0, cy + 4.0, 1.5, fg);
                gpu.draw_line(cx + 4.0, cy - 4.0, cx - 4.0, cy + 4.0, 1.5, fg);
            }
            Hit::ToolbarBg => {}
        }
    }
}

fn draw_tool_icon(gpu: &GpuContext, r: Rect, kind: ToolKind, color: Color) {
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    match kind {
        ToolKind::Select => {
            let d = 5.5;
            let k = 2.6;
            // 4 уголка рамки.
            gpu.draw_polyline(&[pt(cx - d, cy - d + k), pt(cx - d, cy - d), pt(cx - d + k, cy - d)], 1.4, false, color);
            gpu.draw_polyline(&[pt(cx + d - k, cy - d), pt(cx + d, cy - d), pt(cx + d, cy - d + k)], 1.4, false, color);
            gpu.draw_polyline(&[pt(cx + d, cy + d - k), pt(cx + d, cy + d), pt(cx + d - k, cy + d)], 1.4, false, color);
            gpu.draw_polyline(&[pt(cx - d + k, cy + d), pt(cx - d, cy + d), pt(cx - d, cy + d - k)], 1.4, false, color);
        }
        ToolKind::Pen => {
            gpu.draw_line(cx - 4.5, cy + 4.5, cx + 3.8, cy - 3.8, 1.5, color);
            gpu.draw_line(cx - 4.5, cy + 4.5, cx - 2.0, cy + 4.0, 1.3, color);
            gpu.fill_circle(cx + 4.0, cy - 4.0, 1.2, color);
        }
        ToolKind::Rect => {
            gpu.stroke_rounded_rect(Rect::new(cx - 5.5, cy - 4.5, 11.0, 9.0), 1.4, 1.4, color);
        }
        ToolKind::Ellipse => {
            gpu.stroke_circle(cx, cy, 5.0, 1.4, color);
        }
        ToolKind::Arrow => {
            gpu.draw_line(cx - 4.5, cy + 4.5, cx + 4.5, cy - 4.5, 1.5, color);
            gpu.draw_polyline(&[pt(cx - 0.5, cy - 4.5), pt(cx + 4.5, cy - 4.5), pt(cx + 4.5, cy + 0.5)], 1.5, false, color);
        }
        ToolKind::Blur => {
            gpu.stroke_rounded_rect(Rect::new(cx - 5.5, cy - 4.5, 11.0, 9.0), 1.5, 1.2, color.with_alpha(0.75));
            gpu.fill_circle(cx - 2.0, cy, 1.4, color);
            gpu.fill_circle(cx + 2.0, cy, 1.4, color);
        }
    }
}

fn draw_undo_icon(gpu: &GpuContext, r: Rect, undo: bool, color: Color) {
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    let dir = if undo { -1.0 } else { 1.0 };
    let tip_x = cx + dir * 4.5;
    let top_y = cy - 1.5;
    gpu.draw_polyline(
        &[
            pt(tip_x - dir * 2.5, top_y - 2.5),
            pt(tip_x, top_y),
            pt(tip_x - dir * 2.5, top_y + 2.5),
        ],
        1.4,
        false,
        color,
    );
    gpu.draw_polyline(
        &[
            pt(tip_x, top_y),
            pt(cx - dir * 3.0, top_y),
            pt(cx - dir * 4.2, cy + 1.5),
            pt(cx - dir * 2.5, cy + 4.0),
            pt(cx + dir * 1.0, cy + 4.0),
        ],
        1.4,
        false,
        color,
    );
}

// ---------------------------------------------------------------------------
// Быстрый CPU-размыватель + растеризатор аннотаций в BGRA для экспорта и превью
// ---------------------------------------------------------------------------

/// Создаёт размытый BGRA-фрагмент (3 прохода separable box blur) для области `rect`.
pub fn blur_region_bgra(
    src_bgra: &[u8],
    src_w: u32,
    src_h: u32,
    rect: PxRect,
    strength: f32,
) -> Option<(Vec<u8>, u32, u32)> {
    let r = rect.clamp(src_w as f32, src_h as f32);
    let rx = r.x.floor() as usize;
    let ry = r.y.floor() as usize;
    let rw = (r.w.ceil() as usize).clamp(1, (src_w as usize).saturating_sub(rx));
    let rh = (r.h.ceil() as usize).clamp(1, (src_h as usize).saturating_sub(ry));
    if rw == 0 || rh == 0 {
        return None;
    }

    // При большом размере делаем 1/2 downsample для скорости (визуально неотличимо для блюра).
    let ds = if rw.max(rh) > 240 && strength >= 10.0 { 2usize } else { 1usize };
    let dw = (rw / ds).max(1);
    let dh = (rh / ds).max(1);
    let mut buf = vec![0u8; dw * dh * 4];
    let src_stride = src_w as usize * 4;
    for y in 0..dh {
        let sy = (ry + y * ds).min(src_h as usize - 1);
        let row = &src_bgra[sy * src_stride..(sy + 1) * src_stride];
        for x in 0..dw {
            let sx = (rx + x * ds).min(src_w as usize - 1);
            let s = sx * 4;
            let d = (y * dw + x) * 4;
            buf[d] = row[s];
            buf[d + 1] = row[s + 1];
            buf[d + 2] = row[s + 2];
            buf[d + 3] = 255;
        }
    }

    let rad = ((strength / ds as f32).round() as usize).clamp(1, 24);
    let mut tmp = vec![0u8; buf.len()];
    for _ in 0..3 {
        box_blur_h(&buf, &mut tmp, dw, dh, rad);
        box_blur_v(&tmp, &mut buf, dw, dh, rad);
    }
    Some((buf, dw as u32, dh as u32))
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    for y in 0..h {
        let row = y * w * 4;
        let mut sb = 0u32;
        let mut sg = 0u32;
        let mut sr = 0u32;
        for k in -(r as isize)..=(r as isize) {
            let x = k.clamp(0, w as isize - 1) as usize;
            let idx = row + x * 4;
            sb += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sr += src[idx + 2] as u32;
        }
        for x in 0..w {
            let idx = row + x * 4;
            dst[idx] = (sb / win) as u8;
            dst[idx + 1] = (sg / win) as u8;
            dst[idx + 2] = (sr / win) as u8;
            dst[idx + 3] = 255;
            let rem_x = (x as isize - r as isize).clamp(0, w as isize - 1) as usize;
            let add_x = (x as isize + r as isize + 1).clamp(0, w as isize - 1) as usize;
            let ri = row + rem_x * 4;
            let ai = row + add_x * 4;
            sb = sb + src[ai] as u32 - src[ri] as u32;
            sg = sg + src[ai + 1] as u32 - src[ri + 1] as u32;
            sr = sr + src[ai + 2] as u32 - src[ri + 2] as u32;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    let stride = w * 4;
    for x in 0..w {
        let col = x * 4;
        let mut sb = 0u32;
        let mut sg = 0u32;
        let mut sr = 0u32;
        for k in -(r as isize)..=(r as isize) {
            let y = k.clamp(0, h as isize - 1) as usize;
            let idx = y * stride + col;
            sb += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sr += src[idx + 2] as u32;
        }
        for y in 0..h {
            let idx = y * stride + col;
            dst[idx] = (sb / win) as u8;
            dst[idx + 1] = (sg / win) as u8;
            dst[idx + 2] = (sr / win) as u8;
            dst[idx + 3] = 255;
            let rem_y = (y as isize - r as isize).clamp(0, h as isize - 1) as usize;
            let add_y = (y as isize + r as isize + 1).clamp(0, h as isize - 1) as usize;
            let ri = rem_y * stride + col;
            let ai = add_y * stride + col;
            sb = sb + src[ai] as u32 - src[ri] as u32;
            sg = sg + src[ai + 1] as u32 - src[ri + 1] as u32;
            sr = sr + src[ai + 2] as u32 - src[ri + 2] as u32;
        }
    }
}

/// Облегчённая копия аннотации для фонового экспорта (без `ID2D1Bitmap1`).
#[derive(Clone)]
pub enum ExportAnnotation {
    Pen {
        color: Color,
        width: f32,
        points: Vec<(f32, f32)>,
    },
    Rect {
        color: Color,
        width: f32,
        rect: PxRect,
    },
    Ellipse {
        color: Color,
        width: f32,
        rect: PxRect,
    },
    Arrow {
        color: Color,
        width: f32,
        from: (f32, f32),
        to: (f32, f32),
    },
    Blur {
        strength: f32,
        rect: PxRect,
    },
}

impl From<&Annotation> for ExportAnnotation {
    fn from(value: &Annotation) -> Self {
        match value {
            Annotation::Pen { color, width, points } => Self::Pen {
                color: *color,
                width: *width,
                points: points.clone(),
            },
            Annotation::Rect { color, width, rect } => Self::Rect {
                color: *color,
                width: *width,
                rect: *rect,
            },
            Annotation::Ellipse { color, width, rect } => Self::Ellipse {
                color: *color,
                width: *width,
                rect: *rect,
            },
            Annotation::Arrow { color, width, from, to } => Self::Arrow {
                color: *color,
                width: *width,
                from: *from,
                to: *to,
            },
            Annotation::Blur { strength, rect, .. } => Self::Blur {
                strength: *strength,
                rect: *rect,
            },
        }
    }
}

/// Растеризует аннотации прямо в обрезанный BGRA-буфер (`crop_x`, `crop_y` — смещение области).
pub fn rasterize_annotations_bgra(
    bgra: &mut [u8],
    w: u32,
    h: u32,
    crop_x: f32,
    crop_y: f32,
    annotations: &[ExportAnnotation],
) {
    for ann in annotations {
        match ann {
            ExportAnnotation::Blur { strength, rect } => {
                let local = PxRect {
                    x: rect.x - crop_x,
                    y: rect.y - crop_y,
                    w: rect.w,
                    h: rect.h,
                };
                let x0 = local.x.floor().max(0.0) as i32;
                let y0 = local.y.floor().max(0.0) as i32;
                let x1 = (local.x + local.w).ceil().min(w as f32) as i32;
                let y1 = (local.y + local.h).ceil().min(h as f32) as i32;
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                let rw = (x1 - x0) as u32;
                let rh = (y1 - y0) as u32;
                if let Some((blurred, bw, bh)) = blur_region_bgra(
                    bgra,
                    w,
                    h,
                    PxRect {
                        x: x0 as f32,
                        y: y0 as f32,
                        w: rw as f32,
                        h: rh as f32,
                    },
                    *strength,
                ) {
                    let dst_stride = w as usize * 4;
                    let src_stride = bw as usize * 4;
                    for dy in 0..rh as usize {
                        let sy = ((dy * bh as usize) / rh as usize).min(bh as usize - 1);
                        for dx in 0..rw as usize {
                            let sx = ((dx * bw as usize) / rw as usize).min(bw as usize - 1);
                            let s = sy * src_stride + sx * 4;
                            let d = (y0 as usize + dy) * dst_stride + (x0 as usize + dx) * 4;
                            bgra[d..d + 4].copy_from_slice(&blurred[s..s + 4]);
                        }
                    }
                }
            }
            ExportAnnotation::Pen { color, width, points } => {
                let rad = (*width * 0.5).max(0.75);
                if points.len() == 1 {
                    let (px, py) = points[0];
                    draw_capsule_bgra(bgra, w, h, px - crop_x, py - crop_y, px - crop_x, py - crop_y, rad, *color);
                } else {
                    for pair in points.windows(2) {
                        draw_capsule_bgra(
                            bgra,
                            w,
                            h,
                            pair[0].0 - crop_x,
                            pair[0].1 - crop_y,
                            pair[1].0 - crop_x,
                            pair[1].1 - crop_y,
                            rad,
                            *color,
                        );
                    }
                }
            }
            ExportAnnotation::Rect { color, width, rect } => {
                let x = rect.x - crop_x;
                let y = rect.y - crop_y;
                let rw = rect.w;
                let rh = rect.h;
                let rad = (*width * 0.5).max(0.75);
                draw_capsule_bgra(bgra, w, h, x, y, x + rw, y, rad, *color);
                draw_capsule_bgra(bgra, w, h, x + rw, y, x + rw, y + rh, rad, *color);
                draw_capsule_bgra(bgra, w, h, x + rw, y + rh, x, y + rh, rad, *color);
                draw_capsule_bgra(bgra, w, h, x, y + rh, x, y, rad, *color);
            }
            ExportAnnotation::Ellipse { color, width, rect } => {
                let rx = rect.w * 0.5;
                let ry = rect.h * 0.5;
                let cx = rect.x - crop_x + rx;
                let cy = rect.y - crop_y + ry;
                let rad = *width * 0.5;
                // Bound the deviation from the ellipse to roughly 1/8 pixel per chord.
                let segments = (std::f32::consts::TAU * rx.max(ry).sqrt()).ceil().max(12.0) as u32;
                let mut from = (cx + rx, cy);
                for step in 1..=segments {
                    let angle = std::f32::consts::TAU * step as f32 / segments as f32;
                    let (sin, cos) = angle.sin_cos();
                    let to = (cx + rx * cos, cy + ry * sin);
                    draw_capsule_bgra(bgra, w, h, from.0, from.1, to.0, to.1, rad, *color);
                    from = to;
                }
            }
            ExportAnnotation::Arrow { color, width, from, to } => {
                let fx = from.0 - crop_x;
                let fy = from.1 - crop_y;
                let tx = to.0 - crop_x;
                let ty = to.1 - crop_y;
                let dx = tx - fx;
                let dy = ty - fy;
                let len = dx.hypot(dy);
                if len < 2.0 {
                    continue;
                }
                let angle = dy.atan2(dx);
                let head_len = (len * 0.65).min((*width * 3.4).max(12.0));
                let head_half = head_len * 0.48;
                let sx = tx - angle.cos() * (head_len * 0.68);
                let sy = ty - angle.sin() * (head_len * 0.68);
                draw_capsule_bgra(bgra, w, h, fx, fy, sx, sy, (*width * 0.5).max(0.75), *color);
                let bx = tx - angle.cos() * head_len;
                let by = ty - angle.sin() * head_len;
                let px = -angle.sin() * head_half;
                let py = angle.cos() * head_half;
                fill_triangle_bgra(bgra, w, h, (tx, ty), (bx + px, by + py), (bx - px, by - py), *color);
            }
        }
    }
}

fn blend_pixel(bgra: &mut [u8], idx: usize, color: Color, cov: f32) {
    let a = (cov * color.a).clamp(0.0, 1.0);
    if a <= 0.001 {
        return;
    }
    let inv = 1.0 - a;
    bgra[idx] = (bgra[idx] as f32 * inv + color.b * 255.0 * a).round() as u8;
    bgra[idx + 1] = (bgra[idx + 1] as f32 * inv + color.g * 255.0 * a).round() as u8;
    bgra[idx + 2] = (bgra[idx + 2] as f32 * inv + color.r * 255.0 * a).round() as u8;
    bgra[idx + 3] = 255;
}

#[allow(clippy::too_many_arguments)]
fn draw_capsule_bgra(
    bgra: &mut [u8],
    w: u32,
    h: u32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    rad: f32,
    color: Color,
) {
    let x0 = (ax.min(bx) - rad - 1.5).floor().max(0.0) as i32;
    let y0 = (ay.min(by) - rad - 1.5).floor().max(0.0) as i32;
    let x1 = (ax.max(bx) + rad + 1.5).ceil().min(w as f32 - 1.0) as i32;
    let y1 = (ay.max(by) + rad + 1.5).ceil().min(h as f32 - 1.0) as i32;
    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = vx * vx + vy * vy;
    let stride = w as usize * 4;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        for px in x0..=x1 {
            let fx = px as f32 + 0.5;
            let t = if len_sq > 1e-4 {
                (((fx - ax) * vx + (fy - ay) * vy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = ax + vx * t;
            let cy = ay + vy * t;
            let dist = (fx - cx).hypot(fy - cy);
            let cov = (rad + 0.6 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let idx = py as usize * stride + px as usize * 4;
                blend_pixel(bgra, idx, color, cov);
            }
        }
    }
}

fn fill_triangle_bgra(
    bgra: &mut [u8],
    w: u32,
    h: u32,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    color: Color,
) {
    let x0 = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as i32;
    let y0 = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as i32;
    let x1 = p0.0.max(p1.0).max(p2.0).ceil().min(w as f32 - 1.0) as i32;
    let y1 = p0.1.max(p1.1).max(p2.1).ceil().min(h as f32 - 1.0) as i32;
    let edge = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| -> f32 {
        (p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)
    };
    let area = edge(p0, p1, p2);
    if area.abs() < 1e-3 {
        return;
    }
    let sign = area.signum();
    let stride = w as usize * 4;
    for py in y0..=y1 {
        let fy = py as f32 + 0.5;
        for px in x0..=x1 {
            let fx = px as f32 + 0.5;
            let e0 = edge(p0, p1, (fx, fy)) * sign;
            let e1 = edge(p1, p2, (fx, fy)) * sign;
            let e2 = edge(p2, p0, (fx, fy)) * sign;
            if e0 >= -0.5 && e1 >= -0.5 && e2 >= -0.5 {
                let idx = py as usize * stride + px as usize * 4;
                blend_pixel(bgra, idx, color, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{rasterize_annotations_bgra, Annotation, Color, ExportAnnotation, PxRect};

    #[test]
    fn exports_ellipse_outline_with_crop_offset() {
        let mut pixels = vec![0; 32 * 24 * 4];
        let annotation = Annotation::Ellipse {
            color: Color::rgb(255, 0, 0),
            width: 2.0,
            rect: PxRect {
                x: 105.0,
                y: 56.0,
                w: 22.0,
                h: 12.0,
            },
        };
        rasterize_annotations_bgra(
            &mut pixels,
            32,
            24,
            100.0,
            50.0,
            &[ExportAnnotation::from(&annotation)],
        );

        let red = |x: usize, y: usize| pixels[(y * 32 + x) * 4 + 2];
        assert!(red(5, 12) > 200);
        assert!(red(16, 6) > 200);
        assert!(red(26, 12) > 200);
        assert!(red(16, 17) > 200);
        assert_eq!(red(16, 12), 0);
        assert_eq!(red(5, 6), 0);
    }
}
