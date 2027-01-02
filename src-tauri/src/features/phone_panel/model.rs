use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub const DEFAULT_PHONE_PANEL_PORT: u16 = 18768;
const CONFIG_FILE: &str = "phone_panel.json";

pub const ALLOWED_WIDGET_KINDS: &[&str] = &[
    "fps",
    "cpu",
    "gpu",
    "ram",
    "vram",
    "network",
    "disks",
    "media",
    "volume",
    "clock",
    "weather",
    "devices",
    "prayer",
    "ups",
    "top_procs",
    "text",
];

fn default_true() -> bool {
    true
}

fn default_port() -> u16 {
    DEFAULT_PHONE_PANEL_PORT
}

fn default_refresh_ms() -> u32 {
    500
}

fn default_screen_fps() -> u8 {
    60
}

fn default_screen_quality() -> u8 {
    72
}

fn default_screen_max_width() -> u16 {
    1280
}

fn default_orientation() -> String {
    "landscape".to_string()
}

fn default_cols() -> u8 {
    12
}

fn default_rows() -> u8 {
    6
}

fn default_variant() -> String {
    "detailed".to_string()
}

fn default_radius() -> u8 {
    18
}

fn default_gap() -> u8 {
    10
}

fn default_font_scale() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelTheme {
    #[serde(default = "default_theme_preset")]
    pub preset: String,
    #[serde(default = "default_bg")]
    pub bg: String,
    #[serde(default = "default_card")]
    pub card: String,
    #[serde(default = "default_ink")]
    pub ink: String,
    #[serde(default = "default_muted")]
    pub muted: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_radius")]
    pub radius: u8,
    #[serde(default = "default_gap")]
    pub gap: u8,
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
}

fn default_theme_preset() -> String {
    "amoled".to_string()
}
fn default_bg() -> String {
    "#000000".to_string()
}
fn default_card() -> String {
    "#0e0f13".to_string()
}
fn default_ink() -> String {
    "#f4f6fa".to_string()
}
fn default_muted() -> String {
    "#8e95a5".to_string()
}
fn default_accent() -> String {
    "#38bdf8".to_string()
}

