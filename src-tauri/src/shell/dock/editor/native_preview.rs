//! Оффскрин-рендер реальных нативных компонентов Lumen (тулбар, меню «Пуск», виджеты)
//! для 1:1 предпросмотра в конструкторе `dock-editor`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::EDITOR_LABEL;
use crate::core::models::{DockPrefs, StartMenuPrefs};
use crate::core::state::{guard, AppState};
use crate::features::phone_companion;
use crate::features::prayer::{self, PrayerStatus};
use crate::features::ups::{UpsState, UpsStatus};
use crate::features::weather::{self, WeatherStatus};
use crate::shell::dock::commands::dock_snapshot_sync;
use crate::shell::dock::native_bar::{
    measure_bar_width, now_clock, paint_bar, BarRenderState, BarRole, DockHit, ToolbarConfig,
};
use crate::shell::dock::sensors_model::{self, SensorsBundle};
use crate::shell::dock::start_menu::{
    editor_preview_view, now_date_clock, paint_editor_preview, PhoneWidgetData, SidebarCard,
};
use crate::shell::dock::start_menu_catalog::{self, StartMenuCatalogSnapshot};
use crate::shell::dock::DockSnapshot;
use crate::shell::native_ui::gpu::with_gpu;
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::theme::{DockPalette, Rect};

