use crate::core::models::MachineStats;
use crate::features::audio::AudioDevice;
use crate::features::prayer::{PrayerName, PrayerStatus};
use crate::features::system::stats::{StatsHistorySnapshot, HISTORY_WINDOW_SECS};
use crate::features::ups::UpsStatus;
use crate::features::weather::WeatherStatus;
use crate::shell::dock::lang::DockLangItem;
use crate::shell::dock::notifications::DockNotificationsSnapshot;
use crate::shell::dock::quick::{DockBtDevice, DockQuickState, DockWifiNetwork};
use crate::shell::dock::{DockAppMenuInfo, DockTray};
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::icons::{draw_icon, Icon};
use crate::shell::native_ui::theme::{pt, Color, DockPalette, Rect};

use super::FLYOUT_PAD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickSub {
    Main,
    Wifi,
    Bt,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorTab {
    All,
    Cpu,
    Ram,
    Gpu,
    Disk,
    Net,
}

impl SensorTab {
    pub const ALL: [Self; 6] = [Self::All, Self::Cpu, Self::Ram, Self::Gpu, Self::Disk, Self::Net];

    pub fn from_kind(kind: &str) -> Self {
        match kind {
            "sensors:cpu" => Self::Cpu,
            "sensors:ram" => Self::Ram,
            "sensors:gpu" => Self::Gpu,
            "sensors:disk" => Self::Disk,
            "sensors:net" => Self::Net,
            _ => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все",
            Self::Cpu => "CPU",
            Self::Ram => "ОЗУ",
            Self::Gpu => "GPU",
            Self::Disk => "Диск",
            Self::Net => "Сеть",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    // lang
    LangItem(String),
    OpenSettings(&'static str),
    OpenMainTab(&'static str),
    // app-menu
    AppMenuAction(&'static str),
    // tray
    TrayCell(String),
    // calendar
    NotifClear,
    NotifDnd,
    NotifDismiss(String),
    CalCollapse,
    CalToday,
    CalPrevMonth,
    CalNextMonth,
    CalDay(i32, u32, u32),
    // quick
    QuickWifiToggle,
    QuickWifiOpen,
    QuickBtToggle,
    QuickBtOpen,
    QuickNightToggle,
    QuickMute,
    QuickVolSlider,
    QuickAudioOpen,
    QuickMicMute,
    QuickBack,
    QuickRefresh,
    WifiConnect(String),
    WifiDisconnect,
    WifiPasswordInput,
    WifiPasswordSubmit,
    BtToggleDevice(String, bool),
    AudioSelect(String),
    // sensors
    SensorTabSelect(SensorTab),
    KillProgram(String),
}

pub struct LayoutOut {
    pub hits: Vec<(Rect, Hit)>,
    pub vol_track: Option<Rect>,
    pub max_scroll: f32,
}

pub struct ViewData<'a> {
    pub kind: &'a str,
    pub card_w: f32,
    pub card_h: f32,
    pub palette: DockPalette,
    pub anim: f32,
    pub slide_dy: f32,
    pub hover: Option<&'a Hit>,
    pub scroll_y: f32,
    // lang
    pub langs: &'a [DockLangItem],
    // app-menu
    pub app_menu: Option<&'a DockAppMenuInfo>,
    // tray
    pub tray: &'a [DockTray],
    pub tray_drag_id: Option<&'a str>,
    pub tray_drop_idx: Option<usize>,
    // prayer
    pub prayer: Option<&'a PrayerStatus>,
    // ups
    pub ups: Option<&'a UpsStatus>,
    pub ups_show_temp: bool,
    // weather
    pub weather: Option<&'a WeatherStatus>,
    // calendar
    pub notifs: &'a DockNotificationsSnapshot,
    pub cal_year: i32,
    pub cal_month: u32,
    pub cal_today: (i32, u32, u32),
    pub cal_selected: (i32, u32, u32),
    pub cal_collapsed: bool,
    // quick
    pub quick: &'a DockQuickState,
    pub quick_sub: QuickSub,
    pub wifi_list: &'a [DockWifiNetwork],
    pub bt_list: &'a [DockBtDevice],
    pub outputs: &'a [AudioDevice],
    pub quick_loading: bool,
    pub wifi_pw_ssid: Option<&'a str>,
    pub wifi_pw_text: &'a str,
    pub wifi_error: Option<&'a str>,
    // sensors
    pub sensor_tab: SensorTab,
    pub stats: Option<&'a MachineStats>,
    pub sensor_hist: &'a StatsHistorySnapshot,
}

pub fn paint_flyout(gpu: &GpuContext, d: &ViewData<'_>) -> LayoutOut {
    let mut out = LayoutOut {
        hits: Vec::with_capacity(64),
        vol_track: None,
        max_scroll: 0.0,
    };
    let a = d.anim.clamp(0.0, 1.0);
    if a <= 0.01 {
        return out;
    }

    let pad = FLYOUT_PAD as f32;
    let card = Rect::new(pad, pad + d.slide_dy, d.card_w, d.card_h);
    let p = d.palette;

    // Calendar рисует 2 отдельные карточки (уведомления + календарь).
    if d.kind == "calendar" {
        paint_calendar(gpu, d, card, &mut out);
        return out;
    }

    draw_card_shell(gpu, card, p, a);

    match d.kind {
        "lang" => paint_lang(gpu, d, card, &mut out),
        "app-menu" => paint_app_menu(gpu, d, card, &mut out),
        "tray" => paint_tray(gpu, d, card, &mut out),
        "prayer" => paint_prayer(gpu, d, card, &mut out),
        "ups" => paint_ups(gpu, d, card, &mut out),
        "weather" => paint_weather(gpu, d, card, &mut out),
        "quick" => paint_quick(gpu, d, card, &mut out),
        k if k == "sensors" || k.starts_with("sensors:") => paint_sensors(gpu, d, card, &mut out),
        _ => {
            gpu.draw_text(
                d.kind,
                card,
                FontFamily::Sans,
                12.0,
                500,
                TextAlign::Center,
                true,
                true,
                p.muted.with_alpha(a),
            );
        }
    }

    out
}

fn draw_card_shell(gpu: &GpuContext, card: Rect, p: DockPalette, alpha: f32) {
    gpu.draw_card_shadow(card, 12.0, alpha);
    gpu.fill_rounded_rect(card, 12.0, p.card_bg.with_alpha(alpha));
    gpu.stroke_rounded_rect(card, 12.0, 1.0, p.border.with_alpha(alpha));
}

fn draw_footer_link(
    gpu: &GpuContext,
    card: Rect,
    label: &str,
    hit: Hit,
    d: &ViewData<'_>,
    out: &mut LayoutOut,
) {
    let a = d.anim;
    let p = d.palette;
    let fh = 40.0;
    let fy = card.y + card.h - fh;
    gpu.fill_rect(Rect::new(card.x + 1.0, fy, card.w - 2.0, 1.0), p.sep.with_alpha(a));
    let btn = Rect::new(card.x + 6.0, fy + 5.0, card.w - 12.0, fh - 10.0);
    let hovered = d.hover == Some(&hit);
    if hovered {
        gpu.fill_rounded_rect(btn, 7.0, p.hover.with_alpha(a));
    }
    gpu.draw_text(
        label,
        Rect::new(btn.x + 8.0, btn.y, btn.w - 16.0, btn.h),
        FontFamily::Sans,
        11.5,
        500,
        TextAlign::Left,
        true,
        true,
        (if hovered { p.ink } else { p.muted }).with_alpha(a),
    );
    out.hits.push((btn, hit));
}

// ---------------------------------------------------------------------------
// 1. LANG FLYOUT
// ---------------------------------------------------------------------------
pub fn lang_height(count: usize) -> f32 {
    let rows = count.clamp(1, 6) as f32;
    50.0 + rows * 48.0 + 44.0
}

fn paint_lang(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let head = Rect::new(card.x + 14.0, card.y + 12.0, card.w - 28.0, 24.0);
    gpu.draw_text(
        "Раскладка клавиатуры",
        head,
        FontFamily::Sans,
        12.5,
        600,
        TextAlign::Left,
        true,
        true,
        p.ink.with_alpha(a),
    );
    let kbd = Rect::new(card.x + card.w - 92.0, card.y + 14.0, 78.0, 20.0);
    gpu.fill_rounded_rect(kbd, 5.0, p.surface.with_alpha(a));
    gpu.draw_text(
        "Win + Пробел",
        kbd,
        FontFamily::Sans,
        9.5,
        600,
        TextAlign::Center,
        true,
        false,
        p.muted.with_alpha(a),
    );

    let mut y = card.y + 44.0;
    for item in d.langs.iter().take(6) {
        let row = Rect::new(card.x + 8.0, y, card.w - 16.0, 44.0);
        let hit = Hit::LangItem(item.hkl.clone());
        let hovered = d.hover == Some(&hit);
        if item.active {
            gpu.fill_rounded_rect(row, 8.0, p.hover.with_alpha(a));
            gpu.fill_rounded_rect(
                Rect::new(row.x + 3.0, row.y + 11.0, 3.0, row.h - 22.0),
                1.5,
                p.accent.with_alpha(a),
            );
        } else if hovered {
            gpu.fill_rounded_rect(row, 8.0, p.hover.with_alpha(a * 0.75));
        }

        let badge = Rect::new(row.x + 14.0, row.y + 10.0, 32.0, 24.0);
        gpu.draw_text(
            &item.code,
            badge,
            FontFamily::Mono,
            13.0,
            700,
            TextAlign::Left,
            true,
            false,
            (if item.active { p.ink } else { p.muted }).with_alpha(a),
        );
        let title_r = Rect::new(row.x + 52.0, row.y + 6.0, row.w - 60.0, 17.0);
        gpu.draw_text(
            &item.name,
            title_r,
            FontFamily::Sans,
            12.0,
            if item.active { 600 } else { 500 },
            TextAlign::Left,
            true,
            true,
            p.ink.with_alpha(a),
        );
        if !item.layout_name.is_empty() {
            let sub_r = Rect::new(row.x + 52.0, row.y + 23.0, row.w - 60.0, 15.0);
            gpu.draw_text(
                &item.layout_name,
                sub_r,
                FontFamily::Sans,
                10.5,
                400,
                TextAlign::Left,
                true,
                true,
                p.muted.with_alpha(a),
            );
        }
        out.hits.push((row, hit));
        y += 48.0;
    }

    draw_footer_link(
        gpu,
        card,
        "Дополнительные настройки клавиатуры",
        Hit::OpenSettings("ms-settings:typing"),
        d,
        out,
    );
}

// ---------------------------------------------------------------------------
// 2. APP MENU FLYOUT
// ---------------------------------------------------------------------------
struct AppMenuRow {
    label: String,
    action: Option<&'static str>,
    danger: bool,
    sep_before: bool,
    use_app_icon: bool,
    icon_kind: &'static str,
}

fn app_menu_rows(info: &DockAppMenuInfo) -> Vec<AppMenuRow> {
    let mut rows = Vec::new();
    let has_launch = info.can_launch || info.can_run_as_admin || info.can_open_location;
    let has_pin = info.pinned || info.can_pin;
    let wc = info.window_count.max(1);

    if info.can_launch {
        rows.push(AppMenuRow {
            label: if info.running {
                "Открыть новое окно".into()
            } else {
                "Открыть".into()
            },
            action: Some("open"),
            danger: false,
            sep_before: false,
            use_app_icon: true,
            icon_kind: "app",
        });
    } else {
        rows.push(AppMenuRow {
            label: info.title.clone(),
            action: None,
            danger: false,
            sep_before: false,
            use_app_icon: true,
            icon_kind: "app",
        });
    }
    if info.can_run_as_admin {
        rows.push(AppMenuRow {
            label: "От имени администратора".into(),
            action: Some("run_admin"),
            danger: false,
            sep_before: false,
            use_app_icon: false,
            icon_kind: "shield",
        });
    }
    if info.can_open_location {
        rows.push(AppMenuRow {
            label: "Расположение файла".into(),
            action: Some("open_location"),
            danger: false,
            sep_before: false,
            use_app_icon: false,
            icon_kind: "folder",
        });
    }
    if info.pinned {
        rows.push(AppMenuRow {
            label: "Открепить от панели задач".into(),
            action: Some("unpin"),
            danger: false,
            sep_before: has_launch,
            use_app_icon: false,
            icon_kind: "unpin",
        });
    } else if info.can_pin {
        rows.push(AppMenuRow {
            label: "Закрепить на панели задач".into(),
            action: Some("pin"),
            danger: false,
            sep_before: has_launch,
            use_app_icon: false,
            icon_kind: "pin",
        });
    }
    if info.running {
        let sep = has_pin || has_launch;
        if info.minimized {
            rows.push(AppMenuRow {
                label: if wc > 1 { "Восстановить все".into() } else { "Восстановить".into() },
                action: Some("restore"),
                danger: false,
                sep_before: sep,
                use_app_icon: false,
                icon_kind: "restore",
            });
        } else {
            rows.push(AppMenuRow {
                label: if wc > 1 { "Свернуть все".into() } else { "Свернуть".into() },
                action: Some("minimize"),
                danger: false,
                sep_before: sep,
                use_app_icon: false,
                icon_kind: "min",
            });
            if info.maximized {
                rows.push(AppMenuRow {
                    label: "Восстановить размер".into(),
                    action: Some("restore"),
                    danger: false,
                    sep_before: false,
                    use_app_icon: false,
                    icon_kind: "restore",
                });
            } else {
                rows.push(AppMenuRow {
                    label: "Развернуть".into(),
                    action: Some("maximize"),
                    danger: false,
                    sep_before: false,
                    use_app_icon: false,
                    icon_kind: "max",
                });
            }
        }
        rows.push(AppMenuRow {
            label: if wc > 1 {
                format!("Закрыть все окна ({wc})")
            } else {
                "Закрыть окно".into()
            },
            action: Some("close"),
            danger: true,
            sep_before: false,
            use_app_icon: false,
            icon_kind: "close",
        });
    }
    rows
}

pub fn app_menu_height(info: Option<&DockAppMenuInfo>) -> f32 {
    let Some(info) = info else {
        return 46.0;
    };
    let rows = app_menu_rows(info);
    let seps = rows.iter().filter(|r| r.sep_before).count() as f32;
    (12.0 + rows.len() as f32 * 32.0 + seps * 9.0).clamp(60.0, 440.0)
}

fn paint_app_menu(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let Some(info) = d.app_menu else {
        gpu.draw_text("Загрузка…", card, FontFamily::Sans, 12.0, 400, TextAlign::Center, true, true, p.muted.with_alpha(a));
        return;
    };
    let rows = app_menu_rows(info);
    let mut y = card.y + 6.0;
    for row in rows {
        if row.sep_before {
            gpu.fill_rect(Rect::new(card.x + 8.0, y + 4.0, card.w - 16.0, 1.0), p.sep.with_alpha(a));
            y += 9.0;
        }
        let r = Rect::new(card.x + 6.0, y, card.w - 12.0, 30.0);
        let hit = row.action.map(Hit::AppMenuAction);
        let hovered = hit.is_some() && d.hover == hit.as_ref();
        if hovered {
            let bg = if row.danger {
                p.danger.with_alpha(0.18 * a)
            } else {
                p.hover.with_alpha(a)
            };
            gpu.fill_rounded_rect(r, 7.0, bg);
        }
        let fg = if row.action.is_none() {
            p.muted
        } else if row.danger && hovered {
            p.danger
        } else {
            p.ink
        }
        .with_alpha(a);

        let icon_r = Rect::new(r.x + 8.0, r.y + 7.0, 16.0, 16.0);
        if row.use_app_icon && !info.icon.is_empty() {
            gpu.draw_data_url_icon(&info.icon, icon_r);
        } else {
            draw_small_glyph(gpu, icon_r, row.icon_kind, fg);
        }
        gpu.draw_text(
            &row.label,
            Rect::new(r.x + 32.0, r.y, r.w - 40.0, r.h),
            FontFamily::Sans,
            12.0,
            if row.action.is_none() { 600 } else { 400 },
            TextAlign::Left,
            true,
            true,
            fg,
        );
        if let Some(h) = hit {
            out.hits.push((r, h));
        }
        y += 32.0;
    }
}

// ---------------------------------------------------------------------------
// 3. TRAY FLYOUT
// ---------------------------------------------------------------------------
pub const TRAY_COLS: usize = 5;
pub const TRAY_CELL: f32 = 42.0;
pub const TRAY_GAP: f32 = 4.0;
pub const TRAY_PAD: f32 = 10.0;

pub fn tray_size(count: usize) -> (f32, f32) {
    if count == 0 {
        return (220.0, 64.0);
    }
    let cols = count.min(TRAY_COLS).max(1) as f32;
    let rows = count.div_ceil(TRAY_COLS) as f32;
    let w = (TRAY_PAD * 2.0 + cols * TRAY_CELL + (cols - 1.0) * TRAY_GAP + 2.0).max(120.0);
    let h = TRAY_PAD * 2.0 + rows * TRAY_CELL + (rows - 1.0) * TRAY_GAP + 2.0;
    (w, h)
}

fn paint_tray(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    if d.tray.is_empty() {
        gpu.draw_text(
            "Нет скрытых значков",
            card,
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Center,
            true,
            true,
            p.muted.with_alpha(a),
        );
        return;
    }
    let cols = d.tray.len().min(TRAY_COLS).max(1);
    for (idx, icon) in d.tray.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cx = card.x + TRAY_PAD + col as f32 * (TRAY_CELL + TRAY_GAP);
        let cy = card.y + TRAY_PAD + row as f32 * (TRAY_CELL + TRAY_GAP);
        let r = Rect::new(cx, cy, TRAY_CELL, TRAY_CELL);
        let hit = Hit::TrayCell(icon.id.clone());
        let hovered = d.hover == Some(&hit);
        let dragging = d.tray_drag_id == Some(icon.id.as_str());
        if hovered {
            gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(a));
        }
        let ic_r = Rect::new(cx + 12.0, cy + 12.0, 18.0, 18.0);
        if !icon.icon.is_empty() {
            let _ = gpu.draw_data_url_icon(&icon.icon, ic_r);
        } else {
            gpu.fill_circle(cx + TRAY_CELL * 0.5, cy + TRAY_CELL * 0.5, 4.0, p.muted.with_alpha(a));
        }
        if dragging {
            gpu.fill_rounded_rect(r, 8.0, p.card_bg.with_alpha(0.55));
        }
        if d.tray_drop_idx == Some(idx) {
            gpu.fill_rounded_rect(Rect::new(cx - 2.0, cy + 6.0, 2.5, TRAY_CELL - 12.0), 1.2, p.accent);
        }
        out.hits.push((r, hit));
    }
}

// ---------------------------------------------------------------------------
// 4. PRAYER FLYOUT
// ---------------------------------------------------------------------------
pub const PRAYER_W: f32 = 272.0;
pub const PRAYER_H: f32 = 278.0;

fn fmt_remaining(secs: i64) -> String {
    let s = secs.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    if h > 0 {
        format!("{h}ч {m:02}м")
    } else {
        format!("{m}м")
    }
}

fn paint_prayer(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let title = d.prayer.map(|s| s.place.as_str()).filter(|s| !s.is_empty()).unwrap_or("Время намаза");
    let right = d
        .prayer
        .and_then(|s| s.next_prayer.map(|_| format!("через {}", fmt_remaining(s.remaining_seconds))))
        .unwrap_or_else(|| "—".into());

    gpu.draw_text(title, Rect::new(card.x + 14.0, card.y + 12.0, card.w - 110.0, 20.0), FontFamily::Sans, 12.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));
    gpu.draw_text(&right, Rect::new(card.x + card.w - 104.0, card.y + 12.0, 90.0, 20.0), FontFamily::Mono, 11.0, 500, TextAlign::Right, true, true, p.muted.with_alpha(a));

    let next_time = d.prayer.map(|s| s.next_time.as_str()).filter(|s| !s.is_empty()).unwrap_or("—");
    let next_label = d
        .prayer
        .and_then(|s| s.next_prayer.map(|n| format!("следующий: {}", n.label())))
        .unwrap_or_else(|| "нет данных".into());

    gpu.draw_text(next_time, Rect::new(card.x + 14.0, card.y + 38.0, 100.0, 32.0), FontFamily::Mono, 24.0, 700, TextAlign::Left, true, false, p.ink.with_alpha(a));
    gpu.draw_text(&next_label, Rect::new(card.x + 104.0, card.y + 44.0, card.w - 118.0, 22.0), FontFamily::Sans, 11.5, 400, TextAlign::Right, true, true, p.muted.with_alpha(a));

    let mut y = card.y + 82.0;
    for name in PrayerName::ALL {
        let is_next = d.prayer.and_then(|s| s.next_prayer) == Some(name);
        let time = d.prayer.map(|s| s.timings.get(name)).filter(|s| !s.is_empty()).unwrap_or("—");
        let fg = if is_next { p.accent } else { p.ink }.with_alpha(a);
        let row = Rect::new(card.x + 12.0, y, card.w - 24.0, 26.0);
        if is_next {
            gpu.fill_rounded_rect(row, 6.0, p.accent.with_alpha(0.12 * a));
        }
        gpu.draw_text(name.label(), Rect::new(row.x + 8.0, row.y, 120.0, row.h), FontFamily::Sans, 12.0, if is_next { 600 } else { 400 }, TextAlign::Left, true, false, fg);
        gpu.draw_text(time, Rect::new(row.x + row.w - 72.0, row.y, 64.0, row.h), FontFamily::Mono, 12.0, 600, TextAlign::Right, true, false, fg);
        y += 28.0;
    }

    let btn = Rect::new(card.x + 14.0, card.y + card.h - 40.0, card.w - 28.0, 28.0);
    let hit = Hit::OpenMainTab("prayer");
    let hovered = d.hover == Some(&hit);
    gpu.fill_rounded_rect(btn, 8.0, (if hovered { p.hover_strong } else { p.surface }).with_alpha(a));
    gpu.stroke_rounded_rect(btn, 8.0, 1.0, p.border.with_alpha(a));
    gpu.draw_text("Открыть расписание и настройки", btn, FontFamily::Sans, 11.0, 500, TextAlign::Center, true, true, p.ink.with_alpha(a));
    out.hits.push((btn, hit));
}

// ---------------------------------------------------------------------------
// 5. UPS FLYOUT
// ---------------------------------------------------------------------------
pub const UPS_W: f32 = 280.0;
pub fn ups_height(show_temp: bool) -> f32 {
    if show_temp { 286.0 } else { 258.0 }
}

fn paint_ups(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, _out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let model = d.ups.map(|u| u.model.as_str()).filter(|s| !s.is_empty()).unwrap_or("ИБП");
    let mode = match d.ups {
        None => "Нет связи с NUT",
        Some(u) if u.low_battery => "Низкий заряд",
        Some(u) if u.on_battery => "От батареи",
        Some(_) => "От сети",
    };
    let mode_col = match d.ups {
        Some(u) if u.low_battery => p.danger,
        Some(u) if u.on_battery => p.warn,
        Some(_) => p.ok,
        None => p.muted,
    }
    .with_alpha(a);

    gpu.draw_text(model, Rect::new(card.x + 14.0, card.y + 12.0, card.w - 114.0, 20.0), FontFamily::Sans, 12.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));
    gpu.draw_text(mode, Rect::new(card.x + card.w - 110.0, card.y + 12.0, 96.0, 20.0), FontFamily::Sans, 11.0, 600, TextAlign::Right, true, true, mode_col);

    let charge = d.ups.map(|u| format!("{}%", u.charge)).unwrap_or_else(|| "—".into());
    let fw = d
        .ups
        .map(|u| u.firmware.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| format!("прошивка {s}"))
        .unwrap_or_else(|| "NUT UPS".into());
    gpu.draw_text(&charge, Rect::new(card.x + 14.0, card.y + 40.0, 96.0, 34.0), FontFamily::Mono, 28.0, 700, TextAlign::Left, true, false, p.ink.with_alpha(a));
    gpu.draw_text(&fw, Rect::new(card.x + 112.0, card.y + 48.0, card.w - 126.0, 20.0), FontFamily::Sans, 11.0, 400, TextAlign::Right, true, true, p.muted.with_alpha(a));

    let fmt1 = |v: Option<f64>, suf: &str| v.map(|x| format!("{x:.1} {suf}")).unwrap_or_else(|| "—".into());
    let fmt0 = |v: Option<f64>, suf: &str| v.map(|x| format!("{} {suf}", x.round() as i32)).unwrap_or_else(|| "—".into());
    let load_str = d
        .ups
        .and_then(|u| {
            u.load.map(|l| match u.watts {
                Some(w) => format!("{l}% · {w} Вт"),
                None => format!("{l}%"),
            })
        })
        .unwrap_or_else(|| "—".into());

    let mut rows: Vec<(&str, String)> = vec![
        ("Батарея", fmt1(d.ups.and_then(|u| u.voltage), "В")),
        ("Вход", fmt0(d.ups.and_then(|u| u.input_voltage), "В")),
        ("Выход", fmt0(d.ups.and_then(|u| u.output_voltage), "В")),
    ];
    if d.ups_show_temp {
        rows.push(("Температура", fmt1(d.ups.and_then(|u| u.temperature), "°C")));
    }
    rows.push(("Нагрузка", load_str));

    let mut y = card.y + 88.0;
    for (k, v) in rows {
        gpu.fill_rect(Rect::new(card.x + 14.0, y, card.w - 28.0, 1.0), p.sep.with_alpha(a));
        let row = Rect::new(card.x + 14.0, y + 3.0, card.w - 28.0, 28.0);
        gpu.draw_text(k, Rect::new(row.x, row.y, 110.0, row.h), FontFamily::Sans, 12.0, 400, TextAlign::Left, true, false, p.muted.with_alpha(a));
        gpu.draw_text(&v, Rect::new(row.x + 110.0, row.y, row.w - 110.0, row.h), FontFamily::Mono, 12.0, 600, TextAlign::Right, true, true, p.ink.with_alpha(a));
        y += 32.0;
    }
}

// ---------------------------------------------------------------------------
// 6. WEATHER FLYOUT
// ---------------------------------------------------------------------------
pub const WEATHER_W: f32 = 304.0;
pub const WEATHER_H: f32 = 308.0;

fn wmo_label(code: u16) -> &'static str {
    match code {
        0 => "Ясно",
        1 | 2 => "Малооблачно",
        3 => "Пасмурно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        61..=67 | 80..=82 => "Дождь",
        71..=77 | 85 | 86 => "Снег",
        95..=99 => "Гроза",
        _ => "Облачно",
    }
}

