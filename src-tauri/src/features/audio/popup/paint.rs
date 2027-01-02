use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};

use super::super::AudioSnapshot;
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::theme::{pt, Color, Rect, Theme};

pub(super) const CARD_W: f32 = 380.0;
pub(super) const CARD_H: f32 = 480.0;
pub(super) const SHADOW_PAD: f32 = 12.0;
pub(super) const WIN_W: f32 = CARD_W + SHADOW_PAD * 2.0;
pub(super) const WIN_H: f32 = CARD_H + SHADOW_PAD * 2.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum HitTarget {
    HeaderDrag,
    Reload,
    Hide,
    OutputDevice(String),
    Mute(String),
    Slider(String),
    MicListToggle,
    MicSelectedToggle,
    MicMutePill,
    InputDevice(String),
}

#[derive(Clone, Debug)]
pub(super) struct KeyBadge {
    pub rect: Rect,
    pub text: String,
}

#[derive(Clone, Debug)]
pub(super) struct DeviceRowLayout {
    pub id: String,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub(super) struct MixerRowLayout {
    pub id: String,
    pub mute_rect: Rect,
    pub slider_rect: Rect,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Layout {
    pub card: Rect,
    pub header_rect: Rect,
    pub title_rect: Rect,
    pub header_hotkeys: Vec<KeyBadge>,
    pub reload_btn: Rect,
    pub hide_btn: Rect,

    pub devices_heading: Rect,
    pub devices_empty: Option<Rect>,
    pub output_rows: Vec<DeviceRowLayout>,

    pub mixer_heading: Rect,
    pub mixer_viewport: Rect,
    pub mixer_content_h: f32,
    pub mixer_scroll: f32,
    pub mixer_rows: Vec<MixerRowLayout>,
    pub mixer_empty_hint: Option<Rect>,

    pub footer_top: f32,
    pub mic_heading: Rect,
    pub mic_hotkeys: Vec<KeyBadge>,
    pub mic_list_btn: Option<Rect>,
    pub mic_mute_pill: Option<Rect>,
    pub mic_empty: Option<Rect>,
    pub mic_mute_btn: Option<Rect>,
    pub mic_slider: Option<Rect>,
    pub mic_pct_rect: Option<Rect>,
    pub mic_selected_label: Option<Rect>,
    pub mic_selected_expandable: bool,
    pub mic_viewport: Option<Rect>,
    pub mic_content_h: f32,
    pub mic_scroll: f32,
    pub input_rows: Vec<DeviceRowLayout>,

    pub error_rect: Option<Rect>,
}

impl Layout {
    pub(super) fn max_scroll(&self) -> f32 {
        (self.mixer_content_h - self.mixer_viewport.h).max(0.0)
    }

    pub(super) fn max_mic_scroll(&self) -> f32 {
        let Some(vp) = self.mic_viewport else {
            return 0.0;
        };
        (self.mic_content_h - vp.h).max(0.0)
    }

    pub(super) fn slider_track(&self, id: &str) -> Option<Rect> {
        if id == "mic" {
            return self.mic_slider;
        }
        self.mixer_rows
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.slider_rect)
    }

    pub(super) fn hit_test(&self, x: f32, y: f32) -> Option<HitTarget> {
        if !self.card.contains(x, y) {
            return None;
        }
        if self.hide_btn.contains(x, y) {
            return Some(HitTarget::Hide);
        }
        if self.reload_btn.contains(x, y) {
            return Some(HitTarget::Reload);
        }
        if self.header_rect.contains(x, y) {
            return Some(HitTarget::HeaderDrag);
        }
        for row in &self.output_rows {
            if row.rect.contains(x, y) {
                return Some(HitTarget::OutputDevice(row.id.clone()));
            }
        }
        if self.mixer_viewport.contains(x, y) {
            for row in &self.mixer_rows {
                if row.mute_rect.contains(x, y) {
                    return Some(HitTarget::Mute(row.id.clone()));
                }
                if row.slider_rect.contains(x, y) {
                    return Some(HitTarget::Slider(row.id.clone()));
                }
            }
        }
        if let Some(r) = self.mic_mute_pill {
            if r.contains(x, y) {
                return Some(HitTarget::MicMutePill);
            }
        }
        if let Some(r) = self.mic_list_btn {
            if r.contains(x, y) {
                return Some(HitTarget::MicListToggle);
            }
        }
        if let Some(r) = self.mic_mute_btn {
            if r.contains(x, y) {
                return Some(HitTarget::Mute("mic".into()));
            }
        }
        if let Some(r) = self.mic_slider {
            if r.contains(x, y) {
                return Some(HitTarget::Slider("mic".into()));
            }
        }
        if self.mic_selected_expandable {
            if let Some(r) = self.mic_selected_label {
                if r.contains(x, y) {
                    return Some(HitTarget::MicSelectedToggle);
                }
            }
        }
        if let Some(vp) = self.mic_viewport {
            if vp.contains(x, y) {
                for row in &self.input_rows {
                    if row.rect.contains(x, y) {
                        return Some(HitTarget::InputDevice(row.id.clone()));
                    }
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MicFooterMetrics {
    show_list: bool,
    full_list_h: f32,
    list_vp_h: f32,
    footer_h: f32,
    footer_top: f32,
}

fn compute_mic_footer_metrics(
    input_count: usize,
    has_selected: bool,
    mic_list_collapsed: bool,
    outputs_bottom: f32,
    bottom: f32,
) -> MicFooterMetrics {
    let has_multiple = input_count > 1;
    let show_list = has_multiple && !mic_list_collapsed;
    // Оставляем микшеру минимум 2 строки + заголовок, чтобы он не схлопывался.
    let min_footer_top = outputs_bottom + 98.0;

    if input_count == 0 {
        let footer_h = 8.0 + 20.0 + 6.0 + 24.0 + 8.0;
        let footer_top = (bottom - footer_h).min(bottom - 66.0);
        return MicFooterMetrics {
            show_list: false,
            full_list_h: 0.0,
            list_vp_h: 0.0,
            footer_h,
            footer_top,
        };
    }

    if show_list {
        let full_list_h =
            input_count as f32 * 30.0 + (input_count.saturating_sub(1)) as f32 * 2.0;
        let chrome_h = 8.0 + 26.0 + 28.0 + 6.0 + 8.0;
        let avail_for_list = (bottom - min_footer_top - chrome_h).max(62.0);
        let list_vp_h = full_list_h.min(avail_for_list.min(126.0));
        let footer_h = chrome_h + list_vp_h;
        let footer_top = (bottom - footer_h).max(outputs_bottom + 64.0);
        let clamped_list_vp_h = (bottom - footer_top - chrome_h).max(30.0).min(list_vp_h);
        return MicFooterMetrics {
            show_list: true,
            full_list_h,
            list_vp_h: clamped_list_vp_h,
            footer_h: chrome_h + clamped_list_vp_h,
            footer_top,
        };
    }

    let label_h = if has_multiple && has_selected {
        28.0
    } else if has_selected {
        20.0
    } else {
        0.0
    };
    let footer_h = 8.0 + 26.0 + 28.0 + label_h + 8.0;
    let footer_top = (bottom - footer_h).max(outputs_bottom + 64.0);
    MicFooterMetrics {
        show_list: false,
        full_list_h: 0.0,
        list_vp_h: 0.0,
        footer_h,
        footer_top,
    }
}

pub(super) fn compute_layout(
    gpu: &GpuContext,
    snap: &AudioSnapshot,
    hotkey_parts: &[String],
    mic_hotkey_parts: &[String],
    mic_list_collapsed: bool,
    error: &str,
    scroll: f32,
    mic_scroll: f32,
) -> Layout {
    let card = Rect::new(SHADOW_PAD, SHADOW_PAD, CARD_W, CARD_H);
    let mut lay = Layout {
        card,
        ..Default::default()
    };

    // 1. Header (px-3 pt-2.5 pb-1 => 38px)
    lay.header_rect = Rect::new(card.x, card.y, card.w, 38.0);
    let title_w = gpu.measure_text_width("Аудиовыход", FontFamily::Sans, 13.0, 500);
    lay.title_rect = Rect::new(card.x + 12.0, card.y + 10.0, title_w + 4.0, 22.0);
    lay.header_hotkeys = layout_hotkey_badges(
        gpu,
        hotkey_parts,
        lay.title_rect.right() + 6.0,
        card.y + 12.0,
    );
    lay.hide_btn = Rect::new(card.right() - 12.0 - 26.0, card.y + 8.0, 26.0, 26.0);
    lay.reload_btn = Rect::new(lay.hide_btn.x - 4.0 - 26.0, card.y + 8.0, 26.0, 26.0);

    // 2. Output devices section (px-2.5 pt-1)
    let mut y = lay.header_rect.bottom() + 4.0;
    lay.devices_heading = Rect::new(card.x + 14.0, y, card.w - 28.0, 18.0);
    y = lay.devices_heading.bottom() + 4.0;
    if snap.devices.is_empty() {
        lay.devices_empty = Some(Rect::new(card.x + 14.0, y, card.w - 28.0, 28.0));
        y += 30.0;
    } else {
        for (idx, device) in snap.devices.iter().enumerate() {
            let row = Rect::new(card.x + 10.0, y, card.w - 20.0, 30.0);
            lay.output_rows.push(DeviceRowLayout {
                id: device.id.clone(),
                rect: row,
            });
            y = row.bottom() + if idx + 1 < snap.devices.len() { 2.0 } else { 0.0 };
        }
    }

    // 3. Footer (bottom-pinned: error + mic section)
    let mut bottom = card.bottom();
    if !error.is_empty() {
        bottom -= 22.0;
        lay.error_rect = Some(Rect::new(card.x + 12.0, bottom, card.w - 24.0, 18.0));
    }

    let has_multiple_mics = snap.input_devices.len() > 1;
    let has_selected_mic = snap.input_devices.iter().any(|d| d.selected);
    let metrics = compute_mic_footer_metrics(
        snap.input_devices.len(),
        has_selected_mic,
        mic_list_collapsed,
        y,
        bottom,
    );
    let footer_top = metrics.footer_top;
    lay.footer_top = footer_top;

    // Mic header row
    let mic_hdr_y = footer_top + 8.0;
    let mic_title_w = gpu.measure_text_width("Микрофон (ввод)", FontFamily::Sans, 11.0, 400);
    lay.mic_heading = Rect::new(card.x + 14.0, mic_hdr_y, mic_title_w + 4.0, 20.0);
    lay.mic_hotkeys = layout_hotkey_badges(
        gpu,
        mic_hotkey_parts,
        lay.mic_heading.right() + 4.0,
        mic_hdr_y + 1.0,
    );
    if !snap.input_devices.is_empty() {
        let pill_label = if snap.mic_muted { "Выкл" } else { "Вкл" };
        let pill_w = (gpu.measure_text_width(pill_label, FontFamily::Sans, 11.0, 400) + 16.0)
            .max(38.0);
        let pill = Rect::new(card.right() - 14.0 - pill_w, mic_hdr_y, pill_w, 20.0);
        lay.mic_mute_pill = Some(pill);

        if has_multiple_mics {
            let toggle_label = if metrics.show_list {
                "Скрыть"
            } else {
                "Выбрать"
            };
            let toggle_w =
                gpu.measure_text_width(toggle_label, FontFamily::Sans, 11.0, 400) + 12.0;
            lay.mic_list_btn = Some(Rect::new(
                pill.x - 6.0 - toggle_w,
                mic_hdr_y,
                toggle_w,
                20.0,
            ));
        }
    }

    let mut my = mic_hdr_y + 26.0;
    if snap.input_devices.is_empty() {
        lay.mic_empty = Some(Rect::new(card.x + 14.0, my, card.w - 28.0, 22.0));
    } else {
        let mute_btn = Rect::new(card.x + 14.0, my, 28.0, 28.0);
        let pct_w = 34.0;
        let pct_rect = Rect::new(card.right() - 14.0 - pct_w, my, pct_w, 28.0);
        let slider = Rect::new(
            mute_btn.right() + 10.0,
            my,
            (pct_rect.x - 10.0 - (mute_btn.right() + 10.0)).max(40.0),
            28.0,
        );
        lay.mic_mute_btn = Some(mute_btn);
        lay.mic_slider = Some(slider);
        lay.mic_pct_rect = Some(pct_rect);
        my += 28.0;

        if !metrics.show_list {
            if has_selected_mic {
                if has_multiple_mics {
                    lay.mic_selected_expandable = true;
                    lay.mic_selected_label =
                        Some(Rect::new(card.x + 10.0, my + 4.0, card.w - 20.0, 24.0));
                } else {
                    lay.mic_selected_label =
                        Some(Rect::new(card.x + 14.0, my + 4.0, card.w - 28.0, 16.0));
                }
            }
        } else {
            let vp = Rect::new(card.x + 10.0, my + 6.0, card.w - 20.0, metrics.list_vp_h);
            lay.mic_viewport = Some(vp);
            lay.mic_content_h = metrics.full_list_h;
            let max_mic_scroll = (metrics.full_list_h - vp.h).max(0.0);
            lay.mic_scroll = mic_scroll.clamp(0.0, max_mic_scroll);
            let sb_pad = if max_mic_scroll > 0.5 { 8.0 } else { 0.0 };
            let mut ry = vp.y - lay.mic_scroll;
            for (idx, dev) in snap.input_devices.iter().enumerate() {
                let row = Rect::new(vp.x, ry, (vp.w - sb_pad).max(40.0), 30.0);
                lay.input_rows.push(DeviceRowLayout {
                    id: dev.id.clone(),
                    rect: row,
                });
                ry = row.bottom()
                    + if idx + 1 < snap.input_devices.len() {
                        2.0
                    } else {
                        0.0
                    };
            }
        }
    }

    // 4. Mixer section (flex-1 scrollable between devices and footer)
    let mixer_top = y + 8.0;
    lay.mixer_heading = Rect::new(card.x + 14.0, mixer_top, card.w - 28.0, 18.0);
    let vp_top = lay.mixer_heading.bottom() + 4.0;
    let vp_h = (footer_top - 6.0 - vp_top).max(36.0);
    lay.mixer_viewport = Rect::new(card.x + 10.0, vp_top, card.w - 20.0, vp_h);

    let total_rows = 1 + snap.sessions.len();
    let mut content_h = total_rows as f32 * 28.0 + (total_rows.saturating_sub(1)) as f32 * 6.0;
    if snap.sessions.is_empty() {
        content_h += 28.0;
    }
    lay.mixer_content_h = content_h;
    let max_scroll = (content_h - vp_h).max(0.0);
    lay.mixer_scroll = scroll.clamp(0.0, max_scroll);
    let scrollbar_pad = if max_scroll > 0.5 { 8.0 } else { 0.0 };

    let mut ry = vp_top - lay.mixer_scroll;
    let row_right = lay.mixer_viewport.right() - 4.0 - scrollbar_pad;
    let push_mixer_row = |rows: &mut Vec<MixerRowLayout>, id: String, ry: f32| {
        let mute_rect = Rect::new(card.x + 14.0, ry, 28.0, 28.0);
        let slider_rect = Rect::new(
            mute_rect.right() + 10.0,
            ry,
            (row_right - (mute_rect.right() + 10.0)).max(40.0),
            28.0,
        );
        rows.push(MixerRowLayout {
            id,
            mute_rect,
            slider_rect,
        });
    };

    push_mixer_row(&mut lay.mixer_rows, "master".into(), ry);
    ry += 34.0;
    for sess in &snap.sessions {
        push_mixer_row(&mut lay.mixer_rows, sess.id.clone(), ry);
        ry += 34.0;
    }
    if snap.sessions.is_empty() {
        lay.mixer_empty_hint = Some(Rect::new(card.x + 14.0, ry + 2.0, card.w - 28.0, 20.0));
    }

    lay
}

fn layout_hotkey_badges(gpu: &GpuContext, parts: &[String], mut x: f32, y: f32) -> Vec<KeyBadge> {
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let tw = gpu.measure_text_width(part, FontFamily::Mono, 10.0, 400);
        let w = (tw + 9.0).max(16.0);
        out.push(KeyBadge {
            rect: Rect::new(x, y, w, 17.0),
            text: part.clone(),
        });
        x += w + 4.0;
    }
    out
}

pub(super) struct RenderContext<'a> {
    pub theme: Theme,
    pub snapshot: &'a AudioSnapshot,
    pub hotkey_parts: &'a [String],
    pub mic_hotkey_parts: &'a [String],
    pub mic_list_collapsed: bool,
    pub error: &'a str,
    pub layout: &'a Layout,
    pub hover: Option<&'a HitTarget>,
    pub dragging_slider: Option<&'a str>,
    pub open_progress: f32,
}

pub(super) fn render(ctx: &GpuContext, r: &RenderContext<'_>) {
    let _ = (r.hotkey_parts, r.mic_hotkey_parts);
    let t = r.open_progress.clamp(0.0, 1.0);
    if t <= 0.001 {
        return;
    }
    let dy = (1.0 - t) * 7.0;
    let lay = r.layout;
    let theme = r.theme;

    // Сдвиг для плавного появления (flyout-in).
    let shift = |rect: Rect| rect.translate(0.0, dy);
    let card = shift(lay.card);

    // 1. Тень + подложка карточки + тонкий 1px бордер.
    ctx.draw_card_shadow(card, 12.0, t);
    ctx.fill_rounded_rect(card, 12.0, theme.panel.with_alpha(t));
    ctx.stroke_rounded_rect(card.inset(0.5), 11.5, 1.0, theme.line.with_alpha(t));

    // 2. Header
    ctx.draw_text(
        "Аудиовыход",
        shift(lay.title_rect),
        FontFamily::Sans,
        13.0,
        500,
        TextAlign::Left,
        true,
        false,
        theme.ink.with_alpha(t),
    );
    draw_hotkey_badges(ctx, &lay.header_hotkeys, theme, dy, t);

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
    draw_hide_icon(
        ctx,
        hide_rect.center(),
        (if hide_hover { theme.ink } else { theme.muted }).with_alpha(t),
    );

    // 3. Output devices
    ctx.draw_text(
        "Устройство вывода",
        shift(lay.devices_heading),
        FontFamily::Sans,
        11.0,
        400,
        TextAlign::Left,
        true,
        false,
        theme.faint.with_alpha(t),
    );
    if let Some(empty_rect) = lay.devices_empty {
        ctx.draw_text(
            "Нет активных выходов.",
            shift(empty_rect),
            FontFamily::Sans,
            13.0,
            400,
            TextAlign::Left,
            true,
            false,
            theme.muted.with_alpha(t),
        );
    } else {
        for (row_lay, device) in lay.output_rows.iter().zip(&r.snapshot.devices) {
            let rect = shift(row_lay.rect);
            let hovered = matches!(r.hover, Some(HitTarget::OutputDevice(id)) if id == &device.id);
            if device.selected {
                ctx.fill_rounded_rect(rect, 8.0, theme.hover_strong.with_alpha(t));
            } else if hovered {
                ctx.fill_rounded_rect(rect, 8.0, theme.hover.with_alpha(t));
            }
            let icon_center = (rect.x + 16.0, rect.y + rect.h * 0.5);
            draw_form_glyph(ctx, icon_center, &device.form, theme.ink.with_alpha(t));
            let text_rect = Rect::new(rect.x + 34.0, rect.y, (rect.w - 42.0).max(10.0), rect.h);
            ctx.draw_text(
                &device.name,
                text_rect,
                FontFamily::Sans,
                13.0,
                400,
                TextAlign::Left,
                true,
                true,
                theme.ink.with_alpha(t),
            );
        }
    }

    // 4. Mixer (clipped scroll viewport)
    ctx.draw_text(
        "Микшер громкости",
        shift(lay.mixer_heading),
        FontFamily::Sans,
        11.0,
        400,
        TextAlign::Left,
        true,
        false,
        theme.faint.with_alpha(t),
    );

    let vp = shift(lay.mixer_viewport);
    ctx.push_clip(vp);
    let selected_form = r
        .snapshot
        .devices
        .iter()
        .find(|d| d.selected)
        .map(|d| d.form.as_str())
        .unwrap_or("speakers");

    for row_lay in &lay.mixer_rows {
        let mute_rect = shift(row_lay.mute_rect);
        let slider_rect = shift(row_lay.slider_rect);
        if mute_rect.bottom() < vp.y - 4.0 || mute_rect.y > vp.bottom() + 4.0 {
            continue;
        }
        let is_master = row_lay.id == "master";
        let (volume, muted, icon_url, name) = if is_master {
            (r.snapshot.master, r.snapshot.master_muted, "", "Выход")
        } else if let Some(sess) = r.snapshot.sessions.iter().find(|s| s.id == row_lay.id) {
            (sess.volume, sess.muted, sess.icon.as_str(), sess.name.as_str())
        } else {
            continue;
        };

        let mute_hover = matches!(r.hover, Some(HitTarget::Mute(id)) if id == &row_lay.id);
        if mute_hover {
            ctx.fill_rounded_rect(mute_rect, 6.0, theme.hover.with_alpha(t));
        }
        let icon_alpha = if muted { 0.4 * t } else { t };
        if is_master {
            let color = (if mute_hover { theme.ink } else { theme.muted }).with_alpha(icon_alpha);
            draw_form_glyph(ctx, mute_rect.center(), selected_form, color);
        } else {
            let dest = Rect::new(mute_rect.x + 4.0, mute_rect.y + 4.0, 20.0, 20.0);
            if !ctx.draw_data_url_icon(icon_url, dest) {
                ctx.fill_rounded_rect(dest, 4.0, theme.hover_strong.with_alpha(icon_alpha));
                let letter: String = name
                    .trim()
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "•".into());
                ctx.draw_text(
                    &letter,
                    dest,
                    FontFamily::Sans,
                    10.0,
                    500,
                    TextAlign::Center,
                    true,
                    false,
                    theme.ink.with_alpha(icon_alpha),
                );
            } else if muted {
                // Приглушаем иконку приложения при mute.
                ctx.fill_rounded_rect(dest, 4.0, theme.panel.with_alpha(0.55 * t));
            }
        }

        let slider_hover = matches!(r.hover, Some(HitTarget::Slider(id)) if id == &row_lay.id)
            || r.dragging_slider == Some(row_lay.id.as_str());
        draw_slider(
            ctx,
            slider_rect,
            f32::from(volume) / 100.0,
            slider_hover,
            theme,
            t,
        );
    }

    if let Some(hint_rect) = lay.mixer_empty_hint {
        ctx.draw_text(
            "Приложения со звуком появятся здесь.",
            shift(hint_rect),
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Left,
            true,
            false,
            theme.muted.with_alpha(t),
        );
    }

    // Тонкий скроллбар при переполнении.
    let max_scroll = lay.max_scroll();
    if max_scroll > 0.5 {
        let thumb_h = ((vp.h / lay.mixer_content_h) * vp.h).clamp(24.0, vp.h);
        let ratio = lay.mixer_scroll / max_scroll;
        let thumb_y = vp.y + (vp.h - thumb_h) * ratio;
        ctx.fill_rounded_rect(
            Rect::new(vp.right() - 4.0, thumb_y, 3.5, thumb_h),
            1.75,
            theme.line.with_alpha(0.9 * t),
        );
    }
    ctx.pop_clip();

    // 5. Footer: Microphone (border-t border-line)
    let sep_y = lay.footer_top + dy;
    ctx.draw_line(
        card.x + 1.0,
        sep_y,
        card.right() - 1.0,
        sep_y,
        1.0,
        theme.line.with_alpha(t),
    );
    ctx.draw_text(
        "Микрофон (ввод)",
        shift(lay.mic_heading),
        FontFamily::Sans,
        11.0,
        400,
        TextAlign::Left,
        true,
        false,
        theme.faint.with_alpha(t),
    );
    draw_hotkey_badges(ctx, &lay.mic_hotkeys, theme, dy, t);

    if let Some(btn) = lay.mic_list_btn {
        let rect = shift(btn);
        let hover = matches!(r.hover, Some(HitTarget::MicListToggle));
        if hover {
            ctx.fill_rounded_rect(rect, 4.0, theme.hover.with_alpha(t));
        }
        ctx.draw_text(
            if !r.mic_list_collapsed {
                "Скрыть"
            } else {
                "Выбрать"
            },
            rect,
            FontFamily::Sans,
            11.0,
            400,
            TextAlign::Center,
            true,
            false,
            (if hover { theme.ink } else { theme.muted }).with_alpha(t),
        );
    }

    if let Some(pill) = lay.mic_mute_pill {
        let rect = shift(pill);
        let hover = matches!(r.hover, Some(HitTarget::MicMutePill));
        if r.snapshot.mic_muted {
            ctx.fill_rounded_rect(rect, 6.0, theme.warn.with_alpha(0.14 * t));
            ctx.stroke_rounded_rect(
                rect.inset(0.5),
                5.5,
                1.0,
                theme.line.mix(theme.warn, 0.45).with_alpha(t),
            );
            ctx.draw_text(
                "Выкл",
                rect,
                FontFamily::Sans,
                11.0,
                400,
                TextAlign::Center,
                true,
                false,
                theme.warn.with_alpha(t),
            );
        } else {
            ctx.fill_rounded_rect(
                rect,
                6.0,
                (if hover { theme.hover } else { theme.surface }).with_alpha(t),
            );
            ctx.stroke_rounded_rect(rect.inset(0.5), 5.5, 1.0, theme.line.with_alpha(t));
            ctx.draw_text(
                "Вкл",
                rect,
                FontFamily::Sans,
                11.0,
                400,
                TextAlign::Center,
                true,
                false,
                theme.ink.with_alpha(t),
            );
        }
    }

    if let Some(empty_rect) = lay.mic_empty {
        ctx.draw_text(
            "Активных микрофонов нет.",
            shift(empty_rect),
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Left,
            true,
            false,
            theme.muted.with_alpha(t),
        );
    } else {
        if let Some(mute_btn) = lay.mic_mute_btn {
            let rect = shift(mute_btn);
            let hover = matches!(r.hover, Some(HitTarget::Mute(id)) if id == "mic");
            if hover {
                ctx.fill_rounded_rect(rect, 6.0, theme.hover.with_alpha(t));
            }
            let color = if r.snapshot.mic_muted {
                theme.warn.with_alpha(0.85 * t)
            } else if hover {
                theme.ink.with_alpha(t)
            } else {
                theme.muted.with_alpha(t)
            };
            draw_mic_glyph(ctx, rect.center(), r.snapshot.mic_muted, color);
        }

        if let Some(slider) = lay.mic_slider {
            let fill = if r.snapshot.mic_muted {
                0.0
            } else {
                f32::from(r.snapshot.mic_level) / 100.0
            };
            let hover = matches!(r.hover, Some(HitTarget::Slider(id)) if id == "mic")
                || r.dragging_slider == Some("mic");
            draw_slider(ctx, shift(slider), fill, hover, theme, t);
        }

        if let Some(pct_rect) = lay.mic_pct_rect {
            let pct = format!("{}%", r.snapshot.mic_level);
            ctx.draw_text(
                &pct,
                shift(pct_rect),
                FontFamily::Mono,
                11.0,
                400,
                TextAlign::Right,
                true,
                false,
                theme.muted.with_alpha(t),
            );
        }

        if let Some(sel_rect) = lay.mic_selected_label {
            if let Some(sel) = r.snapshot.input_devices.iter().find(|d| d.selected) {
                let rect = shift(sel_rect);
                if lay.mic_selected_expandable {
                    let hover = matches!(r.hover, Some(HitTarget::MicSelectedToggle));
                    if hover {
                        ctx.fill_rounded_rect(rect, 6.0, theme.hover.with_alpha(t));
                    }
                    let text_rect =
                        Rect::new(rect.x + 6.0, rect.y, (rect.w - 28.0).max(10.0), rect.h);
                    ctx.draw_text(
                        &sel.name,
                        text_rect,
                        FontFamily::Sans,
                        11.5,
                        400,
                        TextAlign::Left,
                        true,
                        true,
                        (if hover { theme.ink } else { theme.muted }).with_alpha(t),
                    );
                    draw_chevron_down(
                        ctx,
                        (rect.right() - 12.0, rect.y + rect.h * 0.5),
                        (if hover { theme.ink } else { theme.muted }).with_alpha(t),
                    );
                } else {
                    ctx.draw_text(
                        &sel.name,
                        rect,
                        FontFamily::Sans,
                        11.0,
                        400,
                        TextAlign::Left,
                        true,
                        true,
                        theme.muted.with_alpha(t),
                    );
                }
            }
        }

        if let Some(mic_vp_raw) = lay.mic_viewport {
            let mic_vp = shift(mic_vp_raw);
            ctx.push_clip(mic_vp);
            for (row_lay, dev) in lay.input_rows.iter().zip(&r.snapshot.input_devices) {
                let rect = shift(row_lay.rect);
                if rect.bottom() < mic_vp.y - 4.0 || rect.y > mic_vp.bottom() + 4.0 {
                    continue;
                }
                let hover = matches!(r.hover, Some(HitTarget::InputDevice(id)) if id == &dev.id);
                if dev.selected {
                    ctx.fill_rounded_rect(rect, 8.0, theme.hover_strong.with_alpha(t));
                } else if hover {
                    ctx.fill_rounded_rect(rect, 8.0, theme.hover.with_alpha(t));
                }
                draw_mic_glyph(
                    ctx,
                    (rect.x + 16.0, rect.y + rect.h * 0.5),
                    dev.selected && r.snapshot.mic_muted,
                    theme.ink.with_alpha(t),
                );
                let text_rect =
                    Rect::new(rect.x + 34.0, rect.y, (rect.w - 42.0).max(10.0), rect.h);
                ctx.draw_text(
                    &dev.name,
                    text_rect,
                    FontFamily::Sans,
                    13.0,
                    400,
                    TextAlign::Left,
                    true,
                    true,
                    theme.ink.with_alpha(t),
                );
            }
            let max_mic_scroll = lay.max_mic_scroll();
            if max_mic_scroll > 0.5 {
                let thumb_h = ((mic_vp.h / lay.mic_content_h) * mic_vp.h).clamp(20.0, mic_vp.h);
                let ratio = lay.mic_scroll / max_mic_scroll;
                let thumb_y = mic_vp.y + (mic_vp.h - thumb_h) * ratio;
                ctx.fill_rounded_rect(
                    Rect::new(mic_vp.right() - 4.0, thumb_y, 3.5, thumb_h),
                    1.75,
                    theme.line.with_alpha(0.9 * t),
                );
            }
            ctx.pop_clip();
        }
    }

    if let Some(err_rect) = lay.error_rect {
        ctx.draw_text(
            r.error,
            shift(err_rect),
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Left,
            true,
            true,
            theme.muted.with_alpha(t),
        );
    }
}

fn draw_hotkey_badges(
    ctx: &GpuContext,
    badges: &[KeyBadge],
    theme: Theme,
    dy: f32,
    alpha: f32,
) {
    for badge in badges {
        let r = badge.rect.translate(0.0, dy);
        ctx.fill_rounded_rect(r, 4.0, theme.surface.with_alpha(alpha));
        ctx.stroke_rounded_rect(r.inset(0.5), 3.5, 1.0, theme.line.with_alpha(alpha));
        ctx.draw_text(
            &badge.text,
            r,
            FontFamily::Mono,
            10.0,
            400,
            TextAlign::Center,
            true,
            false,
            theme.ink.with_alpha(alpha),
        );
    }
}

/// Ползунок 1:1 с `input[type="range"]` из `src/app/styles.css`.
fn draw_slider(
    ctx: &GpuContext,
    rect: Rect,
    fraction: f32,
    active: bool,
    theme: Theme,
    alpha: f32,
) {
    let f = fraction.clamp(0.0, 1.0);
    let cy = rect.y + rect.h * 0.5;
    let track_h = 6.0;
    let track_y = cy - track_h * 0.5;
    let track = Rect::new(rect.x, track_y, rect.w, track_h);

    ctx.fill_rounded_rect(track, 3.0, theme.meter.with_alpha(alpha));
    if f > 0.001 {
        let fill_w = (rect.w * f).max(track_h);
        ctx.fill_rounded_rect(
            Rect::new(rect.x, track_y, fill_w.min(rect.w), track_h),
            3.0,
            theme.meter_fill.with_alpha(alpha),
        );
    }

    let thumb_r = if active { 7.8 } else { 7.0 };
    let usable = (rect.w - 14.0).max(0.0);
    let cx = rect.x + 7.0 + usable * f;
    // Мягкая тень под бегунком (`0 1px 4px rgba(0,0,0,0.45)`).
    ctx.fill_circle(cx, cy + 1.2, thumb_r + 1.2, Color::rgba(0, 0, 0, 0.34 * alpha));
    ctx.fill_circle(cx, cy, thumb_r, theme.ink.with_alpha(alpha));
    ctx.stroke_circle(
        cx,
        cy,
        thumb_r - 0.5,
        1.4,
        Color::rgba(0, 0, 0, 0.35 * alpha),
    );
}

fn draw_hide_icon(ctx: &GpuContext, (cx, cy): (f32, f32), color: Color) {
    let d = 4.2;
    ctx.draw_line(cx - d, cy - d, cx + d, cy + d, 1.5, color);
    ctx.draw_line(cx + d, cy - d, cx - d, cy + d, 1.5, color);
}

fn draw_reload_icon(ctx: &GpuContext, (cx, cy): (f32, f32), color: Color) {
    // 16px viewBox 24x24 -> scale 16/24
    let s = 15.0 / 24.0;
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let r = 9.0 * s;
    if let Ok(geo) = unsafe { ctx.d2d_factory.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(p(21.0, 12.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(5.6, 18.4),
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);

                sink.BeginFigure(p(3.0, 12.0), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(18.4, 5.6),
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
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
                    .DrawGeometry(&geo, &ctx.brush, 1.45, Some(&ctx.round_stroke));
            }
        }
    }
    ctx.draw_polyline(&[p(18.0, 2.5), p(18.0, 8.0), p(12.5, 8.0)], 1.45, false, color);
    ctx.draw_polyline(&[p(6.0, 21.5), p(6.0, 16.0), p(11.5, 16.0)], 1.45, false, color);
}

fn draw_form_glyph(ctx: &GpuContext, (cx, cy): (f32, f32), form: &str, color: Color) {
    let s = 16.0 / 24.0;
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let sw = 1.4;
    match form {
        "headphones" => {
            if let Ok(geo) = unsafe { ctx.d2d_factory.CreatePathGeometry() } {
                if let Ok(sink) = unsafe { geo.Open() } {
                    unsafe {
                        sink.BeginFigure(p(4.0, 13.0), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: p(20.0, 13.0),
                            size: D2D_SIZE_F {
                                width: 8.0 * s,
                                height: 8.0 * s,
                            },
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
                            .DrawGeometry(&geo, &ctx.brush, sw, Some(&ctx.round_stroke));
                    }
                }
            }
            ctx.stroke_rounded_rect(
                Rect::new(cx - 9.0 * s, cy + 1.0 * s, 4.0 * s, 7.0 * s),
                1.5 * s,
                sw,
                color,
            );
            ctx.stroke_rounded_rect(
                Rect::new(cx + 5.0 * s, cy + 1.0 * s, 4.0 * s, 7.0 * s),
                1.5 * s,
                sw,
                color,
            );
        }
        "display" => {
            ctx.stroke_rounded_rect(
                Rect::new(cx - 9.0 * s, cy - 8.0 * s, 18.0 * s, 12.0 * s),
                1.5 * s,
                sw,
                color,
            );
            let a = p(8.0, 20.0);
            let b = p(16.0, 20.0);
            let c = p(12.0, 16.0);
            let d = p(12.0, 20.0);
            ctx.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
            ctx.draw_line(c.X, c.Y, d.X, d.Y, sw, color);
        }
        "mic" => draw_mic_glyph(ctx, (cx, cy), false, color),
        _ => {
            ctx.draw_polyline(
                &[
                    p(4.0, 10.0),
                    p(8.0, 10.0),
                    p(13.0, 6.0),
                    p(13.0, 18.0),
                    p(8.0, 14.0),
                    p(4.0, 14.0),
                ],
                sw,
                true,
                color,
            );
            ctx.draw_polyline(
                &[p(16.0, 9.5), p(17.1, 10.7), p(17.4, 12.0), p(17.1, 13.3), p(16.0, 14.5)],
                sw,
                false,
                color,
            );
        }
    }
}

fn draw_chevron_down(ctx: &GpuContext, (cx, cy): (f32, f32), color: Color) {
    ctx.draw_polyline(
        &[
            pt(cx - 3.5, cy - 1.5),
            pt(cx, cy + 2.0),
            pt(cx + 3.5, cy - 1.5),
        ],
        1.4,
        false,
        color,
    );
}

fn draw_mic_glyph(ctx: &GpuContext, (cx, cy): (f32, f32), muted: bool, color: Color) {
    let s = 16.0 / 24.0;
    let p = |x: f32, y: f32| pt(cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let sw = 1.4;
    ctx.stroke_rounded_rect(
        Rect::new(cx - 3.0 * s, cy - 9.0 * s, 6.0 * s, 11.0 * s),
        3.0 * s,
        sw,
        color,
    );
    ctx.draw_polyline(
        &[
            p(5.0, 11.0),
            p(5.9, 14.5),
            p(8.5, 17.1),
            p(12.0, 18.0),
            p(15.5, 17.1),
            p(18.1, 14.5),
            p(19.0, 11.0),
        ],
        sw,
        false,
        color,
    );
    let a = p(12.0, 18.0);
    let b = p(12.0, 21.0);
    let c = p(8.5, 21.0);
    let d = p(15.5, 21.0);
    ctx.draw_line(a.X, a.Y, b.X, b.Y, sw, color);
    ctx.draw_line(c.X, c.Y, d.X, d.Y, sw, color);
    if muted {
        let m1 = p(4.0, 4.0);
        let m2 = p(20.0, 20.0);
        ctx.draw_line(m1.X, m1.Y, m2.X, m2.Y, sw + 0.15, color);
    }
}

#[cfg(test)]
mod tests {
    use super::compute_mic_footer_metrics;

    #[test]
    fn single_mic_stays_compact_without_list() {
        let m = compute_mic_footer_metrics(1, true, false, 140.0, 492.0);
        assert!(!m.show_list);
        assert_eq!(m.list_vp_h, 0.0);
        assert!((m.footer_top + m.footer_h - 492.0).abs() < 0.01);
    }

    #[test]
    fn multiple_mics_open_list_by_default_and_collapse_on_demand() {
        let open = compute_mic_footer_metrics(2, true, false, 140.0, 492.0);
        assert!(open.show_list);
        assert_eq!(open.full_list_h, 62.0);
        assert_eq!(open.list_vp_h, 62.0);
        assert!((open.footer_top + open.footer_h - 492.0).abs() < 0.01);

        let collapsed = compute_mic_footer_metrics(2, true, true, 140.0, 492.0);
        assert!(!collapsed.show_list);
        assert_eq!(collapsed.list_vp_h, 0.0);
        assert!(collapsed.footer_h < open.footer_h);
        assert!((collapsed.footer_top + collapsed.footer_h - 492.0).abs() < 0.01);
    }

    #[test]
    fn many_mics_stay_within_card_and_scroll() {
        let m = compute_mic_footer_metrics(6, true, false, 140.0, 492.0);
        assert!(m.show_list);
        assert!(m.full_list_h > m.list_vp_h);
        assert!(m.footer_top + m.footer_h <= 492.01);
        assert!(m.footer_top >= 140.0 + 98.0);
    }
}
