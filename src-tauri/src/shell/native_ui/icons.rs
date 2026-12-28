//! Векторные иконки в стиле Lucide (24×24, плавные дуги `AddArc`, скруглённые стыки),
//! рисуемые аппаратно через Direct2D `ID2D1PathGeometry` без эмодзи и грубых ломаных.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows_numerics::Vector2;

use super::gpu::GpuContext;
use super::theme::{pt, Color, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Wifi,
    WifiOff,
    Bluetooth,
    Moon,
    Sun,
    Cloud,
    CloudRain,
    Volume2,
    VolumeX,
    Mic,
    MicOff,
    Settings,
    Power,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Download,
    Folder,
    FileText,
    Image,
    Bell,
    BellOff,
    RefreshCw,
    Search,
    X,
    Minus,
    Square,
    Pin,
    PinOff,
    Shield,
    Play,
}

struct Mapper {
    ox: f32,
    oy: f32,
    s: f32,
}

impl Mapper {
    fn from_rect(r: Rect) -> Self {
        let side = r.w.min(r.h);
        Self {
            ox: r.x + (r.w - side) * 0.5,
            oy: r.y + (r.h - side) * 0.5,
            s: side / 24.0,
        }
    }

    fn p(&self, x: f32, y: f32) -> Vector2 {
        pt(self.ox + x * self.s, self.oy + y * self.s)
    }

    fn r(&self, v: f32) -> f32 {
        v * self.s
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(self.ox + x * self.s, self.oy + y * self.s, w * self.s, h * self.s)
    }
}

