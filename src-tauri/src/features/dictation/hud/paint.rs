use super::HudContent;
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect, Theme};

pub(super) const SHADOW_PAD: f32 = 14.0;
pub(super) const CARD_W: f32 = 420.0;
const CARD_MIN_H: f32 = 68.0;
const CARD_MAX_H: f32 = 204.0;
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 13.0;
const HEADER_H: f32 = 22.0;
const HEADER_GAP: f32 = 8.0;
const MAX_DISPLAY_CHARS: usize = 260;

pub(super) fn trim_tail_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let skip = count - max_chars;
    let tail: String = trimmed.chars().skip(skip).collect();
    // Avoid starting mid-word when possible.
    let clean = tail
        .find(' ')
        .filter(|&idx| idx < 32)
        .map_or(tail.as_str(), |idx| tail[idx + 1..].trim_start());
    format!("…{clean}")
}

pub(super) fn display_body_text(content: &HudContent) -> Option<String> {
    match content {
        HudContent::Downloading { file, .. } => Some(format!("Загрузка модели {file}")),
        HudContent::Loading => Some("Загрузка модели TinyASR в память…".into()),
        HudContent::Listening {
            text,
            locked,
            hotkey_label,
            ..
        } => {
            if text.trim().is_empty() {
                if *locked {
                    Some(format!("Говорите… нажмите {hotkey_label} для завершения"))
                } else {
                    Some(format!("Говорите… отпустите {hotkey_label}"))
                }
            } else {
                Some(trim_tail_chars(text, MAX_DISPLAY_CHARS))
            }
        }
        HudContent::Finalizing { text, .. } => {
            if text.trim().is_empty() {
                Some("Финализация…".into())
            } else {
                Some(trim_tail_chars(text, MAX_DISPLAY_CHARS))
            }
        }
        HudContent::Done { text, copied } => {
            let trimmed = trim_tail_chars(text, MAX_DISPLAY_CHARS);
            if !trimmed.is_empty() {
                Some(trimmed)
            } else if *copied {
                Some("Текст скопирован в буфер обмена".into())
            } else {
                Some("Текст вставлен в поле".into())
            }
        }
        HudContent::Empty => Some("Речь не распознана".into()),
        HudContent::Error { message } => Some(trim_tail_chars(message, 220)),
    }
}

pub(super) fn measure_card_height(ctx: &GpuContext, content: &HudContent) -> f32 {
    let body_w = CARD_W - PAD_X * 2.0;
    let extra = match content {
        HudContent::Downloading { .. } => 14.0 + 18.0, // progress bar + caption
        _ => {
            let body = display_body_text(content).unwrap_or_default();
            if body.is_empty() {
                0.0
            } else {
                ctx.measure_text_height(&body, body_w, FontFamily::Sans, 13.5, 400)
                    .ceil()
                    .max(19.0)
            }
        }
    };
    (PAD_Y * 2.0 + HEADER_H + HEADER_GAP + extra).clamp(CARD_MIN_H, CARD_MAX_H)
}

fn accent_color(content: &HudContent, theme: Theme) -> Color {
    match content {
        HudContent::Listening { .. } => theme.warn,
        HudContent::Done { .. } => Color::hex(0x34d399),
        HudContent::Error { .. } => theme.warn,
        HudContent::Empty => theme.muted,
        HudContent::Downloading { .. } | HudContent::Loading | HudContent::Finalizing { .. } => {
            theme.signal
        }
    }
}

