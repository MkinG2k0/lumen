use std::collections::BTreeMap;

use serde::de::Deserializer;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

use super::default_true;

/// Флаги фич. Состав и дефолты — из `features.json`, не из полей структуры.
#[derive(Debug, Clone)]
pub struct Features {
    flags: BTreeMap<String, bool>,
}

impl Features {
    pub fn on(&self, id: &str) -> bool {
        self.flags
            .get(id)
            .copied()
            .unwrap_or_else(|| crate::core::catalog::default_on(id))
    }

    pub fn set_flag(&mut self, id: &str, value: bool) -> Result<(), String> {
        if !crate::core::catalog::known(id) {
            return Err("Неизвестная фича".into());
        }
        self.flags.insert(id.to_string(), value);
        Ok(())
    }

    pub fn rows(&self) -> Vec<(String, bool)> {
        crate::core::catalog::entries()
            .iter()
            .map(|entry| (entry.id.clone(), self.on(&entry.id)))
            .collect()
    }
}

impl Default for Features {
    fn default() -> Self {
        let mut flags = BTreeMap::new();
        for entry in crate::core::catalog::entries() {
            flags.insert(entry.id.clone(), entry.default);
        }
        Self { flags }
    }
}

impl Serialize for Features {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries = crate::core::catalog::entries();
        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for entry in entries {
            map.serialize_entry(&entry.id, &self.on(&entry.id))?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Features {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = BTreeMap::<String, bool>::deserialize(deserializer)?;
        let mut features = Features::default();
        for (id, value) in raw {
            if crate::core::catalog::known(&id) {
                features.flags.insert(id, value);
            }
        }
        Ok(features)
    }
}

/// Установленные расширения (базовый пакет + доустановленные из магазина).
#[derive(Debug, Clone)]
pub struct InstalledFeatures {
    flags: BTreeMap<String, bool>,
}

impl InstalledFeatures {
    pub fn has(&self, id: &str) -> bool {
        self.flags
            .get(id)
            .copied()
            .unwrap_or_else(|| crate::core::catalog::default_installed(id))
    }