fn arc_seg(
    to: Vector2,
    rx: f32,
    ry: f32,
    clockwise: bool,
    large: bool,
) -> D2D1_ARC_SEGMENT {
    D2D1_ARC_SEGMENT {
        point: to,
        size: D2D_SIZE_F {
            width: rx.max(0.01),
            height: ry.max(0.01),
        },
        rotationAngle: 0.0,
        sweepDirection: if clockwise {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        },
        arcSize: if large {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    }
}

fn stroke_arc(
    gpu: &GpuContext,
    from: Vector2,
    to: Vector2,
    rx: f32,
    ry: f32,
    clockwise: bool,
    large: bool,
    stroke: f32,
    color: Color,
) {
    let Ok(geo) = (unsafe { gpu.d2d_factory().CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { geo.Open() }) else {
        return;
    };
    unsafe {
        sink.BeginFigure(from, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&arc_seg(to, rx, ry, clockwise, large));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = sink.Close();
    }
    gpu.stroke_path(&geo, stroke, color);
}

/// Рисует чёткую векторную иконку Lucide, центрированную внутри `rect`.
pub fn draw_icon(gpu: &GpuContext, icon: Icon, rect: Rect, stroke: f32, color: Color) {
    if color.a <= 0.001 || rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let m = Mapper::from_rect(rect);
    let sw = stroke.max(1.0);

    match icon {
        Icon::Wifi | Icon::WifiOff => {
            // 3 концентрические дуги вокруг (12, 20) + точка.
            let c = (12.0f32, 20.0f32);
            for rad in [13.2f32, 9.0, 4.9] {
                let ang = 42.0f32.to_radians();
                let x0 = c.0 - rad * ang.sin();
                let y0 = c.1 - rad * ang.cos();
                let x1 = c.0 + rad * ang.sin();
                let y1 = y0;
                stroke_arc(
                    gpu,
                    m.p(x0, y0),
                    m.p(x1, y1),
                    m.r(rad),
                    m.r(rad),
                    true,
                    false,
                    sw,
                    color,
                );
            }
            gpu.fill_circle(m.ox + 12.0 * m.s, m.oy + 19.6 * m.s, (sw * 0.72).max(1.1), color);
            if icon == Icon::WifiOff {
                let a = m.p(3.0, 3.0);
                let b = m.p(21.0, 21.0);
                gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, Color::hex(0xf87171).with_alpha(color.a));
            }
        }
        Icon::Bluetooth => {
            let pts = [
                m.p(7.0, 7.0),
                m.p(17.0, 17.0),
                m.p(12.0, 22.0),
                m.p(12.0, 2.0),
                m.p(17.0, 7.0),
                m.p(7.0, 17.0),
            ];
            gpu.draw_polyline(&pts, sw, false, color);
        }
        Icon::Moon => {
            // Классический Lucide полумесяц: внешняя дуга 270° + внутренняя дуга-вырез.
            let Ok(geo) = (unsafe { gpu.d2d_factory().CreatePathGeometry() }) else {
                return;
            };
            let Ok(sink) = (unsafe { geo.Open() }) else {
                return;
            };
            unsafe {
                sink.BeginFigure(m.p(12.0, 3.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&arc_seg(m.p(21.0, 12.0), m.r(9.0), m.r(9.0), false, true));
                sink.AddArc(&arc_seg(m.p(12.0, 3.0), m.r(6.35), m.r(6.35), true, false));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
            }
            gpu.stroke_path(&geo, sw, color);
        }
        Icon::Sun => {
            gpu.stroke_circle(m.ox + 12.0 * m.s, m.oy + 12.0 * m.s, m.r(4.2), sw, color);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p0 = m.p(12.0 + 7.2 * a.cos(), 12.0 + 7.2 * a.sin());
                let p1 = m.p(12.0 + 9.8 * a.cos(), 12.0 + 9.8 * a.sin());
                gpu.draw_line(p0.X, p0.Y, p1.X, p1.Y, sw, color);
            }
        }
        Icon::Cloud | Icon::CloudRain => {
            let dy = if icon == Icon::CloudRain { -2.2 } else { 0.8 };
            let Ok(geo) = (unsafe { gpu.d2d_factory().CreatePathGeometry() }) else {
                return;
            };
            let Ok(sink) = (unsafe { geo.Open() }) else {
                return;
            };
            unsafe {
                sink.BeginFigure(m.p(17.5, 17.5 + dy), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(m.p(7.5, 17.5 + dy));
                sink.AddArc(&arc_seg(m.p(7.5, 9.5 + dy), m.r(4.0), m.r(4.0), true, false));
                sink.AddArc(&arc_seg(m.p(16.8, 10.5 + dy), m.r(5.2), m.r(5.2), true, false));
                sink.AddArc(&arc_seg(m.p(17.5, 17.5 + dy), m.r(3.6), m.r(3.6), true, false));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
            }
            gpu.stroke_path(&geo, sw, color);
            if icon == Icon::CloudRain {
                let drop = Color::hex(0x60a5fa).with_alpha(color.a);
                for (x0, y0) in [(8.5, 18.2), (12.5, 18.8), (16.2, 18.2)] {
                    let a = m.p(x0, y0);
                    let b = m.p(x0 - 1.1, y0 + 3.2);
                    gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, drop);
                }
            }
        }
        Icon::Volume2 | Icon::VolumeX => {
            let body = [
                m.p(11.0, 5.0),
                m.p(6.0, 9.0),
                m.p(2.5, 9.0),
                m.p(2.5, 15.0),
                m.p(6.0, 15.0),
                m.p(11.0, 19.0),
            ];
            gpu.draw_polyline(&body, sw, true, color);
            if icon == Icon::VolumeX {
                let a1 = m.p(15.5, 9.2);
                let b1 = m.p(21.0, 14.8);
                let a2 = m.p(21.0, 9.2);
                let b2 = m.p(15.5, 14.8);
                gpu.draw_line(a1.X, a1.Y, b1.X, b1.Y, sw, color);
                gpu.draw_line(a2.X, a2.Y, b2.X, b2.Y, sw, color);
            } else {
                stroke_arc(
                    gpu,
                    m.p(15.2, 8.6),
                    m.p(15.2, 15.4),
                    m.r(4.8),
                    m.r(4.8),
                    true,
                    false,
                    sw,
                    color,
                );
                stroke_arc(
                    gpu,
                    m.p(18.6, 5.6),
                    m.p(18.6, 18.4),
                    m.r(8.6),
                    m.r(8.6),
                    true,
                    false,
                    sw,
                    color,
                );
            }
        }
        Icon::Mic | Icon::MicOff => {
            gpu.stroke_rounded_rect(m.rect(9.0, 2.5, 6.0, 11.0), m.r(3.0), sw, color);
            stroke_arc(
                gpu,
                m.p(5.2, 10.5),
                m.p(18.8, 10.5),
                m.r(6.8),
                m.r(6.8),
                false,
                false,
                sw,
                color,
            );
            let s0 = m.p(12.0, 17.3);
            let s1 = m.p(12.0, 21.5);
            gpu.draw_line(s0.X, s0.Y, s1.X, s1.Y, sw, color);
            let b0 = m.p(8.5, 21.5);
            let b1 = m.p(15.5, 21.5);
            gpu.draw_line(b0.X, b0.Y, b1.X, b1.Y, sw, color);
            if icon == Icon::MicOff {
                let x0 = m.p(3.0, 3.0);
                let x1 = m.p(21.0, 21.0);
                gpu.draw_line(x0.X, x0.Y, x1.X, x1.Y, sw, color);
            }
        }
        Icon::Settings => {
            // Монохромная шестерёнка (8 симметричных зубцов + внутреннее кольцо).
            let mut pts = Vec::with_capacity(32);
            let teeth = 8usize;
            let r_in = 7.1f32;
            let r_out = 9.7f32;
            let step = std::f32::consts::TAU / teeth as f32;
            for i in 0..teeth {
                let base = i as f32 * step;
                let angles = [
                    (base - step * 0.28, r_in),
                    (base - step * 0.16, r_out),
                    (base + step * 0.16, r_out),
                    (base + step * 0.28, r_in),
                ];
                for (ang, rad) in angles {
                    pts.push(m.p(12.0 + rad * ang.cos(), 12.0 + rad * ang.sin()));
                }
            }
            gpu.draw_polyline(&pts, sw, true, color);
            gpu.stroke_circle(m.ox + 12.0 * m.s, m.oy + 12.0 * m.s, m.r(3.1), sw, color);
        }
        Icon::Power => {
            stroke_arc(
                gpu,
                m.p(17.8, 6.2),
                m.p(6.2, 6.2),
                m.r(8.2),
                m.r(8.2),
                true,
                true,
                sw,
                color,
            );
            let a = m.p(12.0, 2.5);
            let b = m.p(12.0, 12.0);
            gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
        }
        Icon::ChevronUp => {
            gpu.draw_polyline(&[m.p(6.0, 15.0), m.p(12.0, 9.0), m.p(18.0, 15.0)], sw, false, color);
        }
        Icon::ChevronDown => {
            gpu.draw_polyline(&[m.p(6.0, 9.0), m.p(12.0, 15.0), m.p(18.0, 9.0)], sw, false, color);
        }
        Icon::ChevronLeft => {
            gpu.draw_polyline(&[m.p(15.0, 6.0), m.p(9.0, 12.0), m.p(15.0, 18.0)], sw, false, color);
        }
        Icon::ChevronRight => {
            gpu.draw_polyline(&[m.p(9.0, 6.0), m.p(15.0, 12.0), m.p(9.0, 18.0)], sw, false, color);
        }
        Icon::Download => {
            let a = m.p(12.0, 3.0);
            let b = m.p(12.0, 15.0);
            gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
            gpu.draw_polyline(&[m.p(7.0, 10.5), m.p(12.0, 15.5), m.p(17.0, 10.5)], sw, false, color);
            gpu.draw_polyline(&[m.p(4.0, 16.5), m.p(4.0, 20.0), m.p(20.0, 20.0), m.p(20.0, 16.5)], sw, false, color);
        }
        Icon::Folder => {
            gpu.draw_polyline(
                &[
                    m.p(3.0, 6.5),
                    m.p(9.5, 6.5),
                    m.p(11.5, 9.0),
                    m.p(21.0, 9.0),
                    m.p(21.0, 19.0),
                    m.p(3.0, 19.0),
                ],
                sw,
                true,
                color,
            );
        }
        Icon::FileText => {
            gpu.draw_polyline(
                &[
                    m.p(6.0, 3.0),
                    m.p(14.0, 3.0),
                    m.p(18.5, 7.5),
                    m.p(18.5, 21.0),
                    m.p(6.0, 21.0),
                ],
                sw,
                true,
                color,
            );
            gpu.draw_polyline(&[m.p(14.0, 3.0), m.p(14.0, 7.5), m.p(18.5, 7.5)], sw, false, color);
            let l1a = m.p(9.0, 12.5);
            let l1b = m.p(15.5, 12.5);
            let l2a = m.p(9.0, 16.5);
            let l2b = m.p(15.5, 16.5);
            gpu.draw_line(l1a.X, l1a.Y, l1b.X, l1b.Y, sw, color);
            gpu.draw_line(l2a.X, l2a.Y, l2b.X, l2b.Y, sw, color);
        }
        Icon::Image => {
            gpu.stroke_rounded_rect(m.rect(3.0, 4.0, 18.0, 16.0), m.r(2.5), sw, color);
            gpu.fill_circle(m.ox + 8.5 * m.s, m.oy + 9.2 * m.s, m.r(1.4), color);
            gpu.draw_polyline(&[m.p(4.0, 18.0), m.p(10.0, 12.5), m.p(13.5, 16.0), m.p(16.5, 13.0), m.p(20.5, 17.5)], sw, false, color);
        }
        Icon::Bell | Icon::BellOff => {
            let Ok(geo) = (unsafe { gpu.d2d_factory().CreatePathGeometry() }) else {
                return;
            };
            let Ok(sink) = (unsafe { geo.Open() }) else {
                return;
            };
            unsafe {
                sink.BeginFigure(m.p(6.0, 10.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&arc_seg(m.p(18.0, 10.0), m.r(6.0), m.r(6.5), true, false));
                sink.AddLine(m.p(18.5, 15.0));
                sink.AddLine(m.p(20.5, 17.5));
                sink.AddLine(m.p(3.5, 17.5));
                sink.AddLine(m.p(5.5, 15.0));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
            }
            gpu.stroke_path(&geo, sw, color);
            stroke_arc(
                gpu,
                m.p(9.8, 20.2),
                m.p(14.2, 20.2),
                m.r(2.4),
                m.r(2.4),
                false,
                false,
                sw,
                color,
            );
            if icon == Icon::BellOff {
                let a = m.p(3.0, 3.0);
                let b = m.p(21.0, 21.0);
                gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
            }
        }
        Icon::RefreshCw => {
            stroke_arc(
                gpu,
                m.p(19.5, 10.0),
                m.p(17.5, 17.5),
                m.r(7.8),
                m.r(7.8),
                false,
                true,
                sw,
                color,
            );
            gpu.draw_polyline(&[m.p(16.2, 5.8), m.p(19.8, 9.8), m.p(15.2, 10.6)], sw, false, color);
        }
        Icon::Search => {
            gpu.stroke_circle(m.ox + 10.8 * m.s, m.oy + 10.8 * m.s, m.r(6.5), sw, color);
            let a = m.p(15.6, 15.6);
            let b = m.p(20.5, 20.5);
            gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
        }
        Icon::X => {
            let a1 = m.p(6.0, 6.0);
            let b1 = m.p(18.0, 18.0);
            let a2 = m.p(18.0, 6.0);
            let b2 = m.p(6.0, 18.0);
            gpu.draw_line(a1.X, a1.Y, b1.X, b1.Y, sw, color);
            gpu.draw_line(a2.X, a2.Y, b2.X, b2.Y, sw, color);
        }
        Icon::Minus => {
            let a = m.p(5.0, 12.0);
            let b = m.p(19.0, 12.0);
            gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
        }
        Icon::Square => {
            gpu.stroke_rounded_rect(m.rect(5.0, 5.0, 14.0, 14.0), m.r(2.2), sw, color);
        }
        Icon::Pin | Icon::PinOff => {
            let a = m.p(12.0, 15.5);
            let b = m.p(12.0, 21.5);
            gpu.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
            gpu.draw_polyline(
                &[
                    m.p(8.5, 4.0),
                    m.p(15.5, 4.0),
                    m.p(14.5, 11.0),
                    m.p(17.5, 15.0),
                    m.p(6.5, 15.0),
                    m.p(9.5, 11.0),
                ],
                sw,
                true,
                color,
            );
            if icon == Icon::PinOff {
                let x0 = m.p(3.0, 3.0);
                let x1 = m.p(21.0, 21.0);
                gpu.draw_line(x0.X, x0.Y, x1.X, x1.Y, sw, color);
            }
        }
        Icon::Shield => {
            gpu.draw_polyline(
                &[
                    m.p(12.0, 3.0),
                    m.p(19.5, 6.0),
                    m.p(19.5, 12.5),
                    m.p(12.0, 21.0),
                    m.p(4.5, 12.5),
                    m.p(4.5, 6.0),
                ],
                sw,
                true,
                color,
            );
        }
        Icon::Play => {
            let Ok(geo) = (unsafe { gpu.d2d_factory().CreatePathGeometry() }) else {
                return;
            };
            let Ok(sink) = (unsafe { geo.Open() }) else {
                return;
            };
            unsafe {
                sink.BeginFigure(m.p(7.5, 5.0), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&[m.p(19.0, 12.0), m.p(7.5, 19.0)]);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
            }
            gpu.fill_path(&geo, color);
        }
    }
}