pub(super) fn render(
    ctx: &GpuContext,
    theme: Theme,
    content: &HudContent,
    card_h: f32,
    alpha: f32,
    phase_secs: f32,
) {
    let card = Rect::new(SHADOW_PAD, SHADOW_PAD, CARD_W, card_h);
    let accent = accent_color(content, theme);

    ctx.draw_card_shadow(card, 16.0, alpha);
    ctx.fill_rounded_rect(card, 16.0, theme.panel.with_alpha(0.96 * alpha));
    ctx.stroke_rounded_rect(
        card.inset(0.75),
        15.25,
        1.5,
        theme.line.mix(accent, 0.42).with_alpha(alpha),
    );

    // Header row.
    let header_y = card.y + PAD_Y;
    let icon_cx = card.x + PAD_X + 7.0;
    let icon_cy = header_y + HEADER_H * 0.5;
    let title_x = card.x + PAD_X + 22.0;

    let status_label = match content {
        HudContent::Downloading { .. } => "Загрузка TinyASR",
        HudContent::Loading => "Подготовка",
        HudContent::Listening { .. } => "Слушаю",
        HudContent::Finalizing { .. } => "Финализация",
        HudContent::Done { copied: true, .. } => "Скопировано в буфер",
        HudContent::Done { copied: false, .. } => "Вставлено",
        HudContent::Empty => "Тишина",
        HudContent::Error { .. } => "Ошибка",
    };

    match content {
        HudContent::Listening { level, .. } => {
            let pulse = 0.55 + 0.45 * (phase_secs * 5.0).sin().abs();
            ctx.fill_circle(icon_cx, icon_cy, 7.0, accent.with_alpha(0.22 * pulse * alpha));
            ctx.fill_circle(icon_cx, icon_cy, 4.0, accent.with_alpha(alpha));
            // 5 reactive audio bars beside status label.
            let label_w = ctx.measure_text_width(status_label, FontFamily::Sans, 12.0, 600);
            let bars_x = title_x + label_w + 10.0;
            for i in 0..5 {
                let phase = phase_secs * 8.0 + i as f32 * 0.9;
                let wave = 0.3 + 0.7 * phase.sin().abs();
                let energy = (*level * 1.45).clamp(0.08, 1.0);
                let h = (4.0 + 12.0 * energy * wave).min(16.0);
                let bx = bars_x + i as f32 * 4.5;
                let by = icon_cy - h * 0.5;
                ctx.fill_rounded_rect(
                    Rect::new(bx, by, 2.5, h),
                    1.25,
                    accent.with_alpha((0.55 + 0.45 * energy) * alpha),
                );
            }
        }
        HudContent::Downloading { .. } | HudContent::Loading | HudContent::Finalizing { .. } => {
            let orbit_a = phase_secs * 4.2;
            ctx.stroke_circle(icon_cx, icon_cy, 5.5, 1.4, accent.with_alpha(0.28 * alpha));
            ctx.fill_circle(
                icon_cx + orbit_a.cos() * 5.5,
                icon_cy + orbit_a.sin() * 5.5,
                2.1,
                accent.with_alpha(alpha),
            );
        }
        HudContent::Done { .. } => {
            let p = |x: f32, y: f32| pt(icon_cx + x, icon_cy + y);
            ctx.draw_polyline(
                &[p(-5.0, 0.5), p(-1.5, 4.0), p(5.0, -3.5)],
                1.8,
                false,
                accent.with_alpha(alpha),
            );
        }
        HudContent::Empty => {
            ctx.stroke_circle(icon_cx, icon_cy, 4.5, 1.4, accent.with_alpha(alpha));
        }
        HudContent::Error { .. } => {
            ctx.draw_line(
                icon_cx - 4.0,
                icon_cy - 4.0,
                icon_cx + 4.0,
                icon_cy + 4.0,
                1.7,
                accent.with_alpha(alpha),
            );
            ctx.draw_line(
                icon_cx + 4.0,
                icon_cy - 4.0,
                icon_cx - 4.0,
                icon_cy + 4.0,
                1.7,
                accent.with_alpha(alpha),
            );
        }
    }

    // Right-aligned badges.
    let mut right_cursor = card.right() - PAD_X;
    let draw_badge = |right: &mut f32, text: &str, color: Color, bg_alpha: f32| {
        let tw = ctx.measure_text_width(text, FontFamily::Mono, 10.0, 500);
        let bw = tw + 10.0;
        let bx = *right - bw;
        let r = Rect::new(bx, header_y + 2.5, bw, 17.0);
        ctx.fill_rounded_rect(r, 5.0, theme.surface.with_alpha(bg_alpha * alpha));
        ctx.stroke_rounded_rect(r.inset(0.5), 4.5, 1.0, theme.line.with_alpha(0.9 * alpha));
        ctx.draw_text(
            text,
            r,
            FontFamily::Mono,
            10.0,
            500,
            TextAlign::Center,
            true,
            false,
            color.with_alpha(alpha),
        );
        *right = bx - 5.0;
    };

    match content {
        HudContent::Listening {
            lang,
            target_is_input,
            locked,
            elapsed_secs,
            ..
        } => {
            let mins = elapsed_secs / 60;
            let secs = elapsed_secs % 60;
            let timer = format!("{mins}:{secs:02}");
            let tw = ctx.measure_text_width(&timer, FontFamily::Mono, 10.5, 500);
            ctx.draw_text(
                &timer,
                Rect::new(right_cursor - tw, header_y, tw, HEADER_H),
                FontFamily::Mono,
                10.5,
                500,
                TextAlign::Right,
                true,
                false,
                theme.muted.with_alpha(alpha),
            );
            right_cursor -= tw + 8.0;
            draw_badge(
                &mut right_cursor,
                if *target_is_input {
                    "В поле"
                } else {
                    "В буфер"
                },
                theme.muted,
                0.85,
            );
            if *locked {
                draw_badge(&mut right_cursor, "Закреплено", theme.warn, 0.92);
            }
            draw_badge(&mut right_cursor, &lang.to_ascii_uppercase(), theme.signal, 0.9);
        }
        HudContent::Finalizing {
            lang,
            target_is_input,
            ..
        } => {
            draw_badge(
                &mut right_cursor,
                if *target_is_input {
                    "В поле"
                } else {
                    "В буфер"
                },
                theme.muted,
                0.85,
            );
            draw_badge(&mut right_cursor, &lang.to_ascii_uppercase(), theme.signal, 0.9);
        }
        HudContent::Downloading {
            downloaded_mb,
            total_mb,
            ..
        } => {
            let label = format!("{downloaded_mb:.1} / {total_mb:.1} МБ");
            let tw = ctx.measure_text_width(&label, FontFamily::Mono, 10.0, 500);
            ctx.draw_text(
                &label,
                Rect::new(right_cursor - tw, header_y, tw, HEADER_H),
                FontFamily::Mono,
                10.0,
                500,
                TextAlign::Right,
                true,
                false,
                theme.muted.with_alpha(alpha),
            );
            right_cursor -= tw + 6.0;
        }
        _ => {}
    }

    let title_w = (right_cursor - title_x).max(40.0);
    ctx.draw_text(
        status_label,
        Rect::new(title_x, header_y, title_w, HEADER_H),
        FontFamily::Sans,
        12.0,
        600,
        TextAlign::Left,
        true,
        true,
        theme.ink.with_alpha(alpha),
    );

    // Body.
    let body_y = header_y + HEADER_H + HEADER_GAP;
    let body_w = CARD_W - PAD_X * 2.0;
    let body_h = (card.bottom() - PAD_Y - body_y).max(16.0);

    if let HudContent::Downloading { file, progress, .. } = content {
        let track = Rect::new(card.x + PAD_X, body_y + 2.0, body_w, 6.0);
        ctx.fill_rounded_rect(track, 3.0, theme.meter.with_alpha(alpha));
        let fill_w = (track.w * progress.clamp(0.0, 1.0)).max(if *progress > 0.0 { 6.0 } else { 0.0 });
        if fill_w > 0.0 {
            ctx.fill_rounded_rect(
                Rect::new(track.x, track.y, fill_w, track.h),
                3.0,
                theme.signal.with_alpha(alpha),
            );
        }
        let pct = (progress.clamp(0.0, 1.0) * 100.0).round() as u32;
        ctx.draw_text(
            &format!("{file} · {pct}%"),
            Rect::new(card.x + PAD_X, body_y + 13.0, body_w, 16.0),
            FontFamily::Mono,
            10.5,
            400,
            TextAlign::Left,
            true,
            true,
            theme.faint.with_alpha(alpha),
        );
        return;
    }

    let is_placeholder = matches!(
        content,
        HudContent::Listening { text, .. } if text.trim().is_empty()
    ) || matches!(content, HudContent::Loading | HudContent::Empty);
    let body_color = match content {
        HudContent::Error { .. } => theme.warn,
        _ if is_placeholder => theme.faint,
        _ => theme.ink,
    };
    let body_text = display_body_text(content).unwrap_or_default();
    if !body_text.is_empty() {
        ctx.draw_text_wrapped(
            &body_text,
            Rect::new(card.x + PAD_X, body_y, body_w, body_h),
            FontFamily::Sans,
            13.5,
            400,
            body_color.with_alpha(alpha),
        );
    }
}
