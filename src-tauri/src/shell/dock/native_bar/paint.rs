use crate::core::models::DockPrefs;
use crate::features::prayer::PrayerStatus;
use crate::features::ups::UpsStatus;
use crate::features::weather::WeatherStatus;
use crate::shell::dock::modules::{parse_layout, ParsedPlacement};
use crate::shell::dock::sensors_model::{select_metrics, SensorsBundle};
use crate::shell::dock::{DockSnapshot, DockTray};
use crate::shell::native_ui::gpu::{FontFamily, GpuContext, TextAlign};
use crate::shell::native_ui::icons::{draw_icon, Icon};
use crate::shell::native_ui::theme::{Color, DockPalette, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarRole {
    Apps,
    Tools,
    Sensors,
}

impl BarRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apps => "dock",
            Self::Tools => "dock-tools",
            Self::Sensors => "dock-sensors",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockHit {
    Start,
    Search,
    App(usize),
    TrayChevron,
    TrayIcon(String),
    Mic,
    Weather,
    Prayer,
    Ups,
    Quick,
    Lang,
    Clock,
    Sensor(&'static str),
}

#[derive(Clone, Debug)]
pub struct ToolbarConfig {
    pub show_start: bool,
    pub show_search: bool,
    pub tools_order: Vec<String>,
    pub tools_gap: f32,
    pub sensors_enabled_block: bool,
    pub sensors_width: f32,
    pub sensors_gap: f32,
    pub sensors_metrics: Vec<String>,
    pub sensors_sparklines: bool,
    pub sensors_subline: bool,
    pub clock_date: bool,
    pub clock_hour24: bool,
    pub clock_seconds: bool,
    pub prayer_show_icon: bool,
    pub prayer_show_name: bool,
    pub prayer_show_remaining: bool,
}

impl ToolbarConfig {
    pub fn from_prefs(prefs: &DockPrefs, shell_layout: Option<&serde_json::Value>) -> Self {
        let mut cfg = Self {
            show_start: prefs.start,
            show_search: prefs.search,
            tools_order: vec![
                "tray".into(),
                "lang".into(),
                "quick".into(),
                "mic".into(),
                "ups".into(),
                "prayer".into(),
                "weather".into(),
                "clock".into(),
            ],
            tools_gap: 10.0,
            sensors_enabled_block: prefs.sensors,
            sensors_width: 410.0,
            sensors_gap: 10.0,
            sensors_metrics: vec!["cpu".into(), "ram".into(), "net".into(), "gpu".into()],
            sensors_sparklines: true,
            sensors_subline: true,
            clock_date: prefs.date,
            clock_hour24: prefs.hour24,
            clock_seconds: prefs.seconds,
            prayer_show_icon: true,
            prayer_show_name: false,
            prayer_show_remaining: true,
        };

        let Some(layout) = parse_layout(&shell_layout.cloned()) else {
            return cfg;
        };

        if let Some(tp) = &layout.tools_panel {
            if let crate::shell::dock::modules::ParsedAnchor::Relative { gap, .. } = &tp.anchor {
                cfg.tools_gap = (*gap as f32).clamp(2.0, 32.0);
            }
        }

        let mut tools_inline: Vec<(i32, String)> = Vec::new();
        let mut saw_start = false;
        let mut saw_search = false;
        let mut saw_sensors_toolbar = false;

        for b in &layout.blocks {
            if b.when_visible != "toolbar" {
                continue;
            }
            match b.kind.as_str() {
                "start-btn" => {
                    saw_start = true;
                    cfg.show_start = b.enabled;
                }
                "search-btn" => {
                    saw_search = true;
                    cfg.show_search = b.enabled;
                }
                "sensors" => {
                    saw_sensors_toolbar = true;
                    cfg.sensors_enabled_block = b.enabled;
                    if let ParsedPlacement::Standalone { width, anchor, .. } = &b.placement {
                        cfg.sensors_width = (*width as f32).clamp(180.0, 720.0);
                        if let crate::shell::dock::modules::ParsedAnchor::Relative { gap, .. } = anchor {
                            cfg.sensors_gap = (*gap as f32).clamp(2.0, 32.0);
                        }
                    }
                    if let Some(arr) = b.settings.get("metrics").and_then(|v| v.as_array()) {
                        let list: Vec<String> = arr
                            .iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect();
                        if !list.is_empty() {
                            cfg.sensors_metrics = list;
                        }
                    }
                    if let Some(v) = b.settings.get("showSparklines").and_then(|v| v.as_bool()) {
                        cfg.sensors_sparklines = v;
                    }
                    if let Some(v) = b.settings.get("showSubline").and_then(|v| v.as_bool()) {
                        cfg.sensors_subline = v;
                    }
                }
                _ => {}
            }

            if b.enabled {
                if let ParsedPlacement::Inline { container, order } = &b.placement {
                    if container == "tools" {
                        tools_inline.push((*order, b.kind.clone()));
                        if b.kind == "clock" {
                            if let Some(v) = b.settings.get("date").and_then(|v| v.as_bool()) {
                                cfg.clock_date = v;
                            }
                            if let Some(v) = b.settings.get("hour24").and_then(|v| v.as_bool()) {
                                cfg.clock_hour24 = v;
                            }
                            if let Some(v) = b.settings.get("seconds").and_then(|v| v.as_bool()) {
                                cfg.clock_seconds = v;
                            }
                        } else if b.kind == "prayer" {
                            if let Some(v) = b.settings.get("showIcon").and_then(|v| v.as_bool()) {
                                cfg.prayer_show_icon = v;
                            }
                            if let Some(v) = b.settings.get("showName").and_then(|v| v.as_bool()) {
                                cfg.prayer_show_name = v;
                            }
                            if let Some(v) = b.settings.get("showRemaining").and_then(|v| v.as_bool()) {
                                cfg.prayer_show_remaining = v;
                            }
                        }
                    }
                }
            }
        }

        if !saw_start {
            cfg.show_start = prefs.start;
        }
        if !saw_search {
            cfg.show_search = prefs.search;
        }
        if !saw_sensors_toolbar {
            cfg.sensors_enabled_block = prefs.sensors;
        }
        if !tools_inline.is_empty() {
            tools_inline.sort_by_key(|(ord, _)| *ord);
            cfg.tools_order = tools_inline.into_iter().map(|(_, k)| k).collect();
        }
        cfg
    }
}

pub struct BarPaintOut {
    pub hits: Vec<(Rect, DockHit)>,
}

pub struct BarRenderState<'a> {
    pub role: BarRole,
    pub w_dip: f32,
    pub h_dip: f32,
    pub prefs: &'a DockPrefs,
    pub cfg: &'a ToolbarConfig,
    pub palette: DockPalette,
    pub snap: &'a DockSnapshot,
    pub sensors: &'a SensorsBundle,
    pub weather: Option<&'a WeatherStatus>,
    pub prayer: Option<&'a PrayerStatus>,
    pub ups: Option<&'a UpsStatus>,
    pub weather_enabled: bool,
    pub prayer_enabled: bool,
    pub ups_enabled: bool,
    pub start_open: bool,
    pub active_flyout: Option<&'a str>,
    pub hover: Option<&'a DockHit>,
    pub time_str: &'a str,
    pub date_str: &'a str,
}

fn prayer_text(pr: &PrayerStatus, cfg: &ToolbarConfig) -> String {
    let time_part = if cfg.prayer_show_remaining && pr.remaining_seconds > 0 {
        let h = pr.remaining_seconds / 3600;
        let m = (pr.remaining_seconds % 3600) / 60;
        if h > 0 {
            format!("{h}ч {m:02}м")
        } else {
            format!("{m}м")
        }
    } else {
        pr.next_time.clone()
    };
    if cfg.prayer_show_name {
        if let Some(name) = pr.next_prayer {
            return format!("{} {time_part}", name.label());
        }
    }
    time_part
}

/// Вычисляет нужную логическую ширину островка (DIP).
#[allow(clippy::too_many_arguments)]
pub fn measure_bar_width(
    role: BarRole,
    prefs: &DockPrefs,
    cfg: &ToolbarConfig,
    snap: &DockSnapshot,
    sensors: &SensorsBundle,
    weather: Option<&WeatherStatus>,
    prayer: Option<&PrayerStatus>,
    ups: Option<&UpsStatus>,
    weather_enabled: bool,
    prayer_enabled: bool,
    ups_enabled: bool,
) -> f32 {
    let h = (prefs.height as f32).clamp(36.0, 68.0);
    let pad = 8.0;
    let gap = (prefs.gap as f32).clamp(2.0, 12.0);
    let btn = (h - 10.0).clamp(28.0, 52.0);

    match role {
        BarRole::Apps => {
            let mut w = pad * 2.0;
            let mut items = 0usize;
            if cfg.show_start {
                w += btn;
                items += 1;
            }
            if cfg.show_search {
                if items > 0 {
                    w += gap;
                }
                w += btn;
                items += 1;
            }
            if !snap.apps.is_empty() {
                if items > 0 {
                    w += gap + 7.0;
                }
                w += snap.apps.len() as f32 * btn + snap.apps.len().saturating_sub(1) as f32 * gap;
            }
            w.clamp(56.0, 1400.0)
        }
        BarRole::Tools => {
            let mut w = pad * 2.0;
            let visible_tray = visible_tray_icons(prefs, snap).len();
            let has_hidden = snap.tray.iter().any(|t| t.hidden);

            for kind in &cfg.tools_order {
                match kind.as_str() {
                    "tray" if prefs.tray => {
                        if has_hidden {
                            w += 24.0 + 4.0;
                        }
                        if visible_tray > 0 {
                            w += visible_tray as f32 * 26.0
                                + visible_tray.saturating_sub(1) as f32 * 2.0
                                + 4.0;
                        }
                    }
                    "mic" if snap.mic_available => w += 28.0 + 4.0,
                    "weather" if weather_enabled && weather.is_some() => w += 52.0 + 4.0,
                    "prayer"
                        if prayer_enabled
                            && prayer.is_some_and(|pr| pr.next_prayer.is_some()) =>
                    {
                        let pr = prayer.unwrap();
                        let txt = prayer_text(pr, cfg);
                        let icon_w = if cfg.prayer_show_icon { 16.0 } else { 0.0 };
                        w += (14.0 + icon_w + txt.chars().count() as f32 * 6.5).clamp(48.0, 118.0)
                            + 4.0;
                    }
                    "ups" if ups_enabled && prefs.ups && ups.is_some() => w += 48.0 + 4.0,
                    "quick" if prefs.network || prefs.volume => w += 50.0 + 4.0,
                    "lang" if prefs.lang => w += 34.0 + 4.0,
                    "clock" => {
                        let cw = if cfg.clock_date {
                            74.0
                        } else if cfg.clock_seconds {
                            66.0
                        } else {
                            52.0
                        };
                        w += cw;
                    }
                    _ => {}
                }
            }
            w.clamp(110.0, 760.0)
        }
        BarRole::Sensors => {
            let count = select_metrics(&sensors.metrics, &cfg.sensors_metrics).len().max(1);
            let min_w = count as f32 * 94.0 + 16.0;
            cfg.sensors_width.max(min_w).clamp(180.0, 720.0)
        }
    }
}

pub fn visible_tray_icons<'a>(prefs: &DockPrefs, snap: &'a DockSnapshot) -> Vec<&'a DockTray> {
    snap.tray
        .iter()
        .filter(|t| prefs.tray_hidden || !t.hidden)
        .take(12)
        .collect()
}

