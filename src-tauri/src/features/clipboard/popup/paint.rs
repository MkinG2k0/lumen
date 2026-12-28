use std::path::Path;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};

use crate::core::models::{now_ms, ClipDisk};
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect, Theme};

pub(super) const SHADOW_PAD: f32 = 12.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum HitTarget {
    HeaderDrag,
    ClearAll,
    Reload,
    Hide,
    SearchBox,
    SearchClear,
    ResizeCorner,
    CardPaste(String),
    CardExpand(String),
    CardSave(String),
    CardPin(String),
    CardRemove(String),
}

#[derive(Clone, Debug)]
pub(super) struct CardLayout {
    pub id: String,
    pub rect: Rect,
    pub body_rect: Rect,
    pub time_rect: Rect,
    pub expand_btn: Option<Rect>,
    pub save_btn: Option<Rect>,
    pub pin_btn: Rect,
    pub remove_btn: Rect,
    pub is_expanded: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Layout {
    pub card: Rect,
    pub header_rect: Rect,
    pub title_rect: Rect,
    pub clear_btn: Rect,
    pub reload_btn: Rect,
    pub hide_btn: Rect,
    pub search_rect: Rect,
    pub search_clear_btn: Option<Rect>,
    pub viewport: Rect,
    pub resize_corner: Rect,
    pub cols: usize,
    pub content_h: f32,
    pub scroll: f32,
    pub cards: Vec<CardLayout>,
    pub empty_rect: Option<Rect>,
}

impl Layout {
    pub(super) fn max_scroll(&self) -> f32 {
        (self.content_h - self.viewport.h).max(0.0)
    }

