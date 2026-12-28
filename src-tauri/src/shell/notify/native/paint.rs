use super::NoticeItem;
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect, Theme};
use crate::shell::notify::{NoticeTone, COLLAPSED_VISIBLE, MAX_STACK_ITEMS};

pub(super) const SHADOW_PAD: f32 = 12.0;
const CARD_W: f32 = 328.0;
const CARD_COMPACT_W: f32 = 292.0;
const CARD_H: f32 = 68.0;
const CARD_COMPACT_H: f32 = 52.0;
const COLLAPSED_PEEK: f32 = 11.0;
const COLLAPSED_COMPACT_PEEK: f32 = 9.0;
const EXPANDED_GAP: f32 = 8.0;
const EXPANDED_COMPACT_GAP: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HitAction {
    Card(u64),
    Close(u64),
}

impl HitAction {
    pub(super) fn id(self) -> u64 {
        match self {
            Self::Card(id) | Self::Close(id) => id,
        }
    }
}

pub(super) fn card_width(compact: bool) -> f32 {
    if compact {
        CARD_COMPACT_W
    } else {
        CARD_W
    }
}

pub(super) fn stack_height(count: usize, expanded: bool, compact: bool) -> f32 {
    let card_h = if compact { CARD_COMPACT_H } else { CARD_H };
    if count <= 1 {
        return card_h;
    }
    if expanded {
        let visible = count.min(MAX_STACK_ITEMS) as f32;
        let gap = if compact {
            EXPANDED_COMPACT_GAP
        } else {
            EXPANDED_GAP
        };
        visible * card_h + (visible - 1.0) * gap
    } else {
        let visible = count.min(COLLAPSED_VISIBLE) as f32;
        let peek = if compact {
            COLLAPSED_COMPACT_PEEK
        } else {
            COLLAPSED_PEEK
        };
        card_h + (visible - 1.0) * peek
    }
}

struct CardSlot {
    rect: Rect,
    close_rect: Rect,
    opacity: f32,
    interactive: bool,
}

