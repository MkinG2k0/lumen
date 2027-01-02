use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::core::state::{guard, StatsState};
use crate::features::{audio, devices, media, prayer, ups, weather};
use crate::features::system::{hud, stats};

use super::screen::{self, PanelScreenTelemetry};

const MEDIA_CACHE_MS: u64 = 1200;
const HISTORY_CAP: usize = 36;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelFpsData {
    pub fps: f64,
    pub avg_fps: f64,
    pub min_fps: f64,
    pub max_fps: f64,
    pub low_1_fps: f64,
    pub low_01_fps: f64,
    pub frametime_ms: f64,
    pub frametime_history: Vec<f64>,
    pub fps_history: Vec<f64>,
    pub process: String,
    pub api: String,
    pub status: String,
    pub elevated: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelDiskItem {
    pub mount: String,
    pub name: String,
    pub used_gb: f32,
    pub total_gb: f32,
    pub pct: f32,
    pub load: f32,
    pub read_mbs: f32,
    pub write_mbs: f32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelProcItem {
    pub name: String,
    pub cpu: f32,
    pub mem_mb: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelSystemData {
    pub cpu: f32,
    pub cpu_name: String,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: u64,
    pub cores: Vec<f32>,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    pub mem_pct: f32,
    pub gpu_name: String,
    pub gpu_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mhz: u64,
    pub vram_used_gb: f32,
    pub vram_total_gb: f32,
    pub vram_pct: f32,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
    pub net_name: String,
    pub net_ip: String,
    pub uptime_secs: u64,
    pub disks: Vec<PanelDiskItem>,
    pub top_procs: Vec<PanelProcItem>,
    pub cpu_history: Vec<f32>,
    pub gpu_history: Vec<f32>,
    pub ram_history: Vec<f32>,
    pub net_history: Vec<f32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelMediaData {
    pub active: bool,
    pub session_id: String,
    pub app_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: String,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub thumbnail: Option<String>,
    pub can_next: bool,
    pub can_prev: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelAudioData {
    pub master_volume: u8,
    pub master_muted: bool,
    pub mic_available: bool,
    pub mic_volume: u8,
    pub mic_muted: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelWeatherData {
    pub available: bool,
    pub city: String,
    pub temp: Option<f32>,
    pub feels: Option<f32>,
    pub condition: String,
    pub humidity: Option<u8>,
    pub wind: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelDeviceItem {
    pub name: String,
    pub kind: String,
    pub level: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPrayerData {
    pub available: bool,
    pub next_name: String,
    pub next_time: String,
    pub remaining: String,
    pub city: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelUpsData {
    pub available: bool,
    pub status: String,
    pub battery: Option<f32>,
    pub load: Option<f32>,
    pub runtime_min: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePanelTelemetry {
    pub ts_ms: i64,
    pub pc_name: String,
    pub fps: PanelFpsData,
    pub system: PanelSystemData,
    pub media: PanelMediaData,
    pub audio: PanelAudioData,
    pub weather: PanelWeatherData,
    pub devices: Vec<PanelDeviceItem>,
    pub prayer: PanelPrayerData,
    pub ups: PanelUpsData,
    pub screen: PanelScreenTelemetry,
}

struct MediaCache {
    fetched_at: Instant,
    data: PanelMediaData,
    master_vol: u8,
    master_muted: bool,
}

fn media_cache() -> &'static Mutex<Option<MediaCache>> {
    static CACHE: OnceLock<Mutex<Option<MediaCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn fps_ring() -> &'static Mutex<VecDeque<f64>> {
    static RING: OnceLock<Mutex<VecDeque<f64>>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(HISTORY_CAP)))
}

pub fn invalidate_media_cache() {
    if let Ok(mut lock) = media_cache().lock() {
        *lock = None;
    }
}

fn tail_slice_f32(src: &[f32], max_len: usize) -> Vec<f32> {
    if src.len() <= max_len {
        src.to_vec()
    } else {
        src[src.len() - max_len..].to_vec()
    }
}

fn read_media_cached() -> (PanelMediaData, Option<(u8, bool)>) {
    if let Ok(lock) = media_cache().lock() {
        if let Some(ref hit) = *lock {
            if hit.fetched_at.elapsed().as_millis() < MEDIA_CACHE_MS as u128 {
                return (hit.data.clone(), Some((hit.master_vol, hit.master_muted)));
            }
        }
    }

    let snap = media::read_snapshot_direct().ok();
    let (data, audio_pair) = if let Some(s) = snap {
        let active_session = s
            .active_id
            .as_deref()
            .and_then(|aid| s.sessions.iter().find(|item| item.id == aid))
            .or_else(|| s.sessions.first());
        let media_data = match active_session {
            Some(sess) => PanelMediaData {
                active: true,
                session_id: sess.id.clone(),
                app_name: sess.app_name.clone(),
                title: sess.title.clone(),
                artist: sess.artist.clone(),
                album: sess.album.clone(),
                status: sess.status.clone(),
                position_ms: sess.position_ms,
                duration_ms: sess.duration_ms,
                thumbnail: sess.thumbnail.clone(),
                can_next: sess.can_next,
                can_prev: sess.can_prev,
            },
            None => PanelMediaData::default(),
        };
        (media_data, Some((s.master_volume, s.master_muted)))
    } else {
        (PanelMediaData::default(), None)
    };

    if let Ok(mut lock) = media_cache().lock() {
        let (v, m) = audio_pair.unwrap_or((0, false));
        *lock = Some(MediaCache {
            fetched_at: Instant::now(),
            data: data.clone(),
            master_vol: v,
            master_muted: m,
        });
    }
    (data, audio_pair)
}

fn weather_code_label(code: u16) -> &'static str {
    match code {
        0 => "Ясно",
        1 | 2 => "Малооблачно",
        3 => "Пасмурно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        61..=67 => "Дождь",
        71..=77 => "Снег",
        80..=82 => "Ливень",
        85 | 86 => "Снегопад",
        95..=99 => "Гроза",
        _ => "Переменно",
    }
}

pub fn collect(app: &AppHandle, include_media: bool) -> PhonePanelTelemetry {
    let ts_ms = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    // 1. FPS / HUD
    let hud_snap = hud::telemetry_snapshot(app);
    let fps_history = {
        let mut ring = fps_ring().lock().unwrap_or_else(|e| e.into_inner());
        ring.push_back(hud_snap.fps);
        while ring.len() > HISTORY_CAP {
            ring.pop_front();
        }
        ring.iter().copied().collect::<Vec<f64>>()
    };
    let etw_status = serde_json::to_value(&hud_snap.etw_status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "stopped".into());

    let fps = PanelFpsData {
        fps: hud_snap.fps,
        avg_fps: hud_snap.avg_fps,
        min_fps: hud_snap.min_fps,
        max_fps: hud_snap.max_fps,
        low_1_fps: hud_snap.low_1_fps,
        low_01_fps: hud_snap.low_01_fps,
        frametime_ms: hud_snap.frametime_ms,
        frametime_history: hud_snap
            .frametime_history
            .into_iter()
            .rev()
            .take(40)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect(),
        fps_history,
        process: hud_snap.target_process.unwrap_or_default(),
        api: hud_snap.graphics_api,
        status: etw_status,
        elevated: hud_snap.elevated,
    };

    // 2. System stats + history
    let raw_stats = app
        .try_state::<StatsState>()
        .map(|s| guard(&s.stats).clone())
        .unwrap_or_else(crate::core::models::MachineStats::empty);
    let hist = stats::history_snapshot();

    let gb = 1_073_741_824.0f32;
    let mem_used_gb = raw_stats.mem_used as f32 / gb;
    let mem_total_gb = raw_stats.mem_total as f32 / gb;
    let mem_pct = if raw_stats.mem_total > 0 {
        (raw_stats.mem_used as f32 / raw_stats.mem_total as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let vram_used_gb = raw_stats.gpu_mem_used as f32 / gb;
    let vram_total_gb = raw_stats.gpu_mem_total as f32 / gb;
    let vram_pct = if raw_stats.gpu_mem_total > 0 {
        (raw_stats.gpu_mem_used as f32 / raw_stats.gpu_mem_total as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let disks: Vec<PanelDiskItem> = raw_stats
        .disks
        .iter()
        .take(5)
        .map(|d| {
            let pct = if d.total > 0 {
                (d.used as f32 / d.total as f32 * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            PanelDiskItem {
                mount: d.mount.clone(),
                name: d.name.clone(),
                used_gb: d.used as f32 / gb,
                total_gb: d.total as f32 / gb,
                pct,
                load: d.load,
                read_mbs: d.read_bps as f32 / (1024.0 * 1024.0),
                write_mbs: d.write_bps as f32 / (1024.0 * 1024.0),
            }
        })
        .collect();

    let top_procs: Vec<PanelProcItem> = raw_stats
        .cpu_top
        .iter()
        .take(5)
        .map(|p| PanelProcItem {
            name: p.name.clone(),
            cpu: p.cpu,
            mem_mb: p.memory / (1024 * 1024),
        })
        .collect();

    let system = PanelSystemData {
        cpu: raw_stats.cpu,
        cpu_name: raw_stats.cpu_name,
        cpu_temp: raw_stats.cpu_temp,
        cpu_watts: raw_stats.cpu_watts,
        cpu_mhz: raw_stats.cpu_mhz,
        cores: raw_stats.cores,
        mem_used_gb,
        mem_total_gb,
        mem_pct,
        gpu_name: raw_stats.gpu_name,
        gpu_load: raw_stats.gpu_load,
        gpu_temp: raw_stats.gpu_temp,
        gpu_watts: raw_stats.gpu_watts,
        gpu_mhz: raw_stats.gpu_mhz,
        vram_used_gb,
        vram_total_gb,
        vram_pct,
        net_rx_bps: raw_stats.net_rx_bps,
        net_tx_bps: raw_stats.net_tx_bps,
        net_name: raw_stats.net_name,
        net_ip: raw_stats.net_ip,
        uptime_secs: raw_stats.uptime_secs,
        disks,
        top_procs,
        cpu_history: tail_slice_f32(&hist.cpu, HISTORY_CAP),
        gpu_history: tail_slice_f32(&hist.gpu, HISTORY_CAP),
        ram_history: tail_slice_f32(&hist.ram, HISTORY_CAP),
        net_history: tail_slice_f32(&hist.net_bps, HISTORY_CAP),
    };

    // 3. Media & Audio
    let (media_data, media_audio) = if include_media {
        read_media_cached()
    } else {
        (PanelMediaData::default(), None)
    };
    let (master_volume, master_muted) = audio::master_volume_state()
        .or(media_audio)
        .unwrap_or((100, false));
    let (mic_available, mic_volume, mic_muted) = audio::dock_mic_state();
    let audio_data = PanelAudioData {
        master_volume,
        master_muted,
        mic_available,
        mic_volume,
        mic_muted,
    };

    // 4. Weather
    let weather_data = match weather::cached_status(app) {
        Some(w) if !w.place.is_empty() && w.error.is_none() => PanelWeatherData {
            available: true,
            city: w.place,
            temp: Some(w.current.temp as f32),
            feels: Some(w.current.feels_like as f32),
            condition: weather_code_label(w.current.weather_code).to_string(),
            humidity: Some(w.current.humidity),
            wind: Some(w.current.wind_speed_kmh as f32),
        },
        _ => PanelWeatherData::default(),
    };

    // 5. Devices battery
    let devices_data: Vec<PanelDeviceItem> = devices::snapshot(app)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.connected)
        .filter_map(|d| {
            let level = d.percent?;
            Some(PanelDeviceItem {
                name: d.name,
                kind: d.kind,
                level,
                charging: d.charging,
            })
        })
        .take(6)
        .collect();

    // 6. Prayer
    let prayer_data = match prayer::cached_status(app) {
        Some(p) => {
            let next_name = p
                .next_prayer
                .map(|n| match n {
                    prayer::PrayerName::Fajr => "Фаджр",
                    prayer::PrayerName::Dhuhr => "Зухр",
                    prayer::PrayerName::Asr => "Аср",
                    prayer::PrayerName::Maghrib => "Магриб",
                    prayer::PrayerName::Isha => "Иша",
                })
                .unwrap_or("")
                .to_string();
            let mins = (p.remaining_seconds.max(0) / 60) as u32;
            let remaining = if mins >= 60 {
                format!("{}ч {:02}м", mins / 60, mins % 60)
            } else {
                format!("{mins} мин")
            };
            PanelPrayerData {
                available: !next_name.is_empty(),
                next_name,
                next_time: p.next_time,
                remaining,
                city: p.place,
            }
        }
        None => PanelPrayerData::default(),
    };

    // 7. UPS
    let ups_data = app
        .try_state::<ups::UpsState>()
        .and_then(|s| guard(&s.latest).clone())
        .map(|u| {
            let status = if u.overload {
                "Перегрузка"
            } else if u.low_battery {
                "Низкий заряд"
            } else if u.on_battery {
                "От батареи"
            } else if u.online {
                "От сети"
            } else {
                "Нет связи"
            }
            .to_string();
            PanelUpsData {
                available: u.online || u.on_battery,
                status,
                battery: Some(u.charge as f32),
                load: u.load.map(|v| v as f32),
                runtime_min: u.runtime_seconds.map(|sec| sec / 60),
            }
        })
        .unwrap_or_default();

    let screen_data = screen::collect_screen_telemetry(app);

    PhonePanelTelemetry {
        ts_ms,
        pc_name: crate::features::phone_companion::current_pc_name(),
        fps,
        system,
        media: media_data,
        audio: audio_data,
        weather: weather_data,
        devices: devices_data,
        prayer: prayer_data,
        ups: ups_data,
        screen: screen_data,
    }
}
