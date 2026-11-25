use std::path::Path;

use serde_json::Value;
use tauri::State;

use crate::models::{PanelChrome, PanelLayout, PanelLive, PanelPage, PanelTheme, PanelWidget, WidgetOpts};
use crate::state::{guard, AppState};

const KINDS: &[&str] = &[
    "clock", "date", "weather", "cpu", "gpu", "ram", "vram", "disk", "cores", "uptime", "host",
    "cursor", "grok", "text", "board",
];

const GRID_COLS: u8 = 4;
const MAX_ROWS: u8 = 6;
const MAX_WIDGETS: usize = 8;

fn default_size(kind: &str) -> (u8, u8) {
    match kind {
        "clock" | "cores" => (4, 2),
        "weather" | "cursor" | "grok" => (4, 2),
        "cpu" | "gpu" | "ram" | "vram" | "disk" => (2, 2),
        _ => (2, 1),
    }
}

fn widget_at(kind: &str, col: u8, row: u8, w: u8, h: u8) -> PanelWidget {
    PanelWidget {
        kind: kind.into(),
        span: None,
        col,
        row,
        w,
        h,
        label: String::new(),
        opts: WidgetOpts::for_kind(kind),
    }
}

fn flag(value: bool) -> u8 {
    if value { 1 } else { 0 }
}

fn opts_line(opts: &WidgetOpts) -> String {
    format!(
        "O L={} S={} wd={} pl={} cd={} hu={} dt={} tp={} wt={} br={} by={}\n",
        flag(opts.show_label),
        flag(opts.seconds),
        flag(opts.weekday),
        flag(opts.place),
        flag(opts.condition),
        flag(opts.humidity),
        flag(opts.detail),
        flag(opts.temp),
        flag(opts.watts),
        flag(opts.bar),
        flag(opts.bytes),
    )
}

fn page(title: &str, widgets: Vec<PanelWidget>) -> PanelPage {
    PanelPage {
        title: title.into(),
        widgets,
        columns: None,
    }
}

fn hex_color(value: &str, fallback: &str) -> String {
    let raw = value.trim().trim_start_matches('#');
    if raw.len() == 6 && raw.chars().all(|ch| ch.is_ascii_hexdigit()) {
        raw.to_ascii_uppercase()
    } else {
        fallback.into()
    }
}

fn font_name(value: &str) -> String {
    match value {
        "compact" => "compact".into(),
        "display" => "display".into(),
        _ => "plain".into(),
    }
}

fn font_code(value: &str) -> u8 {
    match value {
        "compact" => 0,
        "display" => 2,
        _ => 1,
    }
}

pub fn default_layout() -> PanelLayout {
    PanelLayout {
        city: "Москва".into(),
        theme: PanelTheme::default(),
        chrome: PanelChrome::default(),
        pages: vec![
            page(
                "Время",
                vec![
                    widget_at("clock", 0, 0, 4, 2),
                    widget_at("date", 0, 2, 2, 1),
                    widget_at("weather", 2, 2, 2, 2),
                ],
            ),
            page(
                "Нагрузка",
                vec![
                    widget_at("cpu", 0, 0, 2, 2),
                    widget_at("gpu", 2, 0, 2, 2),
                    widget_at("ram", 0, 2, 2, 2),
                    widget_at("disk", 2, 2, 2, 2),
                ],
            ),
            page(
                "Лимиты",
                vec![widget_at("cursor", 0, 0, 4, 2), widget_at("grok", 0, 2, 4, 2)],
            ),
            page("Ядра", vec![widget_at("cores", 0, 0, 4, 2)]),
        ],
    }
}

