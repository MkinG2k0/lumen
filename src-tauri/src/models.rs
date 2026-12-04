use std::collections::BTreeMap;

use serde::de::Deserializer;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub text: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
    #[serde(default, skip)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDto {
    pub id: String,
    pub kind: String,
    pub text: Option<String>,
    pub thumb: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDisk {
    pub id: String,
    pub kind: String,
    pub text: Option<String>,
    pub image_file: Option<String>,
    pub thumb_file: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
    pub hash: String,
}

#[derive(Debug, Clone)]
pub struct ClipStore {
    pub items: Vec<ClipDisk>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadHit {
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
    pub gpu: f32,
    pub gpu_mem: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineStats {
    pub cpu: f32,
    pub cpu_name: String,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: u64,
    pub cores: Vec<f32>,
    /// 0 — нет деления, 1 — P, 2 — E. Пусто, если процессор не гибридный.
    pub core_kinds: Vec<u8>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu_name: String,
    pub gpu_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mem_used: u64,
    pub gpu_mem_total: u64,
    pub gpu_mhz: u64,
    pub uptime_secs: u64,
    pub node_mem: u64,
    pub node_top: Vec<LoadHit>,
    pub cpu_top: Vec<LoadHit>,
    pub ram_top: Vec<LoadHit>,
    pub gpu_top: Vec<LoadHit>,
}

impl MachineStats {
    pub fn empty() -> Self {
        Self {
            cpu: 0.0,
            cpu_name: String::new(),
            cpu_temp: None,
            cpu_watts: None,
            cpu_mhz: 0,
            cores: Vec::new(),
            core_kinds: Vec::new(),
            mem_used: 0,
            mem_total: 0,
            gpu_name: String::new(),
            gpu_load: None,
            gpu_temp: None,
            gpu_watts: None,
            gpu_mem_used: 0,
            gpu_mem_total: 0,
            gpu_mhz: 0,
            uptime_secs: 0,
            node_mem: 0,
            node_top: Vec::new(),
            cpu_top: Vec::new(),
            ram_top: Vec::new(),
            gpu_top: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CaptureSession {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub text: String,
    pub preview: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorStatus {
    pub running: bool,
    pub process_count: u32,
    pub memory_mb: u64,
    pub plan: Option<String>,
    pub subscription: Option<String>,
    pub auto_percent: Option<f64>,
    pub api_percent: Option<f64>,
    pub total_percent: Option<f64>,
    pub unlimited: Option<bool>,
    pub cycle_end: Option<String>,
    pub on_demand: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrokProduct {
    pub name: String,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrokUsage {
    pub used_percent: f64,
    pub period_end: Option<String>,
    pub products: Vec<GrokProduct>,
    pub extra_usd: Option<f64>,
    pub extra_cap_usd: Option<f64>,
    pub credit_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub saved: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfigStatus {
    pub saved: bool,
    pub hint: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub shortcut_error: Option<String>,
}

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
            .unwrap_or_else(|| crate::catalog::default_on(id))
    }

    pub fn set_flag(&mut self, id: &str, value: bool) -> Result<(), String> {
        if !crate::catalog::known(id) {
            return Err("Неизвестная фича".into());
        }
        self.flags.insert(id.to_string(), value);
        Ok(())
    }

    pub fn rows(&self) -> Vec<(String, bool)> {
        crate::catalog::entries()
            .iter()
            .map(|entry| (entry.id.clone(), self.on(&entry.id)))
            .collect()
    }
}

impl Default for Features {
    fn default() -> Self {
        let mut flags = BTreeMap::new();
        for entry in crate::catalog::entries() {
            flags.insert(entry.id.clone(), entry.default);
        }
        Self { flags }
    }
}

impl Serialize for Features {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries = crate::catalog::entries();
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
            if crate::catalog::known(&id) {
                features.flags.insert(id, value);
            }
        }
        Ok(features)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugLogLine {
    pub at: i64,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugProcess {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
    pub path: String,
    pub self_process: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSnapshot {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub pid: u32,
    pub root: String,
    pub exe_path: String,
    pub open_mode: String,
    pub pinned: bool,
    pub close_outside: bool,
    pub autostart: bool,
    pub hotkey_hints: bool,
    pub theme: String,
    pub window_w: Option<f64>,
    pub window_h: Option<f64>,
    pub obsidian_path: String,
    pub features: Vec<DebugFeatureFlag>,
    pub clips: usize,
    pub notes: usize,
    pub chats: usize,
    pub panel_linked: bool,
    pub panel_port: Option<String>,
    pub panel_port_pref: Option<String>,
    pub panel_host: String,
    pub panel_frame_err: Option<String>,
    pub shortcut_error: Option<String>,
    pub windows: Vec<String>,
    pub lumen_process_count: u32,
    pub lumen_memory: u64,
    pub lumen_cpu: f32,
    pub processes: Vec<DebugProcess>,
    pub system: MachineStats,
    pub logs: Vec<DebugLogLine>,
    pub collected_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugFeatureFlag {
    pub id: String,
    pub on: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    pub text: String,
    pub images: Vec<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThread {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurn {
    pub chats: Vec<ChatThread>,
    pub active_id: String,
}

fn default_hotkey_hints() -> bool {
    true
}

fn default_obsidian_path() -> String {
    String::from(r"D:\Data\Obsidian Vault")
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
        }
    }
}

impl DockPrefs {
    pub fn clamped(mut self) -> Self {
        self.height = self.height.clamp(40, 72);
        self.icon = self.icon.clamp(16, 32);
        self.radius = self.radius.clamp(0, 36);
        self.opacity = self.opacity.clamp(40, 100);
        self.margin = self.margin.clamp(0, 32);
        self.gap = self.gap.clamp(0, 16);
        self.label_len = self.label_len.clamp(4, 36);
        self.show_ms = self.show_ms.clamp(0, 1500);
        self.hide_ms = self.hide_ms.clamp(0, 1500);
        self.reveal_zone = self.reveal_zone.clamp(8, 240);
        self.peek = self.peek.clamp(0, 24);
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
        self
    }
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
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
            welcomed: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RegionArgs {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", now_ms(), n)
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

fn default_true() -> bool {
    true
}

fn default_shape() -> String {
    "bar".into()
}

fn default_card_font() -> String {
    "inherit".into()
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

fn default_one() -> u8 {
    1
}

fn default_two() -> u8 {
    2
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
    pub city: String,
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
    pub devices: Vec<crate::devices::DeviceBattery>,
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPortInfo {
    pub name: String,
    pub ch340: bool,
    pub product: Option<String>,
}

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::WindowPrefs;

    #[test]
    fn old_prefs_keep_the_win_menu() {
        let prefs: WindowPrefs = serde_json::from_str("{}").expect("prefs");
        assert!(prefs.win_menu);
        assert!(prefs.welcomed);
        assert!(!WindowPrefs::default().welcomed);
    }

    #[test]
    fn empty_features_json_keeps_defaults() {
        let features: super::Features = serde_json::from_str("{}").expect("features");
        let defaults = super::Features::default();
        for (id, on) in defaults.rows() {
            assert_eq!(features.on(&id), on, "{id}");
        }
    }

    #[test]
    fn partial_features_json_overrides_one_flag() {
        let features: super::Features =
            serde_json::from_str(r#"{"capture":true,"clipboard":false}"#).expect("features");
        assert!(features.on("capture"));
        assert!(!features.on("clipboard"));
        assert!(features.on("load"));
        assert!(!features.on("notes"));
    }

    #[test]
    fn every_flag_roundtrips_and_unknown_is_rejected() {
        let defaults = super::Features::default();
        assert!(defaults.rows().len() >= 15);
        for (id, on) in defaults.rows() {
            let mut next = defaults.clone();
            next.set_flag(&id, !on).expect(&id);
            assert_eq!(next.on(&id), !on, "{id}");
        }
        assert!(defaults.clone().set_flag("nope", true).is_err());
        assert!(!defaults.on("nope"));
    }
}