fn fmt_temp(c: f64, unit: &str) -> String {
    let val = if unit == "f" { c * 9.0 / 5.0 + 32.0 } else { c };
    format!("{}°", val.round() as i32)
}

fn paint_weather(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let Some(w) = d.weather else {
        gpu.draw_text("Загрузка погоды…", card, FontFamily::Sans, 12.0, 400, TextAlign::Center, true, true, p.muted.with_alpha(a));
        return;
    };
    let unit = if w.unit == "f" { "f" } else { "c" };
    let place = if w.place.is_empty() { "Погода" } else { w.place.as_str() };
    gpu.draw_text(place, Rect::new(card.x + 14.0, card.y + 12.0, card.w - 124.0, 20.0), FontFamily::Sans, 12.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));
    gpu.draw_text(wmo_label(w.current.weather_code), Rect::new(card.x + card.w - 114.0, card.y + 12.0, 100.0, 20.0), FontFamily::Sans, 11.0, 500, TextAlign::Right, true, true, p.muted.with_alpha(a));

    gpu.draw_text(
        &fmt_temp(w.current.temp, unit),
        Rect::new(card.x + 14.0, card.y + 40.0, 110.0, 40.0),
        FontFamily::Mono,
        32.0,
        700,
        TextAlign::Left,
        true,
        false,
        p.ink.with_alpha(a),
    );
    let feels = format!("Ощущается {}", fmt_temp(w.current.feels_like, unit));
    gpu.draw_text(&feels, Rect::new(card.x + 126.0, card.y + 44.0, card.w - 140.0, 16.0), FontFamily::Sans, 11.0, 400, TextAlign::Right, true, true, p.muted.with_alpha(a));
    if let Some(today) = w.daily.first() {
        let mm = format!("{} / {}", fmt_temp(today.temp_min, unit), fmt_temp(today.temp_max, unit));
        gpu.draw_text(&mm, Rect::new(card.x + 126.0, card.y + 62.0, card.w - 140.0, 16.0), FontFamily::Mono, 11.0, 500, TextAlign::Right, true, false, p.faint.with_alpha(a));
    }

    // Две карточки: УФ + Дождь.
    let tile_w = (card.w - 28.0 - 8.0) * 0.5;
    let t1 = Rect::new(card.x + 14.0, card.y + 92.0, tile_w, 48.0);
    let t2 = Rect::new(t1.x + tile_w + 8.0, card.y + 92.0, tile_w, 48.0);
    for r in [t1, t2] {
        gpu.fill_rounded_rect(r, 10.0, p.surface.with_alpha(a));
        gpu.stroke_rounded_rect(r, 10.0, 1.0, p.border.with_alpha(a));
    }
    gpu.draw_text("УФ-ИНДЕКС", Rect::new(t1.x + 10.0, t1.y + 7.0, t1.w - 20.0, 13.0), FontFamily::Sans, 9.0, 600, TextAlign::Left, true, false, p.muted.with_alpha(a));
    let uv_col = if w.current.uv_index >= 6.0 { p.warn } else { p.ok };
    gpu.draw_text(&format!("{:.1}", w.current.uv_index), Rect::new(t1.x + 10.0, t1.y + 22.0, t1.w - 20.0, 20.0), FontFamily::Mono, 15.0, 700, TextAlign::Left, true, false, uv_col.with_alpha(a));

    gpu.draw_text("ДОЖДЬ", Rect::new(t2.x + 10.0, t2.y + 7.0, t2.w - 20.0, 13.0), FontFamily::Sans, 9.0, 600, TextAlign::Left, true, false, p.muted.with_alpha(a));
    let rain_col = if w.current.rain_chance >= 35 { Color::hex(0x64d2ff) } else { p.ink };
    gpu.draw_text(&format!("{}%", w.current.rain_chance), Rect::new(t2.x + 10.0, t2.y + 22.0, t2.w - 20.0, 20.0), FontFamily::Mono, 15.0, 700, TextAlign::Left, true, false, rain_col.with_alpha(a));

    // Почасовая лента (6 часов).
    let strip = Rect::new(card.x + 14.0, card.y + 150.0, card.w - 28.0, 96.0);
    gpu.fill_rounded_rect(strip, 10.0, p.surface.with_alpha(a));
    gpu.stroke_rounded_rect(strip, 10.0, 1.0, p.border.with_alpha(a));
    let hours: Vec<_> = w.hourly.iter().take(6).collect();
    if !hours.is_empty() {
        let cw = (strip.w - 12.0) / hours.len() as f32;
        for (idx, pt_h) in hours.iter().enumerate() {
            let cx = strip.x + 6.0 + idx as f32 * cw;
            let lbl = if idx == 0 {
                "сейч"
            } else {
                pt_h.hour_label.get(..2).unwrap_or(&pt_h.hour_label)
            };
            gpu.draw_text(lbl, Rect::new(cx, strip.y + 10.0, cw, 14.0), FontFamily::Mono, 9.5, 500, TextAlign::Center, true, false, p.muted.with_alpha(a));
            gpu.draw_text(&fmt_temp(pt_h.temp, unit), Rect::new(cx, strip.y + 34.0, cw, 22.0), FontFamily::Mono, 12.0, 700, TextAlign::Center, true, false, p.ink.with_alpha(a));
            let rc = if pt_h.rain_chance >= 30 { Color::hex(0x64d2ff) } else { p.faint };
            gpu.draw_text(&format!("{}%", pt_h.rain_chance), Rect::new(cx, strip.y + 64.0, cw, 14.0), FontFamily::Mono, 9.5, 500, TextAlign::Center, true, false, rc.with_alpha(a));
        }
    }

    let btn = Rect::new(card.x + 14.0, card.y + card.h - 42.0, card.w - 28.0, 28.0);
    let hit = Hit::OpenMainTab("weather");
    let hovered = d.hover == Some(&hit);
    gpu.fill_rounded_rect(btn, 8.0, (if hovered { p.hover_strong } else { p.surface }).with_alpha(a));
    gpu.stroke_rounded_rect(btn, 8.0, 1.0, p.border.with_alpha(a));
    gpu.draw_text("Открыть прогноз на неделю", btn, FontFamily::Sans, 11.5, 500, TextAlign::Center, true, true, p.ink.with_alpha(a));
    out.hits.push((btn, hit));
}