fn clip(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

fn overlaps(a: &PanelWidget, b: &PanelWidget) -> bool {
    a.col < b.col + b.w && a.col + a.w > b.col && a.row < b.row + b.h && a.row + a.h > b.row
}

fn clamp_rect(col: u8, row: u8, w: u8, h: u8) -> (u8, u8, u8, u8) {
    let w = w.clamp(1, GRID_COLS);
    let h = h.clamp(1, MAX_ROWS);
    let col = col.min(GRID_COLS.saturating_sub(w));
    let row = row.min(MAX_ROWS.saturating_sub(h));
    (col, row, w, h)
}

fn find_slot(placed: &[PanelWidget], w: u8, h: u8) -> Option<(u8, u8)> {
    let (w, h) = (w.clamp(1, GRID_COLS), h.clamp(1, MAX_ROWS));
    for row in 0..=MAX_ROWS.saturating_sub(h) {
        for col in 0..=GRID_COLS.saturating_sub(w) {
            let probe = PanelWidget {
                kind: "text".into(),
                span: None,
                col,
                row,
                w,
                h,
                label: String::new(),
                opts: WidgetOpts::default(),
            };
            if placed.iter().all(|item| !overlaps(item, &probe)) {
                return Some((col, row));
            }
        }
    }
    None
}

fn migrate_span_list(items: Vec<PanelWidget>) -> Vec<PanelWidget> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut row = 0u8;
    while i < items.len() && out.len() < MAX_WIDGETS && row < MAX_ROWS {
        let item = &items[i];
        if item.span.is_none() && (item.w > 0 || item.h > 0) && item.col + item.w <= GRID_COLS {
            // already grid-ish; keep if valid later
            let (dw, dh) = default_size(&item.kind);
            let (col, r, w, h) = clamp_rect(item.col, item.row, if item.w == 0 { dw } else { item.w }, if item.h == 0 { dh } else { item.h });
            let mut next = item.clone();
            next.span = None;
            next.col = col;
            next.row = r;
            next.w = w;
            next.h = h;
            if out.iter().all(|p| !overlaps(p, &next)) {
                out.push(next);
            } else if let Some((c, rr)) = find_slot(&out, w, h) {
                next.col = c;
                next.row = rr;
                out.push(next);
            }
            i += 1;
            continue;
        }
        let span = item.span.as_deref().unwrap_or("full");
        let pair = span == "half"
            && i + 1 < items.len()
            && items[i + 1].span.as_deref().unwrap_or("full") == "half";
        if span == "full" || !pair {
            let (dw, dh) = default_size(&item.kind);
            let w = if span == "half" { 2 } else { dw.min(4) };
            let h = dh.min(MAX_ROWS.saturating_sub(row).max(1));
            let mut next = item.clone();
            next.span = None;
            next.col = 0;
            next.row = row;
            next.w = w;
            next.h = h.max(1);
            out.push(next);
            row = row.saturating_add(h.max(1));
            i += 1;
        } else {
            let next_item = &items[i + 1];
            let (_, dha) = default_size(&item.kind);
            let (_, dhb) = default_size(&next_item.kind);
            let h = dha.max(dhb).min(MAX_ROWS.saturating_sub(row).max(1)).max(1);
            let mut left = item.clone();
            left.span = None;
            left.col = 0;
            left.row = row;
            left.w = 2;
            left.h = h;
            let mut right = next_item.clone();
            right.span = None;
            right.col = 2;
            right.row = row;
            right.w = 2;
            right.h = h;
            out.push(left);
            out.push(right);
            row = row.saturating_add(h);
            i += 2;
        }
    }
    out
}

fn normalize_widgets(source: Vec<PanelWidget>) -> Result<Vec<PanelWidget>, String> {
    if source.is_empty() {
        return Ok(vec![]);
    }
    if source.len() > MAX_WIDGETS {
        return Err(format!("На странице не больше {MAX_WIDGETS} виджетов"));
    }
    let needs_migrate = source.iter().any(|item| {
        item.span.is_some() || item.w == 0 || item.h == 0 || item.col + item.w > GRID_COLS
    });
    let migrated = if needs_migrate {
        migrate_span_list(source)
    } else {
        source
    };
    let mut widgets = Vec::new();
    for item in migrated {
        if !KINDS.contains(&item.kind.as_str()) {
            return Err(format!("Неизвестный виджет {}", item.kind));
        }
        let (dw, dh) = default_size(&item.kind);
        let (col, row, w, h) = clamp_rect(
            item.col,
            item.row,
            if item.w == 0 { dw } else { item.w },
            if item.h == 0 { dh } else { item.h },
        );
        let mut opts = item.opts;
        if item.kind == "text" {
            opts.show_label = false;
        }
        let mut next = PanelWidget {
            kind: item.kind.clone(),
            span: None,
            col,
            row,
            w,
            h,
            label: clip(&item.label, 28),
            opts,
        };
        if widgets.iter().any(|p| overlaps(p, &next)) {
            if let Some((c, r)) = find_slot(&widgets, w, h) {
                next.col = c;
                next.row = r;
            } else {
                continue;
            }
        }
        widgets.push(next);
    }
    Ok(widgets)
}

