use std::collections::HashMap;

use windows::Win32::System::SystemInformation::GetLocalTime;

use super::super::config::{
    HudConfig, HudFpsOptions, HudGraphOptions, HudHardwareOptions, HudScene, HudSensorItem,
    HudStyle, HudSystemOptions, HudWidget,
};
use super::super::HudTelemetrySnapshot;
use crate::features::system::hwmon::{self, HwMonSnapshot, HwNode, HwSensor};
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect};

pub(super) const PAD: f32 = 8.0;
pub(super) const GRID_STEP: f64 = 8.0;

pub(super) fn active_scene(cfg: &HudConfig) -> Option<&HudScene> {
    cfg.scenes
        .iter()
        .find(|s| s.id == cfg.active_scene_id)
        .or_else(|| cfg.scenes.first())
}

pub(super) fn scene_bounds(widgets: &[HudWidget]) -> (f32, f32) {
    let mut max_w = 0.0f64;
    let mut max_h = 0.0f64;
    for w in widgets {
        max_w = max_w.max(w.x + w.w);
        max_h = max_h.max(w.y + w.h);
    }
    (max_w.max(120.0) as f32, max_h.max(40.0) as f32)
}

/// Возвращает логическую позицию контейнера виджетов внутри монитора (в DIP).
pub(super) fn container_origin(
    cfg: &HudConfig,
    scene: &HudScene,
    mon_w_dip: f32,
    mon_h_dip: f32,
) -> (f32, f32, f32, f32) {
    let scale = (scene.style.scale as f32).clamp(0.5, 3.0);
    let (bw, bh) = scene_bounds(&scene.widgets);
    let sw = bw * scale;
    let sh = bh * scale;
    let ox = cfg.offset_x as f32;
    let oy = cfg.offset_y as f32;
    let (x, y) = match cfg.anchor.as_str() {
        "top-right" => ((mon_w_dip - sw - ox).max(0.0), oy),
        "bottom-left" => (ox, (mon_h_dip - sh - oy).max(0.0)),
        "bottom-right" => (
            (mon_w_dip - sw - ox).max(0.0),
            (mon_h_dip - sh - oy).max(0.0),
        ),
        _ => (ox, oy),
    };
    (x, y, sw, sh)
}

pub(super) fn edit_banner_rects(mon_w_dip: f32) -> (Rect, Rect) {
    let banner_w = 472.0f32.min((mon_w_dip - 32.0).max(260.0));
    let banner_h = 38.0;
    let banner = Rect::new((mon_w_dip - banner_w) * 0.5, 16.0, banner_w, banner_h);
    let btn_w = 104.0;
    let btn = Rect::new(banner.right() - btn_w - 10.0, banner.y + 6.0, btn_w, 26.0);
    (banner, btn)
}

pub(super) struct RenderState<'a> {
    pub cfg: &'a HudConfig,
    pub scene: &'a HudScene,
    pub telemetry: &'a HudTelemetrySnapshot,
    pub hwmon: &'a HwMonSnapshot,
    pub sensor_history: &'a HashMap<String, Vec<f64>>,
    pub origin_x: f32,
    pub origin_y: f32,
    pub win_w_dip: f32,
    pub win_h_dip: f32,
    pub drag_override: Option<(&'a str, f64, f64)>,
    pub hover_widget: Option<&'a str>,
    pub hover_done_btn: bool,
}