// ---------------------------------------------------------------------------
// 7. CALENDAR + NOTIFICATIONS FLYOUT
// ---------------------------------------------------------------------------
pub const CAL_W: f32 = 336.0;

pub fn calendar_height(notif_count: usize, collapsed: bool) -> f32 {
    let notif_h = if notif_count == 0 {
        92.0
    } else {
        (48.0 + (notif_count.min(4) as f32) * 58.0).min(280.0)
    };
    let cal_h = if collapsed { 46.0 } else { 318.0 };
    (notif_h + 10.0 + cal_h).min(640.0)
}

const MONTHS_RU: [&str; 12] = [
    "Январь", "Февраль", "Март", "Апрель", "Май", "Июнь",
    "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь",
];
const MONTHS_GEN_RU: [&str; 12] = [
    "января", "февраля", "марта", "апреля", "мая", "июня",
    "июля", "августа", "сентября", "октября", "ноября", "декабря",
];
const WEEKDAYS_RU: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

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

/// 0 = Пн .. 6 = Вс (алгоритм Сакамото).
fn weekday_mon0(year: i32, month: u32, day: u32) -> usize {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sun0 = (y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize] + day as i32).rem_euclid(7);
    ((sun0 + 6) % 7) as usize
}

fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let ny = total.div_euclid(12);
    let nm = (total.rem_euclid(12) + 1) as u32;
    (ny, nm)
}