const SOURCE_CACHE_TTL: Duration = Duration::from_secs(20);
const MAX_PREVIEW_DIM_PX: f32 = 4096.0;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorPreviewItemKind {
    BarApps,
    BarTools,
    BarSensors,
    StartMain,
    StartSidebar,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreviewItemRequest {
    pub id: String,
    pub kind: EditorPreviewItemKind,
    #[serde(default)]
    pub sidebar_kind: Option<String>,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub settings: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreviewRequest {
    pub dock: DockPrefs,
    pub start_menu: StartMenuPrefs,
    #[serde(default)]
    pub shell_layout: Option<serde_json::Value>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub start_open: bool,
    pub items: Vec<EditorPreviewItemRequest>,
}

fn default_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreviewHit {
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreviewItemResult {
    pub id: String,
    pub data_url: String,
    pub width: f32,
    pub height: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<EditorPreviewHit>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreviewResponse {
    pub items: Vec<EditorPreviewItemResult>,
}

#[derive(Clone)]
struct CachedPreviewSources {
    fetched_at: Instant,
    generation: u64,
    snap: DockSnapshot,
    catalog: StartMenuCatalogSnapshot,
    weather: Option<WeatherStatus>,
    prayer: Option<PrayerStatus>,
    ups: Option<UpsStatus>,
    phone: PhoneWidgetData,
    phone_device_id: Option<String>,
}

static SOURCES_GEN: AtomicU64 = AtomicU64::new(1);
static SOURCES_CACHE: OnceLock<Mutex<Option<CachedPreviewSources>>> = OnceLock::new();

fn sources_slot() -> &'static Mutex<Option<CachedPreviewSources>> {
    SOURCES_CACHE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn clear_sources() {
    SOURCES_GEN.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut slot) = sources_slot().lock() {
        *slot = None;
    }
}

fn load_or_init_sources(
    app: &AppHandle,
    want_phone: bool,
    phone_device_id: Option<String>,
) -> (CachedPreviewSources, bool) {
    let cur_gen = SOURCES_GEN.load(Ordering::SeqCst);
    if let Ok(slot) = sources_slot().lock() {
        if let Some(cached) = slot.as_ref() {
            if cached.generation == cur_gen
                && cached.fetched_at.elapsed() < SOURCE_CACHE_TTL
                && cached.phone_device_id == phone_device_id
            {
                return (cached.clone(), false);
            }
        }
    }

    let (
        root,
        vis,
        tray_order,
        app_order,
        custom_pins,
        unpinned,
        group_apps,
    ) = {
        let state = app.state::<AppState>();
        let prefs = guard(&state.prefs);
        (
            state.root.clone(),
            prefs.dock_tray_visibility.clone(),
            prefs.dock_tray_order.clone(),
            prefs.dock_app_order.clone(),
            prefs.dock_pinned_extra.clone(),
            prefs.dock_unpinned.clone(),
            prefs.dock.group_apps,
        )
    };

    let snap = dock_snapshot_sync(
        vis,
        tray_order,
        app_order,
        custom_pins,
        unpinned,
        group_apps,
        true,
        true,
    );
    let catalog = start_menu_catalog::get_snapshot(&root, false);
    let weather = weather::cached_status(app);
    let prayer = prayer::cached_status(app);
    let ups = app
        .try_state::<UpsState>()
        .and_then(|u| guard(&u.latest).clone());
    let mut phone = PhoneWidgetData::default();
    phone.filter = "all";

    let fresh = CachedPreviewSources {
        fetched_at: Instant::now(),
        generation: cur_gen,
        snap,
        catalog,
        weather,
        prayer,
        ups,
        phone,
        phone_device_id,
    };

    if let Ok(mut slot) = sources_slot().lock() {
        if SOURCES_GEN.load(Ordering::SeqCst) == cur_gen {
            *slot = Some(fresh.clone());
        }
    }

    let should_refresh_async = want_phone || fresh.weather.is_none() || fresh.prayer.is_none();
    (fresh, should_refresh_async)
}

fn spawn_async_source_refresh(
    app: AppHandle,
    generation: u64,
    need_weather: bool,
    need_prayer: bool,
    need_phone: bool,
    phone_device_id: Option<String>,
) {
    if !need_weather && !need_prayer && !need_phone {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut updated = false;

        if need_weather && SOURCES_GEN.load(Ordering::SeqCst) == generation {
            if let Ok(wt) = weather::weather_status(app.clone()).await {
                if update_cached_sources(generation, |src| src.weather = Some(wt)) {
                    updated = true;
                }
            }
        }

        if need_prayer && SOURCES_GEN.load(Ordering::SeqCst) == generation {
            if let Ok(pr) = prayer::prayer_status(app.clone()).await {
                if update_cached_sources(generation, |src| src.prayer = Some(pr)) {
                    updated = true;
                }
            }
        }

        if need_phone && SOURCES_GEN.load(Ordering::SeqCst) == generation {
            let info = phone_companion::phone_companion_info(app.clone()).await.ok();
            let paired = info.as_ref().is_some_and(|i| i.paired);
            if info.is_some() {
                if update_cached_sources(generation, |src| src.phone.info = info) {
                    updated = true;
                }
            }
            if paired && SOURCES_GEN.load(Ordering::SeqCst) == generation {
                let live =
                    phone_companion::status_for_device(app.clone(), phone_device_id.clone())
                        .await
                        .ok();
                let media = phone_companion::media_for_device(
                    app.clone(),
                    phone_device_id.clone(),
                    Some(12),
                )
                .await
                .unwrap_or_default();
                let thumb_ids: Vec<String> = media.iter().take(9).map(|m| m.id.clone()).collect();
                if update_cached_sources(generation, |src| {
                    src.phone.live = live;
                    src.phone.media = media;
                    src.phone.thumbs.clear();
                }) {
                    updated = true;
                }
                if updated {
                    emit_sources_updated(&app);
                    updated = false;
                }
                for id in thumb_ids {
                    if SOURCES_GEN.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    if let Ok(url) = phone_companion::thumb_for_device(
                        app.clone(),
                        phone_device_id.clone(),
                        id.clone(),
                        Some(240),
                    )
                    .await
                    {
                        if update_cached_sources(generation, |src| {
                            src.phone.thumbs.insert(id, url);
                        }) {
                            updated = true;
                        }
                    }
                }
            }
        }

        if updated && SOURCES_GEN.load(Ordering::SeqCst) == generation {
            emit_sources_updated(&app);
        }
    });
}

fn update_cached_sources(generation: u64, f: impl FnOnce(&mut CachedPreviewSources)) -> bool {
    if SOURCES_GEN.load(Ordering::SeqCst) != generation {
        return false;
    }
    if let Ok(mut slot) = sources_slot().lock() {
        if let Some(src) = slot.as_mut() {
            if src.generation == generation {
                f(src);
                return true;
            }
        }
    }
    false
}

fn emit_sources_updated(app: &AppHandle) {
    for label in [EDITOR_LABEL, "main"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("dock-editor-preview-sources", ());
        }
    }
}

struct RenderedBitmap {
    id: String,
    width_dip: f32,
    height_dip: f32,
    width_px: u32,
    height_px: u32,
    rgba: Vec<u8>,
    hits: Vec<EditorPreviewHit>,
}

fn hit_kind_name(hit: &DockHit) -> Option<&'static str> {
    match hit {
        DockHit::Start => Some("start-btn"),
        DockHit::Search => Some("search-btn"),
        DockHit::App(_) => Some("apps"),
        DockHit::TrayChevron | DockHit::TrayIcon(_) => Some("tray"),
        DockHit::Lang => Some("lang"),
        DockHit::Quick => Some("quick"),
        DockHit::Mic => Some("mic"),
        DockHit::Ups => Some("ups"),
        DockHit::Prayer => Some("prayer"),
        DockHit::Weather => Some("weather"),
        DockHit::Clock => Some("clock"),
        DockHit::Sensor(_) => None,
    }
}