    pub fn set(&mut self, id: &str, value: bool) -> Result<(), String> {
        if !crate::core::catalog::known(id) {
            return Err("Неизвестное расширение".into());
        }
        self.flags.insert(id.to_string(), value);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn rows(&self) -> Vec<(String, bool)> {
        crate::core::catalog::entries()
            .iter()
            .map(|entry| (entry.id.clone(), self.has(&entry.id)))
            .collect()
    }
}

impl Default for InstalledFeatures {
    fn default() -> Self {
        let mut flags = BTreeMap::new();
        for entry in crate::core::catalog::entries() {
            flags.insert(
                entry.id.clone(),
                crate::core::catalog::default_installed(&entry.id),
            );
        }
        Self { flags }
    }
}

impl Serialize for InstalledFeatures {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries = crate::core::catalog::entries();
        let mut map = serializer.serialize_map(Some(entries.len()))?;
        for entry in entries {
            map.serialize_entry(&entry.id, &self.has(&entry.id))?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for InstalledFeatures {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = BTreeMap::<String, bool>::deserialize(deserializer)?;
        let mut installed = InstalledFeatures::default();
        for (id, value) in raw {
            if crate::core::catalog::known(&id) {
                installed.flags.insert(id, value);
            }
        }
        Ok(installed)
    }
}

fn default_hotkey_hints() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpsLink {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub poll_ms: u32,
    pub user: String,
    pub password: String,
}

impl Default for UpsLink {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 3493,
            name: "exegate".into(),
            poll_ms: 5000,
            user: String::new(),
            password: String::new(),
        }
    }
}

fn default_obsidian_path() -> String {
    String::new()
}

fn default_theme() -> String {
    String::from("midnight")
}

fn default_clipboard_layout() -> String {
    String::from("grid")
}

pub fn normalize_theme(value: &str) -> String {
    match value {
        "midnight" | "ember" | "moss" | "plum" | "chalk" | "liquid-glass" | "apple-widgets"
        | "windows" | "amoled" | "graphite" => value.to_string(),
        _ => default_theme(),
    }
}

pub fn normalize_clipboard_layout(value: &str) -> String {
    match value {
        "list" | "grid" => value.to_string(),
        _ => default_clipboard_layout(),
    }
}

fn default_audio_volume_osd_style() -> String {
    "bar".into()
}

pub fn normalize_audio_volume_osd_style(value: &str) -> String {
    match value {
        "bar" | "notch" => value.to_string(),
        _ => default_audio_volume_osd_style(),
    }
}

fn default_audio_volume_osd_side() -> String {
    "left".into()
}

pub fn normalize_audio_volume_osd_side(value: &str) -> String {
    match value {
        "left" | "right" | "top" | "bottom" => value.to_string(),
        _ => default_audio_volume_osd_side(),
    }
}

fn default_window_position() -> String {
    "top-center".into()
}

fn default_window_monitor() -> String {
    "cursor".into()
}

fn default_window_margin() -> u32 {
    16
}

pub fn normalize_window_position(value: &str) -> String {
    match value {
        "top-left" | "top-center" | "top-right" | "center-left" | "center" | "center-right"
        | "bottom-left" | "bottom-center" | "bottom-right" | "cursor" => value.to_string(),
        _ => default_window_position(),
    }
}

pub fn normalize_window_monitor(value: &str) -> String {
    if value == "primary" {
        "primary".into()
    } else {
        default_window_monitor()
    }
}

pub fn clamp_window_margin(value: u32) -> u32 {
    value.clamp(0, 200)
}

fn default_last_mode() -> String {
    "home".into()
}

fn default_dock_monitor() -> String {
    "primary".into()
}

fn default_dock_accent() -> String {
    "#EABB39".into()
}

fn default_slide_ms() -> u32 {
    200
}

fn default_reveal_zone() -> u32 {
    32
}

fn default_reveal_width() -> u32 {
    100
}

fn default_apps_edge() -> String {
    "bottom".into()
}

fn default_tools_place() -> String {
    "right".into()
}

fn default_dock_theme() -> String {
    "windows".into()
}

fn normalize_dock_theme(value: &str) -> String {
    match value {
        "windows" | "windows-light" | "lumen" | "midnight" | "amoled" => value.to_string(),
        _ => default_dock_theme(),
    }
}

fn tools_place(value: &str) -> String {
    match value {
        "left" | "above" | "below" => value.to_string(),
        _ => default_tools_place(),
    }
}

fn dock_edge(value: &str) -> String {
    match value {
        "top" | "left" | "right" => value.to_string(),
        _ => default_apps_edge(),
    }
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockThemeColors {
    pub bg: String,
    pub ink: String,
    pub surface: String,
    pub accent: String,
}

impl DockThemeColors {
    pub fn sanitized(self) -> Option<Self> {
        let norm = |raw: &str| {
            let trimmed = raw.trim();
            is_hex_color(trimmed).then(|| trimmed.to_ascii_lowercase())
        };
        Some(Self {
            bg: norm(&self.bg)?,
            ink: norm(&self.ink)?,
            surface: norm(&self.surface)?,
            accent: norm(&self.accent)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickWidget {
    Wifi,
    Bluetooth,
    NightLight,
    Clipboard,
    Display,
    Screenshot,
    Power,
    #[serde(other)]
    Unknown,
}

impl QuickWidget {
    pub const ALL: [Self; 7] = [
        Self::Wifi, Self::Bluetooth, Self::NightLight, Self::Clipboard,
        Self::Display, Self::Screenshot, Self::Power,
    ];
    pub const DEFAULT: [Self; 5] = [
        Self::Wifi, Self::Bluetooth, Self::NightLight, Self::Clipboard, Self::Display,
    ];

    pub fn normalize(widgets: &[Self]) -> Vec<Self> {
        let mut ordered = Vec::new();
        for &widget in widgets {
            if widget != Self::Unknown && !ordered.contains(&widget) {
                ordered.push(widget);
            }
        }
        ordered
    }
}

/// Свой тулбар на месте панели Windows. Появляется, только когда панель скрыта.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockPrefs {
    pub enabled: bool,
    pub height: u32,
    pub icon: u32,
    pub radius: u32,
    pub opacity: u32,
    pub blur: bool,
    pub margin: u32,
    pub gap: u32,
    pub start: bool,
    /// Кнопка «Поиск». Выключена — на тулбаре её нет.
    #[serde(default)]
    pub search: bool,
    pub label: bool,
    pub label_len: u32,
    pub date: bool,
    pub seconds: bool,
    pub hour24: bool,
    pub lang: bool,
    pub network: bool,
    pub volume: bool,
    pub tray: bool,
    pub tray_hidden: bool,
    /// Панель нагрузки ПК (CPU, память, диск, сеть, GPU) слева от тулбара приложений.
    #[serde(default)]
    pub sensors: bool,
    /// Индикатор ИБП рядом с часами, когда расширение «ИБП» активно.
    #[serde(default = "default_true")]
    pub ups: bool,
    pub minimize_active: bool,
    #[serde(default = "default_true")]
    pub preview: bool,
    /// Показывать потребление ОЗУ программой в превью при наведении.
    #[serde(default = "default_true")]
    pub preview_ram: bool,
    /// Группировать окна одного приложения в одну кнопку (как по умолчанию в Windows).
    #[serde(default = "default_true")]
    pub group_apps: bool,
    pub over_fullscreen: bool,
    /// Прячется за нижний край и выезжает по наведению.
    #[serde(default)]
    pub auto_hide: bool,
    /// Длительность выезда вверх, мс.
    #[serde(default = "default_slide_ms")]
    pub show_ms: u32,
    /// Длительность уезда вниз, мс.
    #[serde(default = "default_slide_ms")]
    pub hide_ms: u32,
    /// Насколько близко к нижнему краю экрана должен подойти курсор, логические px.
    #[serde(default = "default_reveal_zone")]
    pub reveal_zone: u32,
    /// Ширина зоны открытия в процентах от ширины тулбара. 100 — точно по ширине тулбара.
    #[serde(default = "default_reveal_width")]
    pub reveal_width: u32,
    /// Сколько логических пикселей свёрнутой панели остаётся на экране. 0 — целиком за краем.
    #[serde(default)]
    pub peek: u32,
    pub monitor: String,
    /// Край панели приложений: bottom, top, left, right.
    #[serde(default = "default_apps_edge")]
    pub apps_edge: String,
    /// Значки относительно панели приложений: right, left, above, below.
    #[serde(default = "default_tools_place")]
    pub tools_place: String,
    /// Режим панели: floating (плавающая) или notch (привязанная к краю с плавными ушками).
    #[serde(default = "default_dock_style")]
    pub style: String,
    pub accent_system: bool,
    pub accent: String,
    #[serde(default = "default_dock_theme")]
    pub theme: String,
    #[serde(default)]
    pub custom_theme: Option<DockThemeColors>,
}

impl Default for DockPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            height: 52,
            icon: 22,
            radius: 14,
            opacity: 92,
            blur: true,
            margin: 8,
            gap: 2,
            start: true,
            search: false,
            label: true,
            label_len: 18,
            date: true,
            seconds: false,
            hour24: false,
            lang: true,
            network: true,
            volume: true,
            tray: true,
            tray_hidden: false,
            sensors: false,
            ups: true,
            minimize_active: true,
            preview: true,
            preview_ram: true,
            group_apps: true,
            over_fullscreen: false,
            auto_hide: false,
            show_ms: default_slide_ms(),
            hide_ms: default_slide_ms(),
            reveal_zone: default_reveal_zone(),
            reveal_width: default_reveal_width(),
            peek: 0,
            monitor: default_dock_monitor(),
            apps_edge: default_apps_edge(),
            tools_place: default_tools_place(),
            style: default_dock_style(),
            accent_system: true,
            accent: default_dock_accent(),
            theme: default_dock_theme(),
            custom_theme: None,
        }
    }
}

impl DockPrefs {
    pub fn clamped(mut self) -> Self {
        self.height = self.height.clamp(16, 400);
        self.icon = self.icon.clamp(4, 256);
        self.radius = self.radius.clamp(0, 200);
        self.opacity = self.opacity.clamp(0, 100);
        self.margin = self.margin.clamp(0, 400);
        self.gap = self.gap.clamp(0, 200);
        self.label_len = self.label_len.clamp(1, 200);
        self.show_ms = self.show_ms.clamp(0, 10000);
        self.hide_ms = self.hide_ms.clamp(0, 10000);
        self.reveal_zone = self.reveal_zone.clamp(1, 1000);
        self.reveal_width = self.reveal_width.clamp(10, 500);
        self.peek = self.peek.clamp(0, 400);
        if self.monitor != "cursor" {
            self.monitor = default_dock_monitor();
        }
        self.apps_edge = dock_edge(&self.apps_edge);
        self.tools_place = tools_place(&self.tools_place);
        self.style = dock_style(&self.style);
        let accent = self.accent.trim();
        self.accent = if is_hex_color(accent) {
            accent.to_ascii_uppercase()
        } else {
            default_dock_accent()
        };
        self.theme = normalize_dock_theme(&self.theme);
        self.custom_theme = self.custom_theme.and_then(|c| c.sanitized());
        self
    }

    pub fn is_notch(&self) -> bool {
        self.style == "notch"
    }

    pub fn effective_margin(&self) -> u32 {
        if self.is_notch() {
            0
        } else {
            self.margin
        }
    }
}

fn default_dock_style() -> String {
    "floating".into()
}

fn dock_style(value: &str) -> String {
    if value == "notch" {
        "notch".into()
    } else {
        default_dock_style()
    }
}

fn default_start_width() -> u32 {
    680
}

fn default_start_height() -> u32 {
    526
}

fn default_start_radius() -> u32 {
    26
}

fn default_start_opacity() -> u32 {
    88
}

fn default_start_margin() -> u32 {
    12
}

fn default_start_align() -> String {
    "center".into()
}

fn normalize_start_align(value: &str) -> String {
    if value == "start" {
        "start".into()
    } else {
        default_start_align()
    }
}

fn default_start_cols() -> u32 {
    6
}

fn default_start_collapsed_rows() -> u32 {
    3
}

fn default_start_icon_size() -> u32 {
    38
}

fn default_start_all_view() -> String {
    "categories".into()
}

fn normalize_start_all_view(value: &str) -> String {
    match value {
        "grid" | "list" | "categories" => value.to_string(),
        _ => default_start_all_view(),
    }
}

fn default_start_theme() -> String {
    "glass".into()
}

fn normalize_start_theme(value: &str) -> String {
    match value {
        "glass" | "windows" | "windows-light" | "lumen" | "midnight" | "amoled" => {
            value.to_string()
        }
        _ => default_start_theme(),
    }
}

/// Кастомное меню «Пуск».
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StartMenuPrefs {
    #[serde(default = "default_start_width")]
    pub width: u32,
    #[serde(default = "default_start_height")]
    pub height: u32,
    #[serde(default = "default_start_radius")]
    pub radius: u32,
    #[serde(default = "default_start_opacity")]
    pub opacity: u32,
    #[serde(default = "default_true")]
    pub blur: bool,
    #[serde(default = "default_start_margin")]
    pub margin: u32,
    #[serde(default = "default_start_align")]
    pub align: String,
    #[serde(default = "default_start_cols")]
    pub pinned_cols: u32,
    #[serde(default = "default_start_collapsed_rows")]
    pub collapsed_rows: u32,
    #[serde(default = "default_start_icon_size")]
    pub icon_size: u32,
    #[serde(default = "default_start_all_view")]
    pub all_view: String,
    #[serde(default = "default_true")]
    pub show_recommended: bool,
    #[serde(default = "default_true")]
    pub show_view_switch: bool,
    #[serde(default = "default_true")]
    pub show_all_section: bool,
    #[serde(default)]
    pub show_search: bool,
    #[serde(default = "default_true")]
    pub quick_downloads: bool,
    #[serde(default = "default_true")]
    pub quick_settings: bool,
    #[serde(default)]
    pub quick_explorer: bool,
    #[serde(default)]
    pub quick_documents: bool,
    #[serde(default)]
    pub quick_pictures: bool,
    #[serde(default)]
    pub sync_dock_theme: bool,
    #[serde(default)]
    pub show_phone: bool,
    #[serde(default)]
    pub show_media: bool,
    #[serde(default)]
    pub show_calendar: bool,
    #[serde(default = "default_start_theme")]
    pub theme: String,
    #[serde(default)]
    pub custom_theme: Option<DockThemeColors>,
}

impl Default for StartMenuPrefs {
    fn default() -> Self {
        Self {
            width: default_start_width(),
            height: default_start_height(),
            radius: default_start_radius(),
            opacity: default_start_opacity(),
            blur: true,
            margin: default_start_margin(),
            align: default_start_align(),
            pinned_cols: default_start_cols(),
            collapsed_rows: default_start_collapsed_rows(),
            icon_size: default_start_icon_size(),
            all_view: default_start_all_view(),
            show_recommended: true,
            show_view_switch: true,
            show_all_section: true,
            show_search: false,
            quick_downloads: true,
            quick_settings: true,
            quick_explorer: false,
            quick_documents: false,
            quick_pictures: false,
            sync_dock_theme: false,
            show_phone: false,
            show_media: false,
            show_calendar: false,
            theme: default_start_theme(),
            custom_theme: None,
        }
    }
}

impl StartMenuPrefs {
    pub fn clamped(mut self) -> Self {
        self.width = self.width.clamp(520, 960);
        self.height = self.height.clamp(400, 820);
        self.radius = self.radius.clamp(0, 40);
        self.opacity = self.opacity.clamp(30, 100);
        self.margin = self.margin.clamp(0, 48);
        self.align = normalize_start_align(&self.align);
        self.pinned_cols = self.pinned_cols.clamp(4, 8);
        self.collapsed_rows = self.collapsed_rows.clamp(1, 5);
        self.icon_size = self.icon_size.clamp(20, 52);
        self.all_view = normalize_start_all_view(&self.all_view);
        self.theme = normalize_start_theme(&self.theme);
        self.custom_theme = self.custom_theme.and_then(|c| c.sanitized());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormZone {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl NormZone {
    pub fn sanitized(self) -> Option<Self> {
        if !self.x.is_finite() || !self.y.is_finite() || !self.w.is_finite() || !self.h.is_finite()
        {
            return None;
        }
        if self.w <= 0.01 || self.h <= 0.01 {
            return None;
        }
        let x = self.x.clamp(0.0, 0.99);
        let y = self.y.clamp(0.0, 0.99);
        let w = self.w.clamp(0.01, 1.0 - x);
        let h = self.h.clamp(0.01, 1.0 - y);
        Some(Self { x, y, w, h })
    }
}

fn default_zones_layout() -> String {
    "grid-no-space".into()
}

pub fn normalize_zones_layout(value: &str) -> String {
    match value {
        "grid-no-space" | "priority-grid" | "columns-2" | "columns-3" | "main-side"
        | "main-stack" | "quad" | "focus" | "custom" => value.to_string(),
        _ => default_zones_layout(),
    }
}

fn default_zones_mode() -> String {
    "ghost".into()
}

fn normalize_zones_mode(value: &str) -> String {
    match value {
        "ghost" | "live" | "instant" => value.to_string(),
        _ => default_zones_mode(),
    }
}

fn default_zones_duration_ms() -> u32 {
    220
}

fn default_zones_fade_ms() -> u32 {
    55
}

fn default_zones_blur_in_ms() -> u32 {
    120
}

fn default_zones_unblur_ms() -> u32 {
    160
}

fn default_zones_gap() -> i32 {
    0
}

fn default_zones_easing() -> String {
    "quint".into()
}

fn normalize_zones_easing(value: &str) -> String {
    match value {
        "quint" | "cubic" | "expo" => value.to_string(),
        _ => default_zones_easing(),
    }
}

fn default_zones_ghost_style() -> String {
    "blur".into()
}

fn normalize_zones_ghost_style(value: &str) -> String {
    match value {
        "blur" | "glass" | "crop" | "stretch" => value.to_string(),
        _ => default_zones_ghost_style(),
    }
}

/// Плавное перемещение и масштабирование окон по зонам экрана.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ZonesPrefs {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_zones_layout")]
    pub layout: String,
    #[serde(default = "default_zones_mode")]
    pub mode: String,
    #[serde(default = "default_zones_ghost_style")]
    pub ghost_style: String,
    #[serde(default = "default_zones_duration_ms")]
    pub duration_ms: u32,
    #[serde(default = "default_zones_fade_ms")]
    pub fade_ms: u32,
    #[serde(default = "default_zones_blur_in_ms")]
    pub blur_in_ms: u32,
    #[serde(default = "default_zones_unblur_ms")]
    pub unblur_ms: u32,
    #[serde(default = "default_zones_gap")]
    pub gap: i32,
    #[serde(default)]
    pub outer_gap: i32,
    #[serde(default = "default_zones_easing")]
    pub easing: String,
    #[serde(default = "default_true")]
    pub wrap: bool,
    #[serde(default = "default_true")]
    pub drag_shift: bool,
    #[serde(default = "default_true")]
    pub snap_new_windows: bool,
    #[serde(default = "default_true")]
    pub seamless: bool,
    #[serde(default)]
    pub custom_name: String,
    #[serde(default)]
    pub custom_zones: Vec<NormZone>,
}

impl Default for ZonesPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            layout: default_zones_layout(),
            mode: default_zones_mode(),
            ghost_style: default_zones_ghost_style(),
            duration_ms: default_zones_duration_ms(),
            fade_ms: default_zones_fade_ms(),
            blur_in_ms: default_zones_blur_in_ms(),
            unblur_ms: default_zones_unblur_ms(),
            gap: default_zones_gap(),
            outer_gap: 0,
            easing: default_zones_easing(),
            wrap: true,
            drag_shift: true,
            snap_new_windows: true,
            seamless: true,
            custom_name: String::new(),
            custom_zones: Vec::new(),
        }
    }
}

impl ZonesPrefs {
    pub fn clamped(mut self) -> Self {
        self.custom_zones = self
            .custom_zones
            .into_iter()
            .filter_map(NormZone::sanitized)
            .take(16)
            .collect();
        self.custom_name = self.custom_name.trim().chars().take(64).collect();
        self.layout = normalize_zones_layout(&self.layout);
        if self.layout == "custom" && self.custom_zones.is_empty() {
            self.layout = default_zones_layout();
        }
        self.mode = normalize_zones_mode(&self.mode);
        self.ghost_style = normalize_zones_ghost_style(&self.ghost_style);
        self.duration_ms = self.duration_ms.clamp(60, 800);
        self.fade_ms = self.fade_ms.clamp(0, 200);
        self.blur_in_ms = self.blur_in_ms.clamp(0, 500);
        self.unblur_ms = self.unblur_ms.clamp(0, 600);
        self.gap = self.gap.clamp(-16, 48);
        self.outer_gap = self.outer_gap.clamp(-16, 48);
        self.easing = normalize_zones_easing(&self.easing);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockCustomPin {
    pub id: String,
    pub title: String,
    pub path: String,
}

fn default_notification_position() -> String {
    "bottom-right".into()
}

fn default_notification_monitor() -> String {
    "cursor".into()
}

fn default_notification_margin() -> u32 {
    16
}

fn default_notification_duration_ms() -> u32 {
    3200
}

pub fn normalize_notification_position(value: &str) -> String {
    match value {
        "top-left" | "top-center" | "top-right" | "bottom-left" | "bottom-center"
        | "bottom-right" => value.to_string(),
        _ => default_notification_position(),
    }
}

pub fn normalize_notification_monitor(value: &str) -> String {
    if value == "primary" {
        "primary".into()
    } else {
        default_notification_monitor()
    }
}

/// Настройки всплывающих уведомлений Lumen.
fn default_notification_target() -> String {
    "pc".into()
}

pub fn normalize_notification_target(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "phone" => "phone".into(),
        "both" => "both".into(),
        _ => "pc".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationPrefs {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_notification_position")]
    pub position: String,
    #[serde(default = "default_notification_monitor")]
    pub monitor: String,
    #[serde(default = "default_notification_margin")]
    pub margin: u32,
    #[serde(default = "default_notification_duration_ms")]
    pub duration_ms: u32,
    #[serde(default = "default_true")]
    pub show_progress: bool,
    #[serde(default)]
    pub compact: bool,
    #[serde(default)]
    pub sound: bool,
    #[serde(default)]
    pub replace_system: bool,
    #[serde(default = "default_notification_target")]
    pub target: String,
    #[serde(default)]
    pub phone_device_id: Option<String>,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            position: default_notification_position(),
            monitor: default_notification_monitor(),
            margin: default_notification_margin(),
            duration_ms: default_notification_duration_ms(),
            show_progress: true,
            compact: false,
            sound: false,
            replace_system: false,
            target: default_notification_target(),
            phone_device_id: None,
        }
    }
}

impl NotificationPrefs {
    pub fn clamped(mut self) -> Self {
        self.position = normalize_notification_position(&self.position);
        self.monitor = normalize_notification_monitor(&self.monitor);
        self.margin = self.margin.clamp(0, 120);
        self.duration_ms = self.duration_ms.clamp(1000, 15000);
        self.target = normalize_notification_target(&self.target);
        self.phone_device_id = self
            .phone_device_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrayerEnabledMap {
    #[serde(default = "default_true")]
    pub fajr: bool,
    #[serde(default = "default_true")]
    pub dhuhr: bool,
    #[serde(default = "default_true")]
    pub asr: bool,
    #[serde(default = "default_true")]
    pub maghrib: bool,
    #[serde(default = "default_true")]
    pub isha: bool,
}

impl Default for PrayerEnabledMap {
    fn default() -> Self {
        Self {
            fajr: true,
            dhuhr: true,
            asr: true,
            maghrib: true,
            isha: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PrayerOffsetsMap {
    pub fajr: i16,
    pub dhuhr: i16,
    pub asr: i16,
    pub maghrib: i16,
    pub isha: i16,
}

impl PrayerOffsetsMap {
    pub fn clamped(mut self) -> Self {
        self.fajr = self.fajr.clamp(-30, 30);
        self.dhuhr = self.dhuhr.clamp(-30, 30);
        self.asr = self.asr.clamp(-30, 30);
        self.maghrib = self.maghrib.clamp(-30, 30);
        self.isha = self.isha.clamp(-30, 30);
        self
    }
}

fn default_prayer_geo_mode() -> String {
    "city".into()
}

fn default_prayer_city() -> String {
    "Москва".into()
}

fn default_prayer_method() -> u8 {
    14
}

fn default_prayer_school() -> u8 {
    1
}

fn default_prayer_remind_min() -> u8 {
    10
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrayerPrefs {
    #[serde(default = "default_prayer_geo_mode")]
    pub geo_mode: String,
    #[serde(default = "default_prayer_city")]
    pub city: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    #[serde(default)]
    pub timezone: String,
    #[serde(default = "default_prayer_method")]
    pub method: u8,
    #[serde(default = "default_prayer_school")]
    pub school: u8,
    #[serde(default = "default_true")]
    pub show_in_toolbar: bool,
    #[serde(default = "default_true")]
    pub toolbar_show_countdown: bool,
    #[serde(default = "default_prayer_remind_min")]
    pub remind_before_min: u8,
    #[serde(default = "default_true")]
    pub notify_on_time: bool,
    #[serde(default = "default_true")]
    pub priority_notify: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default)]
    pub enabled_prayers: PrayerEnabledMap,
    #[serde(default)]
    pub offsets: PrayerOffsetsMap,
}

impl Default for PrayerPrefs {
    fn default() -> Self {
        Self {
            geo_mode: default_prayer_geo_mode(),
            city: default_prayer_city(),
            lat: None,
            lon: None,
            timezone: String::new(),
            method: default_prayer_method(),
            school: default_prayer_school(),
            show_in_toolbar: true,
            toolbar_show_countdown: true,
            remind_before_min: default_prayer_remind_min(),
            notify_on_time: true,
            priority_notify: true,
            sound: true,
            enabled_prayers: PrayerEnabledMap::default(),
            offsets: PrayerOffsetsMap::default(),
        }
    }
}

impl PrayerPrefs {
    pub fn clamped(mut self) -> Self {
        self.geo_mode = if self.geo_mode == "coords" {
            "coords".into()
        } else {
            "city".into()
        };
        self.city = self.city.trim().chars().take(80).collect();
        self.lat = self
            .lat
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-90.0, 90.0));
        self.lon = self
            .lon
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-180.0, 180.0));
        self.timezone = self.timezone.trim().chars().take(64).collect();
        self.method = self.method.min(23);
        self.school = self.school.min(1);
        self.remind_before_min = match self.remind_before_min {
            0 | 5 | 10 | 15 => self.remind_before_min,
            _ => 10,
        };
        self.offsets = self.offsets.clamped();
        self
    }
}

fn default_weather_unit() -> String {
    "c".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WeatherPrefs {
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub country: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    #[serde(default)]
    pub timezone: String,
    #[serde(default = "default_weather_unit")]
    pub unit: String,
    #[serde(default = "default_true")]
    pub show_in_toolbar: bool,
}

impl Default for WeatherPrefs {
    fn default() -> Self {
        Self {
            city: String::new(),
            country: String::new(),
            lat: None,
            lon: None,
            timezone: String::new(),
            unit: default_weather_unit(),
            show_in_toolbar: true,
        }
    }
}

impl WeatherPrefs {
    pub fn clamped(mut self) -> Self {
        self.city = self.city.trim().chars().take(80).collect();
        self.country = self.country.trim().chars().take(60).collect();
        self.lat = self
            .lat
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-90.0, 90.0));
        self.lon = self
            .lon
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-180.0, 180.0));
        self.timezone = self.timezone.trim().chars().take(64).collect();
        self.unit = if self.unit == "f" {
            "f".into()
        } else {
            "c".into()
        };
        self
    }
}