fn paint_calendar(gpu: &GpuContext, d: &ViewData<'_>, total: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let cal_h = if d.cal_collapsed { 46.0 } else { 318.0 };
    let notif_h = (total.h - cal_h - 10.0).max(80.0);

    let notif_card = Rect::new(total.x, total.y, total.w, notif_h);
    let cal_card = Rect::new(total.x, total.y + notif_h + 10.0, total.w, cal_h);

    // Карточка 1: Уведомления.
    draw_card_shell(gpu, notif_card, p, a);
    gpu.draw_text(
        "Уведомления",
        Rect::new(notif_card.x + 14.0, notif_card.y + 10.0, 140.0, 24.0),
        FontFamily::Sans,
        12.5,
        600,
        TextAlign::Left,
        true,
        false,
        p.ink.with_alpha(a),
    );

    let dnd_btn = Rect::new(notif_card.x + notif_card.w - 38.0, notif_card.y + 10.0, 26.0, 24.0);
    let dnd_hit = Hit::NotifDnd;
    if d.notifs.dnd {
        gpu.fill_rounded_rect(dnd_btn, 6.0, p.accent.with_alpha(0.24 * a));
    } else if d.hover == Some(&dnd_hit) {
        gpu.fill_rounded_rect(dnd_btn, 6.0, p.hover.with_alpha(a));
    }
    draw_icon(
        gpu,
        if d.notifs.dnd { Icon::BellOff } else { Icon::Bell },
        Rect::new(dnd_btn.x + (dnd_btn.w - 14.0) * 0.5, dnd_btn.y + (dnd_btn.h - 14.0) * 0.5, 14.0, 14.0),
        1.5,
        (if d.notifs.dnd { p.accent } else { p.muted }).with_alpha(a),
    );
    out.hits.push((dnd_btn, dnd_hit));

    if !d.notifs.items.is_empty() {
        let clr_btn = Rect::new(dnd_btn.x - 86.0, notif_card.y + 10.0, 80.0, 24.0);
        let clr_hit = Hit::NotifClear;
        if d.hover == Some(&clr_hit) {
            gpu.fill_rounded_rect(clr_btn, 6.0, p.hover.with_alpha(a));
        }
        gpu.draw_text(
            "Очистить все",
            clr_btn,
            FontFamily::Sans,
            10.5,
            500,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
        out.hits.push((clr_btn, clr_hit));
    }

    if d.notifs.items.is_empty() {
        let msg = if d.notifs.dnd {
            "Режим «Не беспокоить» включён"
        } else {
            "Новых уведомлений нет"
        };
        gpu.draw_text(
            msg,
            Rect::new(notif_card.x + 14.0, notif_card.y + 42.0, notif_card.w - 28.0, notif_card.h - 52.0),
            FontFamily::Sans,
            11.5,
            400,
            TextAlign::Center,
            true,
            true,
            p.muted.with_alpha(a),
        );
    } else {
        let list_r = Rect::new(notif_card.x + 10.0, notif_card.y + 40.0, notif_card.w - 20.0, notif_card.h - 48.0);
        let content_h = d.notifs.items.len() as f32 * 56.0;
        out.max_scroll = (content_h - list_r.h).max(0.0);
        gpu.push_clip(list_r);
        let mut y = list_r.y - d.scroll_y;
        for item in &d.notifs.items {
            let r = Rect::new(list_r.x, y, list_r.w, 50.0);
            if r.y + r.h >= list_r.y && r.y <= list_r.y + list_r.h {
                gpu.fill_rounded_rect(r, 8.0, p.surface.with_alpha(a));
                gpu.draw_text(&item.app, Rect::new(r.x + 10.0, r.y + 5.0, r.w - 40.0, 14.0), FontFamily::Sans, 10.0, 600, TextAlign::Left, true, true, p.muted.with_alpha(a));
                let title_line = if !item.title.is_empty() { &item.title } else { &item.body };
                gpu.draw_text(title_line, Rect::new(r.x + 10.0, r.y + 20.0, r.w - 20.0, 16.0), FontFamily::Sans, 11.5, 500, TextAlign::Left, true, true, p.ink.with_alpha(a));
                if !item.title.is_empty() && !item.body.is_empty() {
                    gpu.draw_text(&item.body, Rect::new(r.x + 10.0, r.y + 34.0, r.w - 20.0, 14.0), FontFamily::Sans, 10.5, 400, TextAlign::Left, true, true, p.muted.with_alpha(a));
                }
                let x_btn = Rect::new(r.x + r.w - 24.0, r.y + 4.0, 20.0, 20.0);
                let x_hit = Hit::NotifDismiss(item.id.clone());
                if d.hover == Some(&x_hit) {
                    gpu.fill_rounded_rect(x_btn, 5.0, p.hover_strong.with_alpha(a));
                }
                gpu.draw_text("×", x_btn, FontFamily::Sans, 12.0, 500, TextAlign::Center, true, false, p.muted.with_alpha(a));
                out.hits.push((x_btn, x_hit));
            }
            y += 56.0;
        }
        gpu.pop_clip();
    }

    // Карточка 2: Календарь.
    draw_card_shell(gpu, cal_card, p, a);
    let header_date = format!(
        "{} {} {}",
        d.cal_today.2,
        MONTHS_GEN_RU[(d.cal_today.1.clamp(1, 12) - 1) as usize],
        d.cal_today.0
    );
    gpu.draw_text(
        &header_date,
        Rect::new(cal_card.x + 14.0, cal_card.y + 11.0, cal_card.w - 58.0, 24.0),
        FontFamily::Sans,
        12.5,
        600,
        TextAlign::Left,
        true,
        true,
        p.ink.with_alpha(a),
    );
    let col_btn = Rect::new(cal_card.x + cal_card.w - 38.0, cal_card.y + 11.0, 26.0, 24.0);
    let col_hit = Hit::CalCollapse;
    if d.hover == Some(&col_hit) {
        gpu.fill_rounded_rect(col_btn, 6.0, p.hover.with_alpha(a));
    }
    gpu.draw_text(
        if d.cal_collapsed { "▲" } else { "▼" },
        col_btn,
        FontFamily::Sans,
        9.0,
        600,
        TextAlign::Center,
        true,
        false,
        p.muted.with_alpha(a),
    );
    out.hits.push((col_btn, col_hit));

    if d.cal_collapsed {
        return;
    }

    gpu.fill_rect(Rect::new(cal_card.x + 1.0, cal_card.y + 44.0, cal_card.w - 2.0, 1.0), p.sep.with_alpha(a));

    let month_str = format!(
        "{} {}",
        MONTHS_RU[(d.cal_month.clamp(1, 12) - 1) as usize],
        d.cal_year
    );
    let month_btn = Rect::new(cal_card.x + 12.0, cal_card.y + 52.0, 160.0, 24.0);
    if d.hover == Some(&Hit::CalToday) {
        gpu.fill_rounded_rect(month_btn, 6.0, p.hover.with_alpha(a));
    }
    gpu.draw_text(&month_str, Rect::new(month_btn.x + 6.0, month_btn.y, month_btn.w - 12.0, month_btn.h), FontFamily::Sans, 12.5, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));
    out.hits.push((month_btn, Hit::CalToday));

    let prev_btn = Rect::new(cal_card.x + cal_card.w - 66.0, cal_card.y + 52.0, 24.0, 24.0);
    let next_btn = Rect::new(cal_card.x + cal_card.w - 38.0, cal_card.y + 52.0, 24.0, 24.0);
    for (r, h, sym) in [(prev_btn, Hit::CalPrevMonth, "▲"), (next_btn, Hit::CalNextMonth, "▼")] {
        if d.hover == Some(&h) {
            gpu.fill_rounded_rect(r, 6.0, p.hover.with_alpha(a));
        }
        gpu.draw_text(sym, r, FontFamily::Sans, 9.0, 600, TextAlign::Center, true, false, p.muted.with_alpha(a));
        out.hits.push((r, h));
    }

    let grid_x = cal_card.x + 14.0;
    let cell_w = (cal_card.w - 28.0) / 7.0;
    let wd_y = cal_card.y + 84.0;
    for (i, wd) in WEEKDAYS_RU.iter().enumerate() {
        gpu.draw_text(
            wd,
            Rect::new(grid_x + i as f32 * cell_w, wd_y, cell_w, 20.0),
            FontFamily::Sans,
            10.5,
            600,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
    }

    // 42 ячейки (6 недель).
    let first_wd = weekday_mon0(d.cal_year, d.cal_month, 1);
    let dim = days_in_month(d.cal_year, d.cal_month);
    let (py, pm) = shift_month(d.cal_year, d.cal_month, -1);
    let prev_dim = days_in_month(py, pm);
    let (ny, nm) = shift_month(d.cal_year, d.cal_month, 1);

    let grid_y = wd_y + 24.0;
    let row_h = 33.0;
    for idx in 0..42usize {
        let (cy, cm, cd, in_month) = if idx < first_wd {
            (py, pm, prev_dim - (first_wd - 1 - idx) as u32, false)
        } else if idx < first_wd + dim as usize {
            (d.cal_year, d.cal_month, (idx - first_wd + 1) as u32, true)
        } else {
            (ny, nm, (idx - first_wd - dim as usize + 1) as u32, false)
        };
        let col = idx % 7;
        let row = idx / 7;
        let r = Rect::new(grid_x + col as f32 * cell_w, grid_y + row as f32 * row_h, cell_w, row_h);
        let cx = r.x + r.w * 0.5;
        let cy_pt = r.y + r.h * 0.5;
        let is_today = (cy, cm, cd) == d.cal_today;
        let is_sel = (cy, cm, cd) == d.cal_selected;
        let hit = Hit::CalDay(cy, cm, cd);
        let hovered = d.hover == Some(&hit);

        if is_today {
            gpu.fill_circle(cx, cy_pt, 14.5, p.accent.with_alpha(a));
        } else if is_sel {
            gpu.stroke_circle(cx, cy_pt, 14.5, 1.4, p.accent.with_alpha(a));
        } else if hovered {
            gpu.fill_circle(cx, cy_pt, 14.5, p.hover.with_alpha(a));
        }
        let fg = if is_today {
            p.accent_ink
        } else if in_month {
            p.ink
        } else {
            p.faint
        }
        .with_alpha(a);
        gpu.draw_text(&cd.to_string(), r, FontFamily::Sans, 12.0, if is_today { 700 } else { 500 }, TextAlign::Center, true, false, fg);
        out.hits.push((r, hit));
    }
}

// ---------------------------------------------------------------------------
// 8. QUICK SETTINGS FLYOUT (main / wifi / bt / audio)
// ---------------------------------------------------------------------------
pub const QUICK_W: f32 = 356.0;

pub fn quick_height(sub: QuickSub, list_len: usize, has_pw: bool) -> f32 {
    match sub {
        QuickSub::Main => 232.0,
        QuickSub::Wifi => {
            let extra = if has_pw { 88.0 } else { 0.0 };
            (92.0 + (list_len.clamp(1, 6) as f32) * 44.0 + extra).clamp(200.0, 440.0)
        }
        QuickSub::Bt | QuickSub::Audio => {
            (92.0 + (list_len.clamp(1, 6) as f32) * 44.0).clamp(190.0, 400.0)
        }
    }
}

fn paint_quick(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    match d.quick_sub {
        QuickSub::Main => paint_quick_main(gpu, d, card, out),
        QuickSub::Wifi => paint_quick_wifi(gpu, d, card, out),
        QuickSub::Bt => paint_quick_bt(gpu, d, card, out),
        QuickSub::Audio => paint_quick_audio(gpu, d, card, out),
    }
}

fn paint_quick_main(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let q = d.quick;

    let tile_gap = 10.0;
    let tile_w = (card.w - 28.0 - tile_gap * 2.0) / 3.0;
    let tile_h = 46.0;
    let tx0 = card.x + 14.0;
    let ty = card.y + 16.0;

    // 1) Wi-Fi split tile
    let wifi_caption = if !q.wifi_available {
        "Нет Wi-Fi"
    } else if !q.wifi_enabled {
        "Выкл."
    } else if !q.wifi_ssid.is_empty() {
        q.wifi_ssid.as_str()
    } else {
        "Wi-Fi"
    };
    draw_split_tile(
        gpu,
        Rect::new(tx0, ty, tile_w, tile_h),
        q.wifi_enabled && q.wifi_available,
        "wifi",
        wifi_caption,
        Hit::QuickWifiToggle,
        Hit::QuickWifiOpen,
        d,
        out,
    );

    // 2) Bluetooth split tile
    draw_split_tile(
        gpu,
        Rect::new(tx0 + tile_w + tile_gap, ty, tile_w, tile_h),
        q.bt_enabled && q.bt_available,
        "bt",
        if q.bt_label.is_empty() { "Bluetooth" } else { &q.bt_label },
        Hit::QuickBtToggle,
        Hit::QuickBtOpen,
        d,
        out,
    );

    // 3) Night Light single tile
    let nl_r = Rect::new(tx0 + (tile_w + tile_gap) * 2.0, ty, tile_w, tile_h);
    let nl_hit = Hit::QuickNightToggle;
    let nl_hov = d.hover == Some(&nl_hit);
    let nl_bg = if q.night_light {
        p.accent
    } else if nl_hov {
        p.hover_strong
    } else {
        p.surface
    }
    .with_alpha(a);
    gpu.fill_rounded_rect(nl_r, 8.0, nl_bg);
    gpu.stroke_rounded_rect(nl_r, 8.0, 1.0, p.border.with_alpha(a));
    let nl_fg = (if q.night_light { p.accent_ink } else { p.ink }).with_alpha(a);
    draw_small_glyph(gpu, Rect::new(nl_r.x + (nl_r.w - 18.0) * 0.5, nl_r.y + 14.0, 18.0, 18.0), "moon", nl_fg);
    gpu.draw_text("Ночной свет", Rect::new(nl_r.x, nl_r.y + nl_r.h + 4.0, nl_r.w, 16.0), FontFamily::Sans, 10.5, 500, TextAlign::Center, true, true, p.muted.with_alpha(a));
    out.hits.push((nl_r, nl_hit));

    // Разделитель.
    let div_y = ty + tile_h + 32.0;
    gpu.fill_rect(Rect::new(card.x + 14.0, div_y, card.w - 28.0, 1.0), p.sep.with_alpha(a));

    // Ряд громкости.
    let vol_y = div_y + 16.0;
    let mute_r = Rect::new(card.x + 14.0, vol_y, 32.0, 32.0);
    if d.hover == Some(&Hit::QuickMute) {
        gpu.fill_rounded_rect(mute_r, 7.0, p.hover.with_alpha(a));
    }
    draw_small_glyph(
        gpu,
        Rect::new(mute_r.x + 7.0, mute_r.y + 7.0, 18.0, 18.0),
        if q.muted || q.volume == 0 { "vol_mute" } else { "vol" },
        p.ink.with_alpha(a),
    );
    out.hits.push((mute_r, Hit::QuickMute));

    let out_r = Rect::new(card.x + card.w - 50.0, vol_y, 36.0, 32.0);
    if d.hover == Some(&Hit::QuickAudioOpen) {
        gpu.fill_rounded_rect(out_r, 7.0, p.hover.with_alpha(a));
    }
    draw_icon(
        gpu,
        Icon::ChevronRight,
        Rect::new(out_r.x + (out_r.w - 15.0) * 0.5, out_r.y + (out_r.h - 15.0) * 0.5, 15.0, 15.0),
        1.6,
        p.muted.with_alpha(a),
    );
    out.hits.push((out_r, Hit::QuickAudioOpen));

    let slider_hit = Rect::new(mute_r.x + mute_r.w + 8.0, vol_y + 2.0, out_r.x - (mute_r.x + mute_r.w + 16.0), 28.0);
    let track_y = slider_hit.y + slider_hit.h * 0.5;
    let frac = if q.muted { 0.0 } else { q.volume as f32 / 100.0 }.clamp(0.0, 1.0);
    gpu.fill_rounded_rect(Rect::new(slider_hit.x, track_y - 2.0, slider_hit.w, 4.0), 2.0, p.surface.with_alpha(a));
    if frac > 0.005 {
        gpu.fill_rounded_rect(Rect::new(slider_hit.x, track_y - 2.0, slider_hit.w * frac, 4.0), 2.0, p.accent.with_alpha(a));
    }
    let knob_x = slider_hit.x + slider_hit.w * frac;
    gpu.fill_circle(knob_x, track_y, 7.5, p.ink.with_alpha(a));
    gpu.fill_circle(knob_x, track_y, 3.8, p.accent.with_alpha(a));
    out.vol_track = Some(slider_hit);
    out.hits.push((slider_hit, Hit::QuickVolSlider));

    // Футер: микрофон + настройки Windows.
    let fy = card.y + card.h - 42.0;
    gpu.fill_rect(Rect::new(card.x + 1.0, fy, card.w - 2.0, 1.0), p.sep.with_alpha(a));
    if q.mic_available {
        let mic_r = Rect::new(card.x + 12.0, fy + 7.0, 96.0, 28.0);
        let mic_hit = Hit::QuickMicMute;
        let bg = if q.mic_muted {
            p.danger.with_alpha(0.20 * a)
        } else if d.hover == Some(&mic_hit) {
            p.hover.with_alpha(a)
        } else {
            p.surface.with_alpha(0.7 * a)
        };
        gpu.fill_rounded_rect(mic_r, 7.0, bg);
        gpu.draw_text(
            if q.mic_muted { "Мик выкл" } else { "Мик вкл" },
            mic_r,
            FontFamily::Sans,
            11.0,
            600,
            TextAlign::Center,
            true,
            false,
            (if q.mic_muted { p.danger } else { p.ink }).with_alpha(a),
        );
        out.hits.push((mic_r, mic_hit));
    }
    let gear_r = Rect::new(card.x + card.w - 40.0, fy + 7.0, 28.0, 28.0);
    let gear_hit = Hit::OpenSettings("ms-settings:");
    if d.hover == Some(&gear_hit) {
        gpu.fill_rounded_rect(gear_r, 7.0, p.hover.with_alpha(a));
    }
    draw_icon(
        gpu,
        Icon::Settings,
        Rect::new(gear_r.x + (gear_r.w - 16.0) * 0.5, gear_r.y + (gear_r.h - 16.0) * 0.5, 16.0, 16.0),
        1.55,
        p.muted.with_alpha(a),
    );
    out.hits.push((gear_r, gear_hit));
}

#[allow(clippy::too_many_arguments)]
fn draw_split_tile(
    gpu: &GpuContext,
    rect: Rect,
    active: bool,
    glyph: &'static str,
    caption: &str,
    hit_main: Hit,
    hit_more: Hit,
    d: &ViewData<'_>,
    out: &mut LayoutOut,
) {
    let a = d.anim;
    let p = d.palette;
    let base_bg = if active { p.accent } else { p.surface }.with_alpha(a);
    let fg = (if active { p.accent_ink } else { p.ink }).with_alpha(a);
    gpu.fill_rounded_rect(rect, 8.0, base_bg);
    gpu.stroke_rounded_rect(rect, 8.0, 1.0, p.border.with_alpha(a));

    let split_x = rect.x + rect.w - 30.0;
    let main_r = Rect::new(rect.x, rect.y, rect.w - 30.0, rect.h);
    let more_r = Rect::new(split_x, rect.y, 30.0, rect.h);
    if d.hover == Some(&hit_main) {
        gpu.fill_rounded_rect(main_r, 8.0, Color::rgba(255, 255, 255, 0.12 * a));
    }
    if d.hover == Some(&hit_more) {
        gpu.fill_rounded_rect(more_r, 8.0, Color::rgba(255, 255, 255, 0.12 * a));
    }
    gpu.fill_rect(Rect::new(split_x, rect.y + 10.0, 1.0, rect.h - 20.0), fg.with_alpha(0.22));
    draw_small_glyph(gpu, Rect::new(main_r.x + (main_r.w - 18.0) * 0.5, main_r.y + 14.0, 18.0, 18.0), glyph, fg);
    draw_icon(
        gpu,
        Icon::ChevronRight,
        Rect::new(more_r.x + (more_r.w - 14.0) * 0.5, more_r.y + (more_r.h - 14.0) * 0.5, 14.0, 14.0),
        1.6,
        fg,
    );
    gpu.draw_text(caption, Rect::new(rect.x, rect.y + rect.h + 4.0, rect.w, 16.0), FontFamily::Sans, 10.5, 500, TextAlign::Center, true, true, p.muted.with_alpha(a));
    out.hits.push((main_r, hit_main));
    out.hits.push((more_r, hit_more));
}

fn draw_sub_header(gpu: &GpuContext, card: Rect, title: &str, d: &ViewData<'_>, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    let back_r = Rect::new(card.x + 10.0, card.y + 10.0, 28.0, 28.0);
    if d.hover == Some(&Hit::QuickBack) {
        gpu.fill_rounded_rect(back_r, 7.0, p.hover.with_alpha(a));
    }
    draw_icon(
        gpu,
        Icon::ChevronLeft,
        Rect::new(back_r.x + (back_r.w - 16.0) * 0.5, back_r.y + (back_r.h - 16.0) * 0.5, 16.0, 16.0),
        1.7,
        p.ink.with_alpha(a),
    );
    out.hits.push((back_r, Hit::QuickBack));

    gpu.draw_text(title, Rect::new(card.x + 44.0, card.y + 10.0, card.w - 94.0, 28.0), FontFamily::Sans, 13.0, 600, TextAlign::Left, true, true, p.ink.with_alpha(a));

    let ref_r = Rect::new(card.x + card.w - 38.0, card.y + 10.0, 28.0, 28.0);
    if d.hover == Some(&Hit::QuickRefresh) {
        gpu.fill_rounded_rect(ref_r, 7.0, p.hover.with_alpha(a));
    }
    draw_icon(
        gpu,
        Icon::RefreshCw,
        Rect::new(ref_r.x + (ref_r.w - 15.0) * 0.5, ref_r.y + (ref_r.h - 15.0) * 0.5, 15.0, 15.0),
        1.55,
        p.muted.with_alpha(a),
    );
    out.hits.push((ref_r, Hit::QuickRefresh));
    gpu.fill_rect(Rect::new(card.x + 1.0, card.y + 44.0, card.w - 2.0, 1.0), p.sep.with_alpha(a));
}

fn paint_quick_wifi(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    draw_sub_header(gpu, card, "Сети Wi-Fi", d, out);

    let pw_h = if d.wifi_pw_ssid.is_some() { 82.0 } else { 0.0 };
    let list_r = Rect::new(card.x + 8.0, card.y + 50.0, card.w - 16.0, card.h - 94.0 - pw_h);
    if d.wifi_list.is_empty() {
        gpu.draw_text(
            if d.quick_loading { "Поиск сетей…" } else { "Сети не найдены" },
            list_r,
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
    } else {
        out.max_scroll = (d.wifi_list.len() as f32 * 44.0 - list_r.h).max(0.0);
        gpu.push_clip(list_r);
        let mut y = list_r.y - d.scroll_y;
        for net in d.wifi_list {
            let r = Rect::new(list_r.x, y, list_r.w, 40.0);
            if r.y + r.h >= list_r.y && r.y <= list_r.y + list_r.h {
                let hit = if net.connected {
                    Hit::WifiDisconnect
                } else {
                    Hit::WifiConnect(net.ssid.clone())
                };
                if net.connected {
                    gpu.fill_rounded_rect(r, 8.0, p.accent.with_alpha(0.16 * a));
                } else if d.hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(a));
                }
                gpu.draw_text(&net.ssid, Rect::new(r.x + 12.0, r.y + 4.0, r.w - 94.0, 18.0), FontFamily::Sans, 12.0, if net.connected { 600 } else { 500 }, TextAlign::Left, true, true, p.ink.with_alpha(a));
                let sub = if net.connected {
                    "Подключено · нажми чтобы отключить"
                } else if net.secured {
                    "Защищено"
                } else {
                    "Открытая сеть"
                };
                gpu.draw_text(sub, Rect::new(r.x + 12.0, r.y + 21.0, r.w - 94.0, 14.0), FontFamily::Sans, 10.0, 400, TextAlign::Left, true, true, p.muted.with_alpha(a));
                gpu.draw_text(&format!("{}%", net.signal), Rect::new(r.x + r.w - 58.0, r.y, 46.0, r.h), FontFamily::Mono, 11.0, 600, TextAlign::Right, true, false, p.muted.with_alpha(a));
                out.hits.push((r, hit));
            }
            y += 44.0;
        }
        gpu.pop_clip();
    }

    if let Some(ssid) = d.wifi_pw_ssid {
        let box_y = card.y + card.h - 42.0 - pw_h;
        gpu.fill_rect(Rect::new(card.x + 10.0, box_y, card.w - 20.0, 1.0), p.sep.with_alpha(a));
        gpu.draw_text(&format!("Пароль для {ssid}"), Rect::new(card.x + 14.0, box_y + 6.0, card.w - 28.0, 16.0), FontFamily::Sans, 10.5, 600, TextAlign::Left, true, true, p.muted.with_alpha(a));
        let inp = Rect::new(card.x + 14.0, box_y + 26.0, card.w - 108.0, 28.0);
        gpu.fill_rounded_rect(inp, 7.0, p.surface.with_alpha(a));
        gpu.stroke_rounded_rect(inp, 7.0, 1.2, p.accent.with_alpha(a));
        let masked: String = if d.wifi_pw_text.is_empty() {
            "Введите пароль…".into()
        } else {
            "•".repeat(d.wifi_pw_text.chars().count())
        };
        gpu.draw_text(&masked, Rect::new(inp.x + 8.0, inp.y, inp.w - 16.0, inp.h), FontFamily::Sans, 11.5, 400, TextAlign::Left, true, true, (if d.wifi_pw_text.is_empty() { p.faint } else { p.ink }).with_alpha(a));
        out.hits.push((inp, Hit::WifiPasswordInput));

        let ok_btn = Rect::new(inp.x + inp.w + 8.0, box_y + 26.0, 72.0, 28.0);
        gpu.fill_rounded_rect(ok_btn, 7.0, p.accent.with_alpha(a));
        gpu.draw_text("Войти", ok_btn, FontFamily::Sans, 11.0, 600, TextAlign::Center, true, false, p.accent_ink.with_alpha(a));
        out.hits.push((ok_btn, Hit::WifiPasswordSubmit));

        if let Some(err) = d.wifi_error {
            gpu.draw_text(err, Rect::new(card.x + 14.0, box_y + 58.0, card.w - 28.0, 16.0), FontFamily::Sans, 10.0, 500, TextAlign::Left, true, true, p.danger.with_alpha(a));
        }
    }

    draw_footer_link(gpu, card, "Дополнительные параметры Wi-Fi", Hit::OpenSettings("ms-settings:network-wifi"), d, out);
}

