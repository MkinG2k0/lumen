use std::collections::HashMap;
use std::mem::ManuallyDrop;

use windows_numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
};

use crate::core::models::StartMenuPrefs;
use crate::features::phone_companion::{CompanionInfo, CompanionLiveStatus, CompanionMediaItem};
use crate::features::weather::WeatherStatus;
use crate::shell::dock::sensors_model::{select_metrics, SensorsBundle};
use crate::shell::dock::start_menu_catalog::{
    StartMenuApp, StartMenuCatalogSnapshot, StartMenuPin,
};
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::icons::{draw_icon, Icon};
use crate::shell::native_ui::text_input::{paint_single_line, TextInputView};
use crate::shell::native_ui::theme::{parse_hex, Color, DockPalette, Rect};

pub const CATEGORY_ORDER: &[(&str, &str)] = &[
    ("dev", "Разработка"),
    ("internet", "Интернет"),
    ("social", "Социальные сети"),
    ("productivity", "Производительность"),
    ("creative", "Творчество"),
    ("media", "Медиа"),
    ("games", "Игры"),
    ("utilities", "Утилиты"),
    ("system", "Система"),
    ("other", "Другое"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartHit {
    SearchBox,
    ClearSearch,
    OpenRecommended,
    BackToMain,
    ToggleViewMenu,
    SetAllView(&'static str),
    LaunchApp(String),
    LaunchRecent(String),
    OpenFolder(String),
    CloseFolder,
    OpenCategory(String),
    CloseCategory,
    ModalBackdrop,
    ModalSurface,
    QuickAction(&'static str),
    PowerToggle,
    AccountToggle,
    PowerAction(&'static str),
    CtxLaunchAdmin(String),
    CtxOpenLocation(String),
    CtxTogglePin(String),
    CalPrev,
    CalNext,
    CalToday,
    SensorRow(&'static str),
    PhoneHeader,
    PhoneFilter(&'static str),
    PhoneMedia(String),
    WeatherCard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FooterPopup {
    None,
    Account,
    Power,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModalKind {
    Folder(String),
    Category(String),
}

#[derive(Clone, Copy, Debug)]
pub struct PopupView {
    pub progress: f32,
    pub closing: bool,
}

pub struct ModalView<'a> {
    pub kind: &'a ModalKind,
    pub scroll_y: f32,
    pub progress: f32,
    pub closing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Home,
    Recommended,
    Search,
}

pub struct BodyAnimView<'a> {
    pub from: BodyKind,
    pub prev_scroll_y: f32,
    pub prev_search: &'a str,
    pub progress: f32,
    pub dir_x: f32,
}

pub struct AllViewAnimView<'a> {
    pub from: &'a str,
    pub prev_scroll_y: f32,
    pub progress: f32,
}

#[derive(Clone, Debug)]
pub struct CtxMenu {
    pub x: f32,
    pub y: f32,
    pub app_id: String,
    pub pinned: bool,
    pub can_admin: bool,
    pub can_location: bool,
}

#[derive(Clone, Debug)]
pub struct SidebarCard {
    #[allow(dead_code)]
    pub id: String,
    pub kind: String,
    pub rect: Rect,
    pub settings: serde_json::Value,
}

#[derive(Clone, Debug, Default)]
pub struct PhoneWidgetData {
    pub info: Option<CompanionInfo>,
    pub live: Option<CompanionLiveStatus>,
    pub media: Vec<CompanionMediaItem>,
    pub thumbs: HashMap<String, String>,
    pub filter: &'static str, // "all" | "photo" | "video" | "screenshot"
    pub feedback: Option<String>,
}

pub struct PaintOut {
    pub hits: Vec<(Rect, StartHit)>,
    pub max_scroll: f32,
    pub modal_max_scroll: f32,
    pub card_rects: Vec<Rect>,
}

pub struct StartView<'a> {
    pub main_card: Rect,
    pub sidebars: &'a [SidebarCard],
    pub prefs: &'a StartMenuPrefs,
    pub palette: DockPalette,
    pub anim: f32,
    pub slide_dy: f32,
    pub catalog: &'a StartMenuCatalogSnapshot,
    pub search: TextInputView<'a>,
    pub sub_recommended: bool,
    pub all_view: &'a str,
    pub view_menu: Option<PopupView>,
    pub modal: Option<ModalView<'a>>,
    pub footer_popup: Option<(FooterPopup, PopupView)>,
    pub confirm_power: Option<&'static str>,
    pub ctx_menu: Option<(&'a CtxMenu, PopupView)>,
    pub body_anim: Option<BodyAnimView<'a>>,
    pub all_view_anim: Option<AllViewAnimView<'a>>,
    pub selected_idx: usize,
    pub scroll_y: f32,
    pub hover: Option<&'a StartHit>,
    pub cal_year: i32,
    pub cal_month: u32,
    pub cal_today: (i32, u32, u32),
    pub clock_hhmm: &'a str,
    pub sensors: &'a SensorsBundle,
    pub weather: Option<&'a WeatherStatus>,
    pub phone: &'a PhoneWidgetData,
}

const EN_LAYOUT: &[char] = &[
    'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p', '[', ']', 'a', 's', 'd', 'f', 'g', 'h', 'j',
    'k', 'l', ';', '\'', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ',', '.', '`',
];
const RU_LAYOUT: &[char] = &[
    'й', 'ц', 'у', 'к', 'е', 'н', 'г', 'ш', 'щ', 'з', 'х', 'ъ', 'ф', 'ы', 'в', 'а', 'п', 'р', 'о',
    'л', 'д', 'ж', 'э', 'я', 'ч', 'с', 'м', 'и', 'т', 'ь', 'б', 'ю', 'ё',
];

fn flip_keyboard_layout(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|ch| {
            if let Some(idx) = EN_LAYOUT.iter().position(|&c| c == ch) {
                RU_LAYOUT[idx]
            } else if let Some(idx) = RU_LAYOUT.iter().position(|&c| c == ch) {
                EN_LAYOUT[idx]
            } else {
                ch
            }
        })
        .collect()
}

fn score_app_match(app: &StartMenuApp, query: &str) -> u8 {
    if query.is_empty() {
        return 0;
    }
    let name = app.name.to_lowercase();
    if name == query {
        return 4;
    }
    if name.starts_with(query) {
        return 3;
    }
    if name
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '.' | '(' | ')'))
        .filter(|w| !w.is_empty())
        .any(|w| w.starts_with(query))
    {
        return 2;
    }
    if name.contains(query) {
        return 1;
    }
    if !app.category.is_empty() && app.category.to_lowercase().contains(query) {
        return 1;
    }
    0
}

pub fn filtered_apps<'a>(apps: &'a [StartMenuApp], query: &str) -> Vec<&'a StartMenuApp> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let flipped = flip_keyboard_layout(&q);
    let mut scored: Vec<(&StartMenuApp, u8, bool, String)> = Vec::new();
    for app in apps {
        let direct_score = score_app_match(app, &q);
        let flipped_score = if flipped != q {
            score_app_match(app, &flipped)
        } else {
            0
        };
        let best = direct_score.max(flipped_score);
        if best > 0 {
            scored.push((app, best, direct_score >= flipped_score, app.name.to_lowercase()));
        }
    }
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    scored.truncate(40);
    scored.into_iter().map(|(app, _, _, _)| app).collect()
}

pub struct CategoryGroup<'a> {
    pub id: String,
    pub name: String,
    pub items: Vec<&'a StartMenuApp>,
}

pub fn group_by_category<'a>(apps: &'a [StartMenuApp]) -> Vec<CategoryGroup<'a>> {
    let mut buckets: Vec<CategoryGroup<'a>> = CATEGORY_ORDER
        .iter()
        .map(|(id, name)| CategoryGroup {
            id: (*id).to_string(),
            name: (*name).to_string(),
            items: Vec::new(),
        })
        .collect();
    for app in apps {
        let key = if app.category_id.is_empty() {
            "other"
        } else {
            app.category_id.as_str()
        };
        if let Some(g) = buckets.iter_mut().find(|b| b.id == key) {
            g.items.push(app);
        } else {
            buckets.push(CategoryGroup {
                id: key.to_string(),
                name: if app.category.is_empty() {
                    "Другое".into()
                } else {
                    app.category.clone()
                },
                items: vec![app],
            });
        }
    }
    buckets.retain(|g| !g.items.is_empty());
    buckets
}

pub fn paint_start(gpu: &GpuContext, v: &StartView<'_>) -> PaintOut {
    let mut out = PaintOut {
        hits: Vec::with_capacity(140),
        max_scroll: 0.0,
        modal_max_scroll: 0.0,
        card_rects: Vec::with_capacity(1 + v.sidebars.len()),
    };
    let a = v.anim.clamp(0.0, 1.0);
    if a <= 0.01 {
        return out;
    }

    let radius = (v.prefs.radius as f32).clamp(10.0, 26.0);
    let side_radius = radius.min(20.0);
    let card = Rect::new(
        v.main_card.x,
        v.main_card.y + v.slide_dy,
        v.main_card.w,
        v.main_card.h,
    );
    let sidebars = v.sidebars.iter().filter_map(|sb| {
        let kind = sb.kind.as_str();
        if !matches!(kind, "sensors" | "phone" | "weather" | "calendar") {
            return None;
        }
        let r = Rect::new(sb.rect.x, sb.rect.y + v.slide_dy, sb.rect.w, sb.rect.h);
        Some((sb, r))
    });

    // Тени соседних карточек лежат под всеми поверхностями.
    for (_, r) in sidebars.clone() {
        gpu.draw_card_shadow(r, side_radius, a);
    }
    gpu.draw_card_shadow(card, radius, a);

    for (sb, r) in sidebars {
        out.card_rects.push(r);
        paint_sidebar(gpu, v, sb, r, side_radius, &mut out);
    }

    // Главная карточка рисуется последней, чтобы её меню открывались поверх виджетов.
    out.card_rects.push(card);
    paint_main_card(gpu, v, card, radius, &mut out);

    out
}

pub(in crate::shell::dock) fn paint_editor_preview(
    gpu: &GpuContext,
    view: &StartView<'_>,
    sidebar: Option<&SidebarCard>,
) {
    let mut out = PaintOut {
        hits: Vec::new(),
        max_scroll: 0.0,
        modal_max_scroll: 0.0,
        card_rects: Vec::new(),
    };
    let Some(sidebar) = sidebar else {
        let radius = (view.prefs.radius as f32).clamp(10.0, 26.0);
        paint_main_card(gpu, view, view.main_card, radius, &mut out);
        return;
    };
    let radius = (view.prefs.radius as f32).clamp(10.0, 20.0);
    paint_sidebar(gpu, view, sidebar, sidebar.rect, radius, &mut out);
}

fn paint_sidebar(
    gpu: &GpuContext, v: &StartView<'_>, sb: &SidebarCard, r: Rect, radius: f32, out: &mut PaintOut,
) {
    match sb.kind.as_str() {
        "sensors" => paint_sensors_sidebar(gpu, v, r, radius, &sb.settings, out),
        "phone" => paint_phone_sidebar(gpu, v, r, radius, out),
        "weather" => paint_weather_sidebar(gpu, v, r, radius, out),
        "calendar" => paint_calendar_sidebar(gpu, v, r, radius, &sb.settings, out),
        _ => {}
    }
}