impl Default for PhonePanelTheme {
    fn default() -> Self {
        Self {
            preset: default_theme_preset(),
            bg: default_bg(),
            card: default_card(),
            ink: default_ink(),
            muted: default_muted(),
            accent: default_accent(),
            radius: default_radius(),
            gap: default_gap(),
            font_scale: default_font_scale(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneWidgetOpts {
    #[serde(default = "default_true")]
    pub show_label: bool,
    #[serde(default = "default_true")]
    pub show_graph: bool,
    #[serde(default = "default_true")]
    pub show_sub: bool,
    #[serde(default = "default_true")]
    pub show_temp: bool,
    #[serde(default = "default_true")]
    pub show_watts: bool,
    #[serde(default = "default_true")]
    pub show_cores: bool,
    #[serde(default = "default_true")]
    pub show_lows: bool,
    #[serde(default = "default_true")]
    pub show_art: bool,
    #[serde(default = "default_true")]
    pub show_controls: bool,
    #[serde(default = "default_true")]
    pub show_seconds: bool,
    #[serde(default = "default_true")]
    pub show_date: bool,
    #[serde(default)]
    pub custom_text: String,
    #[serde(default = "default_variant")]
    pub variant: String,
}

impl Default for PhoneWidgetOpts {
    fn default() -> Self {
        Self {
            show_label: true,
            show_graph: true,
            show_sub: true,
            show_temp: true,
            show_watts: true,
            show_cores: false,
            show_lows: true,
            show_art: true,
            show_controls: true,
            show_seconds: true,
            show_date: true,
            custom_text: String::new(),
            variant: default_variant(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelWidget {
    pub id: String,
    pub kind: String,
    pub col: u8,
    pub row: u8,
    pub w: u8,
    pub h: u8,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub opts: PhoneWidgetOpts,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelPage {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub widgets: Vec<PhonePanelWidget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelProfile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_orientation")]
    pub orientation: String,
    #[serde(default = "default_cols")]
    pub cols: u8,
    #[serde(default = "default_rows")]
    pub rows: u8,
    #[serde(default)]
    pub theme: PhonePanelTheme,
    #[serde(default = "default_true")]
    pub show_header: bool,
    #[serde(default = "default_true")]
    pub show_page_dots: bool,
    #[serde(default = "default_true")]
    pub pixel_shift: bool,
    #[serde(default = "default_true")]
    pub wake_lock: bool,
    #[serde(default)]
    pub pages: Vec<PhonePanelPage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub token: String,
    #[serde(default = "default_true")]
    pub require_token: bool,
    #[serde(default = "default_refresh_ms")]
    pub refresh_ms: u32,
    #[serde(default = "default_true")]
    pub usb_power_sync: bool,
    #[serde(default)]
    pub screen_monitor_id: String,
    #[serde(default = "default_screen_fps")]
    pub screen_fps: u8,
    #[serde(default = "default_screen_quality")]
    pub screen_quality: u8,
    #[serde(default = "default_screen_max_width")]
    pub screen_max_width: u16,
    #[serde(default = "default_true")]
    pub screen_auto_switch: bool,
    #[serde(default)]
    pub active_profile_id: String,
    #[serde(default)]
    pub device_profiles: HashMap<String, String>,
    #[serde(default)]
    pub profiles: Vec<PhonePanelProfile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelClientInfo {
    pub id: String,
    pub ip: String,
    pub label: String,
    pub viewport: String,
    pub connected_secs: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelStatus {
    pub running: bool,
    pub enabled: bool,
    pub port: u16,
    pub url: String,
    pub urls: Vec<String>,
    pub pc_name: String,
    pub token: String,
    pub require_token: bool,
    pub clients: Vec<PhonePanelClientInfo>,
    pub active_profile_id: String,
    pub active_profile_name: String,
}

pub fn generate_panel_token() -> String {
    let mut h1 = RandomState::new().build_hasher();
    let mut h2 = RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h1.write_u128(nanos);
    h1.write_u32(std::process::id());
    h2.write_u128(nanos.rotate_left(29));
    h2.write(b"lumen-phone-panel");
    format!("{:016x}{:016x}", h1.finish(), h2.finish())
}

fn widget(
    id: &str,
    kind: &str,
    col: u8,
    row: u8,
    w: u8,
    h: u8,
    title: &str,
    accent: &str,
    opts: PhoneWidgetOpts,
) -> PhonePanelWidget {
    PhonePanelWidget {
        id: id.to_string(),
        kind: kind.to_string(),
        col,
        row,
        w,
        h,
        title: title.to_string(),
        accent: accent.to_string(),
        opts,
    }
}

pub fn preset_gaming_hud() -> PhonePanelProfile {
    PhonePanelProfile {
        id: "gaming-hud".into(),
        name: "Игровой HUD".into(),
        orientation: "landscape".into(),
        cols: 12,
        rows: 6,
        theme: PhonePanelTheme {
            preset: "amoled".into(),
            bg: "#000000".into(),
            card: "#0d0f14".into(),
            ink: "#f4f6fa".into(),
            muted: "#8c94a6".into(),
            accent: "#22d3ee".into(),
            radius: 18,
            gap: 10,
            font_scale: 1.0,
        },
        show_header: false,
        show_page_dots: true,
        pixel_shift: true,
        wake_lock: true,
        pages: vec![
            PhonePanelPage {
                id: "p-main".into(),
                title: "Игра и ПК".into(),
                widgets: vec![
                    widget("w-fps", "fps", 0, 0, 6, 4, "FPS", "#22d3ee", PhoneWidgetOpts::default()),
                    widget("w-cpu", "cpu", 6, 0, 3, 2, "CPU", "#60a5fa", PhoneWidgetOpts::default()),
                    widget("w-gpu", "gpu", 9, 0, 3, 2, "GPU", "#34d399", PhoneWidgetOpts::default()),
                    widget("w-ram", "ram", 6, 2, 3, 2, "RAM", "#a78bfa", PhoneWidgetOpts::default()),
                    widget("w-vol", "volume", 9, 2, 3, 2, "Звук", "#f59e0b", PhoneWidgetOpts::default()),
                    widget("w-media", "media", 0, 4, 8, 2, "Медиа", "#f472b6", PhoneWidgetOpts::default()),
                    widget("w-clock", "clock", 8, 4, 4, 2, "Время", "", PhoneWidgetOpts::default()),
                ],
            },
            PhonePanelPage {
                id: "p-system".into(),
                title: "Система и стол".into(),
                widgets: vec![
                    widget("w-net", "network", 0, 0, 4, 3, "Сеть", "#38bdf8", PhoneWidgetOpts::default()),
                    widget("w-disks", "disks", 4, 0, 4, 3, "Диски", "#a78bfa", PhoneWidgetOpts::default()),
                    widget("w-top", "top_procs", 8, 0, 4, 3, "Топ процессов", "#fb7185", PhoneWidgetOpts::default()),
                    widget("w-weather", "weather", 0, 3, 4, 3, "Погода", "#fbbf24", PhoneWidgetOpts::default()),
                    widget("w-dev", "devices", 4, 3, 4, 3, "Устройства", "#34d399", PhoneWidgetOpts::default()),
                    widget("w-vram", "vram", 8, 3, 4, 3, "VRAM", "#22d3ee", PhoneWidgetOpts::default()),
                ],
            },
        ],
    }
}

pub fn preset_pc_monitor() -> PhonePanelProfile {
    let mut cpu_opts = PhoneWidgetOpts::default();
    cpu_opts.show_cores = true;
    PhonePanelProfile {
        id: "pc-monitor".into(),
        name: "Мониторинг ПК".into(),
        orientation: "landscape".into(),
        cols: 12,
        rows: 6,
        theme: PhonePanelTheme {
            preset: "midnight".into(),
            bg: "#07090f".into(),
            card: "#111521".into(),
            ink: "#eef2ff".into(),
            muted: "#8b95b0".into(),
            accent: "#60a5fa".into(),
            radius: 16,
            gap: 10,
            font_scale: 1.0,
        },
        show_header: true,
        show_page_dots: true,
        pixel_shift: true,
        wake_lock: true,
        pages: vec![PhonePanelPage {
            id: "p-mon".into(),
            title: "Железо".into(),
            widgets: vec![
                widget("m-cpu", "cpu", 0, 0, 6, 3, "Процессор", "#60a5fa", cpu_opts),
                widget("m-gpu", "gpu", 6, 0, 6, 3, "Видеокарта", "#34d399", PhoneWidgetOpts::default()),
                widget("m-ram", "ram", 0, 3, 4, 3, "Память", "#a78bfa", PhoneWidgetOpts::default()),
                widget("m-net", "network", 4, 3, 4, 3, "Сеть", "#38bdf8", PhoneWidgetOpts::default()),
                widget("m-top", "top_procs", 8, 3, 4, 3, "Процессы", "#fb7185", PhoneWidgetOpts::default()),
            ],
        }],
    }
}

pub fn preset_portrait_desk() -> PhonePanelProfile {
    PhonePanelProfile {
        id: "portrait-desk".into(),
        name: "Вертикальный стол".into(),
        orientation: "portrait".into(),
        cols: 6,
        rows: 12,
        theme: PhonePanelTheme {
            preset: "amoled".into(),
            bg: "#000000".into(),
            card: "#101218".into(),
            ink: "#f5f7fb".into(),
            muted: "#8a92a4".into(),
            accent: "#a78bfa".into(),
            radius: 20,
            gap: 10,
            font_scale: 1.0,
        },
        show_header: false,
        show_page_dots: true,
        pixel_shift: true,
        wake_lock: true,
        pages: vec![PhonePanelPage {
            id: "p-vert".into(),
            title: "Главный".into(),
            widgets: vec![
                widget("v-clock", "clock", 0, 0, 6, 2, "Время", "", PhoneWidgetOpts::default()),
                widget("v-fps", "fps", 0, 2, 6, 3, "FPS", "#22d3ee", PhoneWidgetOpts::default()),
                widget("v-cpu", "cpu", 0, 5, 3, 2, "CPU", "#60a5fa", PhoneWidgetOpts::default()),
                widget("v-gpu", "gpu", 3, 5, 3, 2, "GPU", "#34d399", PhoneWidgetOpts::default()),
                widget("v-ram", "ram", 0, 7, 3, 2, "RAM", "#a78bfa", PhoneWidgetOpts::default()),
                widget("v-vol", "volume", 3, 7, 3, 2, "Звук", "#f59e0b", PhoneWidgetOpts::default()),
                widget("v-media", "media", 0, 9, 6, 3, "Медиа", "#f472b6", PhoneWidgetOpts::default()),
            ],
        }],
    }
}

pub fn default_presets() -> Vec<PhonePanelProfile> {
    vec![
        preset_gaming_hud(),
        preset_pc_monitor(),
        preset_portrait_desk(),
    ]
}

impl Default for PhonePanelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: DEFAULT_PHONE_PANEL_PORT,
            token: generate_panel_token(),
            require_token: true,
            refresh_ms: default_refresh_ms(),
            usb_power_sync: true,
            screen_monitor_id: String::new(),
            screen_fps: default_screen_fps(),
            screen_quality: default_screen_quality(),
            screen_max_width: default_screen_max_width(),
            screen_auto_switch: true,
            active_profile_id: "gaming-hud".into(),
            device_profiles: HashMap::new(),
            profiles: default_presets(),
        }
    }
}

fn clean_hex(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if body.len() == 6 && body.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", body.to_ascii_lowercase())
    } else {
        fallback.to_string()
    }
}

pub fn sanitize_profile(mut profile: PhonePanelProfile) -> PhonePanelProfile {
    if profile.id.trim().is_empty() {
        profile.id = "custom".into();
    }
    if profile.name.trim().is_empty() {
        profile.name = "Профиль".into();
    }
    profile.orientation = match profile.orientation.trim() {
        "portrait" => "portrait".into(),
        "tablet" => "tablet".into(),
        _ => "landscape".into(),
    };
    profile.cols = profile.cols.clamp(4, 16);
    profile.rows = profile.rows.clamp(4, 16);

    profile.theme.bg = clean_hex(&profile.theme.bg, "#000000");
    profile.theme.card = clean_hex(&profile.theme.card, "#0e0f13");
    profile.theme.ink = clean_hex(&profile.theme.ink, "#f4f6fa");
    profile.theme.muted = clean_hex(&profile.theme.muted, "#8e95a5");
    profile.theme.accent = clean_hex(&profile.theme.accent, "#38bdf8");
    profile.theme.radius = profile.theme.radius.clamp(0, 32);
    profile.theme.gap = profile.theme.gap.clamp(2, 24);
    profile.theme.font_scale = profile.theme.font_scale.clamp(0.75, 1.45);

    if profile.pages.is_empty() {
        profile.pages.push(PhonePanelPage {
            id: "page-1".into(),
            title: "Главный".into(),
            widgets: Vec::new(),
        });
    }
    profile.pages.truncate(8);

    let cols = profile.cols;
    let rows = profile.rows;
    for (p_idx, page) in profile.pages.iter_mut().enumerate() {
        if page.id.trim().is_empty() {
            page.id = format!("page-{}", p_idx + 1);
        }
        if page.title.trim().is_empty() {
            page.title = format!("Экран {}", p_idx + 1);
        }
        let mut clean_widgets = Vec::new();
        for (w_idx, mut w) in page.widgets.drain(..).enumerate() {
            if !ALLOWED_WIDGET_KINDS.contains(&w.kind.as_str()) {
                continue;
            }
            if w.id.trim().is_empty() {
                w.id = format!("w-{}-{}", p_idx + 1, w_idx + 1);
            }
            w.w = w.w.clamp(1, cols);
            w.h = w.h.clamp(1, rows);
            w.col = w.col.min(cols.saturating_sub(w.w));
            w.row = w.row.min(rows.saturating_sub(w.h));
            if !w.accent.trim().is_empty() {
                w.accent = clean_hex(&w.accent, "");
            }
            clean_widgets.push(w);
            if clean_widgets.len() >= 24 {
                break;
            }
        }
        page.widgets = clean_widgets;
    }
    profile
}

pub fn sanitize_config(mut cfg: PhonePanelConfig) -> PhonePanelConfig {
    if cfg.port == 0 {
        cfg.port = DEFAULT_PHONE_PANEL_PORT;
    }
    if cfg.token.trim().len() < 12 {
        cfg.token = generate_panel_token();
    }
    cfg.refresh_ms = cfg.refresh_ms.clamp(250, 2000);
    cfg.screen_fps = cfg.screen_fps.clamp(10, 60);
    cfg.screen_quality = cfg.screen_quality.clamp(35, 92);
    cfg.screen_max_width = cfg.screen_max_width.clamp(480, 1920);
    if cfg.profiles.is_empty() {
        cfg.profiles = default_presets();
    }
    cfg.profiles = cfg
        .profiles
        .into_iter()
        .take(12)
        .map(sanitize_profile)
        .collect();
    if !cfg
        .profiles
        .iter()
        .any(|p| p.id == cfg.active_profile_id)
    {
        cfg.active_profile_id = cfg
            .profiles
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "gaming-hud".into());
    }
    let valid_ids: std::collections::HashSet<String> =
        cfg.profiles.iter().map(|p| p.id.clone()).collect();
    cfg.device_profiles
        .retain(|k, v| !k.trim().is_empty() && valid_ids.contains(v));
    cfg
}

impl PhonePanelConfig {
    pub fn active_profile(&self) -> &PhonePanelProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn profile_for_device(&self, device_id: Option<&str>) -> &PhonePanelProfile {
        if let Some(did) = device_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(pid) = self.device_profiles.get(did) {
                if let Some(prof) = self.profiles.iter().find(|p| p.id == *pid) {
                    return prof;
                }
            }
        }
        self.active_profile()
    }

    pub fn has_widget_kind(&self, kind: &str) -> bool {
        self.profiles
            .iter()
            .any(|prof| prof.pages.iter().any(|p| p.widgets.iter().any(|w| w.kind == kind)))
    }
}

pub fn load(root: &Path) -> PhonePanelConfig {
    let path = root.join(CONFIG_FILE);
    let parsed = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PhonePanelConfig>(&bytes).ok());
    let cfg = sanitize_config(parsed.unwrap_or_default());
    if !path.exists() {
        let _ = save(root, &cfg);
    }
    cfg
}

pub fn save(root: &Path, cfg: &PhonePanelConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(root.join(CONFIG_FILE), bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid_and_has_presets() {
        let cfg = PhonePanelConfig::default();
        assert!(cfg.token.len() >= 16);
        assert!(cfg.usb_power_sync);
        assert!(cfg.profiles.len() >= 3);
        assert_eq!(cfg.active_profile().id, "gaming-hud");
        assert!(cfg.has_widget_kind("fps"));
        assert!(cfg.has_widget_kind("media"));
    }

    #[test]
    fn sanitize_clamps_widget_bounds_and_drops_unknown_kinds() {
        let mut cfg = PhonePanelConfig::default();
        cfg.refresh_ms = 10;
        cfg.profiles[0].cols = 12;
        cfg.profiles[0].rows = 6;
        cfg.profiles[0].pages[0].widgets.push(PhonePanelWidget {
            id: "oob".into(),
            kind: "cpu".into(),
            col: 20,
            row: 20,
            w: 50,
            h: 50,
            title: "CPU".into(),
            accent: "not-a-color".into(),
            opts: PhoneWidgetOpts::default(),
        });
        cfg.profiles[0].pages[0].widgets.push(PhonePanelWidget {
            id: "bad".into(),
            kind: "unknown_widget".into(),
            col: 0,
            row: 0,
            w: 2,
            h: 2,
            title: "".into(),
            accent: "".into(),
            opts: PhoneWidgetOpts::default(),
        });

        let clean = sanitize_config(cfg);
        assert_eq!(clean.refresh_ms, 250);
        let widgets = &clean.profiles[0].pages[0].widgets;
        assert!(!widgets.iter().any(|w| w.id == "bad"));
        let oob = widgets.iter().find(|w| w.id == "oob").unwrap();
        assert_eq!(oob.w, 12);
        assert_eq!(oob.h, 6);
        assert_eq!(oob.col, 0);
        assert_eq!(oob.row, 0);
        assert_eq!(oob.accent, "");
    }
}