    pub(super) fn hit_test(&self, x: f32, y: f32) -> Option<HitTarget> {
        if !self.card.contains(x, y) {
            return None;
        }
        if self.resize_corner.contains(x, y) {
            return Some(HitTarget::ResizeCorner);
        }
        if self.hide_btn.contains(x, y) {
            return Some(HitTarget::Hide);
        }
        if self.reload_btn.contains(x, y) {
            return Some(HitTarget::Reload);
        }
        if self.clear_btn.contains(x, y) {
            return Some(HitTarget::ClearAll);
        }
        if self.header_rect.contains(x, y) {
            return Some(HitTarget::HeaderDrag);
        }
        if let Some(clr) = self.search_clear_btn {
            if clr.contains(x, y) {
                return Some(HitTarget::SearchClear);
            }
        }
        if self.search_rect.contains(x, y) {
            return Some(HitTarget::SearchBox);
        }
        if self.viewport.contains(x, y) {
            for c in &self.cards {
                if !c.rect.contains(x, y) {
                    continue;
                }
                if c.remove_btn.contains(x, y) {
                    return Some(HitTarget::CardRemove(c.id.clone()));
                }
                if c.pin_btn.contains(x, y) {
                    return Some(HitTarget::CardPin(c.id.clone()));
                }
                if let Some(sb) = c.save_btn {
                    if sb.contains(x, y) {
                        return Some(HitTarget::CardSave(c.id.clone()));
                    }
                }
                if let Some(eb) = c.expand_btn {
                    if eb.contains(x, y) {
                        return Some(HitTarget::CardExpand(c.id.clone()));
                    }
                }
                return Some(HitTarget::CardPaste(c.id.clone()));
            }
        }
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_layout(
    gpu: &GpuContext,
    card_w: f32,
    card_h: f32,
    items: &[&ClipDisk],
    is_grid: bool,
    show_save: bool,
    open_id: Option<&str>,
    query_non_empty: bool,
    scroll: f32,
) -> Layout {
    let card = Rect::new(SHADOW_PAD, SHADOW_PAD, card_w, card_h);
    let mut lay = Layout {
        card,
        ..Default::default()
    };

    // 1. Header (`px-3 pt-2.5 pb-1.5`, h = 40px)
    lay.header_rect = Rect::new(card.x, card.y, card.w, 40.0);
    let title_w = gpu.measure_text_width("Буфер обмена", FontFamily::Sans, 13.0, 500);
    lay.title_rect = Rect::new(card.x + 12.0, card.y + 10.0, title_w + 4.0, 24.0);
    let clear_w = gpu.measure_text_width("Очистить все", FontFamily::Sans, 12.0, 400) + 18.0;
    lay.clear_btn = Rect::new(lay.title_rect.right() + 4.0, card.y + 8.0, clear_w, 26.0);
    lay.hide_btn = Rect::new(card.right() - 12.0 - 26.0, card.y + 8.0, 26.0, 26.0);
    lay.reload_btn = Rect::new(lay.hide_btn.x - 2.0 - 26.0, card.y + 8.0, 26.0, 26.0);

    // 2. Search bar (`px-3 pb-1.5`)
    lay.search_rect = Rect::new(card.x + 12.0, lay.header_rect.bottom() + 2.0, card.w - 24.0, 30.0);
    if query_non_empty {
        lay.search_clear_btn = Some(Rect::new(
            lay.search_rect.right() - 24.0,
            lay.search_rect.y + 4.0,
            22.0,
            22.0,
        ));
    }

    // 3. Scroll viewport (`px-2.5 pt-0.5 pb-3`)
    let vp_top = lay.search_rect.bottom() + 8.0;
    let vp_h = (card.bottom() - 8.0 - vp_top).max(60.0);
    lay.viewport = Rect::new(card.x + 10.0, vp_top, card.w - 20.0, vp_h);
    lay.resize_corner = Rect::new(card.right() - 14.0, card.bottom() - 14.0, 14.0, 14.0);

    if items.is_empty() {
        lay.cols = 1;
        lay.empty_rect = Some(Rect::new(card.x + 14.0, vp_top + 18.0, card.w - 28.0, 42.0));
        return lay;
    }

    let gap = 8.0f32;
    // Оставляем 6px справа под тонкий скроллбар
    let inner_w = (lay.viewport.w - 6.0).max(120.0);
    let cols = if is_grid {
        ((inner_w + gap) / (160.0 + gap)).floor().max(1.0) as usize
    } else {
        1
    };
    lay.cols = cols;
    let col_w = (inner_w - gap * (cols.saturating_sub(1) as f32)) / (cols as f32);

    // Сначала считаем все карточки в координатах контента (y от 0), чтобы узнать total height.
    struct RawCard {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pad_x: f32,
        pad_top: f32,
        btn_sz: f32,
        show_expand: bool,
        is_expanded: bool,
    }

    let mut raw_cards: Vec<RawCard> = Vec::with_capacity(items.len());
    let mut cur_y = 2.0f32;
    let mut col_idx = 0usize;
    let mut row_max_h = 0.0f32;

    let flush_row = |col_idx: &mut usize, cur_y: &mut f32, row_max_h: &mut f32| {
        if *col_idx > 0 {
            *cur_y += *row_max_h + gap;
            *col_idx = 0;
            *row_max_h = 0.0;
        }
    };

    for clip in items {
        let is_expanded = open_id == Some(clip.id.as_str()) && clip.kind != "image";
        let full_span = !is_grid || is_expanded;
        if full_span && col_idx > 0 {
            flush_row(&mut col_idx, &mut cur_y, &mut row_max_h);
        }

        let w = if full_span { inner_w } else { col_w };
        let pad_x = if is_grid { 8.0 } else { 12.0 };
        let pad_top = 10.0;
        let pad_bot = if is_grid { 6.0 } else { 8.0 };
        let btn_sz = if is_grid { 21.0 } else { 26.0 };
        let footer_h = btn_sz + 6.0;
        let body_w = (w - pad_x * 2.0).max(40.0);

        let (body_h, show_expand) = if clip.kind == "image" {
            let h = if is_grid {
                (body_w * 0.75).clamp(72.0, 148.0)
            } else {
                128.0
            };
            (h, false)
        } else {
            let text = clip.text.as_deref().unwrap_or("");
            let line_h = 16.5f32;
            let collapsed_max = if is_grid { line_h * 4.0 } else { line_h * 3.5 };
            let measured = gpu.measure_text_height(text, body_w, FontFamily::Sans, 12.0, 400);
            let overflows = measured > collapsed_max + 2.0;
            let h = if is_expanded {
                measured.clamp(line_h * 3.0, 320.0)
            } else if is_grid {
                // Единая аккуратная высота текстовых карточек в сетке (`min-h-[4.2em]`)
                collapsed_max
            } else {
                measured.clamp(line_h * 1.4, collapsed_max)
            };
            (h, overflows || is_expanded)
        };

        let h = pad_top + body_h + footer_h + pad_bot;
        let x = lay.viewport.x + if full_span { 0.0 } else { col_idx as f32 * (col_w + gap) };

        raw_cards.push(RawCard {
            id: clip.id.clone(),
            x,
            y: cur_y,
            w,
            h,
            pad_x,
            pad_top,
            btn_sz,
            show_expand,
            is_expanded,
        });

        if full_span {
            cur_y += h + gap;
        } else {
            row_max_h = row_max_h.max(h);
            col_idx += 1;
            if col_idx >= cols {
                flush_row(&mut col_idx, &mut cur_y, &mut row_max_h);
            }
        }
    }
    flush_row(&mut col_idx, &mut cur_y, &mut row_max_h);

    lay.content_h = (cur_y + 4.0).max(0.0);
    let max_scroll = (lay.content_h - vp_h).max(0.0);
    lay.scroll = scroll.clamp(0.0, max_scroll);

    for rc in raw_cards {
        let rect = Rect::new(rc.x, vp_top + rc.y - lay.scroll, rc.w, rc.h);
        let footer_y = rect.bottom() - (if is_grid { 6.0 } else { 8.0 }) - rc.btn_sz;
        let body_rect = Rect::new(
            rect.x + rc.pad_x,
            rect.y + rc.pad_top,
            (rect.w - rc.pad_x * 2.0).max(20.0),
            (footer_y - 6.0 - (rect.y + rc.pad_top)).max(16.0),
        );

        let mut bx = rect.right() - rc.pad_x;
        bx -= rc.btn_sz;
        let remove_btn = Rect::new(bx, footer_y, rc.btn_sz, rc.btn_sz);
        bx -= rc.btn_sz + 1.0;
        let pin_btn = Rect::new(bx, footer_y, rc.btn_sz, rc.btn_sz);
        let save_btn = if show_save {
            bx -= rc.btn_sz + 1.0;
            Some(Rect::new(bx, footer_y, rc.btn_sz, rc.btn_sz))
        } else {
            None
        };
        let expand_btn = if rc.show_expand {
            bx -= rc.btn_sz + 1.0;
            Some(Rect::new(bx, footer_y, rc.btn_sz, rc.btn_sz))
        } else {
            None
        };
        let time_rect = Rect::new(
            rect.x + rc.pad_x,
            footer_y,
            (bx - 4.0 - (rect.x + rc.pad_x)).max(16.0),
            rc.btn_sz,
        );

        lay.cards.push(CardLayout {
            id: rc.id,
            rect,
            body_rect,
            time_rect,
            expand_btn,
            save_btn,
            pin_btn,
            remove_btn,
            is_expanded: rc.is_expanded,
        });
    }

    lay
}

pub(super) struct RenderContext<'a> {
    pub theme: Theme,
    pub root: &'a Path,
    pub items: &'a [&'a ClipDisk],
    pub total_items_count: usize,
    pub clear_disabled: bool,
    pub is_grid: bool,
    pub query: &'a str,
    pub search_focused: bool,
    pub active_id: Option<&'a str>,
    pub hover: Option<&'a HitTarget>,
    pub layout: &'a Layout,
    pub open_progress: f32,
}

pub(super) fn render(ctx: &GpuContext, r: &RenderContext<'_>) {
    let t = r.open_progress.clamp(0.0, 1.0);
    if t <= 0.001 {
        return;
    }
    let dy = (1.0 - t) * 7.0;
    let shift = |rect: Rect| rect.translate(0.0, dy);
    let lay = r.layout;
    let theme = r.theme;
    let card = shift(lay.card);

    // 1. Тень + карточка окна + тонкий бордер
    ctx.draw_card_shadow(card, 12.0, t);
    ctx.fill_rounded_rect(card, 12.0, theme.panel.with_alpha(t));
    ctx.stroke_rounded_rect(card.inset(0.5), 11.5, 1.0, theme.line.with_alpha(t));

    // 2. Header
    ctx.draw_text(
        "Буфер обмена",
        shift(lay.title_rect),
        FontFamily::Sans,
        13.0,
        500,
        TextAlign::Left,
        true,
        true,
        theme.ink.with_alpha(t),
    );

    let clear_hover = !r.clear_disabled && matches!(r.hover, Some(HitTarget::ClearAll));
    let clear_rect = shift(lay.clear_btn);
    if clear_hover {
        ctx.fill_rounded_rect(clear_rect, 10.0, theme.hover.with_alpha(t));
    }
    let clear_color = if r.clear_disabled {
        theme.faint.with_alpha(0.55 * t)
    } else if clear_hover {
        theme.ink.with_alpha(t)
    } else {
        theme.muted.with_alpha(t)
    };
    ctx.draw_text(
        "Очистить все",
        clear_rect,
        FontFamily::Sans,
        12.0,
        400,
        TextAlign::Center,
        true,
        false,
        clear_color,
    );

    let reload_hover = matches!(r.hover, Some(HitTarget::Reload));
    let reload_rect = shift(lay.reload_btn);
    if reload_hover {
        ctx.fill_rounded_rect(reload_rect, 7.0, theme.hover.with_alpha(t));
    }
    draw_reload_icon(
        ctx,
        reload_rect.center(),
        (if reload_hover { theme.ink } else { theme.muted }).with_alpha(t),
    );

    let hide_hover = matches!(r.hover, Some(HitTarget::Hide));
    let hide_rect = shift(lay.hide_btn);
    if hide_hover {
        ctx.fill_rounded_rect(hide_rect, 7.0, theme.hover.with_alpha(t));
    }
    draw_close_icon(
        ctx,
        hide_rect.center(),
        4.2,
        (if hide_hover { theme.ink } else { theme.muted }).with_alpha(t),
    );

    // 3. Search box
    let sr = shift(lay.search_rect);
    let sr_border = if r.search_focused {
        theme.line.mix(theme.ink, 0.28)
    } else if matches!(r.hover, Some(HitTarget::SearchBox)) {
        theme.line.mix(theme.ink, 0.14)
    } else {
        theme.line
    };
    ctx.fill_rounded_rect(sr, 12.0, theme.surface.with_alpha(t));
    ctx.stroke_rounded_rect(sr.inset(0.5), 11.5, 1.0, sr_border.with_alpha(t));

    let text_right = if lay.search_clear_btn.is_some() {
        sr.right() - 26.0
    } else {
        sr.right() - 10.0
    };
    let text_rect = Rect::new(sr.x + 10.0, sr.y, (text_right - (sr.x + 10.0)).max(20.0), sr.h);
    if r.query.is_empty() {
        ctx.draw_text(
            "Поиск",
            text_rect,
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Left,
            true,
            true,
            theme.faint.with_alpha(t),
        );
    } else {
        ctx.draw_text(
            r.query,
            text_rect,
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Left,
            true,
            true,
            theme.ink.with_alpha(t),
        );
    }
    if r.search_focused {
        let qw = ctx
            .measure_text_width(r.query, FontFamily::Sans, 12.0, 400)
            .min(text_rect.w - 2.0);
        let cx = text_rect.x + qw + 1.0;
        ctx.draw_line(cx, sr.y + 7.0, cx, sr.bottom() - 7.0, 1.2, theme.ink.with_alpha(0.9 * t));
    }
    if let Some(clr) = lay.search_clear_btn {
        let cr = shift(clr);
        let ch = matches!(r.hover, Some(HitTarget::SearchClear));
        if ch {
            ctx.fill_rounded_rect(cr, 6.0, theme.hover.with_alpha(t));
        }
        draw_close_icon(
            ctx,
            cr.center(),
            3.2,
            (if ch { theme.ink } else { theme.faint }).with_alpha(t),
        );
    }

    // 4. Empty state or clipped card viewport
    if let Some(empty_rect) = lay.empty_rect {
        let msg = if r.total_items_count == 0 {
            "Скопируйте текст или картинку. История появится здесь."
        } else {
            "В истории нет такой записи."
        };
        ctx.draw_text_wrapped(
            msg,
            shift(empty_rect),
            FontFamily::Sans,
            13.0,
            400,
            theme.muted.with_alpha(t),
        );
    } else {
        let vp = shift(lay.viewport);
        ctx.push_clip(vp);
        let now = now_ms();
        for (cl, clip) in lay.cards.iter().zip(r.items.iter()) {
            let crect = shift(cl.rect);
            if crect.bottom() < vp.y - 6.0 || crect.y > vp.bottom() + 6.0 {
                continue;
            }
            let selected = r.active_id == Some(clip.id.as_str());
            let card_hovered = matches!(
                r.hover,
                Some(
                    HitTarget::CardPaste(id)
                        | HitTarget::CardExpand(id)
                        | HitTarget::CardSave(id)
                        | HitTarget::CardPin(id)
                        | HitTarget::CardRemove(id)
                ) if id == &clip.id
            );

            let bg = if selected || card_hovered {
                theme.panel
            } else {
                theme.surface
            };
            let border = if selected {
                theme.line.mix(theme.signal, 0.65)
            } else if clip.pinned {
                theme.signal.with_alpha(0.32)
            } else if card_hovered {
                theme.line.mix(theme.ink, 0.22)
            } else {
                theme.line
            };

            if selected {
                ctx.stroke_rounded_rect(
                    Rect::new(crect.x - 0.8, crect.y - 0.8, crect.w + 1.6, crect.h + 1.6),
                    14.8,
                    1.2,
                    theme.signal.with_alpha(0.35 * t),
                );
            }
            ctx.fill_rounded_rect(crect, 14.0, bg.with_alpha(t));
            ctx.stroke_rounded_rect(crect.inset(0.5), 13.5, 1.0, border.with_alpha(t));

            // Body: image thumbnail or text
            let body_r = shift(cl.body_rect);
            if clip.kind == "image" {
                ctx.fill_rounded_rect(body_r, 10.0, theme.panel.with_alpha(t));
                let img_name = clip.thumb_file.as_deref().or(clip.image_file.as_deref());
                if let Some(name) = img_name {
                    let path = r.root.join("images").join(name);
                    ctx.push_clip(body_r);
                    let ok = ctx.draw_image_file(&path, body_r, r.is_grid, t);
                    ctx.pop_clip();
                    if !ok {
                        ctx.draw_text(
                            "Изображение",
                            body_r,
                            FontFamily::Sans,
                            11.5,
                            400,
                            TextAlign::Center,
                            true,
                            false,
                            theme.faint.with_alpha(t),
                        );
                    }
                }
            } else if let Some(ref text) = clip.text {
                ctx.draw_text_wrapped(
                    text,
                    body_r,
                    FontFamily::Sans,
                    12.0,
                    400,
                    theme.ink.with_alpha(t),
                );
            }

            // Time label or "just now" dot
            let tr = shift(cl.time_rect);
            let mins = ((now - clip.created_at).max(0)) / 60_000;
            if mins < 1 {
                ctx.fill_circle(
                    tr.x + 5.0,
                    tr.y + tr.h * 0.5,
                    3.0,
                    theme.faint.with_alpha(t),
                );
            } else {
                let lbl = if mins < 60 {
                    format!("{mins} мин")
                } else if mins < 24 * 60 {
                    format!("{} ч", mins / 60)
                } else {
                    format!("{} д", mins / (24 * 60))
                };
                ctx.draw_text(
                    &lbl,
                    tr,
                    FontFamily::Mono,
                    10.5,
                    400,
                    TextAlign::Left,
                    true,
                    true,
                    theme.faint.with_alpha(t),
                );
            }

            // Action buttons
            let icon_s = if r.is_grid { 13.0 / 24.0 } else { 15.0 / 24.0 };
            if let Some(eb) = cl.expand_btn {
                let r_eb = shift(eb);
                let h = matches!(r.hover, Some(HitTarget::CardExpand(id)) if id == &clip.id);
                if h {
                    ctx.fill_rounded_rect(r_eb, 6.0, theme.hover.with_alpha(t));
                }
                draw_expand_icon(
                    ctx,
                    r_eb.center(),
                    icon_s,
                    cl.is_expanded,
                    (if h { theme.ink } else { theme.muted }).with_alpha(t),
                );
            }
            if let Some(sb) = cl.save_btn {
                let r_sb = shift(sb);
                let h = matches!(r.hover, Some(HitTarget::CardSave(id)) if id == &clip.id);
                if h {
                    ctx.fill_rounded_rect(r_sb, 6.0, theme.hover.with_alpha(t));
                }
                draw_save_icon(
                    ctx,
                    r_sb.center(),
                    icon_s,
                    (if h { theme.ink } else { theme.muted }).with_alpha(t),
                );
            }
            {
                let r_pb = shift(cl.pin_btn);
                let h = matches!(r.hover, Some(HitTarget::CardPin(id)) if id == &clip.id);
                if clip.pinned {
                    ctx.fill_rounded_rect(r_pb, 6.0, theme.hover_strong.with_alpha(t));
                } else if h {
                    ctx.fill_rounded_rect(r_pb, 6.0, theme.hover.with_alpha(t));
                }
                draw_pin_icon(
                    ctx,
                    r_pb.center(),
                    icon_s,
                    clip.pinned,
                    (if clip.pinned || h { theme.ink } else { theme.muted }).with_alpha(t),
                );
            }
            {
                let r_rb = shift(cl.remove_btn);
                let h = matches!(r.hover, Some(HitTarget::CardRemove(id)) if id == &clip.id);
                if h {
                    ctx.fill_rounded_rect(r_rb, 6.0, theme.hover.with_alpha(t));
                }
                draw_trash_icon(
                    ctx,
                    r_rb.center(),
                    icon_s,
                    (if h { theme.ink } else { theme.muted }).with_alpha(t),
                );
            }
        }

        // Scrollbar
        let max_scroll = lay.max_scroll();
        if max_scroll > 0.5 {
            let thumb_h = ((vp.h / lay.content_h) * vp.h).clamp(24.0, vp.h);
            let ratio = lay.scroll / max_scroll;
            let thumb_y = vp.y + (vp.h - thumb_h) * ratio;
            ctx.fill_rounded_rect(
                Rect::new(vp.right() - 3.5, thumb_y, 3.5, thumb_h),
                1.75,
                theme.line.with_alpha(0.95 * t),
            );
        }
        ctx.pop_clip();
    }

    // Незаметный уголок ресайза справа снизу
    let grip_c = if matches!(r.hover, Some(HitTarget::ResizeCorner)) {
        theme.muted.with_alpha(0.7 * t)
    } else {
        theme.faint.with_alpha(0.35 * t)
    };
    ctx.draw_line(card.right() - 9.0, card.bottom() - 4.0, card.right() - 4.0, card.bottom() - 9.0, 1.1, grip_c);
    ctx.draw_line(card.right() - 5.5, card.bottom() - 4.0, card.right() - 4.0, card.bottom() - 5.5, 1.1, grip_c);
}

fn draw_close_icon(ctx: &GpuContext, (cx, cy): (f32, f32), d: f32, color: Color) {
    ctx.draw_line(cx - d, cy - d, cx + d, cy + d, 1.45, color);
    ctx.draw_line(cx + d, cy - d, cx - d, cy + d, 1.45, color);
}

fn draw_reload_icon(ctx: &GpuContext, (cx, cy): (f32, f32), color: Color) {
    let s = 15.0 / 24.0;
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let r = 9.0 * s;
    if let Ok(geo) = unsafe { ctx.d2d_factory.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(p(21.0, 12.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(5.6, 18.4),
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.BeginFigure(p(3.0, 12.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(18.4, 5.6),
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
            }
            ctx.set_color(color);
            unsafe {
                ctx.dc
                    .DrawGeometry(&geo, &ctx.brush, 1.4, Some(&ctx.round_stroke));
            }
        }
    }
    ctx.draw_polyline(&[p(18.0, 2.5), p(18.0, 8.0), p(12.5, 8.0)], 1.4, false, color);
    ctx.draw_polyline(&[p(6.0, 21.5), p(6.0, 16.0), p(11.5, 16.0)], 1.4, false, color);
}

fn draw_expand_icon(ctx: &GpuContext, (cx, cy): (f32, f32), s: f32, open: bool, color: Color) {
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    if open {
        ctx.draw_polyline(&[p(6.0, 14.0), p(12.0, 8.0), p(18.0, 14.0)], 1.4, false, color);
    } else {
        ctx.draw_polyline(&[p(6.0, 10.0), p(12.0, 16.0), p(18.0, 10.0)], 1.4, false, color);
    }
}

fn draw_save_icon(ctx: &GpuContext, (cx, cy): (f32, f32), s: f32, color: Color) {
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    ctx.draw_polyline(
        &[
            p(5.0, 3.0),
            p(16.0, 3.0),
            p(21.0, 8.0),
            p(21.0, 19.0),
            p(19.0, 21.0),
            p(5.0, 21.0),
            p(3.0, 19.0),
            p(3.0, 5.0),
        ],
        1.3,
        true,
        color,
    );
    ctx.draw_polyline(&[p(7.0, 21.0), p(7.0, 13.0), p(17.0, 13.0), p(17.0, 21.0)], 1.3, false, color);
    ctx.draw_polyline(&[p(7.0, 3.0), p(7.0, 8.0), p(15.0, 8.0)], 1.3, false, color);
}

fn draw_pin_icon(ctx: &GpuContext, (cx, cy): (f32, f32), s: f32, filled: bool, color: Color) {
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let pts = [
        p(9.0, 4.0),
        p(15.0, 4.0),
        p(14.0, 11.0),
        p(17.0, 14.0),
        p(17.0, 16.0),
        p(7.0, 16.0),
        p(7.0, 14.0),
        p(10.0, 11.0),
    ];
    if filled {
        if let Ok(geo) = unsafe { ctx.d2d_factory.CreatePathGeometry() } {
            if let Ok(sink) = unsafe { geo.Open() } {
                unsafe {
                    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLines(&pts[1..]);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                }
                ctx.fill_path(&geo.into(), color);
            }
        }
    } else {
        ctx.draw_polyline(&pts, 1.35, true, color);
    }
    let a = p(12.0, 16.0);
    let b = p(12.0, 21.0);
    ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.35, color);
}

fn draw_trash_icon(ctx: &GpuContext, (cx, cy): (f32, f32), s: f32, color: Color) {
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let a = p(4.0, 7.0);
    let b = p(20.0, 7.0);
    ctx.draw_line(a.X, a.Y, b.X, b.Y, 1.35, color);
    ctx.draw_polyline(&[p(9.0, 7.0), p(9.0, 4.0), p(15.0, 4.0), p(15.0, 7.0)], 1.35, false, color);
    ctx.draw_polyline(&[p(7.0, 7.0), p(8.0, 20.0), p(16.0, 20.0), p(17.0, 7.0)], 1.35, false, color);
}
