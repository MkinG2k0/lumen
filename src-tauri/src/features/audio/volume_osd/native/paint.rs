use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1PathGeometry, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};

use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Bar,
    Left,
    Right,
    Top,
    Bottom,
}

pub(super) struct RenderState {
    pub layout: Layout,
    pub theme: Theme,
    pub volume: u8,
    pub muted: bool,
    pub mic: bool,
    pub progress: f32,
    pub fill: f32,
    pub hover: bool,
    pub dragging: bool,
}

impl Layout {
    pub(super) fn new(style: &str, side: &str) -> Self {
        if style != "notch" {
            return Self::Bar;
        }
        match side {
            "right" => Self::Right,
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            _ => Self::Left,
        }
    }

    pub(super) fn size(self) -> (f64, f64) {
        match self {
            Self::Bar => (264.0, 68.0),
            Self::Left | Self::Right => (44.0, 220.0),
            Self::Top | Self::Bottom => (220.0, 44.0),
        }
    }

    pub(super) fn anchor(self) -> &'static str {
        match self {
            Self::Left => "center-left",
            Self::Right => "center-right",
            Self::Top => "top-center",
            Self::Bar | Self::Bottom => "bottom-center",
        }
    }

    pub(super) fn margin(self) -> f64 {
        if self == Self::Bar {
            10.0
        } else {
            0.0
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    fn track_shift(self, progress: f32) -> (f32, f32) {
        let t = progress.clamp(0.0, 1.0);
        let shift = 42.0 * (1.0 - t);
        match self {
            Self::Bar => (0.0, 8.0 * (1.0 - t)),
            Self::Left => (-shift, 0.0),
            Self::Right => (shift, 0.0),
            Self::Top => (0.0, -shift),
            Self::Bottom => (0.0, shift),
        }
    }

    pub(super) fn controls(self, progress: f32) -> (Rect, Rect) {
        let (track, mute) = match self {
            Self::Bar => (
                Rect::new(60.0, 18.0, 148.0, 28.0),
                Rect::new(20.0, 18.0, 28.0, 28.0),
            ),
            Self::Left => (
                Rect::new(5.0, 45.0, 32.0, 130.0),
                Rect::new(9.0, 147.0, 24.0, 24.0),
            ),
            Self::Right => (
                Rect::new(7.0, 45.0, 32.0, 130.0),
                Rect::new(11.0, 147.0, 24.0, 24.0),
            ),
            Self::Top => (
                Rect::new(45.0, 5.0, 130.0, 32.0),
                Rect::new(49.0, 9.0, 24.0, 24.0),
            ),
            Self::Bottom => (
                Rect::new(45.0, 7.0, 130.0, 32.0),
                Rect::new(49.0, 11.0, 24.0, 24.0),
            ),
        };
        let (dx, dy) = self.track_shift(progress);
        (track.translate(dx, dy), mute.translate(dx, dy))
    }

    pub(super) fn hit_body(self, point: (f32, f32), progress: f32) -> bool {
        let t = progress.clamp(0.0, 1.0);
        if t <= 0.02 {
            return false;
        }
        match self {
            Self::Bar => {
                let (_, dy) = self.track_shift(t);
                Rect::new(10.0, 10.0 + dy, 244.0, 44.0).contains(point.0, point.1)
            }
            Self::Left => Rect::new(0.0, 36.0, 42.0 * t + 2.0, 148.0).contains(point.0, point.1),
            Self::Right => {
                let h = 42.0 * t + 2.0;
                Rect::new(44.0 - h, 36.0, h, 148.0).contains(point.0, point.1)
            }
            Self::Top => Rect::new(36.0, 0.0, 148.0, 42.0 * t + 2.0).contains(point.0, point.1),
            Self::Bottom => {
                let h = 42.0 * t + 2.0;
                Rect::new(36.0, 44.0 - h, 148.0, h).contains(point.0, point.1)
            }
        }
    }

    pub(super) fn level(self, point: (f32, f32), progress: f32) -> u8 {
        let (track, _) = self.controls(progress);
        let ratio = if self.vertical() {
            (track.y + track.h - point.1) / track.h
        } else {
            (point.0 - track.x) / track.w
        };
        (ratio.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

pub(super) fn render(ctx: &GpuContext, state: &RenderState) {
    let t = state.progress.clamp(0.0, 1.0);
    if t <= 0.001 {
        return;
    }
    let (track, mute) = state.layout.controls(t);
    let silent = state.muted || state.volume == 0;

    if state.layout == Layout::Bar {
        render_bar(ctx, state, track, mute, t, silent);
    } else {
        render_notch(ctx, state, track, mute, t, silent);
    }
}

fn render_bar(
    ctx: &GpuContext,
    state: &RenderState,
    track: Rect,
    mute: Rect,
    t: f32,
    silent: bool,
) {
    let (_, dy) = state.layout.track_shift(t);
    let card = Rect::new(10.0, 10.0 + dy, 244.0, 44.0);
    let border_accent = if state.mic && state.muted {
        state.theme.warn
    } else {
        state.theme.signal
    };

    ctx.draw_card_shadow(card, 14.0, t);
    ctx.fill_rounded_rect(card, 14.0, state.theme.panel.with_alpha(t));
    ctx.stroke_rounded_rect(
        card.inset(0.5),
        13.5,
        1.0,
        state.theme.line.mix(border_accent, 0.34).with_alpha(t),
    );

    let thickness = if state.hover { 6.0 } else { 5.0 };
    let bar_y = track.y + (track.h - thickness) * 0.5;
    ctx.fill_rounded_rect(
        Rect::new(track.x, bar_y, track.w, thickness),
        thickness * 0.5,
        state.theme.ink.with_alpha(0.13 * t),
    );
    let fill = state.fill.clamp(0.0, 1.0);
    if fill > 0.001 {
        let fill_color = if silent {
            state.theme.faint.with_alpha(0.6 * t)
        } else {
            state.theme.signal.with_alpha(t)
        };
        ctx.fill_rounded_rect(
            Rect::new(track.x, bar_y, (track.w * fill).max(thickness), thickness),
            thickness * 0.5,
            fill_color,
        );
    }

    if state.hover || state.dragging {
        let thumb_r = if state.dragging { 6.5 } else { 5.5 };
        let thumb_x = track.x + track.w * fill;
        let thumb_y = track.y + track.h * 0.5;
        ctx.fill_circle(thumb_x, thumb_y + 1.0, thumb_r + 1.0, Color::rgba(0, 0, 0, 0.32 * t));
        ctx.fill_circle(thumb_x, thumb_y, thumb_r, state.theme.ink.with_alpha(t));
        ctx.stroke_circle(
            thumb_x,
            thumb_y,
            thumb_r,
            1.0,
            state.theme.panel.with_alpha(t),
        );
    }

    let icon_color = if state.mic && state.muted {
        state.theme.warn.with_alpha(t)
    } else if silent {
        state.theme.faint.with_alpha(t)
    } else {
        state.theme.ink.with_alpha(t)
    };
    draw_bar_icon(ctx, mute.center(), state.mic, silent, state.volume >= 50, icon_color);

    let num_color = if silent {
        state.theme.faint.with_alpha(t)
    } else {
        state.theme.ink.with_alpha(t)
    };
    let label = state.volume.to_string();
    ctx.draw_text(
        &label,
        Rect::new(212.0, 10.0 + dy, 34.0, 44.0),
        FontFamily::Mono,
        13.0,
        500,
        TextAlign::Right,
        true,
        false,
        num_color,
    );
}

fn render_notch(
    ctx: &GpuContext,
    state: &RenderState,
    track: Rect,
    mute: Rect,
    t: f32,
    silent: bool,
) {
    if let Some(geo) = build_notch_geometry(ctx, state.layout, t) {
        ctx.fill_path(&geo, Color::hex(0x000000));
    }

    let content_alpha = if t >= 0.25 { 1.0 } else { (t * 4.0).clamp(0.0, 1.0) };
    if content_alpha <= 0.01 {
        return;
    }

    // Трек внутри выреза (1:1 с оригиналом).
    ctx.fill_rounded_rect(track, 10.0, Color::hex_alpha(0x323234, content_alpha));

    let fill = state.fill.clamp(0.0, 1.0);
    if fill > 0.001 {
        let clip_rect = if state.layout.vertical() {
            let fill_h = track.h * fill;
            Rect::new(track.x, track.y + track.h - fill_h, track.w, fill_h)
        } else {
            Rect::new(track.x, track.y, track.w * fill, track.h)
        };
        ctx.push_clip(clip_rect);
        ctx.fill_rounded_rect(track, 10.0, Color::hex_alpha(0xf2f2f2, content_alpha));
        ctx.pop_clip();
    }

    let icon_color = if state.mic && state.muted {
        Color::hex_alpha(0xff453a, content_alpha)
    } else if fill >= 0.20 {
        Color::hex_alpha(0x545458, content_alpha)
    } else {
        Color::hex_alpha(0xa1a1a6, content_alpha)
    };
    draw_notch_icon(ctx, mute.center(), state.mic, silent, state.volume >= 50, icon_color);
}

/// Строит точную SVG-кривую выреза из оригинального `buildNotchPath` на GPU (Direct2D Bezier + Arc).
fn build_notch_geometry(ctx: &GpuContext, layout: Layout, progress: f32) -> Option<ID2D1PathGeometry> {
    let t = progress.clamp(0.0, 1.0);
    if t <= 0.001 {
        return None;
    }
    let h = 42.0 * t;
    let r = (h * 0.65).min(15.0);
    let y_arc = h - r;
    let flare_w = 10.0 + 30.0 * t.powf(0.85);
    let x0 = 40.0 - flare_w;
    let x1 = 180.0 + flare_w;
    let cp1 = flare_w * (0.45 + 0.15 * t);
    let cp2 = y_arc * (0.42 - 0.2 * t);
    let a0 = 40.0 + r;
    let a1 = 180.0 - r;

    // Преобразование координат из канонического вида (along ∈ [0..220], depth ∈ [0..44]).
    let map = |along: f32, depth: f32| match layout {
        Layout::Top => pt(along, depth),
        Layout::Bottom => pt(along, 44.0 - depth),
        Layout::Left => pt(depth, along),
        Layout::Right => pt(44.0 - depth, along),
        Layout::Bar => pt(along, depth),
    };
    let sweep = match layout {
        Layout::Top | Layout::Right => D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
        Layout::Bottom | Layout::Left | Layout::Bar => D2D1_SWEEP_DIRECTION_CLOCKWISE,
    };

    let geo = unsafe { ctx.d2d_factory.CreatePathGeometry().ok()? };
    let sink = unsafe { geo.Open().ok()? };
    unsafe {
        sink.BeginFigure(map(x0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: map(x0 + cp1, 0.0),
            point2: map(40.0, cp2),
            point3: map(40.0, y_arc),
        });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: map(a0, h),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: sweep,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(map(a1, h));
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: map(180.0, y_arc),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: sweep,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: map(180.0, cp2),
            point2: map(x1 - cp1, 0.0),
            point3: map(x1, 0.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
    }
    Some(geo.into())
}

fn draw_bar_icon(
    ctx: &GpuContext,
    (cx, cy): (f32, f32),
    mic: bool,
    silent: bool,
    loud: bool,
    color: Color,
) {
    if mic {
        draw_mic_glyph(ctx, (cx, cy), silent, color, 1.45);
        return;
    }
    // Контурный динамик (1:1 с VolumeGlyph, viewBox 18x18 -> offset -9).
    let p = |x: f32, y: f32| pt(cx + (x - 9.0), cy + (y - 9.0));
    ctx.draw_polyline(
        &[
            p(2.5, 6.75),
            p(5.8, 6.75),
            p(9.5, 3.75),
            p(9.5, 14.25),
            p(5.8, 11.25),
            p(2.5, 11.25),
        ],
        1.4,
        true,
        color,
    );
    if silent {
        ctx.draw_line(cx + 3.25, cy - 2.25, cx + 6.75, cy + 2.25, 1.45, color);
        ctx.draw_line(cx + 6.75, cy - 2.25, cx + 3.25, cy + 2.25, 1.45, color);
    } else {
        ctx.draw_polyline(
            &[p(12.2, 6.6), p(13.2, 7.8), p(13.45, 9.0), p(13.2, 10.2), p(12.2, 11.4)],
            1.4,
            false,
            color,
        );
        if loud {
            ctx.draw_polyline(
                &[p(14.1, 4.8), p(15.5, 6.8), p(16.0, 9.0), p(15.5, 11.2), p(14.1, 13.2)],
                1.4,
                false,
                color,
            );
        }
    }
}

fn draw_notch_icon(
    ctx: &GpuContext,
    (cx, cy): (f32, f32),
    mic: bool,
    silent: bool,
    loud: bool,
    color: Color,
) {
    if mic {
        draw_mic_glyph(ctx, (cx, cy), silent, color, 1.45);
        return;
    }
    // Заполненный динамик (1:1 с NotchVolumeGlyph, viewBox 20x20 -> 16px).
    let s = 16.0 / 20.0;
    let p = |x: f32, y: f32| pt(cx + (x - 10.0) * s, cy + (y - 10.0) * s);
    if let Ok(geo) = unsafe { ctx.d2d_factory.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(p(2.4, 7.7), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&[
                    p(6.2, 7.5),
                    p(10.8, 3.9),
                    p(11.4, 4.4),
                    p(11.4, 15.6),
                    p(10.8, 16.1),
                    p(6.2, 12.5),
                    p(2.4, 12.3),
                ]);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
            }
            ctx.fill_path(&geo.into(), color);
        }
    }
    if silent {
        let a = p(13.6, 7.4);
        let b = p(17.4, 12.6);
        let c = p(17.4, 7.4);
        let d = p(13.6, 12.6);
        ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.5, color);
        ctx.draw_line(c.X, c.Y, d.X, d.Y, 1.5, color);
    } else {
        ctx.draw_polyline(
            &[
                p(13.5, 7.25),
                p(14.5, 8.5),
                p(14.85, 10.0),
                p(14.5, 11.5),
                p(13.5, 12.75),
            ],
            1.4,
            false,
            color,
        );
        if loud {
            ctx.draw_polyline(
                &[
                    p(15.65, 5.3),
                    p(17.2, 7.4),
                    p(17.75, 10.0),
                    p(17.2, 12.6),
                    p(15.65, 14.7),
                ],
                1.4,
                false,
                color,
            );
        }
    }
}

fn draw_mic_glyph(ctx: &GpuContext, (cx, cy): (f32, f32), muted: bool, color: Color, stroke: f32) {
    let p = |x: f32, y: f32| pt(cx + (x - 9.0), cy + (y - 9.0));
    ctx.stroke_rounded_rect(
        Rect::new(cx - 2.25, cy - 6.75, 4.5, 8.25),
        2.25,
        stroke,
        color,
    );
    ctx.draw_polyline(
        &[
            p(3.75, 8.25),
            p(4.4, 10.9),
            p(6.4, 12.8),
            p(9.0, 13.5),
            p(11.6, 12.8),
            p(13.6, 10.9),
            p(14.25, 8.25),
        ],
        stroke,
        false,
        color,
    );
    ctx.draw_line(cx, cy + 4.5, cx, cy + 6.75, stroke, color);
    ctx.draw_line(cx - 2.5, cy + 6.75, cx + 2.5, cy + 6.75, stroke, color);
    if muted {
        ctx.draw_line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, stroke + 0.15, color);
    }
}