pub fn paint_bar(gpu: &GpuContext, s: &BarRenderState<'_>) -> BarPaintOut {
    let mut out = BarPaintOut {
        hits: Vec::with_capacity(32),
    };
    let p = s.palette;
    let bar = Rect::new(0.0, 0.0, s.w_dip, s.h_dip);
    let r = if s.prefs.is_notch() {
        (s.prefs.radius as f32).clamp(8.0, 18.0)
    } else {
        (s.prefs.radius as f32).clamp(6.0, s.h_dip * 0.5)
    };

    gpu.fill_rounded_rect(bar, r, p.bg);
    gpu.stroke_rounded_rect(
        Rect::new(0.5, 0.5, s.w_dip - 1.0, s.h_dip - 1.0),
        r,
        1.0,
        p.border,
    );

    match s.role {
        BarRole::Apps => paint_apps(gpu, s, &mut out),
        BarRole::Tools => paint_tools(gpu, s, &mut out),
        BarRole::Sensors => paint_sensors(gpu, s, &mut out),
    }

    out
}

fn paint_apps(gpu: &GpuContext, s: &BarRenderState<'_>, out: &mut BarPaintOut) {
    let p = s.palette;
    let pad = 8.0;
    let gap = (s.prefs.gap as f32).clamp(2.0, 12.0);
    let btn = (s.h_dip - 10.0).clamp(28.0, 52.0);
    let icon_sz = (s.prefs.icon as f32).clamp(16.0, (btn - 8.0).max(16.0));
    let by = (s.h_dip - btn) * 0.5;
    let mut x = pad;
    let mut has_prev = false;

    if s.cfg.show_start {
        let r = Rect::new(x, by, btn, btn);
        let hovered = s.hover == Some(&DockHit::Start);
        if s.start_open {
            gpu.fill_rounded_rect(r, 8.0, p.accent.with_alpha(0.22));
        } else if hovered {
            gpu.fill_rounded_rect(r, 8.0, p.hover);
        }
        draw_start_glyph(gpu, r, if s.start_open { p.accent } else { p.ink });
        out.hits.push((r, DockHit::Start));
        x += btn;
        has_prev = true;
    }

    if s.cfg.show_search {
        if has_prev {
            x += gap;
        }
        let r = Rect::new(x, by, btn, btn);
        if s.hover == Some(&DockHit::Search) {
            gpu.fill_rounded_rect(r, 8.0, p.hover);
        }
        draw_icon(gpu, Icon::Search, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), 1.6, p.ink);
        out.hits.push((r, DockHit::Search));
        x += btn;
        has_prev = true;
    }

    if !s.snap.apps.is_empty() && has_prev {
        x += gap;
        gpu.fill_rect(Rect::new(x + 2.0, by + 6.0, 1.0, btn - 12.0), p.sep);
        x += 7.0;
    }

    for (idx, app) in s.snap.apps.iter().enumerate() {
        let r = Rect::new(x, by, btn, btn);
        let hit = DockHit::App(idx);
        let hovered = s.hover == Some(&hit);
        let running = !app.hwnd.is_empty() && !app.hwnd.starts_with("pin:");
        if app.active {
            gpu.fill_rounded_rect(r, 8.0, p.hover_strong);
        } else if hovered {
            gpu.fill_rounded_rect(r, 8.0, p.hover);
        }

        let ix = r.x + (r.w - icon_sz) * 0.5;
        let iy = r.y + (r.h - icon_sz) * 0.5 - if running { 1.5 } else { 0.0 };
        let ic = Rect::new(ix, iy, icon_sz, icon_sz);
        if !app.icon.is_empty() {
            let _ = gpu.draw_data_url_icon(&app.icon, ic);
        } else {
            gpu.fill_rounded_rect(ic, 5.0, p.surface);
            let ch = app.title.chars().next().unwrap_or('•').to_uppercase().to_string();
            gpu.draw_text(&ch, ic, FontFamily::Sans, 11.0, 600, TextAlign::Center, true, false, p.ink);
        }

        if running {
            let pill_w = if app.active {
                14.0
            } else if app.windows.len() > 1 {
                8.0
            } else {
                5.0
            };
            let pill_col = if app.active { p.accent } else { p.muted };
            gpu.fill_rounded_rect(
                Rect::new(r.x + (r.w - pill_w) * 0.5, r.y + r.h - 3.5, pill_w, 2.5),
                1.25,
                pill_col,
            );
        }

        out.hits.push((r, hit));
        x += btn + gap;
    }
}