fn collapse_bar_hits(raw: &[(Rect, DockHit)]) -> Vec<EditorPreviewHit> {
    let mut out: Vec<EditorPreviewHit> = Vec::new();
    for (rect, hit) in raw {
        let Some(kind) = hit_kind_name(hit) else {
            continue;
        };
        if let Some(existing) = out.iter_mut().find(|entry| entry.kind == kind) {
            let min_x = existing.x.min(rect.x);
            let min_y = existing.y.min(rect.y);
            let max_r = (existing.x + existing.w).max(rect.right());
            let max_b = (existing.y + existing.h).max(rect.bottom());
            existing.x = min_x;
            existing.y = min_y;
            existing.w = (max_r - min_x).max(0.0);
            existing.h = (max_b - min_y).max(0.0);
        } else {
            out.push(EditorPreviewHit {
                kind: kind.to_string(),
                x: rect.x,
                y: rect.y,
                w: rect.w.max(0.0),
                h: rect.h.max(0.0),
            });
        }
    }
    out
}

fn apply_sensor_settings(cfg: &mut ToolbarConfig, settings: Option<&serde_json::Value>) {
    let Some(obj) = settings else {
        return;
    };
    if let Some(arr) = obj.get("metrics").and_then(|v| v.as_array()) {
        let list: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        if !list.is_empty() {
            cfg.sensors_metrics = list;
        }
    }
    if let Some(v) = obj.get("showSparklines").and_then(|v| v.as_bool()) {
        cfg.sensors_sparklines = v;
    }
    if let Some(v) = obj.get("showSubline").and_then(|v| v.as_bool()) {
        cfg.sensors_subline = v;
    }
}

fn encode_rgba_data_url(width: u32, height: u32, rgba: &[u8]) -> Result<String, String> {
    let mut png = Vec::with_capacity((rgba.len() / 6).max(512));
    let encoder = PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|e| format!("Не удалось закодировать превью PNG: {e}"))?;
    let mut url = String::with_capacity(22 + png.len() * 4 / 3 + 4);
    url.push_str("data:image/png;base64,");
    base64::engine::general_purpose::STANDARD.encode_string(&png, &mut url);
    Ok(url)
}

fn dip_to_px(dip: f32, scale: f32) -> u32 {
    (dip * scale).round().clamp(1.0, MAX_PREVIEW_DIM_PX) as u32
}