fn default_dictation_hud_position() -> String {
    "center".into()
}

pub fn normalize_dictation_hud_position(value: &str) -> String {
    match value {
        "center" | "above-input" => value.to_string(),
        _ => default_dictation_hud_position(),
    }
}

fn default_dictation_language() -> String {
    "ru".into()
}

pub fn normalize_dictation_language(value: &str) -> String {
    match value {
        "ru" | "auto" | "en" | "uk" => value.to_string(),
        _ => default_dictation_language(),
    }
}

fn default_dictation_double_tap_lock() -> bool {
    true
}

fn default_dictation_stop_word() -> String {
    "стоп".into()
}

pub fn normalize_dictation_stop_word(value: &str) -> String {
    value.trim().chars().take(64).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DictationPrefs {
    #[serde(default = "default_dictation_hud_position")]
    pub hud_position: String,
    #[serde(default = "default_dictation_language")]
    pub language: String,
    #[serde(default)]
    pub input_device_id: String,
    #[serde(default)]
    pub copy_on_insert: bool,
    #[serde(default = "default_dictation_double_tap_lock")]
    pub double_tap_lock: bool,
    #[serde(default = "default_dictation_stop_word")]
    pub stop_word: String,
}

impl Default for DictationPrefs {
    fn default() -> Self {
        Self {
            hud_position: default_dictation_hud_position(),
            language: default_dictation_language(),
            input_device_id: String::new(),
            copy_on_insert: false,
            double_tap_lock: default_dictation_double_tap_lock(),
            stop_word: default_dictation_stop_word(),
        }
    }
}

impl DictationPrefs {
    pub fn clamped(mut self) -> Self {
        self.hud_position = normalize_dictation_hud_position(&self.hud_position);
        self.language = normalize_dictation_language(&self.language);
        self.input_device_id = self.input_device_id.trim().chars().take(256).collect();
        self.stop_word = normalize_dictation_stop_word(&self.stop_word);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowPrefs {
    pub close_outside: bool,
    pub pinned: bool,
    pub autostart: bool,
    #[serde(default = "default_hotkey_hints")]
    pub hotkey_hints: bool,
    /// При открытии панели (Alt+X / трей) — последний выбранный раздел.
    #[serde(default = "default_true")]
    pub remember_last_mode: bool,
    #[serde(default = "default_last_mode")]
    pub last_mode: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    #[serde(default)]
    pub clipboard_w: Option<f64>,
    #[serde(default)]
    pub clipboard_h: Option<f64>,
    #[serde(default = "default_window_position")]
    pub window_position: String,
    #[serde(default = "default_window_monitor")]
    pub window_monitor: String,
    #[serde(default = "default_window_margin")]
    pub window_margin: u32,
    pub features: Features,
    #[serde(default)]
    pub installed_features: InstalledFeatures,
    /// Универсальные namespaced-настройки расширений (`extId -> { key: value }`).
    #[serde(default)]
    pub extension_settings: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    #[serde(default = "default_obsidian_path")]
    pub obsidian_path: String,
    /// Кнопка «в последнюю заметку» в буфере.
    #[serde(default = "default_true")]
    pub obsidian_append_last: bool,
    /// Нагрузка: цвет каждого приложения на полосе. По умолчанию выкл, полоса белая.
    #[serde(default)]
    pub load_color_apps: bool,
    /// Нижняя панель Windows. true — показана. Старые prefs хранили это в features.taskbar.
    #[serde(default = "default_true")]
    pub taskbar_shown: bool,
    /// Меню «Пуск» на клавишу Win. true — открывается. false — Lumen его глушит, и из трея тоже.
    #[serde(default = "default_true")]
    pub win_menu: bool,
    /// Свой тулбар. Виден на экране, только когда `taskbar_shown == false` и `enabled`.
    #[serde(default)]
    pub dock: DockPrefs,
    pub dock_quick_widgets: Vec<QuickWidget>,
    /// Кастомное меню «Пуск».
    #[serde(default)]
    pub start_menu: StartMenuPrefs,
    /// Единая раскладка блоков тулбара и меню «Пуск».
    #[serde(default)]
    pub shell_layout: Option<serde_json::Value>,
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Вид буфера: `grid` или `list`.
    #[serde(default = "default_clipboard_layout")]
    pub clipboard_layout: String,
    /// Попап буфера прячется после вставки. Выкл — окно остаётся, можно вставить ещё.
    #[serde(default = "default_true")]
    pub clipboard_close_on_paste: bool,
    /// Показывать иконку сохранения записи на диск на карточках буфера.
    #[serde(default = "default_true")]
    pub clipboard_show_save_button: bool,
    /// Запомненная папка для сохранения записей буфера на диск. Пустая строка — спрашивать каждый раз.
    #[serde(default)]
    pub clipboard_save_dir: String,
    /// Новое устройство воспроизведения сразу становится выходом по умолчанию.
    #[serde(default = "default_true")]
    pub audio_follow_plug: bool,
    /// Заменяет системную полоску громкости Windows на оверлей Lumen. По умолчанию выкл.
    #[serde(default)]
    pub audio_volume_osd: bool,
    /// Стиль индикатора громкости: `"bar"` (полоска снизу) или `"notch"` (вырез у края экрана).
    #[serde(default = "default_audio_volume_osd_style")]
    pub audio_volume_osd_style: String,
    /// Сторона экрана для стиля `"notch"`: `"left"` или `"right"`.
    #[serde(default = "default_audio_volume_osd_side")]
    pub audio_volume_osd_side: String,
    /// Горячие клавиши: actionId → "ctrl+shift+t" или "" (выкл). Нет ключа = дефолт.
    #[serde(default)]
    pub hotkeys: std::collections::HashMap<String, String>,
    /// COM-порты, которые панель не трогает при автопоиске и ручном выборе.
    #[serde(default)]
    pub panel_ignored_ports: Vec<String>,
    /// Куда Lumen ходит за показаниями. Порт — TCP службы NUT, не COM.
    #[serde(default)]
    pub ups: UpsLink,
    /// ИБП: показывать температуру. По умолчанию выкл — многие модели отдают постоянную заглушку.
    #[serde(default)]
    pub ups_show_temperature: bool,
    /// Приветствие пройдено. В старых prefs поля нет — окно не показываем.
    /// У новой установки `Default` = false, экран один раз.
    #[serde(default = "default_true")]
    pub welcomed: bool,
    /// Переопределения видимости значков трея: устойчивый ключ -> true (видимый) / false (скрытый).
    #[serde(default)]
    pub dock_tray_visibility: std::collections::HashMap<String, bool>,
    /// Порядок значков трея (список устойчивых ключей).
    #[serde(default)]
    pub dock_tray_order: Vec<String>,
    /// Порядок закреплённых значков приложений на тулбаре (устойчивые ключи `pin:<id>`).
    #[serde(default)]
    pub dock_app_order: Vec<String>,
    /// Приложения, закреплённые пользователем в тулбаре Lumen (не меняют папку TaskBar Windows).
    #[serde(default)]
    pub dock_pinned_extra: Vec<DockCustomPin>,
    /// Ключи `pin:<id>` штатных закреплений Windows, откреплённых пользователем в тулбаре Lumen.
    #[serde(default)]
    pub dock_unpinned: Vec<String>,
    /// Настройки плавного перемещения окон по зонам.
    #[serde(default)]
    pub zones: ZonesPrefs,
    /// Одноразовая миграция старых хоткеев зон (Alt+←/→, Alt+[/], Win+↑/↓) на Win+←/→ и Win+PgUp/PgDn.
    #[serde(default)]
    pub zones_hotkeys_v2: bool,
    /// Папка для сохранения скриншотов. Пустая строка — папка по умолчанию (<Pictures>\lumen\screenshot).
    #[serde(default)]
    pub screenshot_dir: String,
    /// Настройки всплывающих уведомлений.
    #[serde(default)]
    pub notifications: NotificationPrefs,
    /// Настройки времени намаза и приоритетных напоминаний.
    #[serde(default)]
    pub prayer: PrayerPrefs,
    /// Настройки фичи «Погода».
    #[serde(default)]
    pub weather: WeatherPrefs,
    /// Настройки фичи «Диктовка».
    #[serde(default)]
    pub dictation: DictationPrefs,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            close_outside: true,
            pinned: false,
            autostart: false,
            hotkey_hints: false,
            remember_last_mode: true,
            last_mode: default_last_mode(),
            x: None,
            y: None,
            w: None,
            h: None,
            clipboard_w: None,
            clipboard_h: None,
            window_position: default_window_position(),
            window_monitor: default_window_monitor(),
            window_margin: default_window_margin(),
            features: Features::default(),
            installed_features: InstalledFeatures::default(),
            extension_settings: BTreeMap::new(),
            obsidian_path: default_obsidian_path(),
            obsidian_append_last: true,
            load_color_apps: false,
            taskbar_shown: true,
            win_menu: true,
            dock: DockPrefs::default(),
            dock_quick_widgets: QuickWidget::DEFAULT.to_vec(),
            start_menu: StartMenuPrefs::default(),
            shell_layout: None,
            theme: default_theme(),
            clipboard_layout: default_clipboard_layout(),
            clipboard_close_on_paste: true,
            clipboard_show_save_button: true,
            clipboard_save_dir: String::new(),
            audio_follow_plug: true,
            audio_volume_osd: false,
            audio_volume_osd_style: default_audio_volume_osd_style(),
            audio_volume_osd_side: default_audio_volume_osd_side(),
            hotkeys: std::collections::HashMap::new(),
            panel_ignored_ports: Vec::new(),
            ups: UpsLink::default(),
            ups_show_temperature: false,
            welcomed: false,
            dock_tray_visibility: std::collections::HashMap::new(),
            dock_tray_order: Vec::new(),
            dock_app_order: Vec::new(),
            dock_pinned_extra: Vec::new(),
            dock_unpinned: Vec::new(),
            zones: ZonesPrefs::default(),
            zones_hotkeys_v2: true,
            screenshot_dir: String::new(),
            notifications: NotificationPrefs::default(),
            prayer: PrayerPrefs::default(),
            weather: WeatherPrefs::default(),
            dictation: DictationPrefs::default(),
        }
    }
}

impl WindowPrefs {
    pub(crate) fn sync_toolbar_clock_format(&mut self) -> bool {
        let Some(blocks) = self
            .shell_layout
            .as_mut()
            .and_then(|layout| layout.get_mut("blocks"))
            .and_then(serde_json::Value::as_array_mut)
        else {
            return false;
        };

        let mut changed = false;
        for block in blocks {
            if block["kind"] != "clock" {
                continue;
            }
            if let Some(settings) = block
                .get_mut("settings")
                .and_then(serde_json::Value::as_object_mut)
            {
                if settings.get("hour24").and_then(serde_json::Value::as_bool)
                    != Some(self.dock.hour24)
                {
                    settings.insert("hour24".into(), self.dock.hour24.into());
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.installed_features.has(id)
    }

    pub fn is_active(&self, id: &str) -> bool {
        crate::core::catalog::available_in_current_build(id)
            && self.is_installed(id)
            && self.features.on(id)
    }

    /// Гарантирует два инварианта:
    /// 1) все базовые фичи (`tier == "default"`) всегда установлены;
    /// 2) неустановленные фичи не могут быть включены.
    pub fn sync_installed_invariant(&mut self) -> bool {
        let mut changed = false;
        for entry in crate::core::catalog::entries() {
            if entry.tier == "default" && !self.installed_features.has(&entry.id) {
                let _ = self.installed_features.set(&entry.id, true);
                changed = true;
            }
            if !self.installed_features.has(&entry.id) && self.features.on(&entry.id) {
                let _ = self.features.set_flag(&entry.id, false);
                changed = true;
            }
        }
        changed
    }
}