pub(super) fn render(ctx: &GpuContext, r: &RenderState<'_>) {
    let style = &r.scene.style;
    let scale = (style.scale as f32).clamp(0.5, 3.0);

    if r.cfg.edit_mode {
        ctx.fill_rounded_rect(
            Rect::new(0.0, 0.0, r.win_w_dip, r.win_h_dip),
            0.0,
            Color::rgba(0, 0, 0, 0.22),
        );
        let (banner, btn) = edit_banner_rects(r.win_w_dip);
        ctx.draw_card_shadow(banner, 12.0, 1.0);
        ctx.fill_rounded_rect(banner, 12.0, Color::rgba(13, 13, 15, 0.95));
        ctx.stroke_rounded_rect(banner.inset(0.5), 11.5, 1.0, Color::rgba(255, 255, 255, 0.16));

        ctx.draw_text(
            "Режим перемещения оверлея",
            Rect::new(banner.x + 14.0, banner.y, 195.0, banner.h),
            FontFamily::Sans,
            12.0,
            500,
            TextAlign::Left,
            true,
            true,
            Color::hex(0xffffff),
        );
        ctx.draw_text(
            "Перетащите блоки мышью",
            Rect::new(banner.x + 206.0, banner.y, (btn.x - (banner.x + 212.0)).max(20.0), banner.h),
            FontFamily::Sans,
            11.5,
            400,
            TextAlign::Left,
            true,
            true,
            Color::rgba(255, 255, 255, 0.55),
        );
        let btn_bg = if r.hover_done_btn {
            Color::rgba(255, 255, 255, 0.88)
        } else {
            Color::hex(0xffffff)
        };
        ctx.fill_rounded_rect(btn, 8.0, btn_bg);
        ctx.draw_text(
            "Зафиксировать",
            btn,
            FontFamily::Sans,
            11.0,
            600,
            TextAlign::Center,
            true,
            false,
            Color::hex(0x000000),
        );
    }

    for widget in &r.scene.widgets {
        let (wx, wy) = match r.drag_override {
            Some((id, dx, dy)) if id == widget.id => (dx, dy),
            _ => (widget.x, widget.y),
        };
        let rect = Rect::new(
            r.origin_x + wx as f32 * scale,
            r.origin_y + wy as f32 * scale,
            widget.w as f32 * scale,
            widget.h as f32 * scale,
        );
        draw_widget(ctx, widget, style, scale, rect, r.telemetry, r.hwmon, r.sensor_history);

        if r.cfg.edit_mode {
            let hovered = r.hover_widget == Some(widget.id.as_str())
                || matches!(r.drag_override, Some((id, _, _)) if id == widget.id);
            let ring_color = if hovered {
                Color::rgba(255, 255, 255, 0.85)
            } else {
                Color::rgba(255, 255, 255, 0.38)
            };
            let rad = widget
                .style_override
                .as_ref()
                .and_then(|o| o.border_radius)
                .unwrap_or(style.border_radius) as f32
                * scale;
            ctx.stroke_rounded_rect(rect, rad.max(6.0), 1.5, ring_color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_widget(
    ctx: &GpuContext,
    widget: &HudWidget,
    style: &HudStyle,
    scale: f32,
    rect: Rect,
    telemetry: &HudTelemetrySnapshot,
    hwmon: &HwMonSnapshot,
    sensor_history: &HashMap<String, Vec<f64>>,
) {
    let ov = widget.style_override.as_ref();
    let bg_opacity = ov.and_then(|o| o.bg_opacity).unwrap_or(style.bg_opacity) as f32;
    let bg_hex = ov
        .and_then(|o| o.bg_color.as_deref())
        .unwrap_or(&style.bg_color);
    let radius = ov.and_then(|o| o.border_radius).unwrap_or(style.border_radius) as f32 * scale;
    let font_size = ov.and_then(|o| o.font_size).unwrap_or(style.font_size) as f32 * scale;
    let text_shadow = ov.and_then(|o| o.text_shadow).unwrap_or(style.text_shadow);
    let pad_x = style.padding as f32 * scale;
    let pad_y = (style.padding as f32 * 0.7).max(4.0) * scale;

    let bg = parse_hex(bg_hex, Color::hex(0x0b0b0e)).with_alpha(bg_opacity);
    ctx.fill_rounded_rect(rect, radius, bg);
    if style.border_opacity > 0.001 {
        ctx.stroke_rounded_rect(
            rect.inset(0.5),
            (radius - 0.5).max(0.0),
            1.0,
            Color::rgba(255, 255, 255, style.border_opacity as f32),
        );
    }

    let inner = Rect::new(
        rect.x + pad_x,
        rect.y + pad_y,
        (rect.w - pad_x * 2.0).max(8.0),
        (rect.h - pad_y * 2.0).max(8.0),
    );
    ctx.push_clip(rect);

    match widget.kind.as_str() {
        "fps" => {
            let opt = widget.fps.clone().unwrap_or_default();
            let accent = parse_hex(
                ov.and_then(|o| o.accent.as_deref()).unwrap_or(&style.accent_fps),
                Color::hex(0x4ade80),
            );
            draw_fps_widget(ctx, inner, &opt, style, telemetry, accent, font_size, text_shadow);
        }
        "hardware" => {
            let opt = widget.hardware.clone().unwrap_or_default();
            let accent = parse_hex(
                ov.and_then(|o| o.accent.as_deref())
                    .unwrap_or_else(|| category_accent(&opt.category, style)),
                Color::hex(0x60a5fa),
            );
            draw_hardware_widget(
                ctx,
                inner,
                &widget.title,
                &opt,
                style,
                hwmon,
                accent,
                font_size,
                text_shadow,
            );
        }
        "graph" => {
            let opt = widget.graph.clone().unwrap_or_default();
            let color = parse_hex(
                ov.and_then(|o| o.accent.as_deref())
                    .or(opt.color.as_deref())
                    .unwrap_or(&style.accent_fps),
                Color::hex(0x4ade80),
            );
            draw_graph_widget(
                ctx,
                inner,
                &widget.title,
                &opt,
                style,
                telemetry,
                hwmon,
                sensor_history,
                color,
                font_size,
                text_shadow,
            );
        }
        _ => {
            let opt = widget.system.clone().unwrap_or_default();
            let accent = parse_hex(
                ov.and_then(|o| o.accent.as_deref()).unwrap_or(&style.accent_sys),
                Color::hex(0x94a3b8),
            );
            draw_system_widget(ctx, inner, &opt, telemetry, accent, font_size, text_shadow);
        }
    }

    ctx.pop_clip();
}

#[allow(clippy::too_many_arguments)]
fn draw_fps_widget(
    ctx: &GpuContext,
    inner: Rect,
    opt: &HudFpsOptions,
    style: &HudStyle,
    t: &HudTelemetrySnapshot,
    accent: Color,
    fs: f32,
    shadow: bool,
) {
    let is_spike = t.frametime_ms > 0.0 && t.frametime_ms >= style.thresholds.frametime_spike_ms;
    let ft_color = if is_spike {
        Color::hex(0xf87171)
    } else {
        Color::rgba(255, 255, 255, 0.85)
    };
    let ink = Color::hex(0xf4f4f5);

    if opt.compact_row {
        let api = if opt.show_api && !t.graphics_api.is_empty() {
            t.graphics_api.as_str()
        } else {
            "FPS"
        };
        let fps_txt = if t.fps > 0.0 {
            format!("{}", t.fps.round() as u64)
        } else {
            "—".into()
        };
        let api_w = ctx.measure_text_width(api, FontFamily::Mono, fs, 600);
        draw_mono(ctx, api, Rect::new(inner.x, inner.y, api_w + 4.0, inner.h), fs, 600, TextAlign::Left, accent, shadow);
        let fps_x = inner.x + api_w + 6.0;
        let fps_w = ctx.measure_text_width(&fps_txt, FontFamily::Mono, fs * 1.15, 700);
        draw_mono(ctx, &fps_txt, Rect::new(fps_x, inner.y, fps_w + 4.0, inner.h), fs * 1.15, 700, TextAlign::Left, ink, shadow);

        let mut right = inner.right();
        if opt.show_frametime {
            let ft = if t.frametime_ms > 0.0 {
                format!("{:.1}ms", t.frametime_ms)
            } else {
                "—".into()
            };
            let w = ctx.measure_text_width(&ft, FontFamily::Mono, fs * 0.88, 500) + 4.0;
            draw_mono(ctx, &ft, Rect::new(right - w, inner.y, w, inner.h), fs * 0.88, 500, TextAlign::Right, ft_color, shadow);
            right -= w + 8.0;
        }
        if opt.show_low1 && right > fps_x + fps_w + 16.0 {
            let low1 = if t.low_1_fps > 0.0 {
                format!("1% {}", t.low_1_fps.round() as u64)
            } else {
                "1% —".into()
            };
            let w = (right - (fps_x + fps_w + 8.0)).max(20.0);
            draw_mono(ctx, &low1, Rect::new(fps_x + fps_w + 8.0, inner.y, w, inner.h), fs * 0.88, 400, TextAlign::Center, Color::rgba(255, 255, 255, 0.80), shadow);
        }
        return;
    }

    let mut y = inner.y;
    let top_h = (fs * 1.55).max(16.0);
    if opt.show_fps {
        let fps_txt = if t.fps > 0.0 {
            format!("{}", t.fps.round() as u64)
        } else {
            "—".into()
        };
        let fps_w = ctx.measure_text_width(&fps_txt, FontFamily::Mono, fs * 1.45, 700);
        draw_mono(ctx, &fps_txt, Rect::new(inner.x, y, fps_w + 4.0, top_h), fs * 1.45, 700, TextAlign::Left, accent, shadow);
        let api = if opt.show_api && !t.graphics_api.is_empty() {
            t.graphics_api.to_uppercase()
        } else {
            "FPS".into()
        };
        draw_mono(
            ctx,
            &api,
            Rect::new(inner.x + fps_w + 6.0, y + 2.0, 72.0, top_h - 2.0),
            fs * 0.8,
            500,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.65),
            shadow,
        );
    }
    if opt.show_frametime {
        let ft = if t.frametime_ms > 0.0 {
            format!("{:.1} ms", t.frametime_ms)
        } else {
            "— ms".into()
        };
        draw_mono(ctx, &ft, Rect::new(inner.x, y, inner.w, top_h), fs * 0.95, 500, TextAlign::Right, ft_color, shadow);
    }
    y += top_h + 2.0;

    if opt.show_process {
        if let Some(ref proc_name) = t.target_process {
            if !proc_name.is_empty() {
                let ph = fs * 1.05;
                draw_mono(
                    ctx,
                    proc_name,
                    Rect::new(inner.x, y, inner.w, ph),
                    fs * 0.78,
                    400,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.55),
                    shadow,
                );
                y += ph + 2.0;
            }
        }
    }

    let mut stats: Vec<(&str, String)> = Vec::new();
    let fmt_v = |v: f64| if v > 0.0 { format!("{}", v.round() as u64) } else { "—".into() };
    if opt.show_avg {
        stats.push(("AVG", fmt_v(t.avg_fps)));
    }
    if opt.show_min {
        stats.push(("MIN", fmt_v(t.min_fps)));
    }
    if opt.show_max {
        stats.push(("MAX", fmt_v(t.max_fps)));
    }
    if opt.show_low1 {
        stats.push(("1%", fmt_v(t.low_1_fps)));
    }
    if opt.show_low01 {
        stats.push(("0.1%", fmt_v(t.low_01_fps)));
    }
    if !stats.is_empty() {
        let sh = fs * 1.1;
        let mut sx = inner.x;
        let sfs = fs * 0.82;
        for (lbl, val) in stats {
            let lw = ctx.measure_text_width(lbl, FontFamily::Mono, sfs, 400);
            draw_mono(ctx, lbl, Rect::new(sx, y, lw + 3.0, sh), sfs, 400, TextAlign::Left, Color::rgba(255, 255, 255, 0.50), shadow);
            sx += lw + 4.0;
            let vw = ctx.measure_text_width(&val, FontFamily::Mono, sfs, 500);
            draw_mono(ctx, &val, Rect::new(sx, y, vw + 3.0, sh), sfs, 500, TextAlign::Left, Color::rgba(255, 255, 255, 0.85), shadow);
            sx += vw + 9.0;
            if sx > inner.right() - 10.0 {
                break;
            }
        }
        y += sh + 3.0;
    }

    if opt.graph_mode != "none" {
        let gh = (inner.bottom() - y).max(0.0);
        if gh >= 12.0 {
            draw_mini_graph(
                ctx,
                Rect::new(inner.x, y, inner.w, gh),
                &t.frametime_history,
                accent,
                Some(style.thresholds.frametime_spike_ms),
                if opt.graph_mode == "bars" { "bars" } else { "line" },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hardware_widget(
    ctx: &GpuContext,
    inner: Rect,
    title: &str,
    opt: &HudHardwareOptions,
    style: &HudStyle,
    hwmon: &HwMonSnapshot,
    accent: Color,
    fs: f32,
    shadow: bool,
) {
    let ink = Color::hex(0xf4f4f5);
    let upper_title = title.to_uppercase();

    if opt.layout == "list" {
        let hdr_h = fs * 1.15;
        draw_mono(ctx, &upper_title, Rect::new(inner.x, inner.y, inner.w, hdr_h), fs * 0.82, 600, TextAlign::Left, accent, shadow);
        let mut y = inner.y + hdr_h + 3.0;
        let row_h = fs * 1.25;
        for item in &opt.items {
            if y + row_h > inner.bottom() + 2.0 {
                break;
            }
            let sensor = resolve_hud_sensor(item, hwmon);
            let tone = sensor_tone_color(sensor, item.warn_at, item.crit_at, style).unwrap_or(ink);
            let lbl = if !item.label.is_empty() {
                item.label.as_str()
            } else if let Some(s) = sensor {
                s.name.as_str()
            } else {
                item.auto_role.as_deref().unwrap_or("Датчик")
            };
            let val = format_hud_sensor_value(sensor, item.show_unit);
            let vw = ctx.measure_text_width(&val, FontFamily::Mono, fs * 0.92, 500) + 4.0;
            draw_mono(ctx, lbl, Rect::new(inner.x, y, (inner.w - vw - 6.0).max(20.0), row_h), fs * 0.92, 400, TextAlign::Left, Color::rgba(255, 255, 255, 0.65), shadow);
            draw_mono(ctx, &val, Rect::new(inner.right() - vw, y, vw, row_h), fs * 0.92, 500, TextAlign::Right, tone, shadow);
            y += row_h + 2.0;
        }
        return;
    }

    // "row" и "grid": заголовок слева, значения справа в одну аккуратную строку
    let title_fs = if opt.layout == "grid" { fs * 0.85 } else { fs };
    let val_fs = if opt.layout == "grid" { fs * 0.92 } else { fs };
    let tw = ctx.measure_text_width(&upper_title, FontFamily::Mono, title_fs, 600) + 4.0;
    draw_mono(ctx, &upper_title, Rect::new(inner.x, inner.y, tw, inner.h), title_fs, 600, TextAlign::Left, accent, shadow);

    let mut right = inner.right();
    for item in opt.items.iter().rev() {
        let sensor = resolve_hud_sensor(item, hwmon);
        let tone = sensor_tone_color(sensor, item.warn_at, item.crit_at, style).unwrap_or(ink);
        let val = format_hud_sensor_value(sensor, item.show_unit);
        let vw = ctx.measure_text_width(&val, FontFamily::Mono, val_fs, 500) + 2.0;
        if right - vw < inner.x + tw + 4.0 {
            break;
        }
        draw_mono(ctx, &val, Rect::new(right - vw, inner.y, vw, inner.h), val_fs, 500, TextAlign::Right, tone, shadow);
        right -= vw;
        if !item.label.is_empty() {
            let lfs = val_fs * 0.85;
            let lw = ctx.measure_text_width(&item.label, FontFamily::Mono, lfs, 400) + 4.0;
            if right - lw >= inner.x + tw + 4.0 {
                draw_mono(
                    ctx,
                    &item.label,
                    Rect::new(right - lw, inner.y, lw, inner.h),
                    lfs,
                    400,
                    TextAlign::Right,
                    Color::rgba(255, 255, 255, 0.55),
                    shadow,
                );
                right -= lw;
            }
        }
        right -= 9.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_graph_widget(
    ctx: &GpuContext,
    inner: Rect,
    title: &str,
    opt: &HudGraphOptions,
    style: &HudStyle,
    t: &HudTelemetrySnapshot,
    hwmon: &HwMonSnapshot,
    sensor_history: &HashMap<String, Vec<f64>>,
    color: Color,
    fs: f32,
    shadow: bool,
) {
    let sensor = if opt.source == "sensor" {
        let probe = HudSensorItem {
            sensor_id: opt.sensor_id.clone().unwrap_or_default(),
            auto_role: opt.auto_role.clone(),
            ..Default::default()
        };
        resolve_hud_sensor(&probe, hwmon)
    } else {
        None
    };

    let current_text = if opt.source == "frametime" {
        if t.frametime_ms > 0.0 {
            format!("{:.1} ms", t.frametime_ms)
        } else {
            "—".into()
        }
    } else {
        format_hud_sensor_value(sensor, true)
    };

    let label = if !opt.label.is_empty() {
        opt.label.as_str()
    } else {
        title
    };
    let hdr_h = fs * 1.15;
    let cw = ctx.measure_text_width(&current_text, FontFamily::Mono, fs * 0.85, 600) + 4.0;
    draw_mono(
        ctx,
        label,
        Rect::new(inner.x, inner.y, (inner.w - cw - 6.0).max(20.0), hdr_h),
        fs * 0.85,
        400,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.75),
        shadow,
    );
    draw_mono(
        ctx,
        &current_text,
        Rect::new(inner.right() - cw, inner.y, cw, hdr_h),
        fs * 0.85,
        600,
        TextAlign::Right,
        color,
        shadow,
    );

    let body_y = inner.y + hdr_h + 4.0;
    let body_h = (inner.bottom() - body_y).max(0.0);
    if opt.mode == "bar" {
        let bar_h = 8.0f32.min(body_h.max(4.0));
        let bar_y = body_y + (body_h - bar_h) * 0.5;
        let max_v = opt.max.unwrap_or(100.0);
        let min_v = opt.min.unwrap_or(0.0);
        let cur_v = if opt.source == "frametime" {
            t.frametime_ms
        } else {
            sensor.and_then(|s| s.value).unwrap_or(0.0)
        };
        let pct = ((cur_v - min_v) / (max_v - min_v).max(1.0)).clamp(0.0, 1.0) as f32;
        ctx.fill_rounded_rect(
            Rect::new(inner.x, bar_y, inner.w, bar_h),
            bar_h * 0.5,
            Color::rgba(255, 255, 255, 0.15),
        );
        if pct > 0.005 {
            ctx.fill_rounded_rect(
                Rect::new(inner.x, bar_y, (inner.w * pct).max(bar_h), bar_h),
                bar_h * 0.5,
                color,
            );
        }
    } else if body_h >= 12.0 {
        let empty = Vec::new();
        let values: &[f64] = if opt.source == "frametime" {
            &t.frametime_history
        } else if let Some(s) = sensor {
            sensor_history.get(&s.id).map(Vec::as_slice).unwrap_or(&empty)
        } else {
            &empty
        };
        let spike = if opt.source == "frametime" {
            Some(style.thresholds.frametime_spike_ms)
        } else {
            None
        };
        draw_mini_graph(
            ctx,
            Rect::new(inner.x, body_y, inner.w, body_h),
            values,
            color,
            spike,
            if opt.mode == "sparkline" { "sparkline" } else { "line" },
        );
    }
}

fn draw_system_widget(
    ctx: &GpuContext,
    inner: Rect,
    opt: &HudSystemOptions,
    t: &HudTelemetrySnapshot,
    accent: Color,
    fs: f32,
    shadow: bool,
) {
    let mut left = inner.x;
    if opt.show_clock {
        let lt = unsafe { GetLocalTime() };
        let clock = format!("{:02}:{:02}", lt.wHour, lt.wMinute);
        let w = ctx.measure_text_width(&clock, FontFamily::Mono, fs, 600) + 4.0;
        draw_mono(ctx, &clock, Rect::new(left, inner.y, w, inner.h), fs, 600, TextAlign::Left, accent, shadow);
        left += w + 8.0;
    }
    if opt.show_session_timer {
        let timer = format_session_timer(t.session_secs);
        let w = ctx.measure_text_width(&timer, FontFamily::Mono, fs * 0.88, 400) + 4.0;
        draw_mono(ctx, &timer, Rect::new(left, inner.y, w, inner.h), fs * 0.88, 400, TextAlign::Left, Color::rgba(255, 255, 255, 0.75), shadow);
        left += w + 8.0;
    }

    let mut right = inner.right();
    if opt.show_api && !t.graphics_api.is_empty() {
        let w = ctx.measure_text_width(&t.graphics_api, FontFamily::Mono, fs * 0.85, 500) + 4.0;
        draw_mono(ctx, &t.graphics_api, Rect::new(right - w, inner.y, w, inner.h), fs * 0.85, 500, TextAlign::Right, accent, shadow);
        right -= w + 8.0;
    }
    if opt.show_process {
        if let Some(ref proc_name) = t.target_process {
            if !proc_name.is_empty() && right > left + 16.0 {
                let w = (right - left).min(140.0);
                draw_mono(
                    ctx,
                    proc_name,
                    Rect::new(right - w, inner.y, w, inner.h),
                    fs * 0.85,
                    400,
                    TextAlign::Right,
                    Color::rgba(255, 255, 255, 0.65),
                    shadow,
                );
            }
        }
    }
}

fn draw_mini_graph(
    ctx: &GpuContext,
    rect: Rect,
    values: &[f64],
    color: Color,
    spike_at: Option<f64>,
    mode: &str,
) {
    let fallback = [0.0, 0.0];
    let pts = if values.is_empty() { &fallback[..] } else { values };
    let mut max_v = spike_at.unwrap_or(16.7).max(1.0);
    let mut min_v = if mode == "sparkline" { f64::INFINITY } else { 0.0 };
    for &v in pts {
        if v.is_finite() {
            max_v = max_v.max(v);
            if mode == "sparkline" {
                min_v = min_v.min(v);
            }
        }
    }
    if !min_v.is_finite() {
        min_v = 0.0;
    }
    let span = (max_v - min_v).max(1.0);

    if mode == "bars" {
        let count = pts.len().min(48);
        let slice = &pts[pts.len() - count..];
        let bar_w = rect.w / (count.max(1) as f32);
        for (idx, &val) in slice.iter().enumerate() {
            let norm = ((val - min_v) / span).clamp(0.06, 1.0) as f32;
            let bh = norm * rect.h;
            let is_spike = spike_at.is_some_and(|s| val >= s);
            let c = if is_spike {
                Color::hex(0xf87171).with_alpha(0.95)
            } else {
                color.with_alpha(0.80)
            };
            ctx.fill_rounded_rect(
                Rect::new(
                    rect.x + idx as f32 * bar_w + 0.5,
                    rect.bottom() - bh,
                    (bar_w - 1.0).max(1.0),
                    bh,
                ),
                0.6,
                c,
            );
        }
        return;
    }

    let mut poly = Vec::with_capacity(pts.len());
    let denom = (pts.len().saturating_sub(1)).max(1) as f32;
    for (idx, &val) in pts.iter().enumerate() {
        let x = if pts.len() == 1 {
            rect.right()
        } else {
            rect.x + (idx as f32 / denom) * rect.w
        };
        let norm = ((val - min_v) / span).clamp(0.0, 1.0) as f32;
        let y = rect.bottom() - norm * (rect.h - 4.0).max(1.0) - 2.0;
        poly.push(pt(x, y));
    }
    ctx.draw_polyline(&poly, 1.6, false, color);
}

#[allow(clippy::too_many_arguments)]
fn draw_mono(
    ctx: &GpuContext,
    text: &str,
    rect: Rect,
    size: f32,
    weight: u16,
    align: TextAlign,
    color: Color,
    shadow: bool,
) {
    if shadow {
        ctx.draw_text(
            text,
            rect.translate(0.0, 1.0),
            FontFamily::Mono,
            size,
            weight,
            align,
            true,
            true,
            Color::rgba(0, 0, 0, 0.82),
        );
    }
    ctx.draw_text(text, rect, FontFamily::Mono, size, weight, align, true, true, color);
}

fn parse_hex(hex: &str, fallback: Color) -> Color {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(v) = u32::from_str_radix(clean, 16) {
            return Color::hex(v);
        }
    } else if clean.len() == 3 {
        let bytes = clean.as_bytes();
        let hex6 = format!(
            "{0}{0}{1}{1}{2}{2}",
            bytes[0] as char, bytes[1] as char, bytes[2] as char
        );
        if let Ok(v) = u32::from_str_radix(&hex6, 16) {
            return Color::hex(v);
        }
    }
    fallback
}

fn category_accent<'a>(category: &str, style: &'a HudStyle) -> &'a str {
    match category {
        "cpu" => &style.accent_cpu,
        "gpu" => &style.accent_gpu,
        "ram" => &style.accent_ram,
        _ => &style.accent_sys,
    }
}

fn sensor_tone_color(
    sensor: Option<&HwSensor>,
    warn_at: Option<f64>,
    crit_at: Option<f64>,
    style: &HudStyle,
) -> Option<Color> {
    let s = sensor?;
    let v = s.value?;
    if !v.is_finite() {
        return None;
    }
    if crit_at.is_some_and(|c| v >= c) {
        return Some(Color::hex(0xf87171));
    }
    if warn_at.is_some_and(|w| v >= w) {
        return Some(Color::hex(0xfbbf24));
    }
    if s.sensor_type == "Temperature" {
        if v >= style.thresholds.temp_crit {
            return Some(Color::hex(0xf87171));
        }
        if v >= style.thresholds.temp_warn {
            return Some(Color::hex(0xfbbf24));
        }
    } else if s.sensor_type == "Load" && v >= style.thresholds.load_warn {
        return Some(Color::hex(0xfbbf24));
    }
    None
}

fn collect_sensors<'a>(nodes: &'a [HwNode], pred: impl Fn(&HwNode) -> bool) -> Vec<&'a HwSensor> {
    let mut out = Vec::new();
    for hw in nodes {
        if pred(hw) {
            out.extend(hw.sensors.iter());
        }
    }
    out
}

fn resolve_auto_role<'a>(role: &str, nodes: &'a [HwNode]) -> Option<&'a HwSensor> {
    let cpu = collect_sensors(nodes, |n| n.hardware_type == "Cpu");
    let gpu = collect_sensors(nodes, |n| n.hardware_type.starts_with("Gpu"));
    let mem = collect_sensors(nodes, |n| n.hardware_type == "Memory");
    let board = collect_sensors(nodes, |n| {
        matches!(
            n.hardware_type.as_str(),
            "Motherboard" | "SuperIO" | "EmbeddedController"
        )
    });
    let find_ci = |list: &[&'a HwSensor], st: &str, needle: &str| -> Option<&'a HwSensor> {
        list.iter()
            .copied()
            .find(|s| s.sensor_type == st && s.name.to_lowercase().contains(needle))
    };
    let find_eq = |list: &[&'a HwSensor], st: &str, exact: &str| -> Option<&'a HwSensor> {
        list.iter()
            .copied()
            .find(|s| s.sensor_type == st && s.name.eq_ignore_ascii_case(exact))
    };
    let find_first = |list: &[&'a HwSensor], st: &str| -> Option<&'a HwSensor> {
        list.iter().copied().find(|s| s.sensor_type == st)
    };

    match role {
        "cpu_temp" => find_ci(&cpu, "Temperature", "package")
            .or_else(|| find_ci(&cpu, "Temperature", "tctl"))
            .or_else(|| find_ci(&cpu, "Temperature", "core max"))
            .or_else(|| find_ci(&cpu, "Temperature", "core average"))
            .or_else(|| find_first(&cpu, "Temperature")),
        "cpu_load" => find_eq(&cpu, "Load", "cpu total").or_else(|| find_first(&cpu, "Load")),
        "cpu_clock" => find_ci(&cpu, "Clock", "core #1")
            .or_else(|| {
                cpu.iter()
                    .copied()
                    .find(|s| s.sensor_type == "Clock" && !s.name.to_lowercase().contains("bus"))
            })
            .or_else(|| find_first(&cpu, "Clock")),
        "cpu_power" => find_ci(&cpu, "Power", "package").or_else(|| find_first(&cpu, "Power")),
        "cpu_fan" => find_ci(&board, "Fan", "cpu")
            .or_else(|| {
                board
                    .iter()
                    .copied()
                    .find(|s| s.sensor_type == "Fan" && s.value.unwrap_or(0.0) > 0.0)
            })
            .or_else(|| find_first(&board, "Fan")),
        "gpu_temp" => find_ci(&gpu, "Temperature", "gpu core")
            .or_else(|| find_first(&gpu, "Temperature")),
        "gpu_hotspot" => find_ci(&gpu, "Temperature", "hot spot"),
        "gpu_load" => find_eq(&gpu, "Load", "gpu core").or_else(|| find_first(&gpu, "Load")),
        "gpu_clock" => find_ci(&gpu, "Clock", "gpu core").or_else(|| find_first(&gpu, "Clock")),
        "gpu_power" => find_ci(&gpu, "Power", "package")
            .or_else(|| find_ci(&gpu, "Power", "total"))
            .or_else(|| find_ci(&gpu, "Power", "board"))
            .or_else(|| find_first(&gpu, "Power")),
        "gpu_fan" => find_first(&gpu, "Fan"),
        "ram_used" => find_ci(&mem, "Data", "used").or_else(|| find_first(&mem, "Data")),
        "ram_load" => find_eq(&mem, "Load", "memory").or_else(|| find_first(&mem, "Load")),
        "vram_used" => gpu
            .iter()
            .copied()
            .find(|s| {
                (s.sensor_type == "SmallData" || s.sensor_type == "Data")
                    && s.name.to_lowercase().contains("memory used")
            })
            .or_else(|| find_ci(&gpu, "SmallData", "used")),
        "board_temp" => find_ci(&board, "Temperature", "system")
            .or_else(|| find_ci(&board, "Temperature", "motherboard"))
            .or_else(|| find_ci(&board, "Temperature", "vrm"))
            .or_else(|| find_first(&board, "Temperature")),
        _ => None,
    }
}

pub(super) fn resolve_hud_sensor<'a>(
    item: &HudSensorItem,
    snap: &'a HwMonSnapshot,
) -> Option<&'a HwSensor> {
    let raw = item.sensor_id.trim();
    if !raw.is_empty() {
        if let Some(found) = hwmon::resolve_sensor_id_in(snap, raw) {
            return Some(found);
        }
    }
    if let Some(ref role) = item.auto_role {
        return resolve_auto_role(role, &snap.hardware);
    }
    None
}

fn format_hud_sensor_value(sensor: Option<&HwSensor>, show_unit: bool) -> String {
    let Some(s) = sensor else {
        return "—".into();
    };
    let Some(v) = s.value else {
        return "—".into();
    };
    if !v.is_finite() {
        return "—".into();
    }
    if !show_unit {
        return match s.sensor_type.as_str() {
            "Temperature" => format!("{v:.1}°"),
            "Fan" | "Clock" => format!("{}", v.round() as i64),
            "Voltage" => format!("{v:.3}"),
            "Power" => format!("{v:.1}"),
            "Load" | "Control" | "Level" => format!("{:.0}%", v),
            "Throughput" => {
                if v >= 1_048_576.0 {
                    format!("{:.1}M", v / 1_048_576.0)
                } else if v >= 1024.0 {
                    format!("{:.0}K", v / 1024.0)
                } else {
                    format!("{}", v.round() as i64)
                }
            }
            _ => format!("{v:.1}"),
        };
    }
    match s.sensor_type.as_str() {
        "Temperature" => format!("{v:.1} °C"),
        "Fan" => format!("{} RPM", v.round() as i64),
        "Voltage" => format!("{v:.3} V"),
        "Power" => format!("{v:.1} W"),
        "Clock" => format!("{} MHz", v.round() as i64),
        "Load" | "Control" | "Level" => {
            if (v.fract()).abs() < 0.05 {
                format!("{:.0} %", v)
            } else {
                format!("{v:.1} %")
            }
        }
        "Throughput" => {
            if v >= 1_048_576.0 {
                format!("{:.1} MB/s", v / 1_048_576.0)
            } else if v >= 1024.0 {
                format!("{:.0} KB/s", v / 1024.0)
            } else {
                format!("{} B/s", v.round() as i64)
            }
        }
        "SmallData" => {
            if v >= 1024.0 {
                format!("{:.1} GB", v / 1024.0)
            } else {
                format!("{} MB", v.round() as i64)
            }
        }
        "Data" => format!("{v:.1} GB"),
        _ => {
            if s.unit.is_empty() {
                format!("{v:.1}")
            } else {
                format!("{v:.1} {}", s.unit)
            }
        }
    }
}

fn format_session_timer(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