#[allow(clippy::too_many_arguments)]
fn render_items_with_gpu(
    gpu: &crate::shell::native_ui::gpu::GpuContext,
    items: &[EditorPreviewItemRequest],
    dock: &DockPrefs,
    start_menu: &StartMenuPrefs,
    base_cfg: &ToolbarConfig,
    scale: f32,
    start_open: bool,
    sources: &CachedPreviewSources,
    sensors: &SensorsBundle,
    weather_enabled: bool,
    prayer_enabled: bool,
    ups_enabled: bool,
    time_str: &str,
    date_str: &str,
    today: (i32, u32, u32),
    clock_hhmm: &str,
) -> Result<Vec<RenderedBitmap>, String> {
    let dock_palette = DockPalette::from_dock(dock);
    let mut rendered = Vec::with_capacity(items.len());

    for item in items {
        match item.kind {
            EditorPreviewItemKind::BarApps
            | EditorPreviewItemKind::BarTools
            | EditorPreviewItemKind::BarSensors => {
                let role = match item.kind {
                    EditorPreviewItemKind::BarApps => BarRole::Apps,
                    EditorPreviewItemKind::BarTools => BarRole::Tools,
                    EditorPreviewItemKind::BarSensors => BarRole::Sensors,
                    _ => unreachable!(),
                };
                let mut item_cfg = base_cfg.clone();
                if role == BarRole::Sensors {
                    apply_sensor_settings(&mut item_cfg, item.settings.as_ref());
                }
                let h_dip = match role {
                    BarRole::Sensors => item
                        .height
                        .filter(|v| v.is_finite())
                        .map(|v| v.clamp(36.0, 200.0))
                        .unwrap_or_else(|| (dock.height as f32).clamp(36.0, 68.0)),
                    _ => (dock.height as f32).clamp(36.0, 68.0),
                };
                let w_dip = match role {
                    BarRole::Sensors => item
                        .width
                        .filter(|v| v.is_finite())
                        .map(|v| v.clamp(180.0, 2400.0))
                        .unwrap_or_else(|| {
                            measure_bar_width(
                                role,
                                dock,
                                &item_cfg,
                                &sources.snap,
                                sensors,
                                sources.weather.as_ref(),
                                sources.prayer.as_ref(),
                                sources.ups.as_ref(),
                                weather_enabled,
                                prayer_enabled,
                                ups_enabled,
                            )
                        }),
                    _ => measure_bar_width(
                        role,
                        dock,
                        &item_cfg,
                        &sources.snap,
                        sensors,
                        sources.weather.as_ref(),
                        sources.prayer.as_ref(),
                        sources.ups.as_ref(),
                        weather_enabled,
                        prayer_enabled,
                        ups_enabled,
                    ),
                };
                if role == BarRole::Sensors {
                    item_cfg.sensors_width = w_dip;
                }
                let width_px = dip_to_px(w_dip, scale);
                let height_px = dip_to_px(h_dip, scale);
                let mut hits = Vec::new();
                let rgba = gpu
                    .render_preview_rgba(width_px, height_px, scale, |g| {
                        let out = paint_bar(
                            g,
                            &BarRenderState {
                                role,
                                w_dip,
                                h_dip,
                                prefs: dock,
                                cfg: &item_cfg,
                                palette: dock_palette,
                                snap: &sources.snap,
                                sensors,
                                weather: sources.weather.as_ref(),
                                prayer: sources.prayer.as_ref(),
                                ups: sources.ups.as_ref(),
                                weather_enabled,
                                prayer_enabled,
                                ups_enabled,
                                start_open,
                                active_flyout: None,
                                hover: None,
                                previous_hover: None,
                                hover_progress: 1.0,
                                time_str,
                                date_str,
                            },
                        );
                        if matches!(role, BarRole::Apps | BarRole::Tools) {
                            hits = collapse_bar_hits(&out.hits);
                        }
                    })
                    .map_err(|e| format!("Ошибка рендера нативной панели {}: {e}", item.id))?;
                rendered.push(RenderedBitmap {
                    id: item.id.clone(),
                    width_dip: w_dip,
                    height_dip: h_dip,
                    width_px,
                    height_px,
                    rgba,
                    hits,
                });
            }
            EditorPreviewItemKind::StartMain => {
                let w_dip = item
                    .width
                    .filter(|v| v.is_finite())
                    .unwrap_or(start_menu.width as f32)
                    .clamp(320.0, 1400.0);
                let h_dip = item
                    .height
                    .filter(|v| v.is_finite())
                    .unwrap_or(start_menu.height as f32)
                    .clamp(260.0, 1200.0);
                let width_px = dip_to_px(w_dip, scale);
                let height_px = dip_to_px(h_dip, scale);
                let mut view = editor_preview_view(
                    start_menu,
                    dock,
                    &sources.catalog,
                    sensors,
                    sources.weather.as_ref(),
                    &sources.phone,
                    today,
                    clock_hhmm,
                );
                view.main_card = Rect::new(0.0, 0.0, w_dip, h_dip);
                let rgba = gpu
                    .render_preview_rgba(width_px, height_px, scale, |g| {
                        paint_editor_preview(g, &view, None);
                    })
                    .map_err(|e| format!("Ошибка рендера меню «Пуск»: {e}"))?;
                rendered.push(RenderedBitmap {
                    id: item.id.clone(),
                    width_dip: w_dip,
                    height_dip: h_dip,
                    width_px,
                    height_px,
                    rgba,
                    hits: Vec::new(),
                });
            }
            EditorPreviewItemKind::StartSidebar => {
                let Some(sidebar_kind) = item.sidebar_kind.as_deref() else {
                    continue;
                };
                if !matches!(sidebar_kind, "sensors" | "phone" | "weather" | "calendar") {
                    continue;
                }
                let w_dip = item
                    .width
                    .filter(|v| v.is_finite())
                    .unwrap_or(310.0)
                    .clamp(140.0, 1400.0);
                let h_dip = item
                    .height
                    .filter(|v| v.is_finite())
                    .unwrap_or(340.0)
                    .clamp(120.0, 1200.0);
                let width_px = dip_to_px(w_dip, scale);
                let height_px = dip_to_px(h_dip, scale);
                let view = editor_preview_view(
                    start_menu,
                    dock,
                    &sources.catalog,
                    sensors,
                    sources.weather.as_ref(),
                    &sources.phone,
                    today,
                    clock_hhmm,
                );
                let sidebar = SidebarCard {
                    id: item.id.clone(),
                    kind: sidebar_kind.to_string(),
                    rect: Rect::new(0.0, 0.0, w_dip, h_dip),
                    settings: item
                        .settings
                        .clone()
                        .unwrap_or_else(|| serde_json::json!({})),
                };
                let rgba = gpu
                    .render_preview_rgba(width_px, height_px, scale, |g| {
                        paint_editor_preview(g, &view, Some(&sidebar));
                    })
                    .map_err(|e| format!("Ошибка рендера виджета {}: {e}", item.id))?;
                rendered.push(RenderedBitmap {
                    id: item.id.clone(),
                    width_dip: w_dip,
                    height_dip: h_dip,
                    width_px,
                    height_px,
                    rgba,
                    hits: Vec::new(),
                });
            }
        }
    }

    Ok(rendered)
}