pub fn normalize(layout: PanelLayout) -> Result<PanelLayout, String> {
    if layout.pages.is_empty() {
        return Err("Нужна хотя бы одна страница".into());
    }
    if layout.pages.len() > 6 {
        return Err("Не больше шести страниц".into());
    }
    let mut pages = Vec::new();
    for source in layout.pages {
        let widgets = normalize_widgets(source.widgets)?;
        if widgets.is_empty() {
            continue;
        }
        let title = clip(&source.title, 18);
        pages.push(PanelPage {
            title: if title.is_empty() { "страница".into() } else { title },
            widgets,
            columns: None,
        });
    }
    if pages.is_empty() {
        return Err("Нужен хотя бы один виджет".into());
    }
    let fallback = PanelTheme::default();
    Ok(PanelLayout {
        city: clip(&layout.city, 40),
        pages,
        theme: PanelTheme {
            font: font_name(&layout.theme.font),
            ink: hex_color(&layout.theme.ink, &fallback.ink),
            bg: hex_color(&layout.theme.bg, &fallback.bg),
            card: hex_color(&layout.theme.card, &fallback.card),
            accent: hex_color(&layout.theme.accent, &fallback.accent),
        },
        chrome: PanelChrome {
            header: layout.chrome.header,
            title: layout.chrome.title,
            dots: layout.chrome.dots,
            clock: layout.chrome.clock,
        },
    })
}

pub fn load(root: &Path) -> PanelLayout {
    std::fs::read(root.join("panel.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .and_then(|raw| normalize(raw).ok())
        .unwrap_or_else(default_layout)
}

pub fn store(root: &Path, layout: &PanelLayout) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(layout).map_err(|err| err.to_string())?;
    std::fs::write(root.join("panel.json"), bytes).map_err(|err| err.to_string())
}

pub fn lay(layout: &PanelLayout) -> String {
    let mut out = format!("LAY {}\n", layout.pages.len());
    out.push_str(&format!(
        "TH f={} i={} b={} c={} a={}\n",
        font_code(&layout.theme.font),
        layout.theme.ink,
        layout.theme.bg,
        layout.theme.card,
        layout.theme.accent,
    ));
    out.push_str(&format!(
        "CH h={} t={} d={} k={}\n",
        flag(layout.chrome.header),
        flag(layout.chrome.title),
        flag(layout.chrome.dots),
        flag(layout.chrome.clock),
    ));
    for page in &layout.pages {
        out.push_str(&format!("P {}\n", page.title));
        for widget in &page.widgets {
            if widget.label.is_empty() {
                out.push_str(&format!(
                    "W {} {} {} {} {}\n",
                    widget.kind, widget.col, widget.row, widget.w, widget.h
                ));
            } else {
                out.push_str(&format!(
                    "W {} {} {} {} {} {}\n",
                    widget.kind, widget.col, widget.row, widget.w, widget.h, widget.label
                ));
            }
            out.push_str(&opts_line(&widget.opts));
        }
    }
    out.push_str("END\n");
    out
}

#[derive(Debug)]
pub struct WeatherHit {
    pub temp: Option<f32>,
    pub condition: String,
    pub place: String,
    pub humidity: Option<u8>,
    pub feels: Option<f32>,
    pub wind: Option<f32>,
}

fn condition_text(code: i64) -> &'static str {
    match code {
        0 | 1 => "ясно",
        2 => "облачно",
        3 => "пасмурно",
        45 | 48 => "туман",
        51..=67 => "дождь",
        71..=77 | 85 | 86 => "снег",
        80..=82 => "ливень",
        95..=99 => "гроза",
        _ => "погода",
    }
}