fn paint_card_shell(gpu: &GpuContext, r: Rect, radius: f32, p: DockPalette, a: f32) {
    gpu.fill_rounded_rect(r, radius, p.card_bg.with_alpha(a));
    gpu.stroke_rounded_rect(
        Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0),
        radius,
        1.0,
        p.border.with_alpha(a),
    );
}

fn paint_main_card(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    radius: f32,
    out: &mut PaintOut,
) {
    let a = v.anim.clamp(0.0, 1.0);
    let p = v.palette;
    paint_card_shell(gpu, card, radius, p, a);

    let apps_by_id: HashMap<&str, &StartMenuApp> =
        v.catalog.apps.iter().map(|app| (app.id.as_str(), app)).collect();

    let inner_x = card.x + 24.0;
    let inner_w = card.w - 48.0;
    let footer_h = 54.0;
    let footer_y = card.bottom() - footer_h;

    let mut content_top = card.y + 20.0;
    let show_search = v.prefs.show_search || !v.search.text.is_empty();

    let modal_blocks_bg = v.modal.is_some();
    let bg_hover = if modal_blocks_bg { None } else { v.hover };
    let mut dummy_out = PaintOut {
        hits: Vec::new(),
        max_scroll: 0.0,
        modal_max_scroll: 0.0,
        card_rects: Vec::new(),
    };

    if show_search {
        let sr = Rect::new(inner_x, content_top, inner_w, 36.0);
        gpu.fill_rounded_rect(sr, 18.0, p.surface.with_alpha(0.85 * a));
        gpu.stroke_rounded_rect(sr, 18.0, 1.0, p.border.with_alpha(a));
        draw_icon(
            gpu,
            Icon::Search,
            Rect::new(sr.x + 11.0, sr.y + (sr.h - 15.0) * 0.5, 15.0, 15.0),
            1.6,
            p.muted.with_alpha(a),
        );

        let text_w = if v.search.text.is_empty() {
            sr.w - 48.0
        } else {
            sr.w - 64.0
        };
        paint_single_line(
            gpu,
            Rect::new(sr.x + 34.0, sr.y, text_w.max(20.0), sr.h),
            v.search,
            "Поиск приложений…",
            false,
            !modal_blocks_bg && !v.search.text.is_empty(),
            FontFamily::Sans,
            12.5,
            500,
            p.ink.with_alpha(a),
            p.faint.with_alpha(a),
            p.accent.with_alpha(0.32 * a),
            p.ink.with_alpha(0.85 * a),
        );
        if !v.search.text.is_empty() {
            let clr = Rect::new(sr.right() - 28.0, sr.y + 6.0, 22.0, 24.0);
            if bg_hover == Some(&StartHit::ClearSearch) {
                gpu.fill_rounded_rect(clr, 6.0, p.hover.with_alpha(a));
            }
            gpu.draw_text("×", clr, FontFamily::Sans, 14.0, 500, TextAlign::Center, true, false, p.muted.with_alpha(a));
            out.hits.push((clr, StartHit::ClearSearch));
        }
        out.hits.push((sr, StartHit::SearchBox));
        content_top = sr.bottom() + 14.0;
    }

    let body_r = Rect::new(inner_x, content_top, inner_w, (footer_y - content_top - 8.0).max(80.0));
    gpu.push_clip(body_r);

    let active_body = if !v.search.text.trim().is_empty() {
        BodyKind::Search
    } else if v.sub_recommended {
        BodyKind::Recommended
    } else {
        BodyKind::Home
    };

    if let Some(ba) = v.body_anim.as_ref().filter(|b| b.progress < 0.999) {
        let t = ba.progress.clamp(0.0, 1.0);
        let out_alpha = (1.0 - t * 1.35).max(0.0) * a;
        let in_alpha = t * a;
        let (out_dx, out_dy, in_dx, in_dy) = if ba.dir_x.abs() > 0.1 {
            (-ba.dir_x * 18.0 * t, 0.0, ba.dir_x * 18.0 * (1.0 - t), 0.0)
        } else {
            (0.0, -5.0 * t, 0.0, 7.0 * (1.0 - t))
        };
        let cx = body_r.x + body_r.w * 0.5;
        let cy = body_r.y + body_r.h * 0.5;
        let layer_bounds = expand_rect(body_r, 24.0);

        if out_alpha > 0.01 {
            with_transform(gpu, cx, cy, 1.0, out_dx, out_dy, || {
                with_layer(gpu, layer_bounds, out_alpha, || match ba.from {
                    BodyKind::Search => paint_search_results(
                        gpu,
                        v,
                        ba.prev_search,
                        ba.prev_scroll_y,
                        body_r,
                        None,
                        1.0,
                        false,
                        &mut dummy_out,
                    ),
                    BodyKind::Recommended => paint_recommended_subview(
                        gpu,
                        v,
                        ba.prev_scroll_y,
                        body_r,
                        None,
                        1.0,
                        false,
                        &mut dummy_out,
                    ),
                    BodyKind::Home => paint_main_home(
                        gpu,
                        v,
                        &apps_by_id,
                        ba.prev_scroll_y,
                        body_r,
                        None,
                        1.0,
                        false,
                        &mut dummy_out,
                    ),
                });
            });
        }

        with_transform(gpu, cx, cy, 1.0, in_dx, in_dy, || {
            with_layer(gpu, layer_bounds, in_alpha, || match active_body {
                BodyKind::Search => paint_search_results(
                    gpu,
                    v,
                    v.search.text,
                    v.scroll_y,
                    body_r,
                    bg_hover,
                    1.0,
                    !modal_blocks_bg,
                    out,
                ),
                BodyKind::Recommended => paint_recommended_subview(
                    gpu,
                    v,
                    v.scroll_y,
                    body_r,
                    bg_hover,
                    1.0,
                    !modal_blocks_bg,
                    out,
                ),
                BodyKind::Home => paint_main_home(
                    gpu,
                    v,
                    &apps_by_id,
                    v.scroll_y,
                    body_r,
                    bg_hover,
                    1.0,
                    !modal_blocks_bg,
                    out,
                ),
            });
        });
    } else {
        match active_body {
            BodyKind::Search => paint_search_results(
                gpu,
                v,
                v.search.text,
                v.scroll_y,
                body_r,
                bg_hover,
                a,
                !modal_blocks_bg,
                out,
            ),
            BodyKind::Recommended => paint_recommended_subview(
                gpu,
                v,
                v.scroll_y,
                body_r,
                bg_hover,
                a,
                !modal_blocks_bg,
                out,
            ),
            BodyKind::Home => paint_main_home(
                gpu,
                v,
                &apps_by_id,
                v.scroll_y,
                body_r,
                bg_hover,
                a,
                !modal_blocks_bg,
                out,
            ),
        }
    }

    gpu.pop_clip();

    // Выпадашка «Вид» (внутри основной области, под модалкой).
    if let Some(vm) = v.view_menu {
        let menu_x = inner_x + inner_w - 134.0;
        let menu_y = content_top + 28.0;
        let interactive = !vm.closing && !modal_blocks_bg;
        let target = if interactive { &mut *out } else { &mut dummy_out };
        paint_view_dropdown(gpu, v, menu_x, menu_y, vm, bg_hover, interactive, target);
    }

    // Футер рисуется до модалки, чтобы backdrop папки/категории затемнял и блокировал всю карточку.
    gpu.fill_rect(Rect::new(card.x + 1.0, footer_y, card.w - 2.0, 1.0), p.sep.with_alpha(a));
    paint_footer(gpu, v, card, footer_y, footer_h, bg_hover, out);

    if let Some((fp_kind, fp_view)) = v.footer_popup {
        if fp_kind != FooterPopup::None {
            let interactive = !fp_view.closing && !modal_blocks_bg;
            let target = if interactive { &mut *out } else { &mut dummy_out };
            paint_footer_popup(gpu, v, card, footer_y, fp_kind, fp_view, bg_hover, interactive, target);
        }
    }

    // Модалка папки или категории поверх всей карточки (включая футер).
    if let Some(modal) = &v.modal {
        match modal.kind {
            ModalKind::Folder(fid) => {
                paint_folder_overlay(gpu, v, card, radius, fid, &apps_by_id, modal, out);
            }
            ModalKind::Category(cid) => {
                paint_category_overlay(gpu, v, card, radius, cid, modal, out);
            }
        }
    }

    // Контекстное меню всегда рисуется поверх модалки.
    if let Some((ctx, ctx_view)) = v.ctx_menu {
        let interactive = !ctx_view.closing;
        let target = if interactive { &mut *out } else { &mut dummy_out };
        paint_ctx_menu(gpu, v, card, ctx, ctx_view, interactive, target);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_search_results(
    gpu: &GpuContext,
    v: &StartView<'_>,
    query: &str,
    scroll_y: f32,
    body: Rect,
    hover: Option<&StartHit>,
    a: f32,
    interactive: bool,
    out: &mut PaintOut,
) {
    let p = v.palette;
    let list = filtered_apps(&v.catalog.apps, query);
    if list.is_empty() {
        gpu.draw_text(
            "Ничего не найдено",
            Rect::new(body.x, body.y + 36.0, body.w, 28.0),
            FontFamily::Sans,
            13.0,
            500,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
        return;
    }
    let row_h = 44.0;
    if interactive {
        out.max_scroll = (list.len() as f32 * row_h - body.h).max(0.0);
    }
    let mut y = body.y - scroll_y;
    for (idx, app) in list.iter().enumerate() {
        let r = Rect::new(body.x, y, body.w, row_h - 4.0);
        if r.bottom() >= body.y && r.y <= body.bottom() {
            let hit = StartHit::LaunchApp(app.id.clone());
            let selected = idx == v.selected_idx;
            if selected || hover == Some(&hit) {
                gpu.fill_rounded_rect(r, 9.0, (if selected { p.hover_strong } else { p.hover }).with_alpha(a));
            }
            draw_app_icon(gpu, Rect::new(r.x + 10.0, r.y + 7.0, 26.0, 26.0), &app.icon, &app.name, p, a);
            gpu.draw_text(
                &app.name,
                Rect::new(r.x + 46.0, r.y + 3.0, r.w - 60.0, 20.0),
                FontFamily::Sans,
                12.5,
                500,
                TextAlign::Left,
                true,
                true,
                p.ink.with_alpha(a),
            );
            gpu.draw_text(
                &app.category,
                Rect::new(r.x + 46.0, r.y + 21.0, r.w - 60.0, 15.0),
                FontFamily::Sans,
                10.5,
                400,
                TextAlign::Left,
                true,
                true,
                p.muted.with_alpha(a),
            );
            if interactive {
                out.hits.push((r, hit));
            }
        }
        y += row_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_recommended_subview(
    gpu: &GpuContext,
    v: &StartView<'_>,
    scroll_y: f32,
    body: Rect,
    hover: Option<&StartHit>,
    a: f32,
    interactive: bool,
    out: &mut PaintOut,
) {
    let p = v.palette;
    let back = Rect::new(body.x, body.y, 82.0, 26.0);
    if hover == Some(&StartHit::BackToMain) {
        gpu.fill_rounded_rect(back, 7.0, p.hover.with_alpha(a));
    }
    gpu.draw_text("‹ Назад", back, FontFamily::Sans, 12.0, 600, TextAlign::Left, true, false, p.muted.with_alpha(a));
    if interactive {
        out.hits.push((back, StartHit::BackToMain));
    }
    gpu.draw_text(
        "Рекомендуемые",
        Rect::new(body.x + 92.0, body.y, body.w - 92.0, 26.0),
        FontFamily::Sans,
        13.5,
        600,
        TextAlign::Left,
        true,
        false,
        p.ink.with_alpha(a),
    );

    let y0 = body.y + 36.0;
    if v.catalog.recent.is_empty() {
        gpu.draw_text(
            "Нет недавних элементов",
            Rect::new(body.x, y0 + 24.0, body.w, 26.0),
            FontFamily::Sans,
            12.5,
            400,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
        return;
    }

    let col_w = (body.w - 10.0) * 0.5;
    let row_h = 52.0;
    let rows = (v.catalog.recent.len() + 1) / 2;
    if interactive {
        out.max_scroll = (36.0 + rows as f32 * row_h - body.h).max(0.0);
    }

    for (idx, item) in v.catalog.recent.iter().enumerate() {
        let col = idx % 2;
        let row = idx / 2;
        let r = Rect::new(
            body.x + col as f32 * (col_w + 10.0),
            y0 - scroll_y + row as f32 * row_h,
            col_w,
            46.0,
        );
        if r.bottom() < body.y + 30.0 || r.y > body.bottom() {
            continue;
        }
        let hit = StartHit::LaunchRecent(item.id.clone());
        if hover == Some(&hit) {
            gpu.fill_rounded_rect(r, 9.0, p.hover.with_alpha(a));
        }
        draw_app_icon(gpu, Rect::new(r.x + 10.0, r.y + 9.0, 28.0, 28.0), &item.icon, &item.name, p, a);
        gpu.draw_text(
            &item.name,
            Rect::new(r.x + 48.0, r.y + 6.0, r.w - 56.0, 18.0),
            FontFamily::Sans,
            12.0,
            500,
            TextAlign::Left,
            true,
            true,
            p.ink.with_alpha(a),
        );
        gpu.draw_text(
            &item.detail,
            Rect::new(r.x + 48.0, r.y + 23.0, r.w - 56.0, 15.0),
            FontFamily::Sans,
            10.5,
            400,
            TextAlign::Left,
            true,
            true,
            p.muted.with_alpha(a),
        );
        if interactive {
            out.hits.push((r, hit));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_main_home(
    gpu: &GpuContext,
    v: &StartView<'_>,
    apps_by_id: &HashMap<&str, &StartMenuApp>,
    scroll_y: f32,
    body: Rect,
    hover: Option<&StartHit>,
    a: f32,
    interactive: bool,
    out: &mut PaintOut,
) {
    let p = v.palette;
    let mut cur_y = body.y - scroll_y;
    let view_menu_active = v.view_menu.is_some_and(|vm| !vm.closing);

    // --- Шапка «Закреплено» + «Рекомендуемые ›» + «Вид ▾» ---
    let hdr_h = 26.0;
    if cur_y + hdr_h >= body.y && cur_y <= body.bottom() {
        gpu.draw_text(
            "Закреплено",
            Rect::new(body.x + 4.0, cur_y, 180.0, hdr_h),
            FontFamily::Sans,
            13.5,
            600,
            TextAlign::Left,
            true,
            false,
            p.ink.with_alpha(a),
        );

        let mut rx = body.right();
        if v.prefs.show_view_switch {
            let vw = 58.0;
            rx -= vw;
            let vr = Rect::new(rx, cur_y + 1.0, vw, 24.0);
            if view_menu_active || hover == Some(&StartHit::ToggleViewMenu) {
                gpu.fill_rounded_rect(vr, 7.0, p.hover.with_alpha(a));
            }
            gpu.draw_text(
                "Вид ▾",
                vr,
                FontFamily::Sans,
                11.5,
                500,
                TextAlign::Center,
                true,
                false,
                p.muted.with_alpha(a),
            );
            if interactive {
                out.hits.push((vr, StartHit::ToggleViewMenu));
            }
            rx -= 6.0;
        }
        if v.prefs.show_recommended {
            let rw = 122.0;
            rx -= rw;
            let rr = Rect::new(rx, cur_y + 1.0, rw, 24.0);
            if hover == Some(&StartHit::OpenRecommended) {
                gpu.fill_rounded_rect(rr, 7.0, p.hover.with_alpha(a));
            }
            gpu.draw_text(
                "Рекомендуемые ›",
                rr,
                FontFamily::Sans,
                11.5,
                500,
                TextAlign::Center,
                true,
                false,
                p.muted.with_alpha(a),
            );
            if interactive {
                out.hits.push((rr, StartHit::OpenRecommended));
            }
        }
    }
    cur_y += hdr_h + 10.0;

    // --- Сетка закреплённых ---
    let cols = (v.prefs.pinned_cols as usize).clamp(4, 8);
    let icon_sz = (v.prefs.icon_size as f32).clamp(26.0, 46.0);
    let tile_w = body.w / cols as f32;
    let tile_h = (icon_sz + 38.0).clamp(66.0, 86.0);

    let mut items: Vec<(&StartMenuPin, Option<&StartMenuApp>, Vec<&StartMenuApp>)> = Vec::new();
    for pin in &v.catalog.pins {
        match pin {
            StartMenuPin::App { app_id } => {
                if let Some(app) = apps_by_id.get(app_id.as_str()) {
                    items.push((pin, Some(*app), Vec::new()));
                }
            }
            StartMenuPin::Folder { app_ids, .. } => {
                let kids: Vec<&StartMenuApp> = app_ids
                    .iter()
                    .filter_map(|id| apps_by_id.get(id.as_str()).copied())
                    .collect();
                if !kids.is_empty() {
                    items.push((pin, None, kids));
                }
            }
        }
    }

    if items.is_empty() && !v.catalog.loaded {
        gpu.draw_text(
            "Загрузка приложений…",
            Rect::new(body.x, cur_y + 16.0, body.w, 26.0),
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
        cur_y += 60.0;
    } else {
        let pin_rows = (items.len() + cols - 1) / cols;
        for (idx, (pin, app_opt, kids)) in items.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let r = Rect::new(
                body.x + col as f32 * tile_w + 3.0,
                cur_y + row as f32 * tile_h,
                tile_w - 6.0,
                tile_h - 6.0,
            );
            if r.bottom() < body.y || r.y > body.bottom() {
                continue;
            }
            match pin {
                StartMenuPin::App { app_id } => {
                    let Some(app) = app_opt else { continue };
                    let hit = StartHit::LaunchApp(app_id.clone());
                    if hover == Some(&hit) {
                        gpu.fill_rounded_rect(r, 10.0, p.hover.with_alpha(a));
                    }
                    let ic = Rect::new(r.x + (r.w - icon_sz) * 0.5, r.y + 7.0, icon_sz, icon_sz);
                    draw_app_icon(gpu, ic, &app.icon, &app.name, p, a);
                    gpu.draw_text(
                        &app.name,
                        Rect::new(r.x + 3.0, ic.bottom() + 5.0, r.w - 6.0, 22.0),
                        FontFamily::Sans,
                        10.8,
                        400,
                        TextAlign::Center,
                        false,
                        true,
                        p.ink.with_alpha(0.92 * a),
                    );
                    if interactive {
                        out.hits.push((r, hit));
                    }
                }
                StartMenuPin::Folder { id, name, .. } => {
                    let hit = StartHit::OpenFolder(id.clone());
                    if hover == Some(&hit) {
                        gpu.fill_rounded_rect(r, 10.0, p.hover.with_alpha(a));
                    }
                    let box_sz = (icon_sz + 6.0).clamp(36.0, 50.0);
                    let fb = Rect::new(r.x + (r.w - box_sz) * 0.5, r.y + 4.0, box_sz, box_sz);
                    gpu.fill_rounded_rect(fb, 11.0, p.surface.with_alpha(0.65 * a));
                    gpu.stroke_rounded_rect(fb, 11.0, 1.0, p.border.with_alpha(0.8 * a));
                    draw_mini_2x2(gpu, fb, kids, p, a);
                    gpu.draw_text(
                        name,
                        Rect::new(r.x + 3.0, fb.bottom() + 4.0, r.w - 6.0, 22.0),
                        FontFamily::Sans,
                        10.8,
                        400,
                        TextAlign::Center,
                        false,
                        true,
                        p.ink.with_alpha(0.92 * a),
                    );
                    if interactive {
                        out.hits.push((r, hit));
                    }
                }
            }
        }
        cur_y += pin_rows.max(1) as f32 * tile_h + 12.0;
    }

    // --- Раздел «Все» (категории 2×2, сетка или список — прямо под Закреплёнными!) ---
    if v.prefs.show_all_section && !v.catalog.apps.is_empty() {
        if cur_y + 24.0 >= body.y && cur_y <= body.bottom() {
            gpu.draw_text(
                "Все",
                Rect::new(body.x + 4.0, cur_y, 120.0, 24.0),
                FontFamily::Sans,
                13.5,
                600,
                TextAlign::Left,
                true,
                false,
                p.ink.with_alpha(a),
            );
        }
        cur_y += 32.0;
        let all_top_offset = cur_y + scroll_y;

        if let Some(av) = v.all_view_anim.as_ref().filter(|x| interactive && x.progress < 0.999) {
            let t = av.progress.clamp(0.0, 1.0);
            let out_alpha = (1.0 - t * 1.45).max(0.0) * a;
            let in_alpha = t * a;
            let cx = body.x + body.w * 0.5;
            let cy = (cur_y + body.bottom()) * 0.5;
            let layer_bounds = expand_rect(body, 20.0);

            if out_alpha > 0.01 {
                let mut dummy_out = PaintOut {
                    hits: Vec::new(),
                    max_scroll: 0.0,
                    modal_max_scroll: 0.0,
                    card_rects: Vec::new(),
                };
                let old_cur_y = all_top_offset - av.prev_scroll_y;
                with_transform(gpu, cx, cy, 1.0, 0.0, -6.0 * t, || {
                    with_layer(gpu, layer_bounds, out_alpha, || {
                        let _ = paint_all_section(
                            gpu,
                            v,
                            body,
                            old_cur_y,
                            av.from,
                            cols,
                            icon_sz,
                            tile_h,
                            None,
                            1.0,
                            false,
                            &mut dummy_out,
                        );
                    });
                });
            }

            let mut next_y = cur_y;
            with_transform(gpu, cx, cy, 1.0, 0.0, 8.0 * (1.0 - t), || {
                with_layer(gpu, layer_bounds, in_alpha, || {
                    next_y = paint_all_section(
                        gpu,
                        v,
                        body,
                        cur_y,
                        v.all_view,
                        cols,
                        icon_sz,
                        tile_h,
                        hover,
                        1.0,
                        true,
                        out,
                    );
                });
            });
            cur_y = next_y;
        } else {
            cur_y = paint_all_section(
                gpu,
                v,
                body,
                cur_y,
                v.all_view,
                cols,
                icon_sz,
                tile_h,
                hover,
                a,
                interactive,
                out,
            );
        }
    }

    if interactive {
        let total_h = (cur_y + scroll_y) - body.y + 8.0;
        out.max_scroll = (total_h - body.h).max(0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_all_section(
    gpu: &GpuContext,
    v: &StartView<'_>,
    body: Rect,
    mut cur_y: f32,
    mode: &str,
    cols: usize,
    icon_sz: f32,
    tile_h: f32,
    hover: Option<&StartHit>,
    a: f32,
    interactive: bool,
    out: &mut PaintOut,
) -> f32 {
    let p = v.palette;
    match mode {
        "list" => {
            let mut sorted: Vec<&StartMenuApp> = v.catalog.apps.iter().collect();
            sorted.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            let row_h = 38.0;
            for app in sorted {
                let r = Rect::new(body.x, cur_y, body.w, row_h - 4.0);
                if r.bottom() >= body.y && r.y <= body.bottom() {
                    let hit = StartHit::LaunchApp(app.id.clone());
                    if hover == Some(&hit) {
                        gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(a));
                    }
                    draw_app_icon(gpu, Rect::new(r.x + 8.0, r.y + 5.0, 24.0, 24.0), &app.icon, &app.name, p, a);
                    gpu.draw_text(
                        &app.name,
                        Rect::new(r.x + 42.0, r.y, r.w - 50.0, r.h),
                        FontFamily::Sans,
                        12.0,
                        500,
                        TextAlign::Left,
                        true,
                        true,
                        p.ink.with_alpha(a),
                    );
                    if interactive {
                        out.hits.push((r, hit));
                    }
                }
                cur_y += row_h;
            }
        }
        "grid" => {
            let mut sorted: Vec<&StartMenuApp> = v.catalog.apps.iter().collect();
            sorted.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            let gcols = cols;
            let gw = body.w / gcols as f32;
            let gh = tile_h;
            let grows = (sorted.len() + gcols - 1) / gcols;
            for (idx, app) in sorted.iter().enumerate() {
                let col = idx % gcols;
                let row = idx / gcols;
                let r = Rect::new(
                    body.x + col as f32 * gw + 3.0,
                    cur_y + row as f32 * gh,
                    gw - 6.0,
                    gh - 6.0,
                );
                if r.bottom() < body.y || r.y > body.bottom() {
                    continue;
                }
                let hit = StartHit::LaunchApp(app.id.clone());
                if hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 10.0, p.hover.with_alpha(a));
                }
                let ic = Rect::new(r.x + (r.w - icon_sz) * 0.5, r.y + 7.0, icon_sz, icon_sz);
                draw_app_icon(gpu, ic, &app.icon, &app.name, p, a);
                gpu.draw_text(
                    &app.name,
                    Rect::new(r.x + 3.0, ic.bottom() + 5.0, r.w - 6.0, 22.0),
                    FontFamily::Sans,
                    10.8,
                    400,
                    TextAlign::Center,
                    false,
                    true,
                    p.ink.with_alpha(0.92 * a),
                );
                if interactive {
                    out.hits.push((r, hit));
                }
            }
            cur_y += grows as f32 * gh;
        }
        _ => {
            let groups = group_by_category(&v.catalog.apps);
            let ccols = 5usize;
            let gap = 12.0;
            let cw = (body.w - gap * (ccols - 1) as f32) / ccols as f32;
            let box_h = (cw - 8.0).clamp(84.0, 118.0);
            let cell_h = box_h + 26.0;
            let crows = (groups.len() + ccols - 1) / ccols;

            for (idx, grp) in groups.iter().enumerate() {
                let col = idx % ccols;
                let row = idx / ccols;
                let x = body.x + col as f32 * (cw + gap);
                let y = cur_y + row as f32 * (cell_h + 8.0);
                let r = Rect::new(x, y, cw, cell_h);
                if r.bottom() < body.y || r.y > body.bottom() {
                    continue;
                }
                let hit = StartHit::OpenCategory(grp.id.clone());
                let hovered = hover == Some(&hit);

                let box_r = Rect::new(x + 4.0, y, cw - 8.0, box_h);
                gpu.fill_rounded_rect(
                    box_r,
                    16.0,
                    if hovered {
                        p.hover_strong.with_alpha(a)
                    } else {
                        p.surface.with_alpha(0.52 * a)
                    },
                );
                gpu.stroke_rounded_rect(box_r, 16.0, 1.0, p.border.with_alpha(0.9 * a));
                draw_category_2x2(gpu, box_r, &grp.items, p, a);

                gpu.draw_text(
                    &grp.name,
                    Rect::new(x, box_r.bottom() + 5.0, cw, 18.0),
                    FontFamily::Sans,
                    11.0,
                    500,
                    TextAlign::Center,
                    true,
                    true,
                    p.ink.with_alpha(0.92 * a),
                );
                if interactive {
                    out.hits.push((r, hit));
                }
            }
            cur_y += crows as f32 * (cell_h + 8.0);
        }
    }
    cur_y
}

fn draw_mini_2x2(gpu: &GpuContext, box_r: Rect, kids: &[&StartMenuApp], p: DockPalette, a: f32) {
    let pad = 5.0;
    let gap = 3.0;
    let sz = ((box_r.w - pad * 2.0 - gap) * 0.5).max(8.0);
    for (i, kid) in kids.iter().take(4).enumerate() {
        let kx = box_r.x + pad + (i % 2) as f32 * (sz + gap);
        let ky = box_r.y + pad + (i / 2) as f32 * (sz + gap);
        draw_app_icon(gpu, Rect::new(kx, ky, sz, sz), &kid.icon, &kid.name, p, a);
    }
}

fn draw_category_2x2(gpu: &GpuContext, box_r: Rect, items: &[&StartMenuApp], p: DockPalette, a: f32) {
    let pad = 12.0;
    let gap = 8.0;
    let cell = ((box_r.w.min(box_r.h) - pad * 2.0 - gap) * 0.5).max(16.0);
    let ox = box_r.x + (box_r.w - (cell * 2.0 + gap)) * 0.5;
    let oy = box_r.y + (box_r.h - (cell * 2.0 + gap)) * 0.5;

    for slot in 0..4usize {
        let sx = ox + (slot % 2) as f32 * (cell + gap);
        let sy = oy + (slot / 2) as f32 * (cell + gap);
        let sr = Rect::new(sx, sy, cell, cell);
        if slot == 3 && items.len() > 4 {
            // 4-я ячейка: мини-сетка 2×2 из следующих приложений.
            let sub_gap = 2.0;
            let sub = ((cell - sub_gap) * 0.5).max(6.0);
            for (j, app) in items.iter().skip(3).take(4).enumerate() {
                let bx = sr.x + (j % 2) as f32 * (sub + sub_gap);
                let by = sr.y + (j / 2) as f32 * (sub + sub_gap);
                draw_app_icon(gpu, Rect::new(bx, by, sub, sub), &app.icon, &app.name, p, a);
            }
        } else if let Some(app) = items.get(slot) {
            draw_app_icon(gpu, sr, &app.icon, &app.name, p, a);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_folder_overlay(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    card_radius: f32,
    fid: &str,
    apps_by_id: &HashMap<&str, &StartMenuApp>,
    modal: &ModalView<'_>,
    out: &mut PaintOut,
) {
    let Some((name, kids)) = v.catalog.pins.iter().find_map(|pin| match pin {
        StartMenuPin::Folder { id, name, app_ids } if id == fid => {
            let list: Vec<&StartMenuApp> = app_ids
                .iter()
                .filter_map(|i| apps_by_id.get(i.as_str()).copied())
                .collect();
            Some((name.as_str(), list))
        }
        _ => None,
    }) else {
        return;
    };
    paint_app_modal(
        gpu,
        v,
        card,
        card_radius,
        name,
        &kids,
        StartHit::CloseFolder,
        modal,
        !modal.closing,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_category_overlay(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    card_radius: f32,
    cid: &str,
    modal: &ModalView<'_>,
    out: &mut PaintOut,
) {
    let groups = group_by_category(&v.catalog.apps);
    let Some(grp) = groups.into_iter().find(|g| g.id == cid) else {
        return;
    };
    paint_app_modal(
        gpu,
        v,
        card,
        card_radius,
        &grp.name,
        &grp.items,
        StartHit::CloseCategory,
        modal,
        !modal.closing,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_app_modal(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    card_radius: f32,
    title: &str,
    apps: &[&StartMenuApp],
    close_hit: StartHit,
    modal: &ModalView<'_>,
    interactive: bool,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let t = modal.progress.clamp(0.0, 1.0);
    let p = v.palette;

    // Backdrop всегда перехватывает клики (включая момент закрытия), чтобы не было click-through.
    gpu.fill_rounded_rect(card, card_radius, Color::rgba(0, 0, 0, 0.46 * a * t));
    out.hits.push((card, StartHit::ModalBackdrop));

    if t <= 0.005 {
        return;
    }

    let cols = 4usize;
    let row_h = 80.0;
    let header_h = 50.0;
    let bottom_pad = 12.0;
    let total_rows = (apps.len().max(1) + cols - 1) / cols;
    let max_rows_fit = (((card.h - 72.0 - header_h - bottom_pad) / row_h).floor() as usize).clamp(3, 5);
    let visible_rows = total_rows.min(max_rows_fit);
    let pw = (card.w - 84.0).clamp(320.0, 480.0);
    let ph = (header_h + bottom_pad + visible_rows as f32 * row_h + 6.0)
        .min((card.h - 72.0).max(160.0));
    let pr = Rect::new(
        card.x + (card.w - pw) * 0.5,
        card.y + (card.h - ph) * 0.5,
        pw,
        ph,
    );

    let panel_hits = out.hits.len();
    // Заголовок и отступы тоже поглощают клики.
    out.hits.push((pr, StartHit::ModalSurface));

    let grid_r = Rect::new(
        pr.x + 12.0,
        pr.y + header_h,
        pr.w - 24.0,
        (pr.bottom() - bottom_pad - (pr.y + header_h)).max(60.0),
    );
    let content_h = total_rows as f32 * row_h;
    let max_scroll = (content_h - grid_r.h).max(0.0);
    if interactive {
        out.modal_max_scroll = max_scroll;
    }
    let scroll_y = modal.scroll_y.clamp(0.0, max_scroll);

    let scale = 0.93 + 0.07 * t;
    let dy = (1.0 - t) * if modal.closing { 8.0 } else { 12.0 };
    let cx = pr.x + pr.w * 0.5;
    let cy = pr.y + pr.h * 0.5;
    let layer_bounds = expand_rect(pr, 28.0);

    with_transform(gpu, cx, cy, scale, 0.0, dy, || {
        with_layer(gpu, layer_bounds, a * t, || {
            gpu.draw_card_shadow(pr, 16.0, 1.0);
            gpu.fill_rounded_rect(pr, 16.0, p.card_bg);
            gpu.stroke_rounded_rect(pr, 16.0, 1.0, p.border);

            let count_w = if apps.len() > 1 { 34.0 } else { 0.0 };
            gpu.draw_text(
                title,
                Rect::new(pr.x + 20.0, pr.y + 13.0, pr.w - 64.0 - count_w, 26.0),
                FontFamily::Sans,
                14.0,
                600,
                TextAlign::Left,
                true,
                true,
                p.ink,
            );
            if apps.len() > 1 {
                gpu.draw_text(
                    &apps.len().to_string(),
                    Rect::new(pr.right() - 72.0, pr.y + 13.0, 30.0, 26.0),
                    FontFamily::Mono,
                    11.0,
                    500,
                    TextAlign::Right,
                    true,
                    false,
                    p.muted,
                );
            }
            let close_r = Rect::new(pr.right() - 36.0, pr.y + 14.0, 24.0, 24.0);
            if interactive && v.hover == Some(&close_hit) {
                gpu.fill_rounded_rect(close_r, 6.0, p.hover);
            }
            gpu.draw_text(
                "×",
                close_r,
                FontFamily::Sans,
                15.0,
                500,
                TextAlign::Center,
                true,
                false,
                p.muted,
            );
            if interactive {
                out.hits.push((close_r, close_hit.clone()));
            }

            if scroll_y > 1.0 {
                gpu.fill_rect(
                    Rect::new(pr.x + 16.0, pr.y + header_h - 4.0, pr.w - 32.0, 1.0),
                    p.sep,
                );
            }

            let inner_w = if max_scroll > 0.5 {
                grid_r.w - 10.0
            } else {
                grid_r.w - 8.0
            };
            let start_x = grid_r.x + 4.0;
            let tw = inner_w / cols as f32;

            gpu.push_clip(grid_r);
            for (i, app) in apps.iter().enumerate() {
                let row = i / cols;
                let col = i % cols;
                let y = grid_r.y + row as f32 * row_h - scroll_y;
                if y + 76.0 < grid_r.y || y > grid_r.bottom() {
                    continue;
                }
                let r = Rect::new(start_x + col as f32 * tw, y, tw, 76.0);
                let hit = StartHit::LaunchApp(app.id.clone());
                if interactive && v.hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 9.0, p.hover);
                }
                let ic = Rect::new(r.x + (r.w - 36.0) * 0.5, r.y + 6.0, 36.0, 36.0);
                draw_app_icon(gpu, ic, &app.icon, &app.name, p, 1.0);
                gpu.draw_text(
                    &app.name,
                    Rect::new(r.x + 3.0, ic.bottom() + 5.0, r.w - 6.0, 20.0),
                    FontFamily::Sans,
                    10.5,
                    400,
                    TextAlign::Center,
                    false,
                    true,
                    p.ink,
                );
                if interactive {
                    if let Some(hit_r) = intersect_rect(r, grid_r) {
                        out.hits.push((hit_r, hit));
                    }
                }
            }
            gpu.pop_clip();

            if max_scroll > 0.5 {
                draw_scrollbar(gpu, grid_r, scroll_y, max_scroll, p, 1.0);
            }
        });
    });
    for (r, _) in &mut out.hits[panel_hits..] {
        *r = Rect::new(
            cx + (r.x - cx) * scale,
            cy + (r.y - cy) * scale + dy,
            r.w * scale,
            r.h * scale,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_view_dropdown(
    gpu: &GpuContext,
    v: &StartView<'_>,
    x: f32,
    y: f32,
    anim: PopupView,
    hover: Option<&StartHit>,
    interactive: bool,
    out: &mut PaintOut,
) {
    let t = anim.progress.clamp(0.0, 1.0);
    if t <= 0.005 {
        return;
    }
    let a = v.anim * t;
    let p = v.palette;
    let rows = [("categories", "Категории"), ("grid", "Сетка"), ("list", "Список")];
    let r = Rect::new(x, y, 134.0, 12.0 + rows.len() as f32 * 28.0);
    let scale = 0.95 + 0.05 * t;
    let dy = -(1.0 - t) * 6.0;

    with_transform(gpu, r.right() - 16.0, r.y, scale, 0.0, dy, || {
        with_layer(gpu, expand_rect(r, 18.0), a, || {
            gpu.draw_card_shadow(r, 10.0, 1.0);
            gpu.fill_rounded_rect(r, 10.0, p.card_bg);
            gpu.stroke_rounded_rect(r, 10.0, 1.0, p.border);
            for (i, (id, lbl)) in rows.iter().enumerate() {
                let rr = Rect::new(r.x + 6.0, r.y + 6.0 + i as f32 * 28.0, r.w - 12.0, 26.0);
                let hit = StartHit::SetAllView(id);
                let active = v.all_view == *id;
                if active || (interactive && hover == Some(&hit)) {
                    gpu.fill_rounded_rect(
                        rr,
                        6.0,
                        if active { p.hover_strong } else { p.hover },
                    );
                }
                gpu.draw_text(
                    lbl,
                    Rect::new(rr.x + 10.0, rr.y, rr.w - 20.0, rr.h),
                    FontFamily::Sans,
                    11.5,
                    if active { 600 } else { 400 },
                    TextAlign::Left,
                    true,
                    false,
                    p.ink,
                );
                if interactive {
                    out.hits.push((rr, hit));
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn paint_footer(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    footer_y: f32,
    footer_h: f32,
    hover: Option<&StartHit>,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let p = v.palette;
    let cy = footer_y + footer_h * 0.5;
    let active_fp = v
        .footer_popup
        .filter(|(_, pv)| !pv.closing)
        .map(|(k, _)| k)
        .unwrap_or(FooterPopup::None);

    let acc_r = Rect::new(card.x + 20.0, cy - 17.0, 180.0, 34.0);
    if active_fp == FooterPopup::Account || hover == Some(&StartHit::AccountToggle) {
        gpu.fill_rounded_rect(acc_r, 9.0, p.hover.with_alpha(a));
    }
    let av_r = Rect::new(acc_r.x + 5.0, acc_r.y + 4.0, 26.0, 26.0);
    let av_col = parse_hex(&v.catalog.user_avatar_color).unwrap_or(Color::hex(0xd946ef));
    if gpu.draw_data_url_ellipse("start-user-avatar", &v.catalog.user_avatar, av_r, a) {
        gpu.stroke_circle(av_r.x + 13.0, av_r.y + 13.0, 13.0, 1.0, p.border.with_alpha(a));
    } else {
        gpu.fill_circle(av_r.x + 13.0, av_r.y + 13.0, 13.0, av_col.with_alpha(a));
        let ch = v.catalog.user_name.chars().next().unwrap_or('U').to_uppercase().to_string();
        gpu.draw_text(&ch, av_r, FontFamily::Sans, 12.0, 700, TextAlign::Center, true, false, Color::hex(0xffffff).with_alpha(a));
    }
    gpu.draw_text(
        &v.catalog.user_name,
        Rect::new(av_r.right() + 9.0, acc_r.y, acc_r.w - 42.0, acc_r.h),
        FontFamily::Sans,
        12.0,
        500,
        TextAlign::Left,
        true,
        true,
        p.ink.with_alpha(a),
    );
    out.hits.push((acc_r, StartHit::AccountToggle));

    let mut rx = card.right() - 20.0;
    rx -= 34.0;
    let pwr = Rect::new(rx, cy - 17.0, 34.0, 34.0);
    if active_fp == FooterPopup::Power || hover == Some(&StartHit::PowerToggle) {
        gpu.fill_rounded_rect(pwr, 9.0, p.hover.with_alpha(a));
    }
    draw_power_icon(gpu, pwr, p.ink.with_alpha(a));
    out.hits.push((pwr, StartHit::PowerToggle));

    let quicks: &[(bool, &'static str, Icon)] = &[
        (v.prefs.quick_settings, "settings", Icon::Settings),
        (v.prefs.quick_downloads, "downloads", Icon::Download),
        (v.prefs.quick_explorer, "explorer", Icon::Folder),
        (v.prefs.quick_documents, "documents", Icon::FileText),
        (v.prefs.quick_pictures, "pictures", Icon::Image),
    ];
    for &(enabled, action, icon) in quicks {
        if !enabled {
            continue;
        }
        rx -= 36.0;
        let qr = Rect::new(rx, cy - 17.0, 32.0, 34.0);
        let hit = StartHit::QuickAction(action);
        if hover == Some(&hit) {
            gpu.fill_rounded_rect(qr, 9.0, p.hover.with_alpha(a));
        }
        draw_icon(
            gpu,
            icon,
            Rect::new(qr.x + (qr.w - 16.0) * 0.5, qr.y + (qr.h - 16.0) * 0.5, 16.0, 16.0),
            1.55,
            p.muted.with_alpha(a),
        );
        out.hits.push((qr, hit));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_footer_popup(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    footer_y: f32,
    kind: FooterPopup,
    anim: PopupView,
    hover: Option<&StartHit>,
    interactive: bool,
    out: &mut PaintOut,
) {
    let t = anim.progress.clamp(0.0, 1.0);
    if t <= 0.005 {
        return;
    }
    let a = v.anim * t;
    let p = v.palette;
    let rows: Vec<(&'static str, &str)> = match kind {
        FooterPopup::Account => vec![("lock", "Заблокировать"), ("signout", "Выйти из системы")],
        FooterPopup::Power => vec![("sleep", "Сон"), ("restart", "Перезагрузка"), ("shutdown", "Завершение работы")],
        FooterPopup::None => return,
    };
    let w = 186.0;
    let h = 14.0 + rows.len() as f32 * 32.0;
    let x = if kind == FooterPopup::Account {
        card.x + 20.0
    } else {
        card.right() - w - 20.0
    };
    let y = footer_y - h - 8.0;
    let box_r = Rect::new(x, y, w, h);
    let pivot_x = if kind == FooterPopup::Account {
        box_r.x + 24.0
    } else {
        box_r.right() - 20.0
    };
    let scale = 0.94 + 0.06 * t;
    let dy = (1.0 - t) * 8.0;

    with_transform(gpu, pivot_x, box_r.bottom(), scale, 0.0, dy, || {
        with_layer(gpu, expand_rect(box_r, 18.0), a, || {
            gpu.draw_card_shadow(box_r, 11.0, 1.0);
            gpu.fill_rounded_rect(box_r, 11.0, p.card_bg);
            gpu.stroke_rounded_rect(box_r, 11.0, 1.0, p.border);

            let mut ry = y + 7.0;
            for (act, lbl) in rows {
                let r = Rect::new(x + 6.0, ry, w - 12.0, 30.0);
                let hit = StartHit::PowerAction(act);
                let confirm = v.confirm_power == Some(act);
                if confirm {
                    gpu.fill_rounded_rect(r, 7.0, p.danger.with_alpha(0.24));
                } else if interactive && hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 7.0, p.hover);
                }
                let text = if confirm { format!("Подтвердить: {lbl}?") } else { lbl.to_string() };
                gpu.draw_text(
                    &text,
                    Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h),
                    FontFamily::Sans,
                    11.5,
                    if confirm { 600 } else { 400 },
                    TextAlign::Left,
                    true,
                    true,
                    if confirm { p.danger } else { p.ink },
                );
                if interactive {
                    out.hits.push((r, hit));
                }
                ry += 32.0;
            }
        });
    });
}

fn paint_ctx_menu(
    gpu: &GpuContext,
    v: &StartView<'_>,
    card: Rect,
    ctx: &CtxMenu,
    anim: PopupView,
    interactive: bool,
    out: &mut PaintOut,
) {
    let t = anim.progress.clamp(0.0, 1.0);
    if t <= 0.005 {
        return;
    }
    let a = v.anim * t;
    let p = v.palette;
    let mut rows: Vec<(&str, StartHit)> = Vec::new();
    if ctx.can_admin {
        rows.push(("От имени администратора", StartHit::CtxLaunchAdmin(ctx.app_id.clone())));
    }
    if ctx.can_location {
        rows.push(("Расположение файла", StartHit::CtxOpenLocation(ctx.app_id.clone())));
    }
    rows.push((
        if ctx.pinned { "Открепить из Пуска" } else { "Закрепить в Пуске" },
        StartHit::CtxTogglePin(ctx.app_id.clone()),
    ));
    let w = 204.0;
    let h = 12.0 + rows.len() as f32 * 30.0;
    let x = ctx.x.clamp(card.x + 8.0, (card.x + card.w - w - 8.0).max(card.x + 8.0));
    let y = ctx.y.clamp(card.y + 8.0, (card.y + card.h - h - 8.0).max(card.y + 8.0));
    let box_r = Rect::new(x, y, w, h);
    let scale = 0.94 + 0.06 * t;
    let dy = (1.0 - t) * 4.0;

    with_transform(gpu, box_r.x + 16.0, box_r.y + 8.0, scale, 0.0, dy, || {
        with_layer(gpu, expand_rect(box_r, 18.0), a, || {
            gpu.draw_card_shadow(box_r, 9.0, 1.0);
            gpu.fill_rounded_rect(box_r, 9.0, p.card_bg);
            gpu.stroke_rounded_rect(box_r, 9.0, 1.0, p.border);
            let mut ry = y + 6.0;
            for (lbl, hit) in rows {
                let r = Rect::new(x + 6.0, ry, w - 12.0, 28.0);
                if interactive && v.hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 6.0, p.hover);
                }
                gpu.draw_text(
                    lbl,
                    Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h),
                    FontFamily::Sans,
                    11.5,
                    400,
                    TextAlign::Left,
                    true,
                    true,
                    p.ink,
                );
                if interactive {
                    out.hits.push((r, hit));
                }
                ry += 30.0;
            }
        });
    });
}

fn expand_rect(r: Rect, pad: f32) -> Rect {
    Rect::new(r.x - pad, r.y - pad, r.w + pad * 2.0, r.h + pad * 2.0)
}

fn intersect_rect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

fn draw_scrollbar(
    gpu: &GpuContext,
    viewport: Rect,
    scroll_y: f32,
    max_scroll: f32,
    p: DockPalette,
    alpha: f32,
) {
    if max_scroll <= 0.5 || viewport.h <= 16.0 {
        return;
    }
    let track_h = (viewport.h - 8.0).max(16.0);
    let ratio = (viewport.h / (viewport.h + max_scroll)).clamp(0.12, 0.92);
    let thumb_h = (track_h * ratio).clamp(24.0_f32.min(track_h), track_h);
    let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
    let ty = viewport.y + 4.0 + frac * (track_h - thumb_h);
    let thumb = Rect::new(viewport.right() - 4.0, ty, 3.5, thumb_h);
    gpu.fill_rounded_rect(thumb, 2.0, p.muted.with_alpha(0.42 * alpha));
}

fn with_layer(gpu: &GpuContext, bounds: Rect, opacity: f32, f: impl FnOnce()) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.001 {
        return;
    }
    if opacity >= 0.999 {
        f();
        return;
    }
    let layer = D2D1_LAYER_PARAMETERS1 {
        contentBounds: bounds.d2d(),
        geometricMask: ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity,
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        ..Default::default()
    };
    unsafe { gpu.dc.PushLayer(&layer, None) };
    f();
    unsafe { gpu.dc.PopLayer() };
    drop(ManuallyDrop::into_inner(layer.geometricMask));
}

fn with_transform(
    gpu: &GpuContext,
    pivot_x: f32,
    pivot_y: f32,
    scale: f32,
    dx: f32,
    dy: f32,
    f: impl FnOnce(),
) {
    let is_identity = (scale - 1.0).abs() < 0.0005 && dx.abs() < 0.05 && dy.abs() < 0.05;
    if is_identity {
        f();
        return;
    }
    let mut prev = Matrix3x2::identity();
    unsafe { gpu.dc.GetTransform(&mut prev) };
    let local = Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: pivot_x + dx - pivot_x * scale,
        M32: pivot_y + dy - pivot_y * scale,
    };
    unsafe { gpu.dc.SetTransform(&(local * prev)) };
    f();
    unsafe { gpu.dc.SetTransform(&prev) };
}

/// Левый виджет «Нагрузка #2» (`sensors`, 5 строк CPU / ОЗУ / Диск / Сеть / GPU со спарклайнами и деталями).
fn paint_sensors_sidebar(
    gpu: &GpuContext,
    v: &StartView<'_>,
    r: Rect,
    radius: f32,
    settings: &serde_json::Value,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let p = v.palette;
    paint_card_shell(gpu, r, radius, p, a);

    let allowed: Vec<String> = settings
        .get("metrics")
        .and_then(|val| val.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_else(|| vec!["cpu".into(), "ram".into(), "disk".into(), "net".into(), "gpu".into()]);
    let show_spark = settings.get("showSparklines").and_then(|x| x.as_bool()).unwrap_or(true);
    let show_sub = settings.get("showSubline").and_then(|x| x.as_bool()).unwrap_or(true);

    let metrics = select_metrics(&v.sensors.metrics, &allowed);
    if metrics.is_empty() {
        return;
    }

    let pad = 10.0;
    let row_h = (r.h - pad * 2.0) / metrics.len() as f32;

    for (idx, m) in metrics.iter().enumerate() {
        let ry = r.y + pad + idx as f32 * row_h;
        if idx > 0 {
            gpu.fill_rect(Rect::new(r.x + 14.0, ry, r.w - 28.0, 1.0), p.sep.with_alpha(a));
        }
        let cell = Rect::new(r.x + 8.0, ry + 3.0, r.w - 16.0, (row_h - 6.0).max(28.0));
        let hit = StartHit::SensorRow(m.id);
        if v.hover == Some(&hit) {
            gpu.fill_rounded_rect(cell, 10.0, p.hover.with_alpha(a));
        }

        // История на фоне всей ячейки, под показаниями датчиков.
        if show_spark {
            if let Some(pts) = v.sensors.history.get(m.id) {
                gpu.push_clip(cell);
                gpu.draw_sparkline(
                    Rect::new(cell.x + 4.0, cell.y, cell.w - 8.0, cell.h),
                    pts,
                    m.graph_max,
                    m.accent,
                    a,
                );
                gpu.pop_clip();
            }
        }

        // Левая колонка: точка + имя, значение, подстрока.
        let lx = cell.x + 12.0;
        let cy = cell.y + (cell.h - 54.0).max(8.0) * 0.45;
        gpu.fill_circle(lx + 4.0, cy + 7.0, 3.2, m.accent.with_alpha(a));
        gpu.draw_text(
            m.label,
            Rect::new(lx + 13.0, cy, 90.0, 15.0),
            FontFamily::Sans,
            11.0,
            600,
            TextAlign::Left,
            true,
            false,
            p.muted.with_alpha(a),
        );

        let val_str = if m.unit.is_empty() {
            m.primary.clone()
        } else if m.unit == "%" {
            format!("{}%", m.primary)
        } else {
            format!("{} {}", m.primary, m.unit)
        };
        gpu.draw_text(
            &val_str,
            Rect::new(lx, cy + 16.0, 150.0, 22.0),
            FontFamily::Mono,
            16.5,
            700,
            TextAlign::Left,
            true,
            true,
            p.ink.with_alpha(a),
        );
        if show_sub && !m.subline.is_empty() {
            gpu.draw_text(
                &m.subline,
                Rect::new(lx, cy + 39.0, 150.0, 15.0),
                FontFamily::Mono,
                10.5,
                500,
                TextAlign::Left,
                true,
                true,
                p.faint.with_alpha(a),
            );
        }

        // Правая колонка: 2 строки деталей (Загрузка / Температура и т.д.).
        let rx = cell.x + cell.w * 0.48;
        let rw = cell.right() - rx - 12.0;
        let mut dy = cell.y + (cell.h - (m.details.len().min(2) as f32 * 18.0)) * 0.5;
        for (k, val) in m.details.iter().take(2) {
            gpu.draw_text(
                k,
                Rect::new(rx, dy, rw * 0.55, 16.0),
                FontFamily::Sans,
                10.5,
                400,
                TextAlign::Left,
                true,
                true,
                p.faint.with_alpha(a),
            );
            gpu.draw_text(
                val,
                Rect::new(rx + rw * 0.48, dy, rw * 0.52, 16.0),
                FontFamily::Mono,
                10.8,
                600,
                TextAlign::Right,
                true,
                true,
                p.ink.with_alpha(0.92 * a),
            );
            dy += 18.0;
        }

        out.hits.push((cell, hit));
    }
}

/// Правый виджет «Телефон» (`phone`, устройство + батарея + табы медиа + сетка 3×N миниатюр).
fn paint_phone_sidebar(
    gpu: &GpuContext,
    v: &StartView<'_>,
    r: Rect,
    radius: f32,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let p = v.palette;
    paint_card_shell(gpu, r, radius, p, a);

    let px = r.x + 16.0;
    let pw = r.w - 32.0;

    // Шапка: имя устройства + Android + батарея.
    let hdr = Rect::new(px, r.y + 14.0, pw, 48.0);
    let dev_name = v
        .phone
        .live
        .as_ref()
        .map(|l| l.device_name.as_str())
        .or_else(|| v.phone.info.as_ref().and_then(|i| i.device_name.as_deref()))
        .unwrap_or("Телефон");
    let android_owned: String = v
        .phone
        .live
        .as_ref()
        .map(|l| l.android_version.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s.to_lowercase().starts_with("android") {
                s.to_string()
            } else {
                format!("Android {s}")
            }
        })
        .unwrap_or_else(|| {
            if v.phone.info.as_ref().is_some_and(|i| i.paired) {
                "Подключение…".into()
            } else {
                "Не подключён".into()
            }
        });
    let android = android_owned.as_str();

    gpu.draw_text(
        dev_name,
        Rect::new(hdr.x, hdr.y, hdr.w - 86.0, 22.0),
        FontFamily::Sans,
        15.0,
        700,
        TextAlign::Left,
        true,
        true,
        p.ink.with_alpha(a),
    );
    gpu.draw_text(
        android,
        Rect::new(hdr.x, hdr.y + 22.0, hdr.w - 86.0, 16.0),
        FontFamily::Sans,
        11.0,
        400,
        TextAlign::Left,
        true,
        true,
        p.muted.with_alpha(a),
    );

    if let Some(live) = &v.phone.live {
        let pill = Rect::new(hdr.right() - 62.0, hdr.y + 2.0, 62.0, 22.0);
        gpu.fill_rounded_rect(pill, 11.0, p.surface.with_alpha(0.85 * a));
        let bcol = if live.battery_percent <= 15 {
            p.danger
        } else if live.battery_percent <= 30 {
            p.warn
        } else {
            p.ok
        };
        gpu.fill_circle(pill.x + 11.0, pill.y + 11.0, 3.2, bcol.with_alpha(a));
        gpu.draw_text(
            &format!("{}%", live.battery_percent),
            Rect::new(pill.x + 16.0, pill.y, pill.w - 20.0, pill.h),
            FontFamily::Mono,
            11.0,
            700,
            TextAlign::Center,
            true,
            false,
            p.ink.with_alpha(a),
        );
        let sub = if live.charging { "Заряжается" } else { "От батареи" };
        gpu.draw_text(
            sub,
            Rect::new(hdr.x, hdr.y + 40.0, hdr.w, 15.0),
            FontFamily::Sans,
            10.5,
            400,
            TextAlign::Left,
            true,
            false,
            p.faint.with_alpha(a),
        );
    }
    out.hits.push((hdr, StartHit::PhoneHeader));

    let sep_y = hdr.bottom() + 14.0;
    gpu.fill_rect(Rect::new(px, sep_y, pw, 1.0), p.sep.with_alpha(a));

    // Строка фильтров «Медиа: Все | Фото | Видео | Скрины».
    let fy = sep_y + 10.0;
    gpu.draw_text(
        "Медиа",
        Rect::new(px, fy, 64.0, 22.0),
        FontFamily::Sans,
        11.5,
        600,
        TextAlign::Left,
        true,
        false,
        p.muted.with_alpha(a),
    );
    let filters: &[(&'static str, &str, f32)] = &[
        ("screenshot", "Скрины", 52.0),
        ("video", "Видео", 44.0),
        ("photo", "Фото", 40.0),
        ("all", "Все", 32.0),
    ];
    let mut fx = px + pw;
    for &(id, lbl, fw) in filters {
        fx -= fw;
        let fr = Rect::new(fx, fy, fw, 22.0);
        let hit = StartHit::PhoneFilter(id);
        let active = v.phone.filter == id;
        if active {
            gpu.fill_rounded_rect(fr, 6.0, p.hover_strong.with_alpha(a));
        } else if v.hover == Some(&hit) {
            gpu.fill_rounded_rect(fr, 6.0, p.hover.with_alpha(a));
        }
        gpu.draw_text(
            lbl,
            fr,
            FontFamily::Sans,
            10.5,
            if active { 600 } else { 400 },
            TextAlign::Center,
            true,
            false,
            (if active { p.ink } else { p.muted }).with_alpha(a),
        );
        out.hits.push((fr, hit));
        fx -= 3.0;
    }

    // Сетка 3 колонки миниатюр.
    let grid_top = fy + 30.0;
    let grid_h = (r.bottom() - grid_top - 14.0).max(40.0);
    let filtered: Vec<&CompanionMediaItem> = v
        .phone
        .media
        .iter()
        .filter(|m| v.phone.filter == "all" || m.kind == v.phone.filter)
        .collect();

    if filtered.is_empty() {
        let msg = if v.phone.live.is_some() {
            "Нет медиа по фильтру"
        } else {
            "Подключите телефон в разделе «Телефон»"
        };
        gpu.draw_text(
            msg,
            Rect::new(px, grid_top + 30.0, pw, 26.0),
            FontFamily::Sans,
            11.5,
            400,
            TextAlign::Center,
            true,
            true,
            p.muted.with_alpha(a),
        );
        return;
    }

    let cols = 3usize;
    let gap = 5.0;
    let cell = ((pw - gap * (cols - 1) as f32) / cols as f32).floor();
    let max_rows = ((grid_h + gap) / (cell + gap)).floor().max(1.0) as usize;
    let grid_clip = Rect::new(px, grid_top, pw, grid_h);
    gpu.push_clip(grid_clip);

    for (idx, item) in filtered.iter().take(max_rows * cols).enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let tr = Rect::new(px + col as f32 * (cell + gap), grid_top + row as f32 * (cell + gap), cell, cell);
        if tr.y > grid_clip.bottom() {
            break;
        }
        gpu.fill_rounded_rect(tr, 8.0, p.surface.with_alpha(0.7 * a));
        if let Some(url) = v.phone.thumbs.get(&item.id) {
            let key = format!("phone-thumb:{}", item.id);
            let _ = gpu.draw_data_url_cover(&key, url, tr, a);
        }
        let hit = StartHit::PhoneMedia(item.id.clone());
        if v.hover == Some(&hit) {
            gpu.stroke_rounded_rect(tr, 8.0, 1.5, p.accent.with_alpha(a));
        } else {
            gpu.stroke_rounded_rect(tr, 8.0, 0.8, p.border.with_alpha(0.6 * a));
        }
        if item.kind == "video" {
            let badge = Rect::new(tr.x + 5.0, tr.bottom() - 20.0, 34.0, 15.0);
            gpu.fill_rounded_rect(badge, 4.0, Color::rgba(0, 0, 0, 0.65 * a));
            gpu.draw_text("▶", badge, FontFamily::Sans, 9.0, 700, TextAlign::Center, true, false, Color::hex(0xffffff).with_alpha(a));
        }
        out.hits.push((tr, hit));
    }

    gpu.pop_clip();

    if let Some(fb) = &v.phone.feedback {
        let toast = Rect::new(px + 20.0, r.bottom() - 34.0, pw - 40.0, 24.0);
        gpu.fill_rounded_rect(toast, 8.0, Color::rgba(16, 16, 18, 0.92 * a));
        gpu.stroke_rounded_rect(toast, 8.0, 1.0, p.border.with_alpha(a));
        gpu.draw_text(fb, toast, FontFamily::Sans, 10.5, 500, TextAlign::Center, true, true, p.ink.with_alpha(a));
    }
}

/// Правый верхний виджет «Погода» (`weather`, город + текущая температура + Ветер/Дождь + 5 дней).
fn paint_weather_sidebar(
    gpu: &GpuContext,
    v: &StartView<'_>,
    r: Rect,
    radius: f32,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let p = v.palette;
    paint_card_shell(gpu, r, radius, p, a);
    out.hits.push((r, StartHit::WeatherCard));

    let px = r.x + 16.0;
    let pw = r.w - 32.0;

    let Some(wt) = v.weather else {
        gpu.draw_text("Погода", Rect::new(px, r.y + 14.0, pw, 22.0), FontFamily::Sans, 13.5, 600, TextAlign::Left, true, false, p.ink.with_alpha(a));
        gpu.draw_text("Загрузка…", Rect::new(px, r.y + 42.0, pw, 20.0), FontFamily::Sans, 11.5, 400, TextAlign::Left, true, false, p.muted.with_alpha(a));
        return;
    };

    let fmt_t = |c: f64| -> String {
        let val = if wt.unit == "f" { c * 9.0 / 5.0 + 32.0 } else { c };
        format!("{}°", val.round() as i32)
    };

    // Верхняя строка: город + состояние + мин/макс слева; иконка + большая температура справа.
    let place = if wt.place.is_empty() { "Погода" } else { wt.place.as_str() };
    gpu.draw_text(place, Rect::new(px, r.y + 14.0, pw - 96.0, 18.0), FontFamily::Sans, 13.0, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));
    gpu.draw_text(wmo_label(wt.current.weather_code), Rect::new(px, r.y + 32.0, pw - 96.0, 16.0), FontFamily::Sans, 11.0, 400, TextAlign::Left, true, true, p.muted.with_alpha(a));
    if let Some(today) = wt.daily.first() {
        let range = format!("{} / {} · ощущ. {}", fmt_t(today.temp_min), fmt_t(today.temp_max), fmt_t(wt.current.feels_like));
        gpu.draw_text(&range, Rect::new(px, r.y + 49.0, pw - 96.0, 15.0), FontFamily::Mono, 10.0, 400, TextAlign::Left, true, true, p.faint.with_alpha(a));
    }

    draw_weather_icon(gpu, Rect::new(r.right() - 102.0, r.y + 18.0, 30.0, 30.0), wt.current.weather_code, wt.current.is_day, a);
    gpu.draw_text(
        &fmt_t(wt.current.temp),
        Rect::new(r.right() - 70.0, r.y + 14.0, 56.0, 36.0),
        FontFamily::Mono,
        28.0,
        700,
        TextAlign::Right,
        true,
        false,
        p.ink.with_alpha(a),
    );

    // 2 карточки: ВЕТЕР + ДОЖДЬ.
    let cards_y = r.y + 72.0;
    let cw = (pw - 8.0) * 0.5;
    let left_c = Rect::new(px, cards_y, cw, 44.0);
    let right_c = Rect::new(px + cw + 8.0, cards_y, cw, 44.0);
    for cr in [left_c, right_c] {
        gpu.fill_rounded_rect(cr, 10.0, p.surface.with_alpha(0.55 * a));
        gpu.stroke_rounded_rect(cr, 10.0, 1.0, p.border.with_alpha(0.75 * a));
    }
    let wind_ms = wt.current.wind_speed_kmh / 3.6;
    let wind_word = if wind_ms < 1.5 {
        "тихий"
    } else if wind_ms < 5.5 {
        "слабый"
    } else if wind_ms < 10.5 {
        "умерен."
    } else {
        "сильный"
    };
    gpu.draw_text("ВЕТЕР", Rect::new(left_c.x + 9.0, left_c.y + 5.0, left_c.w - 18.0, 13.0), FontFamily::Sans, 8.8, 600, TextAlign::Left, true, false, p.faint.with_alpha(a));
    gpu.draw_text(&format!("{wind_ms:.1} м/с {wind_word}"), Rect::new(left_c.x + 9.0, left_c.y + 20.0, left_c.w - 18.0, 18.0), FontFamily::Mono, 10.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));

    gpu.draw_text("ДОЖДЬ", Rect::new(right_c.x + 9.0, right_c.y + 5.0, right_c.w - 18.0, 13.0), FontFamily::Sans, 8.8, 600, TextAlign::Left, true, false, p.faint.with_alpha(a));
    let max_rain = wt.daily.first().map(|d| d.rain_chance_max).unwrap_or(wt.current.rain_chance);
    gpu.draw_text(&format!("{}% · макс {}%", wt.current.rain_chance, max_rain), Rect::new(right_c.x + 9.0, right_c.y + 20.0, right_c.w - 18.0, 18.0), FontFamily::Mono, 10.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));

    // Прогноз по дням (до 5 строк).
    let mut dy = cards_y + 52.0;
    let avail_h = (r.bottom() - dy - 10.0).max(20.0);
    let max_days = (avail_h / 24.0).floor().clamp(1.0, 5.0) as usize;
    let row_h = (avail_h / max_days.min(wt.daily.len().max(1)) as f32).min(27.0);

    for (i, day) in wt.daily.iter().take(max_days).enumerate() {
        let lbl = day_label_ru(i, &day.date);
        gpu.draw_text(&lbl, Rect::new(px, dy, 88.0, row_h), FontFamily::Sans, 11.2, if i == 0 { 600 } else { 400 }, TextAlign::Left, true, true, (if i == 0 { p.ink } else { p.muted }).with_alpha(a));
        draw_weather_icon(gpu, Rect::new(px + pw * 0.48, dy + (row_h - 16.0) * 0.5, 16.0, 16.0), day.weather_code, true, a);
        let hi_lo = format!("{} / {}", fmt_t(day.temp_max), fmt_t(day.temp_min));
        gpu.draw_text(&hi_lo, Rect::new(px + pw * 0.58, dy, pw * 0.42, row_h), FontFamily::Mono, 11.0, 500, TextAlign::Right, true, false, p.ink.with_alpha(0.9 * a));
        dy += row_h;
    }
}

/// Правый нижний виджет «Календарь» (`calendar`, часы + дата + сетка с белым квадратом сегодня + кнопка «Сегодня»).
fn paint_calendar_sidebar(
    gpu: &GpuContext,
    v: &StartView<'_>,
    r: Rect,
    radius: f32,
    settings: &serde_json::Value,
    out: &mut PaintOut,
) {
    let a = v.anim;
    let p = v.palette;
    paint_card_shell(gpu, r, radius, p, a);

    let show_clock = settings.get("showClock").and_then(|x| x.as_bool()).unwrap_or(true);
    let show_today = settings.get("showTodayButton").and_then(|x| x.as_bool()).unwrap_or(true);
    let px = r.x + 16.0;
    let pw = r.w - 32.0;

    let today_line = full_date_ru(v.cal_today.0, v.cal_today.1, v.cal_today.2);
    let mut y = r.y + 14.0;
    if show_clock {
        gpu.draw_text(
            v.clock_hhmm,
            Rect::new(px, y, pw, 28.0),
            FontFamily::Mono,
            24.0,
            700,
            TextAlign::Left,
            true,
            false,
            p.ink.with_alpha(a),
        );
        y += 28.0;
        gpu.draw_text(
            &today_line,
            Rect::new(px, y, pw, 16.0),
            FontFamily::Sans,
            10.8,
            400,
            TextAlign::Left,
            true,
            true,
            p.muted.with_alpha(a),
        );
        y += 20.0;
        gpu.fill_rect(Rect::new(px, y, pw, 1.0), p.sep.with_alpha(a));
        y += 8.0;
    }

    const MONTHS: [&str; 12] = [
        "Январь", "Февраль", "Март", "Апрель", "Май", "Июнь",
        "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь",
    ];
    let title = format!("{} {}", MONTHS[(v.cal_month.clamp(1, 12) - 1) as usize], v.cal_year);
    gpu.draw_text(&title, Rect::new(px, y, pw - 54.0, 22.0), FontFamily::Sans, 12.0, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));

    let prev = Rect::new(r.right() - 62.0, y, 22.0, 22.0);
    let next = Rect::new(r.right() - 36.0, y, 22.0, 22.0);
    for (b, h, ic) in [(prev, StartHit::CalPrev, Icon::ChevronLeft), (next, StartHit::CalNext, Icon::ChevronRight)] {
        if v.hover == Some(&h) {
            gpu.fill_rounded_rect(b, 5.0, p.hover.with_alpha(a));
        }
        draw_icon(gpu, ic, Rect::new(b.x + 4.0, b.y + 4.0, 14.0, 14.0), 1.6, p.muted.with_alpha(a));
        out.hits.push((b, h));
    }
    y += 26.0;

    let gx = r.x + 12.0;
    let cw = (r.w - 24.0) / 7.0;
    for (i, wd) in ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].iter().enumerate() {
        gpu.draw_text(wd, Rect::new(gx + i as f32 * cw, y, cw, 16.0), FontFamily::Sans, 9.8, 600, TextAlign::Center, true, false, p.faint.with_alpha(a));
    }
    y += 18.0;

    let footer_h = if show_today { 34.0 } else { 10.0 };
    let grid_h = (r.bottom() - footer_h - y).max(96.0);
    let first_wd = weekday_mon0(v.cal_year, v.cal_month, 1);
    let dim = days_in_month(v.cal_year, v.cal_month);
    let prev_m = if v.cal_month == 1 { (v.cal_year - 1, 12) } else { (v.cal_year, v.cal_month - 1) };
    let prev_dim = days_in_month(prev_m.0, prev_m.1);
    let total_cells = if first_wd + dim as usize > 35 { 42 } else { 35 };
    let rows = total_cells / 7;
    let row_h = (grid_h / rows as f32).clamp(20.0, 30.0);

    for slot in 0..total_cells {
        let col = slot % 7;
        let row = slot / 7;
        let cell = Rect::new(gx + col as f32 * cw, y + row as f32 * row_h, cw, row_h);
        let (day_num, in_month, is_today) = if slot < first_wd {
            (prev_dim - (first_wd - 1 - slot) as u32, false, false)
        } else if slot < first_wd + dim as usize {
            let d = (slot - first_wd + 1) as u32;
            (d, true, (v.cal_year, v.cal_month, d) == v.cal_today)
        } else {
            ((slot - first_wd - dim as usize + 1) as u32, false, false)
        };

        if is_today {
            let sz = (row_h - 3.0).min(cw - 4.0).clamp(20.0, 28.0);
            let pill = Rect::new(cell.x + (cell.w - sz) * 0.5, cell.y + (cell.h - sz) * 0.5, sz, sz);
            gpu.fill_rounded_rect(pill, 7.0, p.ink.with_alpha(a));
        }
        let col_txt = if is_today {
            Color::hex(0x101012)
        } else if in_month {
            p.ink
        } else {
            p.faint
        };
        gpu.draw_text(
            &day_num.to_string(),
            cell,
            FontFamily::Sans,
            11.0,
            if is_today { 700 } else { 400 },
            TextAlign::Center,
            true,
            false,
            col_txt.with_alpha(a),
        );
    }

    if show_today {
        let fy = r.bottom() - 32.0;
        gpu.fill_rect(Rect::new(px, fy, pw, 1.0), p.sep.with_alpha(a));
        gpu.draw_text(&today_line, Rect::new(px, fy + 6.0, pw - 70.0, 20.0), FontFamily::Sans, 10.2, 400, TextAlign::Left, true, true, p.muted.with_alpha(a));
        let btn = Rect::new(r.right() - 74.0, fy + 5.0, 58.0, 22.0);
        if v.hover == Some(&StartHit::CalToday) {
            gpu.fill_rounded_rect(btn, 6.0, p.hover.with_alpha(a));
        }
        gpu.draw_text("Сегодня", btn, FontFamily::Sans, 10.5, 600, TextAlign::Center, true, false, p.ink.with_alpha(a));
        out.hits.push((btn, StartHit::CalToday));
    }
}

fn draw_weather_icon(gpu: &GpuContext, r: Rect, code: u16, is_day: bool, a: f32) {
    let sw = (r.w * 0.08).clamp(1.3, 1.8);
    match code {
        0 => {
            if is_day {
                draw_icon(gpu, Icon::Sun, r, sw, Color::hex(0xfbbf24).with_alpha(a));
            } else {
                draw_icon(gpu, Icon::Moon, r, sw, Color::hex(0xe2e8f0).with_alpha(a));
            }
        }
        1..=3 | 45 | 48 => {
            draw_icon(gpu, Icon::Cloud, r, sw, Color::hex(0xe2e8f0).with_alpha(0.92 * a));
        }
        _ => {
            draw_icon(gpu, Icon::CloudRain, r, sw, Color::hex(0xe2e8f0).with_alpha(0.92 * a));
        }
    }
}

fn wmo_label(code: u16) -> &'static str {
    match code {
        0 => "Ясно",
        1 => "Малооблачно",
        2 => "Переменная облачность",
        3 => "Пасмурно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        61..=67 => "Дождь",
        71..=77 => "Снег",
        80..=82 => "Ливень",
        95..=99 => "Гроза",
        _ => "Облачно",
    }
}

fn day_label_ru(idx: usize, iso: &str) -> String {
    if idx == 0 {
        return "Сегодня".into();
    }
    if idx == 1 {
        return "Завтра".into();
    }
    let parts: Vec<i32> = iso.split('-').filter_map(|s| s.parse().ok()).collect();
    if parts.len() == 3 {
        let wd = weekday_mon0(parts[0], parts[1] as u32, parts[2] as u32);
        const WD: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
        return WD[wd].to_string();
    }
    iso.to_string()
}

fn full_date_ru(year: i32, month: u32, day: u32) -> String {
    const WD: [&str; 7] = [
        "Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье",
    ];
    const GEN: [&str; 12] = [
        "января", "февраля", "марта", "апреля", "мая", "июня",
        "июля", "августа", "сентября", "октября", "ноября", "декабря",
    ];
    let wd = weekday_mon0(year, month, day);
    format!("{}, {} {}", WD[wd], day, GEN[(month.clamp(1, 12) - 1) as usize])
}

fn draw_app_icon(gpu: &GpuContext, r: Rect, icon: &str, name: &str, p: DockPalette, alpha: f32) {
    if !icon.is_empty() && gpu.draw_data_url_icon(icon, r) {
        return;
    }
    gpu.fill_rounded_rect(r, 6.0, p.surface.with_alpha(alpha));
    let ch = name.chars().next().unwrap_or('•').to_uppercase().to_string();
    gpu.draw_text(&ch, r, FontFamily::Sans, (r.h * 0.48).clamp(9.0, 15.0), 600, TextAlign::Center, true, false, p.ink.with_alpha(alpha));
}

fn draw_power_icon(gpu: &GpuContext, r: Rect, color: Color) {
    draw_icon(gpu, Icon::Power, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), 1.6, color);
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn weekday_mon0(year: i32, month: u32, day: u32) -> usize {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sun0 = (y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize] + day as i32).rem_euclid(7);
    ((sun0 + 6) % 7) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, category: &str) -> StartMenuApp {
        StartMenuApp {
            id: id.into(),
            name: name.into(),
            icon: String::new(),
            category_id: "other".into(),
            category: category.into(),
            can_run_as_admin: false,
            can_open_location: false,
        }
    }

    #[test]
    fn filtered_apps_supports_wrong_keyboard_layout_and_word_prefix() {
        let apps = vec![
            app("chrome", "Google Chrome", "Интернет"),
            app("calc", "Калькулятор", "Утилиты"),
            app("code", "Visual Studio Code", "Разработка"),
        ];

        let ru_for_chrome = filtered_apps(&apps, "сркщьу");
        assert_eq!(ru_for_chrome.first().map(|a| a.id.as_str()), Some("chrome"));

        let en_for_calc = filtered_apps(&apps, "rfkmr");
        assert_eq!(en_for_calc.first().map(|a| a.id.as_str()), Some("calc"));

        let by_word = filtered_apps(&apps, "studio");
        assert_eq!(by_word.first().map(|a| a.id.as_str()), Some("code"));

        let by_cat = filtered_apps(&apps, "утилиты");
        assert_eq!(by_cat.first().map(|a| a.id.as_str()), Some("calc"));
    }
}