#[tauri::command]
pub async fn dock_editor_native_preview(
    app: AppHandle,
    request: EditorPreviewRequest,
) -> Result<EditorPreviewResponse, String> {
    if request.items.is_empty() {
        return Ok(EditorPreviewResponse { items: Vec::new() });
    }

    let dock = request.dock.clamped();
    let start_menu = request.start_menu.clamped();
    let shell_layout = request.shell_layout;
    let scale = if request.scale.is_finite() {
        request.scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let start_open = request.start_open;
    let items = request.items;
    let phone_item = items.iter().find(|item| {
        matches!(item.kind, EditorPreviewItemKind::StartSidebar)
            && item.sidebar_kind.as_deref() == Some("phone")
    });
    let want_phone_item = phone_item.is_some();
    let phone_device_id = phone_item
        .and_then(|item| item.settings.as_ref())
        .and_then(|s| s.get("deviceId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let (weather_enabled, prayer_enabled, ups_enabled, phone_enabled) = {
        let state = app.state::<AppState>();
        let prefs = guard(&state.prefs);
        let flag = |id: &str| {
            request
                .features
                .as_ref()
                .and_then(|map| map.get(id).copied())
                .unwrap_or_else(|| prefs.features.on(id))
        };
        (
            flag("weather"),
            flag("prayer"),
            flag("ups"),
            flag("phone"),
        )
    };

    let app_for_sources = app.clone();
    let phone_dev_for_load = phone_device_id.clone();
    let (sources, should_refresh_async, sensors) = crate::shell::off_ui(move || {
        let (sources, should_refresh_async) = load_or_init_sources(
            &app_for_sources,
            want_phone_item && phone_enabled,
            phone_dev_for_load,
        );
        let sensors = sensors_model::sample_bundle(&app_for_sources);
        (sources, should_refresh_async, sensors)
    })
    .await?;

    if should_refresh_async {
        spawn_async_source_refresh(
            app.clone(),
            sources.generation,
            weather_enabled && sources.weather.is_none(),
            prayer_enabled && sources.prayer.is_none(),
            phone_enabled && want_phone_item && sources.phone.info.is_none(),
            phone_device_id,
        );
    }

    let base_cfg = ToolbarConfig::from_prefs(&dock, shell_layout.as_ref());
    let (time_str, date_str) = now_clock(&base_cfg);
    let (today, clock_hhmm) = now_date_clock();

    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<Vec<RenderedBitmap>, String>>(1);
    runtime::post(move || {
        let res = with_gpu(|gpu| {
            Ok(render_items_with_gpu(
                gpu,
                &items,
                &dock,
                &start_menu,
                &base_cfg,
                scale,
                start_open,
                &sources,
                &sensors,
                weather_enabled,
                prayer_enabled,
                ups_enabled,
                &time_str,
                &date_str,
                today,
                &clock_hhmm,
            ))
        })
        .map_err(|e| format!("Не удалось инициализировать Direct2D: {e}"))
        .and_then(|inner| inner);
        let _ = tx.send(res);
    });

    let encoded = crate::shell::off_ui(move || -> Result<Vec<EditorPreviewItemResult>, String> {
        let bitmaps = rx
            .recv()
            .map_err(|_| "Поток нативного рендера закрыт".to_string())??;
        let mut results = Vec::with_capacity(bitmaps.len());
        for bmp in bitmaps {
            let data_url = encode_rgba_data_url(bmp.width_px, bmp.height_px, &bmp.rgba)?;
            results.push(EditorPreviewItemResult {
                id: bmp.id,
                data_url,
                width: bmp.width_dip,
                height: bmp.height_dip,
                hits: bmp.hits,
            });
        }
        Ok(results)
    })
    .await??;

    Ok(EditorPreviewResponse { items: encoded })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::dock::{DockApp, DockTray};

    #[test]
    fn collapse_bar_hits_merges_tray_and_apps_bounds() {
        let raw = vec![
            (Rect::new(8.0, 6.0, 24.0, 40.0), DockHit::TrayChevron),
            (Rect::new(36.0, 6.0, 26.0, 40.0), DockHit::TrayIcon("a".into())),
            (Rect::new(64.0, 6.0, 26.0, 40.0), DockHit::TrayIcon("b".into())),
            (Rect::new(96.0, 6.0, 34.0, 40.0), DockHit::Lang),
            (Rect::new(134.0, 6.0, 74.0, 40.0), DockHit::Clock),
        ];
        let collapsed = collapse_bar_hits(&raw);
        assert_eq!(collapsed.len(), 3);
        assert_eq!(
            collapsed[0],
            EditorPreviewHit {
                kind: "tray".into(),
                x: 8.0,
                y: 6.0,
                w: 82.0,
                h: 40.0,
            }
        );
        assert_eq!(collapsed[1].kind, "lang");
        assert_eq!(collapsed[2].kind, "clock");
    }

    #[test]
    fn render_items_with_gpu_produces_valid_pngs_and_hits() {
        let dock = DockPrefs::default();
        let start_menu = StartMenuPrefs::default();
        let base_cfg = ToolbarConfig::from_prefs(&dock, None);
        let sources = CachedPreviewSources {
            fetched_at: Instant::now(),
            generation: 1,
            snap: DockSnapshot {
                apps: vec![DockApp {
                    hwnd: "100".into(),
                    title: "Lumen".into(),
                    icon: String::new(),
                    active: true,
                    launch: String::new(),
                    order_key: "pin:lumen".into(),
                    windows: Vec::new(),
                }],
                tray: vec![DockTray {
                    id: "t1".into(),
                    tip: "Tray".into(),
                    icon: String::new(),
                    hidden: false,
                }],
                lang: "РУС".into(),
                online: true,
                volume: 60,
                muted: false,
                mic_available: true,
                mic_muted: false,
                accent: "#eabb39".into(),
                fullscreen: false,
            },
            catalog: StartMenuCatalogSnapshot {
                apps: Vec::new(),
                pins: Vec::new(),
                recent: Vec::new(),
                user_name: "Test".into(),
                user_avatar: String::new(),
                user_avatar_color: "#0078D4".into(),
                loaded: true,
            },
            weather: None,
            prayer: None,
            ups: None,
            phone: PhoneWidgetData {
                filter: "all",
                ..Default::default()
            },
            phone_device_id: None,
        };
        let sensors = SensorsBundle::default();
        let items = vec![
            EditorPreviewItemRequest {
                id: "apps".into(),
                kind: EditorPreviewItemKind::BarApps,
                sidebar_kind: None,
                width: None,
                height: None,
                settings: None,
            },
            EditorPreviewItemRequest {
                id: "tools".into(),
                kind: EditorPreviewItemKind::BarTools,
                sidebar_kind: None,
                width: None,
                height: None,
                settings: None,
            },
            EditorPreviewItemRequest {
                id: "start-menu".into(),
                kind: EditorPreviewItemKind::StartMain,
                sidebar_kind: None,
                width: Some(560.0),
                height: Some(460.0),
                settings: None,
            },
            EditorPreviewItemRequest {
                id: "cal-1".into(),
                kind: EditorPreviewItemKind::StartSidebar,
                sidebar_kind: Some("calendar".into()),
                width: Some(260.0),
                height: Some(260.0),
                settings: Some(serde_json::json!({ "showClock": true })),
            },
        ];

        let bitmaps = with_gpu(|gpu| {
            Ok(render_items_with_gpu(
                gpu,
                &items,
                &dock,
                &start_menu,
                &base_cfg,
                1.0,
                true,
                &sources,
                &sensors,
                false,
                false,
                false,
                "12:34",
                "30.12.2026",
                (2026, 12, 30),
                "12:34",
            ))
        })
        .expect("gpu")
        .expect("render");

        assert_eq!(bitmaps.len(), 4);
        assert!(bitmaps[0].hits.iter().any(|h| h.kind == "start-btn"));
        assert!(bitmaps[0].hits.iter().any(|h| h.kind == "apps"));
        assert!(bitmaps[1].hits.iter().any(|h| h.kind == "clock"));
        for bmp in &bitmaps {
            assert!(bmp.width_px > 0 && bmp.height_px > 0);
            assert!(bmp.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
            let url = encode_rgba_data_url(bmp.width_px, bmp.height_px, &bmp.rgba)
                .expect("encode png");
            assert!(url.starts_with("data:image/png;base64,"));
        }
    }
}