fn paint_tools(gpu: &GpuContext, s: &BarRenderState<'_>, out: &mut BarPaintOut) {
    let p = s.palette;
    let h = s.h_dip;
    let bh = (h - 10.0).clamp(26.0, 44.0);
    let by = (h - bh) * 0.5;
    let mut x = 8.0;

    let visible_tray = visible_tray_icons(s.prefs, s.snap);
    let has_hidden = s.snap.tray.iter().any(|t| t.hidden);

    for kind in &s.cfg.tools_order {
        match kind.as_str() {
            "tray" if s.prefs.tray => {
                if has_hidden {
                    let r = Rect::new(x, by, 24.0, bh);
                    let active = s.active_flyout == Some("tray");
                    if active || s.hover == Some(&DockHit::TrayChevron) {
                        gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                    }
                    draw_icon(
                        gpu,
                        if active { Icon::ChevronDown } else { Icon::ChevronUp },
                        Rect::new(r.x + (r.w - 14.0) * 0.5, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0),
                        1.6,
                        p.muted,
                    );
                    out.hits.push((r, DockHit::TrayChevron));
                    x += 28.0;
                }
                for icon in &visible_tray {
                    let r = Rect::new(x, by, 26.0, bh);
                    let hit = DockHit::TrayIcon(icon.id.clone());
                    if s.hover == Some(&hit) {
                        gpu.fill_rounded_rect(r, 7.0, p.hover);
                    }
                    let ic = Rect::new(r.x + 5.0, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0);
                    if !icon.icon.is_empty() {
                        let _ = gpu.draw_data_url_icon(&icon.icon, ic);
                    } else {
                        gpu.fill_circle(r.x + 13.0, r.y + r.h * 0.5, 3.5, p.muted);
                    }
                    out.hits.push((r, hit));
                    x += 28.0;
                }
                if !visible_tray.is_empty() {
                    x += 2.0;
                }
            }
            "lang" if s.prefs.lang => {
                let r = Rect::new(x, by, 34.0, bh);
                let active = s.active_flyout == Some("lang");
                if active || s.hover == Some(&DockHit::Lang) {
                    gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                }
                let code = if s.snap.lang.is_empty() { "EN" } else { &s.snap.lang };
                gpu.draw_text(code, r, FontFamily::Mono, 11.0, 600, TextAlign::Center, true, false, p.ink);
                out.hits.push((r, DockHit::Lang));
                x += 38.0;
            }
            "quick" if s.prefs.network || s.prefs.volume => {
                let r = Rect::new(x, by, 50.0, bh);
                let active = s.active_flyout == Some("quick");
                if active || s.hover == Some(&DockHit::Quick) {
                    gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                }
                let net_r = Rect::new(r.x + 5.0, r.y + (r.h - 16.0) * 0.5, 18.0, 16.0);
                let vol_r = Rect::new(r.x + 27.0, r.y + (r.h - 16.0) * 0.5, 18.0, 16.0);
                draw_net_icon(gpu, net_r, s.snap.online, if s.snap.online { p.ink } else { p.muted });
                draw_vol_icon(gpu, vol_r, s.snap.muted || s.snap.volume == 0, p.ink);
                out.hits.push((r, DockHit::Quick));
                x += 54.0;
            }
            "mic" if s.snap.mic_available => {
                let r = Rect::new(x, by, 28.0, bh);
                if s.snap.mic_muted {
                    gpu.fill_rounded_rect(r, 7.0, p.danger.with_alpha(0.18));
                } else if s.hover == Some(&DockHit::Mic) {
                    gpu.fill_rounded_rect(r, 7.0, p.hover);
                }
                draw_mic_icon(gpu, r, s.snap.mic_muted, if s.snap.mic_muted { p.danger } else { p.ink });
                out.hits.push((r, DockHit::Mic));
                x += 32.0;
            }
            "ups" if s.ups_enabled && s.prefs.ups => {
                if let Some(u) = s.ups {
                    let r = Rect::new(x, by, 48.0, bh);
                    let active = s.active_flyout == Some("ups");
                    if active || s.hover == Some(&DockHit::Ups) {
                        gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                    }
                    let fg = if u.low_battery { p.danger } else if u.on_battery { p.warn } else { p.ok };
                    gpu.draw_text(&format!("{}%", u.charge), r, FontFamily::Mono, 11.0, 600, TextAlign::Center, true, false, fg);
                    out.hits.push((r, DockHit::Ups));
                    x += 52.0;
                }
            }
            "prayer" if s.prayer_enabled => {
                if let Some(pr) = s.prayer.filter(|pr| pr.next_prayer.is_some()) {
                    let txt = prayer_text(pr, s.cfg);
                    let icon_w = if s.cfg.prayer_show_icon { 16.0 } else { 0.0 };
                    let w = (14.0 + icon_w + txt.chars().count() as f32 * 6.5).clamp(48.0, 118.0);
                    let r = Rect::new(x, by, w, bh);
                    let active = s.active_flyout == Some("prayer");
                    if active || s.hover == Some(&DockHit::Prayer) {
                        gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                    }
                    if s.cfg.prayer_show_icon {
                        draw_crescent_icon(gpu, Rect::new(r.x + 6.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0), p.muted);
                    }
                    let tx = r.x + if s.cfg.prayer_show_icon { 21.0 } else { 6.0 };
                    gpu.draw_text(
                        &txt,
                        Rect::new(tx, r.y, (r.right() - tx - 4.0).max(16.0), r.h),
                        FontFamily::Mono,
                        10.8,
                        600,
                        TextAlign::Left,
                        true,
                        true,
                        p.ink,
                    );
                    out.hits.push((r, DockHit::Prayer));
                    x += w + 4.0;
                }
            }
            "weather" if s.weather_enabled => {
                if let Some(wt) = s.weather {
                    let r = Rect::new(x, by, 52.0, bh);
                    let active = s.active_flyout == Some("weather");
                    if active || s.hover == Some(&DockHit::Weather) {
                        gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
                    }
                    let temp = if wt.unit == "f" {
                        wt.current.temp * 9.0 / 5.0 + 32.0
                    } else {
                        wt.current.temp
                    };
                    gpu.draw_text(&format!("{}°", temp.round() as i32), r, FontFamily::Mono, 11.5, 600, TextAlign::Center, true, false, p.ink);
                    out.hits.push((r, DockHit::Weather));
                    x += 56.0;
                }
            }
            "clock" => {
                let clock_w = (s.w_dip - x - 8.0).max(48.0);
                let clock_r = Rect::new(x, by, clock_w, bh);
                let cal_active = s.active_flyout == Some("calendar");
                if cal_active || s.hover == Some(&DockHit::Clock) {
                    gpu.fill_rounded_rect(clock_r, 7.0, if cal_active { p.hover_strong } else { p.hover });
                }
                if s.cfg.clock_date {
                    gpu.draw_text(
                        s.time_str,
                        Rect::new(clock_r.x, clock_r.y + 3.0, clock_r.w, bh * 0.48),
                        FontFamily::Mono,
                        11.5,
                        600,
                        TextAlign::Center,
                        true,
                        false,
                        p.ink,
                    );
                    gpu.draw_text(
                        s.date_str,
                        Rect::new(clock_r.x, clock_r.y + bh * 0.50, clock_r.w, bh * 0.44),
                        FontFamily::Mono,
                        9.5,
                        500,
                        TextAlign::Center,
                        true,
                        false,
                        p.muted,
                    );
                } else {
                    gpu.draw_text(s.time_str, clock_r, FontFamily::Mono, 12.5, 600, TextAlign::Center, true, false, p.ink);
                }
                out.hits.push((clock_r, DockHit::Clock));
                x += clock_w;
            }
            _ => {}
        }
    }
}

