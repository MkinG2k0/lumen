use serde::{Deserialize, Serialize};

use super::default_true;

fn default_shape() -> String {
    "bar".into()
}

fn default_card_font() -> String {
    "inherit".into()
}

fn default_one() -> u8 {
    1
}

fn default_two() -> u8 {
    2
}

pub fn default_weather_lang() -> String {
    "ru".into()
}

pub fn default_prayer_method() -> u8 {
    14
}

pub fn default_prayer_school() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetOpts {
    #[serde(default = "default_true")]
    pub show_label: bool,
    #[serde(default = "default_true")]
    pub seconds: bool,
    #[serde(default = "default_true")]
    pub weekday: bool,
    #[serde(default = "default_true")]
    pub place: bool,
    #[serde(default = "default_true")]
    pub condition: bool,
    #[serde(default = "default_true")]
    pub humidity: bool,
    #[serde(default = "default_true")]
    pub feels: bool,
    #[serde(default = "default_true")]
    pub wind: bool,
    #[serde(default = "default_true")]
    pub uv: bool,
    #[serde(default = "default_true")]
    pub detail: bool,
    #[serde(default = "default_true")]
    pub temp: bool,
    #[serde(default = "default_true")]
    pub watts: bool,
    #[serde(default = "default_true")]
    pub bar: bool,
    #[serde(default = "default_true")]
    pub bytes: bool,
    #[serde(default = "default_shape")]
    pub shape: String,
    #[serde(default = "default_card_font")]
    pub font: String,
    /// Размер цифр в px. 0 — авто по ячейке.
    #[serde(default)]
    pub font_size: u8,
    #[serde(default = "default_true")]
    pub pe: bool,
}

impl Default for WidgetOpts {
    fn default() -> Self {
        Self {
            show_label: true,
            seconds: true,
            weekday: true,
            place: true,
            condition: true,
            humidity: true,
            feels: true,
            wind: true,
            uv: true,
            detail: true,
            temp: true,
            watts: true,
            bar: true,
            bytes: true,
            shape: "bar".into(),
            font: "inherit".into(),
            font_size: 0,
            pe: true,
        }
    }
}

impl WidgetOpts {
    pub fn for_kind(kind: &str) -> Self {
        let mut opts = Self::default();
        if kind == "text" {
            opts.show_label = false;
        }
        opts
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelChrome {
    #[serde(default = "default_true")]
    pub header: bool,
    #[serde(default = "default_true")]
    pub title: bool,
    #[serde(default = "default_true")]
    pub dots: bool,
    #[serde(default = "default_true")]
    pub clock: bool,
}

impl Default for PanelChrome {
    fn default() -> Self {
        Self {
            header: true,
            title: true,
            dots: true,
            clock: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelWidget {
    pub kind: String,
    /// Legacy half/full — мигрируется в col/row/w/h при normalize.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<String>,
    #[serde(default)]
    pub col: u8,
    #[serde(default)]
    pub row: u8,
    #[serde(default = "default_two")]
    pub w: u8,
    #[serde(default = "default_one")]
    pub h: u8,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub opts: WidgetOpts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPage {
    pub title: String,
    pub widgets: Vec<PanelWidget>,
    /// Legacy 1|2 columns — игнорируется после миграции на сетку.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelTheme {
    pub font: String,
    pub ink: String,
    pub bg: String,
    pub card: String,
    pub accent: String,
}

impl Default for PanelTheme {
    fn default() -> Self {
        Self {
            font: "consola".into(),
            ink: "F4F4F5".into(),
            bg: "09090B".into(),
            card: "101012".into(),
            accent: "D5DDD0".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelLayout {
    #[serde(default)]
    pub city: String,
    #[serde(default = "default_weather_lang")]
    pub weather_lang: String,
    #[serde(default = "default_prayer_method")]
    pub prayer_method: u8,
    #[serde(default = "default_prayer_school")]
    pub prayer_school: u8,
    pub pages: Vec<PanelPage>,
    #[serde(default)]
    pub theme: PanelTheme,
    #[serde(default)]
    pub chrome: PanelChrome,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PanelLive {
    pub temp: Option<f32>,
    pub condition: String,
    pub place: String,
    pub humidity: Option<u8>,
    pub feels: Option<f32>,
    pub wind: Option<f32>,
    pub uv: Option<f32>,
    #[serde(default)]
    pub devices: Vec<crate::features::devices::DeviceBattery>,
    /// «HH:MM,HH:MM,HH:MM,HH:MM,HH:MM» — фаджр, зухр, аср, магриб, иша.
    pub prayer: String,
    pub print_pct: Option<u8>,
    pub print_left: Option<u32>,
    pub print_name: String,
    /// off, idle, run, pause, done, fail, prep.
    pub print_state: String,
    pub print_nozzle: Option<f32>,
    pub print_bed: Option<f32>,
    pub print_error: bool,
    pub disk_used: u64,
    pub disk_total: u64,
    pub host: String,
    pub linked: bool,
    /// Открытый сейчас COM (если на связи).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// Выбранный в настройках COM; None = авто (CH340 + LUMEN-PANEL).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port_pref: Option<String>,
    /// data:image/jpeg;base64,… — кадр, который хост отдаёт на плату (Wi‑Fi JPEG)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_jpeg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_w: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_h: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_age_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_err: Option<String>,
    /// Текущая страница на хосте (стрим / Studio)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi_ssid: Option<String>,
    #[serde(default)]
    pub stream_wanted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPortInfo {
    pub name: String,
    pub ch340: bool,
    pub product: Option<String>,
}