fn card_slot(
    index: usize,
    position: &str,
    compact: bool,
    expand_t: f32,
    logical_w: f32,
    logical_h: f32,
) -> CardSlot {
    let is_top = position.starts_with("top");
    let dir = if is_top { 1.0 } else { -1.0 };
    let cw = card_width(compact);
    let ch = if compact { CARD_COMPACT_H } else { CARD_H };
    let gap = if compact {
        EXPANDED_COMPACT_GAP
    } else {
        EXPANDED_GAP
    };
    let peek = if compact {
        COLLAPSED_COMPACT_PEEK
    } else {
        COLLAPSED_PEEK
    };

    let vis_idx = index.min(COLLAPSED_VISIBLE - 1) as f32;
    let collapsed_y = dir * vis_idx * peek;
    let collapsed_scale = (1.0 - vis_idx * 0.055).max(0.84);
    let collapsed_opacity = if index < COLLAPSED_VISIBLE {
        (1.0 - index as f32 * 0.14).max(0.0)
    } else {
        0.0
    };

    let expanded_y = dir * index as f32 * (ch + gap);
    let t = expand_t.clamp(0.0, 1.0);
    let translate_y = collapsed_y + (expanded_y - collapsed_y) * t;
    let scale = collapsed_scale + (1.0 - collapsed_scale) * t;
    let opacity = collapsed_opacity + (1.0 - collapsed_opacity) * t;

    let base_y = if is_top {
        SHADOW_PAD
    } else {
        logical_h - SHADOW_PAD - ch
    };
    let w = cw * scale;
    let h = ch * scale;
    let x = (logical_w - w) * 0.5;
    let y = if is_top {
        base_y + translate_y
    } else {
        base_y + (ch - h) + translate_y
    };
    let rect = Rect::new(x, y, w, h);
    let close_rect = Rect::new(
        rect.right() - (if compact { 10.0 } else { 12.0 }) - 20.0,
        rect.y + (rect.h - 20.0) * 0.5,
        20.0,
        20.0,
    );
    CardSlot {
        rect,
        close_rect,
        opacity,
        interactive: index == 0 || t > 0.25,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn hit_test(
    items: &[NoticeItem],
    position: &str,
    compact: bool,
    expand_t: f32,
    logical_w: f32,
    logical_h: f32,
    lx: f32,
    ly: f32,
) -> Option<HitAction> {
    // Проверяем от передней карточки (index 0) к задним.
    for (index, item) in items.iter().take(MAX_STACK_ITEMS).enumerate() {
        let slot = card_slot(index, position, compact, expand_t, logical_w, logical_h);
        if !slot.interactive || slot.opacity <= 0.05 {
            continue;
        }
        if slot.close_rect.contains(lx, ly) {
            return Some(HitAction::Close(item.id));
        }
        if slot.rect.contains(lx, ly) {
            return Some(HitAction::Card(item.id));
        }
    }
    None
}

pub(super) struct RenderState<'a> {
    pub theme: Theme,
    pub items: &'a [NoticeItem],
    pub enter_progress: &'a [f32],
    pub position: &'a str,
    pub compact: bool,
    pub expand_t: f32,
    pub logical_w: f32,
    pub logical_h: f32,
    pub hover_hit: Option<HitAction>,
}

pub(super) fn render(ctx: &GpuContext, state: &RenderState<'_>) {
    let count = state.items.len().min(MAX_STACK_ITEMS);
    // Рисуем от задних карточек к передней (index 0 сверху).
    for index in (0..count).rev() {
        let item = &state.items[index];
        let enter = state.enter_progress.get(index).copied().unwrap_or(1.0);
        let slot = card_slot(
            index,
            state.position,
            state.compact,
            state.expand_t,
            state.logical_w,
            state.logical_h,
        );
        let alpha = slot.opacity * enter;
        if alpha <= 0.01 {
            continue;
        }
        let (dx, dy) = enter_offset(state.position, enter);
        let card = slot.rect.translate(dx, dy);
        let close_rect = slot.close_rect.translate(dx, dy);
        draw_card(ctx, state, item, card, close_rect, alpha);
    }
}

fn enter_offset(position: &str, enter: f32) -> (f32, f32) {
    let rem = 1.0 - enter.clamp(0.0, 1.0);
    if position.ends_with("left") {
        (-14.0 * rem, 0.0)
    } else if position.ends_with("right") {
        (14.0 * rem, 0.0)
    } else if position.starts_with("top") {
        (0.0, -10.0 * rem)
    } else {
        (0.0, 10.0 * rem)
    }
}

fn accent_sides(position: &str) -> (bool, bool) {
    if position.ends_with("center") {
        (true, true)
    } else if position.ends_with("left") {
        (false, true)
    } else {
        (true, false)
    }
}

fn tone_colors(tone: NoticeTone, theme: Theme) -> (Color, Color, f32) {
    // (accent, border_mix_color, mix_amount)
    match tone {
        NoticeTone::Success => {
            let accent = Color::hex(0x34d399);
            (accent, theme.line.mix(accent, 0.42), 0.14)
        }
        NoticeTone::Info => (theme.signal, theme.line.mix(theme.signal, 0.40), 0.14),
        NoticeTone::Warning => (theme.mid, theme.line.mix(theme.mid, 0.46), 0.15),
        NoticeTone::Error => (theme.warn, theme.line.mix(theme.warn, 0.50), 0.15),
    }
}

fn draw_card(
    ctx: &GpuContext,
    state: &RenderState<'_>,
    item: &NoticeItem,
    card: Rect,
    close_rect: Rect,
    alpha: f32,
) {
    let theme = state.theme;
    let compact = state.compact;
    let (accent, default_border, badge_bg_a) = tone_colors(item.tone, theme);
    let border_color = if item.priority {
        theme.line.mix(theme.signal, 0.65)
    } else {
        default_border
    };

    // 1. Тень + приоритетное свечение + подложка + бордер (1:1 с NoticeCard)
    ctx.draw_card_shadow(card, 15.0, alpha);
    if item.priority {
        ctx.stroke_rounded_rect(
            Rect::new(card.x - 1.0, card.y - 1.0, card.w + 2.0, card.h + 2.0),
            16.0,
            1.0,
            theme.signal.with_alpha(0.24 * alpha),
        );
    }
    ctx.fill_rounded_rect(card, 15.0, theme.panel.with_alpha(alpha));
    ctx.stroke_rounded_rect(card.inset(0.75), 14.25, 1.5, border_color.with_alpha(alpha));

    // 2. Акцентная полоса 3px по бокам
    let (left_strip, right_strip) = accent_sides(state.position);
    let strip_inset = if compact { 10.0 } else { 12.0 };
    let strip_h = (card.h - strip_inset * 2.0).max(8.0);
    if left_strip {
        ctx.fill_rounded_rect(
            Rect::new(card.x + 1.0, card.y + strip_inset, 3.0, strip_h),
            1.5,
            accent.with_alpha(0.9 * alpha),
        );
    }
    if right_strip {
        ctx.fill_rounded_rect(
            Rect::new(card.right() - 4.0, card.y + strip_inset, 3.0, strip_h),
            1.5,
            accent.with_alpha(0.9 * alpha),
        );
    }

    // 3. Иконка тона (24px compact / 28px normal, rounded 9px)
    let pad_x = if compact { 12.0 } else { 14.0 };
    let badge_sz = if compact { 24.0 } else { 28.0 };
    let badge = Rect::new(
        card.x + pad_x,
        card.y + (card.h - badge_sz) * 0.5,
        badge_sz,
        badge_sz,
    );
    ctx.fill_rounded_rect(badge, 9.0, accent.with_alpha(badge_bg_a * alpha));
    draw_tone_icon(ctx, badge.center(), item.tone, compact, accent.with_alpha(alpha));

    // 4. Кнопка закрытия справа
    let card_hovered = matches!(state.hover_hit, Some(h) if h.id() == item.id);
    let close_hovered = matches!(state.hover_hit, Some(HitAction::Close(id)) if id == item.id);
    if close_hovered {
        ctx.fill_rounded_rect(close_rect, 6.0, theme.hover.with_alpha(alpha));
    }
    let close_color = if close_hovered {
        theme.ink.with_alpha(alpha)
    } else if card_hovered {
        theme.faint.with_alpha(alpha)
    } else {
        theme.faint.with_alpha(0.6 * alpha)
    };
    let (ccx, ccy) = close_rect.center();
    ctx.draw_line(ccx - 3.2, ccy - 3.2, ccx + 3.2, ccy + 3.2, 1.35, close_color);
    ctx.draw_line(ccx + 3.2, ccy - 3.2, ccx - 3.2, ccy + 3.2, 1.35, close_color);

    // 5. Контент: заголовок + бейджи («ВАЖНО», source) + тело
    let gap = if compact { 8.0 } else { 10.0 };
    let content_x = badge.right() + gap;
    let content_right = close_rect.x - 6.0;
    let content_w = (content_right - content_x).max(20.0);
    let has_body = !item.body.trim().is_empty();

    // Рассчитываем бейджи справа от заголовка
    let mut right_cursor = content_right;
    let mut source_badge: Option<(Rect, String)> = None;
    let mut priority_badge: Option<Rect> = None;

    let title_row_h = if compact { 16.0 } else { 17.0 };
    let body_h = if !has_body {
        0.0
    } else if compact {
        14.0
    } else {
        29.0
    };
    let block_h = title_row_h + if has_body { 2.0 + body_h } else { 0.0 };
    let top_y = card.y + (card.h - block_h) * 0.5;

    if let Some(ref src) = item.source {
        let upper = src.to_uppercase();
        let tw = ctx.measure_text_width(&upper, FontFamily::Mono, 9.0, 400);
        let bw = (tw + 10.0).min(content_w * 0.42);
        let bx = right_cursor - bw;
        source_badge = Some((Rect::new(bx, top_y + 1.0, bw, 15.0), upper));
        right_cursor = bx - 5.0;
    }
    if item.priority {
        let tw = ctx.measure_text_width("ВАЖНО", FontFamily::Mono, 9.0, 500);
        let bw = tw + 10.0;
        let bx = right_cursor - bw;
        priority_badge = Some(Rect::new(bx, top_y + 1.0, bw, 15.0));
        right_cursor = bx - 5.0;
    }

    let title_w = (right_cursor - content_x).max(20.0);
    ctx.draw_text(
        &item.title,
        Rect::new(content_x, top_y, title_w, title_row_h),
        FontFamily::Sans,
        if compact { 12.0 } else { 12.5 },
        500,
        TextAlign::Left,
        true,
        true,
        theme.ink.with_alpha(alpha),
    );

    if let Some(r) = priority_badge {
        ctx.fill_rounded_rect(r, 5.0, theme.signal.with_alpha(0.14 * alpha));
        ctx.stroke_rounded_rect(r.inset(0.5), 4.5, 1.0, theme.signal.with_alpha(0.45 * alpha));
        ctx.draw_text(
            "ВАЖНО",
            r,
            FontFamily::Mono,
            9.0,
            500,
            TextAlign::Center,
            true,
            false,
            theme.signal.with_alpha(alpha),
        );
    }

    if let Some((r, text)) = source_badge {
        ctx.fill_rounded_rect(r, 5.0, theme.surface.with_alpha(0.8 * alpha));
        ctx.stroke_rounded_rect(r.inset(0.5), 4.5, 1.0, theme.line.with_alpha(0.8 * alpha));
        ctx.draw_text(
            &text,
            r,
            FontFamily::Mono,
            9.0,
            400,
            TextAlign::Center,
            true,
            true,
            theme.faint.with_alpha(alpha),
        );
    }

    if has_body {
        let body_rect = Rect::new(content_x, top_y + title_row_h + 2.0, content_w, body_h);
        if compact {
            ctx.draw_text(
                &item.body,
                body_rect,
                FontFamily::Sans,
                11.0,
                400,
                TextAlign::Left,
                true,
                true,
                theme.muted.with_alpha(alpha),
            );
        } else {
            ctx.draw_text_wrapped(
                &item.body,
                body_rect,
                FontFamily::Sans,
                11.5,
                400,
                theme.muted.with_alpha(alpha),
            );
        }
    }
}

fn draw_tone_icon(
    ctx: &GpuContext,
    (cx, cy): (f32, f32),
    tone: NoticeTone,
    compact: bool,
    color: Color,
) {
    let s = if compact { 12.0 / 16.0 } else { 14.0 / 16.0 };
    let p = |x: f32, y: f32| pt(cx + (x - 8.0) * s, cy + (y - 8.0) * s);
    match tone {
        NoticeTone::Success => {
            ctx.draw_polyline(&[p(3.5, 8.5), p(6.5, 11.5), p(12.5, 4.75)], 1.65, false, color);
        }
        NoticeTone::Warning => {
            ctx.draw_polyline(&[p(8.0, 2.5), p(14.0, 13.0), p(2.0, 13.0)], 1.35, true, color);
            let a = p(8.0, 6.2);
            let b = p(8.0, 9.2);
            ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.4, color);
            let dot = p(8.0, 11.2);
            ctx.fill_circle(dot.X, dot.Y, 0.85, color);
        }
        NoticeTone::Error => {
            let a = p(4.75, 4.75);
            let b = p(11.25, 11.25);
            let c = p(11.25, 4.75);
            let d = p(4.75, 11.25);
            ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.6, color);
            ctx.draw_line(c.X, c.Y, d.X, d.Y, 1.6, color);
        }
        NoticeTone::Info => {
            ctx.stroke_circle(cx, cy, 5.5 * s, 1.35, color);
            let a = p(8.0, 7.2);
            let b = p(8.0, 10.8);
            ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.4, color);
            let dot = p(8.0, 5.2);
            ctx.fill_circle(dot.X, dot.Y, 0.85, color);
        }
    }
}