fn paint_sensors(gpu: &GpuContext, s: &BarRenderState<'_>, out: &mut BarPaintOut) {
    let p = s.palette;
    let metrics = select_metrics(&s.sensors.metrics, &s.cfg.sensors_metrics);
    if metrics.is_empty() {
        return;
    }

    let pad = 6.0;
    let cell_w = (s.w_dip - pad * 2.0) / metrics.len() as f32;
    let cell_h = (s.h_dip - 8.0).clamp(28.0, 56.0);
    let cy = (s.h_dip - cell_h) * 0.5;

    for (idx, m) in metrics.iter().enumerate() {
        let cx = pad + idx as f32 * cell_w;
        if idx > 0 {
            gpu.fill_rect(Rect::new(cx, cy + 6.0, 1.0, cell_h - 12.0), p.sep);
        }
        let r = Rect::new(cx + 2.0, cy, (cell_w - 4.0).max(20.0), cell_h);
        let fly_kind: &'static str = match m.id {
            "cpu" => "sensors:cpu",
            "ram" => "sensors:ram",
            "disk" => "sensors:disk",
            "net" => "sensors:net",
            "gpu" => "sensors:gpu",
            _ => "sensors",
        };
        let hit = DockHit::Sensor(fly_kind);
        let active = s.active_flyout == Some(fly_kind);
        if active || s.hover == Some(&hit) {
            gpu.fill_rounded_rect(r, 7.0, if active { p.hover_strong } else { p.hover });
        }

        // Живой спарклайн на фоне ячейки.
        if s.cfg.sensors_sparklines {
            if let Some(pts) = s.sensors.history.get(m.id) {
                gpu.push_clip(r);
                gpu.draw_sparkline(
                    Rect::new(r.x + 2.0, r.y + 8.0, r.w - 4.0, r.h - 10.0),
                    pts,
                    m.graph_max,
                    m.accent,
                    0.9,
                );
                gpu.pop_clip();
            }
        }

        // Верхняя строка: цветная точка + лейбл.
        gpu.fill_circle(r.x + 9.0, r.y + 6.5, 2.5, m.accent);
        gpu.draw_text(
            m.label,
            Rect::new(r.x + 15.0, r.y, r.w - 18.0, 13.0),
            FontFamily::Sans,
            9.2,
            600,
            TextAlign::Left,
            true,
            true,
            p.muted,
        );

        // Средняя строка: основное значение + единица.
        let val_str = if m.unit.is_empty() {
            m.primary.clone()
        } else if m.unit == "%" {
            format!("{}%", m.primary)
        } else {
            format!("{} {}", m.primary, m.unit)
        };
        gpu.draw_text(
            &val_str,
            Rect::new(r.x + 6.0, r.y + 11.5, r.w - 10.0, 15.0),
            FontFamily::Mono,
            11.2,
            700,
            TextAlign::Left,
            true,
            true,
            p.ink,
        );

        // Нижняя подстрока: темп/мощность или %/трафик.
        if s.cfg.sensors_subline && !m.subline.is_empty() && cell_h >= 36.0 {
            gpu.draw_text(
                &m.subline,
                Rect::new(r.x + 6.0, r.y + 25.5, r.w - 10.0, 12.0),
                FontFamily::Mono,
                8.5,
                500,
                TextAlign::Left,
                true,
                true,
                p.faint,
            );
        }

        out.hits.push((r, hit));
    }
}