pub fn fetch_weather(city: &str) -> Result<WeatherHit, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("lumen-panel")
        .build()
        .map_err(|err| err.to_string())?;
    let geo: Value = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[("name", city), ("count", "1"), ("language", "ru")])
        .send()
        .map_err(|_| "Геокодер не ответил".to_string())?
        .json()
        .map_err(|_| "Геокодер ответил не json".to_string())?;
    let Some(place) = geo.get("results").and_then(|item| item.get(0)) else {
        return Ok(WeatherHit {
            temp: None,
            condition: "город не найден".into(),
            place: city.into(),
            humidity: None,
            feels: None,
            wind: None,
        });
    };
    let lat = place
        .get("latitude")
        .and_then(|item| item.as_f64())
        .ok_or("Нет широты")?;
    let lon = place
        .get("longitude")
        .and_then(|item| item.as_f64())
        .ok_or("Нет долготы")?;
    let name = place
        .get("name")
        .and_then(|item| item.as_str())
        .unwrap_or(city)
        .to_string();
    let lat_s = lat.to_string();
    let lon_s = lon.to_string();
    let forecast: Value = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat_s.as_str()),
            ("longitude", lon_s.as_str()),
            (
                "current",
                "temperature_2m,relative_humidity_2m,weather_code,apparent_temperature,wind_speed_10m",
            ),
            ("timezone", "auto"),
        ])
        .send()
        .map_err(|_| "Погода не ответила".to_string())?
        .json()
        .map_err(|_| "Погода ответила не json".to_string())?;
    let current = forecast.get("current").ok_or("В погоде нет current")?;
    let temp = current
        .get("temperature_2m")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    let code = current
        .get("weather_code")
        .and_then(|item| item.as_i64())
        .unwrap_or(-1);
    let humidity = current
        .get("relative_humidity_2m")
        .and_then(|item| item.as_f64())
        .map(|item| item.round().clamp(0.0, 100.0) as u8);
    let feels = current
        .get("apparent_temperature")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    let wind = current
        .get("wind_speed_10m")
        .and_then(|item| item.as_f64())
        .map(|item| item as f32);
    Ok(WeatherHit {
        temp,
        condition: condition_text(code).into(),
        place: name,
        humidity,
        feels,
        wind,
    })
}

pub fn apply_weather(live: &mut PanelLive, hit: WeatherHit) {
    live.temp = hit.temp;
    live.condition = hit.condition;
    live.place = hit.place;
    live.humidity = hit.humidity;
    live.feels = hit.feels;
    live.wind = hit.wind;
}

#[tauri::command]
pub fn panel_layout(state: State<'_, AppState>) -> PanelLayout {
    guard(&state.panel).clone()
}

#[tauri::command]
pub fn panel_save(state: State<'_, AppState>, layout: PanelLayout) -> Result<PanelLayout, String> {
    let layout = normalize(layout)?;
    store(&state.root, &layout)?;
    *guard(&state.panel) = layout.clone();
    let mut rev = guard(&state.panel_rev);
    *rev = rev.saturating_add(1);
    Ok(layout)
}

#[tauri::command]
pub fn panel_live(state: State<'_, AppState>) -> PanelLive {
    let mut live = guard(&state.panel_live).clone();
    crate::panel_stream::fill_live_stream(&mut live, &state.root);
    live
}

#[cfg(test)]
mod tests {
    use super::{default_layout, font_code, font_name, hex_color, lay, normalize, widget_at};
    use crate::models::{PanelChrome, PanelLayout, PanelPage, PanelTheme, PanelWidget, WidgetOpts};

    fn one_page(widgets: Vec<PanelWidget>) -> PanelLayout {
        PanelLayout {
            city: "Москва".into(),
            theme: PanelTheme::default(),
            chrome: PanelChrome::default(),
            pages: vec![PanelPage {
                title: "Тест".into(),
                columns: None,
                widgets,
            }],
        }
    }