fn paint_quick_bt(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    draw_sub_header(gpu, card, "Bluetooth", d, out);

    let list_r = Rect::new(card.x + 8.0, card.y + 50.0, card.w - 16.0, card.h - 94.0);
    if d.bt_list.is_empty() {
        gpu.draw_text(
            if d.quick_loading { "Поиск устройств…" } else { "Нет сопряжённых устройств" },
            list_r,
            FontFamily::Sans,
            12.0,
            400,
            TextAlign::Center,
            true,
            false,
            p.muted.with_alpha(a),
        );
    } else {
        out.max_scroll = (d.bt_list.len() as f32 * 44.0 - list_r.h).max(0.0);
        gpu.push_clip(list_r);
        let mut y = list_r.y - d.scroll_y;
        for dev in d.bt_list {
            let r = Rect::new(list_r.x, y, list_r.w, 40.0);
            if r.y + r.h >= list_r.y && r.y <= list_r.y + list_r.h {
                let hit = Hit::BtToggleDevice(dev.address.clone(), !dev.connected);
                if dev.connected {
                    gpu.fill_rounded_rect(r, 8.0, p.accent.with_alpha(0.16 * a));
                } else if d.hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(a));
                }
                gpu.draw_text(&dev.name, Rect::new(r.x + 12.0, r.y + 4.0, r.w - 86.0, 18.0), FontFamily::Sans, 12.0, if dev.connected { 600 } else { 500 }, TextAlign::Left, true, true, p.ink.with_alpha(a));
                let sub = if dev.connected { "Подключено" } else { "Сопряжено" };
                gpu.draw_text(sub, Rect::new(r.x + 12.0, r.y + 21.0, r.w - 86.0, 14.0), FontFamily::Sans, 10.0, 400, TextAlign::Left, true, true, p.muted.with_alpha(a));
                if let Some(bat) = dev.battery {
                    gpu.draw_text(&format!("{bat}%"), Rect::new(r.x + r.w - 54.0, r.y, 42.0, r.h), FontFamily::Mono, 11.0, 600, TextAlign::Right, true, false, p.ok.with_alpha(a));
                }
                out.hits.push((r, hit));
            }
            y += 44.0;
        }
        gpu.pop_clip();
    }
    draw_footer_link(gpu, card, "Дополнительные параметры Bluetooth", Hit::OpenSettings("ms-settings:bluetooth"), d, out);
}

