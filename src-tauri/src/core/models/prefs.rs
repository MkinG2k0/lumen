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

fn default_hotkey_hints() -> bool {
    true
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
    String::from("graphite")
}

fn default_clipboard_layout() -> String {
    String::from("grid")
}

pub fn normalize_theme(value: &str) -> String {
    match value {
        "midnight" | "ember" | "chalk" | "graphite" => value.to_string(),
        _ => default_theme(),
    }
}

pub fn normalize_clipboard_layout(value: &str) -> String {
    match value {
        "list" | "grid" => value.to_string(),
        _ => default_clipboard_layout(),
    }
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
        "windows" | "windows-light" | "lumen" | "midnight" => value.to_string(),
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
    pub minimize_active: bool,
    #[serde(default = "default_true")]
    pub preview: bool,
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
            minimize_active: true,
            preview: true,
            over_fullscreen: false,
            auto_hide: false,
            show_ms: default_slide_ms(),
            hide_ms: default_slide_ms(),
            reveal_zone: default_reveal_zone(),
            peek: 0,
            monitor: default_dock_monitor(),
            apps_edge: default_apps_edge(),
            tools_place: default_tools_place(),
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
        self.peek = self.peek.clamp(0, 400);
        if self.monitor != "cursor" {
            self.monitor = default_dock_monitor();
        }
        self.apps_edge = dock_edge(&self.apps_edge);
        self.tools_place = tools_place(&self.tools_place);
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
    #[serde(default)]
    pub remember_last_mode: bool,
    #[serde(default = "default_last_mode")]
    pub last_mode: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub features: Features,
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
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Вид буфера: `grid` или `list`.
    #[serde(default = "default_clipboard_layout")]
    pub clipboard_layout: String,
    /// Попап буфера прячется после вставки. Выкл — окно остаётся, можно вставить ещё.
    #[serde(default = "default_true")]
    pub clipboard_close_on_paste: bool,
    /// Новое устройство воспроизведения сразу становится выходом по умолчанию.
    #[serde(default = "default_true")]
    pub audio_follow_plug: bool,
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
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            close_outside: false,
            pinned: false,
            autostart: false,
            hotkey_hints: true,
            remember_last_mode: false,
            last_mode: default_last_mode(),
            x: None,
            y: None,
            w: None,
            h: None,
            features: Features::default(),
            obsidian_path: default_obsidian_path(),
            obsidian_append_last: true,
            load_color_apps: false,
            taskbar_shown: true,
            win_menu: true,
            dock: DockPrefs::default(),
            theme: default_theme(),
            clipboard_layout: default_clipboard_layout(),
            clipboard_close_on_paste: true,
            audio_follow_plug: true,
            hotkeys: std::collections::HashMap::new(),
            panel_ignored_ports: Vec::new(),
            ups: UpsLink::default(),
            ups_show_temperature: false,
            welcomed: false,
        }
    }
}