    #[test]
    fn default_has_four_pages() {
        let layout = default_layout();
        assert_eq!(layout.pages.len(), 4);
        assert_eq!(layout.city, "Москва");
        assert_eq!(layout.pages[0].title, "Время");
        assert_eq!(layout.pages[3].widgets[0].kind, "cores");
        assert_eq!(layout.pages[0].widgets[0].w, 4);
    }

    #[test]
    fn normalize_rejects_empty_and_too_many_pages() {
        let empty = PanelLayout {
            city: "x".into(),
            theme: PanelTheme::default(),
            chrome: PanelChrome::default(),
            pages: vec![],
        };
        assert!(normalize(empty).is_err());

        let mut many = default_layout();
        while many.pages.len() <= 6 {
            many.pages.push(many.pages[0].clone());
        }
        assert!(normalize(many).is_err());
    }

    #[test]
    fn normalize_rejects_unknown_widget() {
        let layout = one_page(vec![PanelWidget {
            kind: "magic".into(),
            span: None,
            col: 0,
            row: 0,
            w: 2,
            h: 1,
            label: String::new(),
            opts: WidgetOpts::default(),
        }]);
        assert!(normalize(layout).unwrap_err().contains("Неизвестный"));
    }

    #[test]
    fn normalize_migrates_legacy_span() {
        let layout = PanelLayout {
            city: "Москва".into(),
            theme: PanelTheme::default(),
            chrome: PanelChrome::default(),
            pages: vec![PanelPage {
                title: "Одна".into(),
                columns: Some(2),
                widgets: vec![
                    PanelWidget {
                        kind: "cpu".into(),
                        span: Some("half".into()),
                        col: 0,
                        row: 0,
                        w: 0,
                        h: 0,
                        label: String::new(),
                        opts: WidgetOpts::for_kind("cpu"),
                    },
                    PanelWidget {
                        kind: "gpu".into(),
                        span: Some("half".into()),
                        col: 0,
                        row: 0,
                        w: 0,
                        h: 0,
                        label: String::new(),
                        opts: WidgetOpts::for_kind("gpu"),
                    },
                ],
            }],
        };
        let ok = normalize(layout).unwrap();
        assert_eq!(ok.pages[0].widgets[0].col, 0);
        assert_eq!(ok.pages[0].widgets[0].w, 2);
        assert_eq!(ok.pages[0].widgets[1].col, 2);
        assert_eq!(ok.pages[0].widgets[1].w, 2);
    }

    #[test]
    fn normalize_clips_label_and_hides_text_label_flag() {
        let layout = one_page(vec![PanelWidget {
            kind: "text".into(),
            span: None,
            col: 0,
            row: 0,
            w: 4,
            h: 1,
            label: "абвгдеёжзийклмнопрстуфхцчшщъыьэюя".into(),
            opts: WidgetOpts {
                show_label: true,
                ..WidgetOpts::default()
            },
        }]);
        let ok = normalize(layout).unwrap();
        assert!(!ok.pages[0].widgets[0].opts.show_label);
        assert!(ok.pages[0].widgets[0].label.chars().count() <= 28);
    }

    #[test]
    fn theme_helpers() {
        assert_eq!(hex_color("#a1b2c3", "000000"), "A1B2C3");
        assert_eq!(hex_color("bad", "09090B"), "09090B");
        assert_eq!(font_name("compact"), "compact");
        assert_eq!(font_name("weird"), "plain");
        assert_eq!(font_code("compact"), 0);
        assert_eq!(font_code("display"), 2);
        assert_eq!(font_code("plain"), 1);
    }

    #[test]
    fn lay_protocol_shape() {
        let text = lay(&default_layout());
        assert!(text.starts_with("LAY 4\n"));
        assert!(text.contains("TH f=1 i=F4F4F5 b=09090B c=101012 a=D5DDD0\n"));
        assert!(text.contains("CH h=1 t=1 d=1 k=1\n"));
        assert!(text.contains("P Время\n"));
        assert!(text.contains("W clock 0 0 4 2\n"));
        assert!(text.contains("W date 0 2 2 1\n"));
        assert!(text.ends_with("END\n"));
        let _ = widget_at("cpu", 0, 0, 2, 2);
    }
}