fn paint_quick_audio(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;
    draw_sub_header(gpu, card, "Устройство вывода", d, out);

    let list_r = Rect::new(card.x + 8.0, card.y + 50.0, card.w - 16.0, card.h - 94.0);
    if d.outputs.is_empty() {
        gpu.draw_text("Устройства не найдены", list_r, FontFamily::Sans, 12.0, 400, TextAlign::Center, true, false, p.muted.with_alpha(a));
    } else {
        out.max_scroll = (d.outputs.len() as f32 * 42.0 - list_r.h).max(0.0);
        gpu.push_clip(list_r);
        let mut y = list_r.y - d.scroll_y;
        for dev in d.outputs {
            let r = Rect::new(list_r.x, y, list_r.w, 38.0);
            if r.y + r.h >= list_r.y && r.y <= list_r.y + list_r.h {
                let hit = Hit::AudioSelect(dev.id.clone());
                if dev.selected {
                    gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(a));
                    gpu.fill_rounded_rect(Rect::new(r.x + 3.0, r.y + 9.0, 3.0, r.h - 18.0), 1.5, p.accent.with_alpha(a));
                } else if d.hover == Some(&hit) {
                    gpu.fill_rounded_rect(r, 8.0, p.hover.with_alpha(0.7 * a));
                }
                gpu.draw_text(&dev.name, Rect::new(r.x + 14.0, r.y, r.w - 24.0, r.h), FontFamily::Sans, 12.0, if dev.selected { 600 } else { 400 }, TextAlign::Left, true, true, p.ink.with_alpha(a));
                out.hits.push((r, hit));
            }
            y += 42.0;
        }
        gpu.pop_clip();
    }
    draw_footer_link(gpu, card, "Дополнительные параметры звука", Hit::OpenSettings("ms-settings:sound"), d, out);
}