fn draw_crescent_icon(gpu: &GpuContext, r: Rect, color: Color) {
    draw_icon(gpu, Icon::Moon, r, 1.45, color);
}

fn draw_start_glyph(gpu: &GpuContext, r: Rect, color: Color) {
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    let sz = 6.2;
    let g = 1.6;
    gpu.fill_rounded_rect(Rect::new(cx - sz - g * 0.5, cy - sz - g * 0.5, sz, sz), 1.4, color);
    gpu.fill_rounded_rect(Rect::new(cx + g * 0.5, cy - sz - g * 0.5, sz, sz), 1.4, color);
    gpu.fill_rounded_rect(Rect::new(cx - sz - g * 0.5, cy + g * 0.5, sz, sz), 1.4, color);
    gpu.fill_rounded_rect(Rect::new(cx + g * 0.5, cy + g * 0.5, sz, sz), 1.4, color);
}

fn draw_net_icon(gpu: &GpuContext, r: Rect, online: bool, color: Color) {
    draw_icon(gpu, if online { Icon::Wifi } else { Icon::WifiOff }, r, 1.5, color);
}

fn draw_vol_icon(gpu: &GpuContext, r: Rect, muted: bool, color: Color) {
    draw_icon(gpu, if muted { Icon::VolumeX } else { Icon::Volume2 }, r, 1.5, color);
}

fn draw_mic_icon(gpu: &GpuContext, r: Rect, muted: bool, color: Color) {
    let sz = 16.0;
    let ir = Rect::new(r.x + (r.w - sz) * 0.5, r.y + (r.h - sz) * 0.5, sz, sz);
    draw_icon(gpu, if muted { Icon::MicOff } else { Icon::Mic }, ir, 1.5, color);
}
