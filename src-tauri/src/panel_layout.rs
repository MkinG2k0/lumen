use std::path::Path;

use serde_json::Value;
use tauri::State;

use crate::models::{PanelLayout, PanelLive, PanelPage, PanelWidget};
use crate::state::{guard, AppState};

const KINDS: &[&str] = &[
    "clock", "date", "weather", "cpu", "gpu", "ram", "vram", "disk", "cores", "uptime", "host",
    "cursor", "grok", "text", "board",
];

fn widget(kind: &str, span: &str) -> PanelWidget {
    PanelWidget {
        kind: kind.into(),
        span: span.into(),
        label: String::new(),
    }
}

fn page(title: &str, widgets: Vec<PanelWidget>) -> PanelPage {
    PanelPage {
        title: title.into(),
        widgets,
    }
}

pub fn default_layout() -> PanelLayout {
    PanelLayout {
        city: "Москва".into(),
        pages: vec![
            page(
                "Время",
                vec![widget("clock", "full"), widget("date", "half"), widget("weather", "half")],
            ),
            page(
                "Нагрузка",
                vec![
                    widget("cpu", "half"),
                    widget("gpu", "half"),
                    widget("ram", "half"),
                    widget("disk", "half"),
                ],
            ),
            page("Лимиты", vec![widget("cursor", "full"), widget("grok", "full")]),
            page("Ядра", vec![widget("cores", "full")]),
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

pub fn normalize(layout: PanelLayout) -> Result<PanelLayout, String> {
    if layout.pages.is_empty() {
        return Err("Нужна хотя бы одна страница".into());
    }
    if layout.pages.len() > 6 {
        return Err("Не больше шести страниц".into());
    }
    let mut pages = Vec::new();
    for source in layout.pages {
        if source.widgets.is_empty() {
            continue;
        }
        if source.widgets.len() > 6 {
            return Err("На странице не больше шести виджетов".into());
        }
        let mut widgets = Vec::new();
        for item in source.widgets {
            if !KINDS.contains(&item.kind.as_str()) {
                return Err(format!("Неизвестный виджет {}", item.kind));
            }
            widgets.push(PanelWidget {
                kind: item.kind,
                span: if item.span == "half" { "half".into() } else { "full".into() },
                label: clip(&item.label, 28),
            });
        }
        let title = clip(&source.title, 18);
        pages.push(PanelPage {
            title: if title.is_empty() { "страница".into() } else { title },
            widgets,
        });
    }
    if pages.is_empty() {
        return Err("Нужен хотя бы один виджет".into());
    }
    Ok(PanelLayout {
        city: clip(&layout.city, 40),
        pages,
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
    for page in &layout.pages {
        out.push_str(&format!("P {}\n", page.title));
        for widget in &page.widgets {
            if widget.label.is_empty() {
                out.push_str(&format!("W {} {}\n", widget.kind, widget.span));
            } else {
                out.push_str(&format!("W {} {} {}\n", widget.kind, widget.span, widget.label));
            }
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
            ("current", "temperature_2m,relative_humidity_2m,weather_code"),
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
    Ok(WeatherHit {
        temp,
        condition: condition_text(code).into(),
        place: name,
        humidity,
    })
}

pub fn apply_weather(live: &mut PanelLive, hit: WeatherHit) {
    live.temp = hit.temp;
    live.condition = hit.condition;
    live.place = hit.place;
    live.humidity = hit.humidity;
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
    *guard(&state.panel_rev) = guard(&state.panel_rev).saturating_add(1);
    Ok(layout)
}

#[tauri::command]
pub fn panel_live(state: State<'_, AppState>) -> PanelLive {
    guard(&state.panel_live).clone()
}