// ---------------------------------------------------------------------------
// 9. SENSORS FLYOUT
// ---------------------------------------------------------------------------
pub const SENSORS_W: f32 = 340.0;
pub const SENSORS_H: f32 = 436.0;

fn fmt_bytes(b: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if b as f64 >= GB {
        format!("{:.1} ГБ", b as f64 / GB)
    } else {
        format!("{:.0} МБ", b as f64 / MB)
    }
}

fn fmt_rate(bps: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    if bps as f64 >= MB {
        format!("{:.1} МБ/с", bps as f64 / MB)
    } else if bps as f64 >= KB {
        format!("{:.0} КБ/с", bps as f64 / KB)
    } else {
        format!("{bps} Б/с")
    }
}

fn fmt_history_window(span_secs: u64) -> String {
    let max_min = HISTORY_WINDOW_SECS / 60;
    if span_secs + 15 >= HISTORY_WINDOW_SECS {
        format!("{max_min} мин")
    } else if span_secs >= 60 {
        format!("{} / {max_min} мин", span_secs / 60)
    } else {
        format!("{span_secs} с / {max_min} мин")
    }
}

fn paint_sensors(gpu: &GpuContext, d: &ViewData<'_>, card: Rect, out: &mut LayoutOut) {
    let a = d.anim;
    let p = d.palette;

    // Вкладки.
    let tab_y = card.y + 10.0;
    let tab_w = (card.w - 24.0 - 5.0 * 4.0) / 6.0;
    for (i, tab) in SensorTab::ALL.iter().copied().enumerate() {
        let r = Rect::new(card.x + 12.0 + i as f32 * (tab_w + 4.0), tab_y, tab_w, 24.0);
        let hit = Hit::SensorTabSelect(tab);
        let active = d.sensor_tab == tab;
        if active {
            gpu.fill_rounded_rect(r, 6.0, p.accent.with_alpha(0.22 * a));
        } else if d.hover == Some(&hit) {
            gpu.fill_rounded_rect(r, 6.0, p.hover.with_alpha(a));
        }
        gpu.draw_text(
            tab.label(),
            r,
            FontFamily::Sans,
            10.5,
            if active { 700 } else { 500 },
            TextAlign::Center,
            true,
            false,
            (if active { p.accent } else { p.muted }).with_alpha(a),
        );
        out.hits.push((r, hit));
    }

    let Some(st) = d.stats else {
        gpu.draw_text("Сбор данных…", card, FontFamily::Sans, 12.0, 400, TextAlign::Center, true, false, p.muted.with_alpha(a));
        draw_footer_link(gpu, card, "Открыть мониторинг датчиков", Hit::OpenMainTab("sensors"), d, out);
        return;
    };

    let ram_pct = if st.mem_total > 0 {
        (st.mem_used as f32 / st.mem_total as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let gpu_pct = st.gpu_load.unwrap_or(0.0);

    // Заголовок + спарклайн.
    let (title, main_val, sub_val, hist, fixed_max, color) = match d.sensor_tab {
        SensorTab::All | SensorTab::Cpu => (
            if st.cpu_name.is_empty() { "Процессор" } else { &st.cpu_name },
            format!("{}%", st.cpu.round() as i32),
            format!(
                "{}{}",
                st.cpu_temp.map(|t| format!("{}°C", t.round() as i32)).unwrap_or_default(),
                st.cpu_watts.map(|w| format!(" · {} Вт", w.round() as i32)).unwrap_or_default(),
            ),
            d.sensor_hist.cpu.as_slice(),
            Some(100.0),
            Color::hex(0x60a5fa),
        ),
        SensorTab::Ram => (
            "Оперативная память",
            format!("{}%", ram_pct.round() as i32),
            format!("{} / {}", fmt_bytes(st.mem_used), fmt_bytes(st.mem_total)),
            d.sensor_hist.ram.as_slice(),
            Some(100.0),
            Color::hex(0xa78bfa),
        ),
        SensorTab::Gpu => (
            if st.gpu_name.is_empty() { "Видеокарта" } else { &st.gpu_name },
            format!("{}%", gpu_pct.round() as i32),
            format!(
                "{}{}",
                st.gpu_temp.map(|t| format!("{}°C", t.round() as i32)).unwrap_or_default(),
                if st.gpu_mem_total > 0 {
                    format!(" · {}/{}", fmt_bytes(st.gpu_mem_used), fmt_bytes(st.gpu_mem_total))
                } else {
                    String::new()
                },
            ),
            d.sensor_hist.gpu.as_slice(),
            Some(100.0),
            Color::hex(0x34d399),
        ),
        SensorTab::Disk => {
            let max_load = st.disks.iter().map(|dk| dk.load).fold(0.0f32, f32::max);
            let rw: u64 = st.disks.iter().map(|dk| dk.read_bps + dk.write_bps).sum();
            (
                "Накопители",
                format!("{}%", max_load.round() as i32),
                fmt_rate(rw),
                d.sensor_hist.disk.as_slice(),
                Some(100.0),
                Color::hex(0xfbbf24),
            )
        }
        SensorTab::Net => (
            if st.net_name.is_empty() { "Сеть" } else { &st.net_name },
            fmt_rate(st.net_rx_bps + st.net_tx_bps),
            format!("↓ {} · ↑ {}", fmt_rate(st.net_rx_bps), fmt_rate(st.net_tx_bps)),
            d.sensor_hist.net_bps.as_slice(),
            None,
            Color::hex(0x38bdf8),
        ),
    };

    gpu.draw_text(title, Rect::new(card.x + 14.0, card.y + 44.0, card.w - 28.0, 16.0), FontFamily::Sans, 11.5, 600, TextAlign::Left, true, true, p.muted.with_alpha(a));
    gpu.draw_text(&main_val, Rect::new(card.x + 14.0, card.y + 62.0, 130.0, 32.0), FontFamily::Mono, 24.0, 700, TextAlign::Left, true, false, p.ink.with_alpha(a));
    gpu.draw_text(&sub_val, Rect::new(card.x + 136.0, card.y + 68.0, card.w - 150.0, 22.0), FontFamily::Mono, 11.0, 500, TextAlign::Right, true, true, p.muted.with_alpha(a));

    // График истории (15 минут).
    let chart = Rect::new(card.x + 14.0, card.y + 100.0, card.w - 28.0, 54.0);
    gpu.fill_rounded_rect(chart, 8.0, p.surface.with_alpha(a));
    gpu.stroke_rounded_rect(chart, 8.0, 1.0, p.border.with_alpha(a));
    gpu.fill_rect(
        Rect::new(chart.x + 6.0, chart.y + chart.h * 0.5, chart.w - 12.0, 1.0),
        p.sep.with_alpha(0.45 * a),
    );
    if !hist.is_empty() {
        let peak = fixed_max.unwrap_or_else(|| {
            hist.iter()
                .copied()
                .fold(1.0f32, |acc, v| if v.is_finite() { acc.max(v) } else { acc })
        });
        let span = peak.max(0.001);
        let plot_left = chart.x + 6.0;
        let plot_right = chart.x + chart.w - 6.0;
        let plot_w = (plot_right - plot_left).max(1.0);
        let plot_bottom = chart.y + chart.h - 5.0;
        let plot_h = (chart.h - 14.0).max(2.0);
        let pts: Vec<_> = if hist.len() == 1 {
            let v = if hist[0].is_finite() { hist[0].max(0.0) } else { 0.0 };
            let y = plot_bottom - (v / span).clamp(0.0, 1.0) * plot_h;
            vec![pt(plot_left, y), pt(plot_right, y)]
        } else {
            let denom = (hist.len() - 1) as f32;
            hist.iter()
                .enumerate()
                .map(|(i, &raw)| {
                    let v = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
                    let x = plot_left + (i as f32 / denom) * plot_w;
                    let y = plot_bottom - (v / span).clamp(0.0, 1.0) * plot_h;
                    pt(x, y)
                })
                .collect()
        };
        let mut area = Vec::with_capacity(pts.len() + 2);
        area.extend_from_slice(&pts);
        area.push(pt(plot_right, plot_bottom));
        area.push(pt(plot_left, plot_bottom));
        gpu.fill_polygon(&area, color.with_alpha(0.15 * a));
        gpu.draw_polyline(&pts, 1.7, false, color.with_alpha(a));
        if let Some(last) = pts.last() {
            gpu.fill_circle(last.X, last.Y, 2.4, color.with_alpha(a));
        }
    }
    let window_label = fmt_history_window(d.sensor_hist.span_secs);
    gpu.draw_text(
        &window_label,
        Rect::new(chart.x + chart.w - 86.0, chart.y + 3.0, 80.0, 12.0),
        FontFamily::Mono,
        8.8,
        500,
        TextAlign::Right,
        true,
        false,
        p.faint.with_alpha(0.85 * a),
    );

    // Мини-плитки 4 метрик.
    let tiles_y = chart.y + chart.h + 10.0;
    let tw = (card.w - 28.0 - 18.0) / 4.0;
    let summary = [
        ("CPU", format!("{}%", st.cpu.round() as i32)),
        ("ОЗУ", format!("{}%", ram_pct.round() as i32)),
        ("GPU", format!("{}%", gpu_pct.round() as i32)),
        ("Сеть", fmt_rate(st.net_rx_bps + st.net_tx_bps)),
    ];
    for (i, (k, v)) in summary.iter().enumerate() {
        let r = Rect::new(card.x + 14.0 + i as f32 * (tw + 6.0), tiles_y, tw, 38.0);
        gpu.fill_rounded_rect(r, 7.0, p.surface.with_alpha(a));
        gpu.draw_text(k, Rect::new(r.x + 4.0, r.y + 4.0, r.w - 8.0, 13.0), FontFamily::Sans, 9.5, 600, TextAlign::Center, true, false, p.muted.with_alpha(a));
        gpu.draw_text(v, Rect::new(r.x + 4.0, r.y + 18.0, r.w - 8.0, 16.0), FontFamily::Mono, 10.5, 700, TextAlign::Center, true, true, p.ink.with_alpha(a));
    }

    // Топ приложений.
    let top_y = tiles_y + 48.0;
    let (top_title, rows): (&str, Vec<(String, String, f32)>) = match d.sensor_tab {
        SensorTab::Ram => (
            "Топ по ОЗУ",
            st.ram_top
                .iter()
                .filter(|r| r.memory > 0)
                .take(5)
                .map(|r| {
                    let pct = if st.mem_total > 0 {
                        (r.memory as f32 / st.mem_total as f32 * 100.0).min(100.0)
                    } else {
                        0.0
                    };
                    (r.name.clone(), fmt_bytes(r.memory), pct)
                })
                .collect(),
        ),
        SensorTab::Gpu => (
            "Топ по GPU",
            st.gpu_top
                .iter()
                .filter(|r| r.gpu >= 1.0 || r.gpu_mem > 0)
                .take(5)
                .map(|r| (r.name.clone(), format!("{}%", r.gpu.round() as i32), r.gpu.min(100.0)))
                .collect(),
        ),
        SensorTab::Disk => (
            "Топ по диску",
            st.disk_top
                .iter()
                .filter(|r| r.disk_bps > 0)
                .take(5)
                .map(|r| (r.name.clone(), fmt_rate(r.disk_bps), 40.0))
                .collect(),
        ),
        _ => (
            "Топ по CPU",
            st.cpu_top
                .iter()
                .filter(|r| r.cpu >= 0.5)
                .take(5)
                .map(|r| (r.name.clone(), format!("{}%", r.cpu.round() as i32), r.cpu.min(100.0)))
                .collect(),
        ),
    };

    gpu.draw_text(top_title, Rect::new(card.x + 14.0, top_y, card.w - 28.0, 16.0), FontFamily::Sans, 10.5, 600, TextAlign::Left, true, false, p.muted.with_alpha(a));
    let mut y = top_y + 20.0;
    for (name, val, pct) in rows {
        let r = Rect::new(card.x + 12.0, y, card.w - 24.0, 26.0);
        gpu.fill_rounded_rect(r, 6.0, p.surface.with_alpha(0.55 * a));
        let bar_w = (r.w * (pct / 100.0)).max(2.0);
        gpu.fill_rounded_rect(Rect::new(r.x, r.y + r.h - 2.5, bar_w, 2.5), 1.2, color.with_alpha(0.7 * a));
        gpu.draw_text(&name, Rect::new(r.x + 8.0, r.y, r.w - 92.0, r.h - 2.0), FontFamily::Sans, 11.5, 500, TextAlign::Left, true, true, p.ink.with_alpha(a));
        gpu.draw_text(&val, Rect::new(r.x + r.w - 86.0, r.y, 58.0, r.h - 2.0), FontFamily::Mono, 11.0, 600, TextAlign::Right, true, true, p.muted.with_alpha(a));
        if name != "Lumen" && name != "Рабочий стол" {
            let kill_r = Rect::new(r.x + r.w - 24.0, r.y + 3.0, 20.0, 20.0);
            let hit = Hit::KillProgram(name);
            if d.hover == Some(&hit) {
                gpu.fill_rounded_rect(kill_r, 5.0, p.danger.with_alpha(0.22 * a));
            }
            gpu.draw_text("×", kill_r, FontFamily::Sans, 12.0, 600, TextAlign::Center, true, false, p.muted.with_alpha(a));
            out.hits.push((kill_r, hit));
        }
        y += 30.0;
    }

    draw_footer_link(gpu, card, "Открыть мониторинг датчиков", Hit::OpenMainTab("sensors"), d, out);
}

fn draw_small_glyph(gpu: &GpuContext, r: Rect, kind: &str, color: Color) {
    let icon = match kind {
        "wifi" => Icon::Wifi,
        "bt" => Icon::Bluetooth,
        "moon" => Icon::Moon,
        "vol" => Icon::Volume2,
        "vol_mute" => Icon::VolumeX,
        "close" => Icon::X,
        "min" => Icon::Minus,
        "max" | "restore" => Icon::Square,
        "pin" => Icon::Pin,
        "unpin" => Icon::PinOff,
        "shield" => Icon::Shield,
        "folder" => Icon::Folder,
        _ => Icon::Play,
    };
    draw_icon(gpu, icon, r, 1.6, color);
}
