//! Потоковая передача камеры, микрофона и динамиков подключённых телефонов по локальной сети.
//!
//! - **Динамики телефонов (мульти-устройства)**: один общий WASAPI Loopback на ПК (текущий выход
//!   или отдельный виртуальный выход Windows) → одновременная рассылка 48 kHz stereo PCM на 1, 2 или
//!   все подключённые телефоны (`POST /api/av/speaker`).
//! - **Микрофоны телефонов (мульти-устройства + устройство записи Windows)**: одновременный приём
//!   `GET /api/av/mic` (48 kHz mono PCM) с 1, 2 или всех телефонов → микширование → вывод в
//!   виртуальный кабель (`CABLE Input` → `CABLE Output` в Windows «Звук → Запись»).
//!   По умолчанию мониторинг в наушники ПК ВЫКЛЮЧЕН, чтобы не было эха.
//! - **Камеры телефонов**: локальный HTTP-прокси MJPEG (`GET /api/av/camera.mjpeg`) с поддержкой
//!   нескольких телефонов одновременно.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::state::guard;
use crate::features::{audio, phone_companion};
use crate::shell::off_ui;

const AUDIO_RATE: u32 = 48_000;
const MIX_FRAME_SAMPLES: usize = 480; // 10 ms @ 48 kHz mono
const MIC_RING_CAP_SAMPLES: usize = 9_600; // 200 ms max buffer per phone

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvOutputOption {
    pub id: String,
    pub name: String,
    pub is_virtual_cable: bool,
    pub is_default: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvActiveDevice {
    pub device_id: String,
    pub device_name: String,
    pub level: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvCameraSession {
    pub device_id: String,
    pub device_name: String,
    pub lens: String,
    pub torch: bool,
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneAvStatus {
    // Динамики (поддержка нескольких телефонов сразу)
    pub speaker_active: bool,
    pub speaker_device_id: Option<String>,
    pub speaker_device_name: Option<String>,
    pub speaker_devices: Vec<AvActiveDevice>,
    pub speaker_source_id: Option<String>,

    // Микрофоны (поддержка нескольких телефонов сразу + виртуальное устройство записи)
    pub mic_active: bool,
    pub mic_device_id: Option<String>,
    pub mic_device_name: Option<String>,
    pub mic_devices: Vec<AvActiveDevice>,
    pub mic_output_id: Option<String>,
    pub mic_monitor: bool,
    pub mic_level: f32,
    pub mic_gain: f32,

    // Камеры (поддержка нескольких телефонов сразу)
    pub camera_active: bool,
    pub camera_device_id: Option<String>,
    pub camera_lens: String,
    pub camera_torch: bool,
    pub camera_url: Option<String>,
    pub cameras: Vec<AvCameraSession>,

    // Аудиоустройства Windows и виртуальные кабели
    pub output_devices: Vec<AvOutputOption>,
    pub input_devices: Vec<AvOutputOption>,
    pub virtual_cable_id: Option<String>,
    pub virtual_mic_capture_id: Option<String>,
    pub virtual_mic_capture_name: Option<String>,
    pub virtual_mic_is_default: bool,
    pub virtual_speaker_render_id: Option<String>,
    pub virtual_speaker_render_name: Option<String>,
    pub virtual_speaker_is_default: bool,
    pub virtual_speaker_dedicated: bool,
    pub error: Option<String>,
}

struct SpeakerTarget {
    device_id: String,
    device_name: String,
    tx: SyncSender<Arc<[u8]>>,
    stop: Arc<AtomicBool>,
}

struct MicSource {
    device_id: String,
    device_name: String,
    stop: Arc<AtomicBool>,
    level_bits: Arc<AtomicU32>,
    ring: Arc<Mutex<VecDeque<i16>>>,
}

#[derive(Clone)]
struct CameraSlot {
    device_id: String,
    device_name: String,
    lens: String,
    torch: bool,
    url: String,
}

pub struct PhoneAvState {
    speaker_targets: Mutex<HashMap<String, SpeakerTarget>>,
    speaker_capture_stop: Mutex<Option<Arc<AtomicBool>>>,
    speaker_source_id: Mutex<Option<String>>,

    mic_sources: Mutex<HashMap<String, MicSource>>,
    mic_mixer_stop: Mutex<Option<Arc<AtomicBool>>>,
    mic_target_render_id: Mutex<Option<String>>,
    mic_monitor: AtomicBool,
    mic_level_bits: Arc<AtomicU32>,
    mic_gain_bits: Arc<AtomicU32>,

    cameras: Mutex<HashMap<String, CameraSlot>>,
    cam_proxy: Mutex<Option<(u16, String)>>,
    last_error: Mutex<Option<String>>,
    shutdown: AtomicBool,
}

impl Default for PhoneAvState {
    fn default() -> Self {
        Self {
            speaker_targets: Mutex::new(HashMap::new()),
            speaker_capture_stop: Mutex::new(None),
            speaker_source_id: Mutex::new(None),
            mic_sources: Mutex::new(HashMap::new()),
            mic_mixer_stop: Mutex::new(None),
            mic_target_render_id: Mutex::new(None),
            mic_monitor: AtomicBool::new(false), // По умолчанию НИКОГДА не воспроизводим микрофон в наушники ПК!
            mic_level_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            mic_gain_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            cameras: Mutex::new(HashMap::new()),
            cam_proxy: Mutex::new(None),
            last_error: Mutex::new(None),
            shutdown: AtomicBool::new(false),
        }
    }
}

pub fn new_state() -> PhoneAvState {
    PhoneAvState::default()
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<PhoneAvState>() {
        state.shutdown.store(true, Ordering::Relaxed);
        stop_all_speakers_inner(&state);
        stop_all_mics_inner(&state);
        guard(&state.cameras).clear();
    }
}

fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("cable input")
        || lower.contains("cable output")
        || lower.contains("hi-fi cable")
        || lower.contains("vb-audio")
        || lower.contains("voicemeeter")
        || lower.contains("virtual audio")
}

fn is_primary_vb_cable(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (lower.contains("cable input") || lower.contains("cable output"))
        && !lower.contains("hi-fi")
        && !lower.contains("voicemeeter")
}

fn is_hifi_cable(name: &str) -> bool {
    name.to_ascii_lowercase().contains("hi-fi cable")
}

struct AudioTopology {
    output_devices: Vec<AvOutputOption>,
    input_devices: Vec<AvOutputOption>,
    virtual_mic_render_id: Option<String>,
    virtual_mic_capture_id: Option<String>,
    virtual_mic_capture_name: Option<String>,
    virtual_mic_is_default: bool,
    virtual_speaker_render_id: Option<String>,
    virtual_speaker_render_name: Option<String>,
    virtual_speaker_is_default: bool,
    virtual_speaker_dedicated: bool,
}

fn detect_topology_from_lists(
    raw_render: Vec<audio::AudioDevice>,
    raw_capture: Vec<audio::AudioDevice>,
) -> AudioTopology {
    let output_devices: Vec<AvOutputOption> = raw_render
        .into_iter()
        .map(|d| AvOutputOption {
            is_virtual_cable: is_virtual_cable_name(&d.name),
            is_default: d.selected,
            id: d.id,
            name: d.name,
        })
        .collect();

    let input_devices: Vec<AvOutputOption> = raw_capture
        .into_iter()
        .map(|d| AvOutputOption {
            is_virtual_cable: is_virtual_cable_name(&d.name),
            is_default: d.selected,
            id: d.id,
            name: d.name,
        })
        .collect();

    // Виртуальный микрофон: предпочитаем обычный VB-Cable (CABLE Input ↔ CABLE Output)
    let mic_render = output_devices
        .iter()
        .find(|d| is_primary_vb_cable(&d.name))
        .or_else(|| output_devices.iter().find(|d| d.is_virtual_cable));

    let mic_capture = if let Some(mr) = mic_render {
        let mr_hifi = is_hifi_cable(&mr.name);
        let mr_primary = is_primary_vb_cable(&mr.name);
        input_devices
            .iter()
            .find(|c| {
                if mr_primary {
                    is_primary_vb_cable(&c.name)
                } else if mr_hifi {
                    is_hifi_cable(&c.name)
                } else {
                    c.is_virtual_cable
                }
            })
            .or_else(|| input_devices.iter().find(|c| c.is_virtual_cable))
    } else {
        input_devices.iter().find(|c| c.is_virtual_cable)
    };

    // Виртуальный динамик (отдельное устройство в Windows «Воспроизведение»):
    // если установлен второй кабель (например Hi-Fi Cable или VoiceMeeter), выбираем его;
    // иначе — тот же кабель (dedicated = false, если микрофон сейчас не занят им).
    let dedicated_speaker = output_devices.iter().find(|d| {
        d.is_virtual_cable && mic_render.map_or(true, |mr| mr.id != d.id)
    });

    let (speaker_render, virtual_speaker_dedicated) = match dedicated_speaker {
        Some(dev) => (Some(dev), true),
        None => (mic_render, false),
    };

    AudioTopology {
        virtual_mic_render_id: mic_render.map(|d| d.id.clone()),
        virtual_mic_capture_id: mic_capture.map(|d| d.id.clone()),
        virtual_mic_capture_name: mic_capture.map(|d| d.name.clone()),
        virtual_mic_is_default: mic_capture.is_some_and(|d| d.is_default),
        virtual_speaker_render_id: speaker_render.map(|d| d.id.clone()),
        virtual_speaker_render_name: speaker_render.map(|d| d.name.clone()),
        virtual_speaker_is_default: speaker_render.is_some_and(|d| d.is_default),
        virtual_speaker_dedicated,
        output_devices,
        input_devices,
    }
}

fn list_audio_topology() -> AudioTopology {
    let raw_render = audio::dock_audio_devices().unwrap_or_default();
    let raw_capture = audio::dock_input_devices().unwrap_or_default();
    detect_topology_from_lists(raw_render, raw_capture)
}

fn set_error(app: &AppHandle, msg: Option<String>) {
    if let Some(state) = app.try_state::<PhoneAvState>() {
        *guard(&state.last_error) = msg;
    }
}

fn stop_speaker_capture_inner(state: &PhoneAvState) {
    if let Some(stop) = guard(&state.speaker_capture_stop).take() {
        stop.store(true, Ordering::SeqCst);
    }
}

fn stop_all_speakers_inner(state: &PhoneAvState) {
    stop_speaker_capture_inner(state);
    let mut targets = guard(&state.speaker_targets);
    for (_, target) in targets.drain() {
        target.stop.store(true, Ordering::SeqCst);
    }
}

fn stop_mic_mixer_inner(state: &PhoneAvState) {
    if let Some(stop) = guard(&state.mic_mixer_stop).take() {
        stop.store(true, Ordering::SeqCst);
    }
}

fn stop_all_mics_inner(state: &PhoneAvState) {
    stop_mic_mixer_inner(state);
    let mut sources = guard(&state.mic_sources);
    for (_, src) in sources.drain() {
        src.stop.store(true, Ordering::SeqCst);
    }
    state
        .mic_level_bits
        .store(0.0f32.to_bits(), Ordering::Relaxed);
}

fn notify_phone_av_stop(app: &AppHandle, device_id: &str, target: &str) {
    if let Ok(cfg) = phone_companion::device_by_id_or_active(app, Some(device_id)) {
        if let Ok(c) = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
        {
            let _ = c
                .post(phone_companion::companion_url(
                    &cfg.host,
                    cfg.port,
                    &format!("/api/av/stop?target={target}"),
                ))
                .bearer_auth(&cfg.token)
                .send();
        }
    }
}

fn build_status(app: &AppHandle) -> PhoneAvStatus {
    let topo = list_audio_topology();
    let Some(state) = app.try_state::<PhoneAvState>() else {
        return PhoneAvStatus {
            speaker_active: false,
            speaker_device_id: None,
            speaker_device_name: None,
            speaker_devices: Vec::new(),
            speaker_source_id: None,
            mic_active: false,
            mic_device_id: None,
            mic_device_name: None,
            mic_devices: Vec::new(),
            mic_output_id: topo.virtual_mic_render_id.clone(),
            mic_monitor: false,
            mic_level: 0.0,
            mic_gain: 1.0,
            camera_active: false,
            camera_device_id: None,
            camera_lens: "back".into(),
            camera_torch: false,
            camera_url: None,
            cameras: Vec::new(),
            output_devices: topo.output_devices,
            input_devices: topo.input_devices,
            virtual_cable_id: topo.virtual_mic_render_id,
            virtual_mic_capture_id: topo.virtual_mic_capture_id,
            virtual_mic_capture_name: topo.virtual_mic_capture_name,
            virtual_mic_is_default: topo.virtual_mic_is_default,
            virtual_speaker_render_id: topo.virtual_speaker_render_id,
            virtual_speaker_render_name: topo.virtual_speaker_render_name,
            virtual_speaker_is_default: topo.virtual_speaker_is_default,
            virtual_speaker_dedicated: topo.virtual_speaker_dedicated,
            error: None,
        };
    };

    let mut speaker_devices: Vec<AvActiveDevice> = guard(&state.speaker_targets)
        .values()
        .filter(|t| !t.stop.load(Ordering::Relaxed))
        .map(|t| AvActiveDevice {
            device_id: t.device_id.clone(),
            device_name: t.device_name.clone(),
            level: 0.0,
        })
        .collect();
    speaker_devices.sort_by(|a, b| a.device_name.cmp(&b.device_name));
    let speaker_active = !speaker_devices.is_empty();
    let speaker_device_id = speaker_devices.first().map(|d| d.device_id.clone());
    let speaker_device_name = speaker_devices.first().map(|d| d.device_name.clone());
    let speaker_source_id = guard(&state.speaker_source_id).clone();

    let mut mic_devices: Vec<AvActiveDevice> = guard(&state.mic_sources)
        .values()
        .filter(|s| !s.stop.load(Ordering::Relaxed))
        .map(|s| AvActiveDevice {
            device_id: s.device_id.clone(),
            device_name: s.device_name.clone(),
            level: f32::from_bits(s.level_bits.load(Ordering::Relaxed)),
        })
        .collect();
    mic_devices.sort_by(|a, b| a.device_name.cmp(&b.device_name));
    let mic_active = !mic_devices.is_empty();
    let mic_device_id = mic_devices.first().map(|d| d.device_id.clone());
    let mic_device_name = mic_devices.first().map(|d| d.device_name.clone());
    let mic_output_id = guard(&state.mic_target_render_id)
        .clone()
        .or_else(|| topo.virtual_mic_render_id.clone());

    let mut cameras: Vec<AvCameraSession> = guard(&state.cameras)
        .values()
        .map(|c| AvCameraSession {
            device_id: c.device_id.clone(),
            device_name: c.device_name.clone(),
            lens: c.lens.clone(),
            torch: c.torch,
            url: c.url.clone(),
        })
        .collect();
    cameras.sort_by(|a, b| a.device_name.cmp(&b.device_name));
    let first_cam = cameras.first().cloned();

    let error = guard(&state.last_error).clone();
    PhoneAvStatus {
        speaker_active,
        speaker_device_id,
        speaker_device_name,
        speaker_devices,
        speaker_source_id,
        mic_active,
        mic_device_id,
        mic_device_name,
        mic_devices,
        mic_output_id,
        mic_monitor: state.mic_monitor.load(Ordering::Relaxed),
        mic_level: f32::from_bits(state.mic_level_bits.load(Ordering::Relaxed)),
        mic_gain: f32::from_bits(state.mic_gain_bits.load(Ordering::Relaxed)),
        camera_active: first_cam.is_some(),
        camera_device_id: first_cam.as_ref().map(|c| c.device_id.clone()),
        camera_lens: first_cam
            .as_ref()
            .map(|c| c.lens.clone())
            .unwrap_or_else(|| "back".into()),
        camera_torch: first_cam.as_ref().is_some_and(|c| c.torch),
        camera_url: first_cam.map(|c| c.url),
        cameras,
        output_devices: topo.output_devices,
        input_devices: topo.input_devices,
        virtual_cable_id: topo.virtual_mic_render_id,
        virtual_mic_capture_id: topo.virtual_mic_capture_id,
        virtual_mic_capture_name: topo.virtual_mic_capture_name,
        virtual_mic_is_default: topo.virtual_mic_is_default,
        virtual_speaker_render_id: topo.virtual_speaker_render_id,
        virtual_speaker_render_name: topo.virtual_speaker_render_name,
        virtual_speaker_is_default: topo.virtual_speaker_is_default,
        virtual_speaker_dedicated: topo.virtual_speaker_dedicated,
        error,
    }
}

/// Смешивает mono i16 фреймы от 1..N телефонов с усилением и защитой от перегруза.
fn mix_pcm_frames(sources: &[&[i16]], frame_len: usize, gain: f32) -> (Vec<i16>, f32) {
    let mut out = vec![0i16; frame_len];
    if sources.is_empty() || frame_len == 0 {
        return (out, 0.0);
    }
    let gain = gain.clamp(0.0, 2.5);
    let mut sum_sq = 0.0f64;
    for i in 0..frame_len {
        let mut acc = 0.0f32;
        for src in sources {
            if let Some(&s) = src.get(i) {
                acc += s as f32;
            }
        }
        let scaled = (acc * gain).clamp(-32768.0, 32767.0) as i16;
        let norm = (scaled as f64) / 32768.0;
        sum_sq += norm * norm;
        out[i] = scaled;
    }
    let rms = (sum_sq / (frame_len as f64)).sqrt() as f32;
    let level = (rms * 3.2).clamp(0.0, 1.0);
    (out, level)
}

#[cfg(windows)]
fn pcm_format(sample_rate: u32, channels: u16) -> windows::Win32::Media::Audio::WAVEFORMATEX {
    use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVE_FORMAT_PCM};
    let bits: u16 = 16;
    let block_align = channels * (bits / 8);
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: channels,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * u32::from(block_align),
        nBlockAlign: block_align,
        wBitsPerSample: bits,
        cbSize: 0,
    }
}

#[cfg(windows)]
fn run_speaker_target_writer(
    app: AppHandle,
    device_id: String,
    device_name: String,
    host: String,
    port: u16,
    token: String,
    rx: mpsc::Receiver<Arc<[u8]>>,
    stop: Arc<AtomicBool>,
) {
    let res = (|| -> Result<(), String> {
        let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| {
            format!("Не удалось подключиться к динамику {device_name}: {e}")
        })?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let req_head = format!(
            "POST /api/av/speaker?rate={AUDIO_RATE}&ch=2 HTTP/1.1\r\nHost: {host}:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req_head.as_bytes())
            .map_err(|e| format!("Ошибка отправки аудио на {device_name}: {e}"))?;
        stream.flush().ok();

        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(buf) => {
                    if stream.write_all(&buf).is_err() {
                        return Err(format!("Связь с динамиком {device_name} прервалась"));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(())
    })();

    stop.store(true, Ordering::SeqCst);
    if let Err(err) = res {
        set_error(&app, Some(err));
    }
    if let Some(state) = app.try_state::<PhoneAvState>() {
        let empty = {
            let mut map = guard(&state.speaker_targets);
            if map
                .get(&device_id)
                .is_some_and(|t| Arc::ptr_eq(&t.stop, &stop))
            {
                map.remove(&device_id);
            }
            map.is_empty()
        };
        if empty {
            stop_speaker_capture_inner(&state);
        }
    }
}

#[cfg(windows)]
fn ensure_speaker_capture_running(app: &AppHandle, restart: bool) -> Result<(), String> {
    let state = app
        .try_state::<PhoneAvState>()
        .ok_or_else(|| "PhoneAvState не инициализирован".to_string())?;
    if restart {
        stop_speaker_capture_inner(&state);
    }
    {
        let cap_guard = guard(&state.speaker_capture_stop);
        if cap_guard
            .as_ref()
            .is_some_and(|flag| !flag.load(Ordering::Relaxed))
        {
            return Ok(());
        }
    }
    let source_id = guard(&state.speaker_source_id).clone();
    let stop = Arc::new(AtomicBool::new(false));
    *guard(&state.speaker_capture_stop) = Some(Arc::clone(&stop));

    let cap_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-speaker-cap".into())
        .spawn(move || run_speaker_capture_loop(cap_app, source_id, stop))
        .map_err(|e| format!("Не удалось запустить захват звука ПК: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn run_speaker_capture_loop(
    app: AppHandle,
    source_device_id: Option<String>,
    stop: Arc<AtomicBool>,
) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let com_owned = com_hr.is_ok();

    let res = (|| -> Result<(), String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("WASAPI enumerator: {e}"))?;
            let device = match source_device_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(id) => {
                    let mut wide: Vec<u16> = id.encode_utf16().collect();
                    wide.push(0);
                    enumerator
                        .GetDevice(PCWSTR(wide.as_ptr()))
                        .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
                        .map_err(|e| format!("Аудиовыход ПК не найден: {e}"))?
                }
                None => enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(|e| format!("Аудиовыход ПК не найден: {e}"))?,
            };
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("WASAPI activate: {e}"))?;

            let fmt = pcm_format(AUDIO_RATE, 2);
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 600_000, 0, &fmt, None)
                .map_err(|e| format!("WASAPI loopback init: {e}"))?;
            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| format!("WASAPI capture service: {e}"))?;
            client.Start().map_err(|e| format!("WASAPI start: {e}"))?;

            while !stop.load(Ordering::Relaxed) {
                let mut packet_frames = capture.GetNextPacketSize().unwrap_or(0);
                if packet_frames == 0 {
                    // Проверяем, остались ли живые цели
                    let has_targets = app
                        .try_state::<PhoneAvState>()
                        .is_some_and(|s| !guard(&s.speaker_targets).is_empty());
                    if !has_targets {
                        break;
                    }
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }
                while packet_frames > 0 && !stop.load(Ordering::Relaxed) {
                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut buf_flags = 0u32;
                    if capture
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut buf_flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let byte_len = (num_frames as usize) * 4;
                    let chunk: Arc<[u8]> = if (buf_flags
                        & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32))
                        != 0
                        || data_ptr.is_null()
                    {
                        Arc::from(vec![0u8; byte_len].into_boxed_slice())
                    } else {
                        let slice = std::slice::from_raw_parts(data_ptr, byte_len);
                        Arc::from(slice)
                    };
                    let _ = capture.ReleaseBuffer(num_frames);

                    if let Some(state) = app.try_state::<PhoneAvState>() {
                        let senders: Vec<SyncSender<Arc<[u8]>>> = guard(&state.speaker_targets)
                            .values()
                            .filter(|t| !t.stop.load(Ordering::Relaxed))
                            .map(|t| t.tx.clone())
                            .collect();
                        if senders.is_empty() {
                            break;
                        }
                        for tx in senders {
                            let _ = tx.try_send(Arc::clone(&chunk));
                        }
                    } else {
                        break;
                    }
                    packet_frames = capture.GetNextPacketSize().unwrap_or(0);
                }
            }
            let _ = client.Stop();
        }
        Ok(())
    })();

    if com_owned {
        unsafe { CoUninitialize() };
    }
    stop.store(true, Ordering::SeqCst);
    if let Err(err) = res {
        set_error(&app, Some(err));
    }
    if let Some(state) = app.try_state::<PhoneAvState>() {
        let mut cap = guard(&state.speaker_capture_stop);
        if cap.as_ref().is_some_and(|f| Arc::ptr_eq(f, &stop)) {
            *cap = None;
        }
    }
}

#[cfg(windows)]
fn run_mic_source_reader(
    app: AppHandle,
    device_id: String,
    device_name: String,
    host: String,
    port: u16,
    token: String,
    level_bits: Arc<AtomicU32>,
    ring: Arc<Mutex<VecDeque<i16>>>,
    stop: Arc<AtomicBool>,
) {
    let res = (|| -> Result<(), String> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .user_agent("Lumen")
            .build()
            .map_err(|e| format!("HTTP клиент: {e}"))?;

        let url = phone_companion::companion_url(
            &host,
            port,
            &format!("/api/av/mic?rate={AUDIO_RATE}"),
        );
        let mut resp = client
            .get(url)
            .bearer_auth(&token)
            .send()
            .map_err(|e| format!("Не удалось открыть микрофон {device_name}: {e}"))?;
        if !resp.status().is_success() {
            let txt = resp.text().unwrap_or_default();
            return Err(if txt.trim().is_empty() {
                format!(
                    "{device_name} отклонил запрос микрофона (обнови APK и выдай право на микрофон)"
                )
            } else {
                txt
            });
        }

        let mut raw = vec![0u8; 1920]; // 20 ms mono 48kHz 16-bit
        let mut carry: Vec<u8> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            let n = match resp.read(&mut raw) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            carry.extend_from_slice(&raw[..n]);
            let usable = carry.len() & !1usize;
            if usable == 0 {
                continue;
            }
            let count = usable / 2;
            let mut sum_sq = 0.0f64;
            let mut q = guard(&ring);
            for chunk in carry[..usable].chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                let norm = (s as f64) / 32768.0;
                sum_sq += norm * norm;
                if q.len() >= MIC_RING_CAP_SAMPLES {
                    q.pop_front();
                }
                q.push_back(s);
            }
            drop(q);
            carry.drain(..usable);

            let rms = (sum_sq / (count.max(1) as f64)).sqrt() as f32;
            let level = (rms * 3.2).clamp(0.0, 1.0);
            level_bits.store(level.to_bits(), Ordering::Relaxed);
        }
        Ok(())
    })();

    stop.store(true, Ordering::SeqCst);
    level_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
    if let Err(err) = res {
        set_error(&app, Some(err));
    }
    if let Some(state) = app.try_state::<PhoneAvState>() {
        let empty = {
            let mut map = guard(&state.mic_sources);
            if map
                .get(&device_id)
                .is_some_and(|s| Arc::ptr_eq(&s.stop, &stop))
            {
                map.remove(&device_id);
            }
            map.is_empty()
        };
        if empty {
            stop_mic_mixer_inner(&state);
            state
                .mic_level_bits
                .store(0.0f32.to_bits(), Ordering::Relaxed);
        }
    }
}

#[cfg(windows)]
struct WasapiMonoSink {
    client: windows::Win32::Media::Audio::IAudioClient,
    render: windows::Win32::Media::Audio::IAudioRenderClient,
    buffer_frames: u32,
}

#[cfg(windows)]
impl WasapiMonoSink {
    unsafe fn open(
        enumerator: &windows::Win32::Media::Audio::IMMDeviceEnumerator,
        device_id: Option<&str>,
    ) -> Result<Self, String> {
        use windows::core::PCWSTR;
        use windows::Win32::Media::Audio::{
            eConsole, eRender, IAudioClient, IAudioRenderClient, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        };
        use windows::Win32::System::Com::CLSCTX_ALL;

        let device = match device_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => {
                let mut wide: Vec<u16> = id.encode_utf16().collect();
                wide.push(0);
                enumerator
                    .GetDevice(PCWSTR(wide.as_ptr()))
                    .map_err(|e| format!("Устройство вывода не найдено: {e}"))?
            }
            None => enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| format!("Устройство вывода по умолчанию не найдено: {e}"))?,
        };

        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("WASAPI activate: {e}"))?;
        let fmt = pcm_format(AUDIO_RATE, 1);
        let flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 800_000, 0, &fmt, None)
            .map_err(|e| format!("WASAPI render init: {e}"))?;
        let buffer_frames = client
            .GetBufferSize()
            .map_err(|e| format!("WASAPI buffer size: {e}"))?;
        let render: IAudioRenderClient = client
            .GetService()
            .map_err(|e| format!("WASAPI render service: {e}"))?;
        client.Start().map_err(|e| format!("WASAPI start: {e}"))?;
        Ok(Self {
            client,
            render,
            buffer_frames,
        })
    }

    unsafe fn write_samples(&self, samples: &[i16]) {
        let padding = self.client.GetCurrentPadding().unwrap_or(0);
        let avail = self.buffer_frames.saturating_sub(padding) as usize;
        if avail == 0 {
            return;
        }
        let to_write = avail.min(samples.len());
        if let Ok(dst) = self.render.GetBuffer(to_write as u32) {
            let dst_slice = std::slice::from_raw_parts_mut(dst.cast::<i16>(), to_write);
            dst_slice.copy_from_slice(&samples[..to_write]);
            let _ = self.render.ReleaseBuffer(to_write as u32, 0);
        }
    }

    unsafe fn stop(self) {
        let _ = self.client.Stop();
    }
}

#[cfg(windows)]
fn ensure_mic_mixer_running(app: &AppHandle, restart: bool) -> Result<(), String> {
    let state = app
        .try_state::<PhoneAvState>()
        .ok_or_else(|| "PhoneAvState не инициализирован".to_string())?;
    if restart {
        stop_mic_mixer_inner(&state);
    }
    {
        let g = guard(&state.mic_mixer_stop);
        if g.as_ref().is_some_and(|f| !f.load(Ordering::Relaxed)) {
            return Ok(());
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    *guard(&state.mic_mixer_stop) = Some(Arc::clone(&stop));

    let mix_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-mic-mixer".into())
        .spawn(move || run_mic_mixer_loop(mix_app, stop))
        .map_err(|e| format!("Не удалось запустить микшер микрофонов: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn run_mic_mixer_loop(app: AppHandle, stop: Arc<AtomicBool>) {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let com_owned = com_hr.is_ok();

    unsafe {
        let enumerator: Option<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let mut active_target_id: Option<String> = None;
        let mut virtual_sink: Option<WasapiMonoSink> = None;
        let mut monitor_sink: Option<WasapiMonoSink> = None;
        let mut next_tick = Instant::now();

        while !stop.load(Ordering::Relaxed) {
            let Some(state) = app.try_state::<PhoneAvState>() else {
                break;
            };
            let rings: Vec<Arc<Mutex<VecDeque<i16>>>> = guard(&state.mic_sources)
                .values()
                .filter(|s| !s.stop.load(Ordering::Relaxed))
                .map(|s| Arc::clone(&s.ring))
                .collect();
            if rings.is_empty() {
                break;
            }

            // Синхронизируем виртуальный выход (VB-Cable Input → CABLE Output в «Запись»)
            let wanted_target = guard(&state.mic_target_render_id).clone();
            if wanted_target != active_target_id {
                if let Some(old) = virtual_sink.take() {
                    old.stop();
                }
                active_target_id = wanted_target.clone();
                if let (Some(ref en), Some(ref tid)) = (&enumerator, &wanted_target) {
                    virtual_sink = WasapiMonoSink::open(en, Some(tid)).ok();
                }
            }

            // Опциональный мониторинг в наушники ПК (по умолчанию ВЫКЛ!)
            let want_monitor = state.mic_monitor.load(Ordering::Relaxed);
            if want_monitor && monitor_sink.is_none() {
                if let Some(ref en) = enumerator {
                    monitor_sink = WasapiMonoSink::open(en, None).ok();
                }
            } else if !want_monitor {
                if let Some(old) = monitor_sink.take() {
                    old.stop();
                }
            }

            // Извлекаем по 480 семплов (10 мс) из каждого активного телефона
            let mut per_phone: Vec<Vec<i16>> = Vec::with_capacity(rings.len());
            for ring in &rings {
                let mut q = guard(ring);
                if q.is_empty() {
                    continue;
                }
                let take = q.len().min(MIX_FRAME_SAMPLES);
                let mut buf = Vec::with_capacity(take);
                for _ in 0..take {
                    if let Some(s) = q.pop_front() {
                        buf.push(s);
                    }
                }
                per_phone.push(buf);
            }

            if !per_phone.is_empty() {
                let gain = f32::from_bits(state.mic_gain_bits.load(Ordering::Relaxed));
                let refs: Vec<&[i16]> = per_phone.iter().map(|v| v.as_slice()).collect();
                let (mixed, level) = mix_pcm_frames(&refs, MIX_FRAME_SAMPLES, gain);
                state
                    .mic_level_bits
                    .store(level.to_bits(), Ordering::Relaxed);

                if let Some(ref sink) = virtual_sink {
                    sink.write_samples(&mixed);
                }
                if let Some(ref sink) = monitor_sink {
                    sink.write_samples(&mixed);
                }
            } else {
                // Подаём тишину в виртуальный кабель, чтобы не было треска
                if let Some(ref sink) = virtual_sink {
                    sink.write_samples(&[0i16; MIX_FRAME_SAMPLES]);
                }
            }

            next_tick += Duration::from_millis(10);
            let now = Instant::now();
            if next_tick > now {
                thread::sleep(next_tick - now);
            } else if now.duration_since(next_tick) > Duration::from_millis(60) {
                next_tick = now;
            }
        }

        if let Some(old) = virtual_sink {
            old.stop();
        }
        if let Some(old) = monitor_sink {
            old.stop();
        }
    }

    if com_owned {
        unsafe { CoUninitialize() };
    }
    stop.store(true, Ordering::SeqCst);
    if let Some(state) = app.try_state::<PhoneAvState>() {
        state
            .mic_level_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        let mut g = guard(&state.mic_mixer_stop);
        if g.as_ref().is_some_and(|f| Arc::ptr_eq(f, &stop)) {
            *g = None;
        }
    }
}

fn ensure_camera_proxy(app: &AppHandle) -> Result<(u16, String), String> {
    let state = app
        .try_state::<PhoneAvState>()
        .ok_or_else(|| "PhoneAvState не инициализирован".to_string())?;
    let mut proxy_guard = guard(&state.cam_proxy);
    if let Some(ref existing) = *proxy_guard {
        return Ok(existing.clone());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Не удалось запустить локальный прокси камеры: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Ошибка адреса прокси камеры: {e}"))?
        .port();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u16(port);
    let nonce = format!("{:016x}", hasher.finish());
    let entry = (port, nonce.clone());
    *proxy_guard = Some(entry.clone());
    drop(proxy_guard);

    let proxy_app = app.clone();
    thread::Builder::new()
        .name("lumen-phone-cam-proxy".into())
        .spawn(move || cam_proxy_loop(proxy_app, listener, nonce))
        .ok();

    Ok(entry)
}

fn cam_proxy_loop(app: AppHandle, listener: TcpListener, expected_nonce: String) {
    let _ = listener.set_nonblocking(true);
    loop {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            if state.shutdown.load(Ordering::Relaxed) {
                break;
            }
        } else {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let conn_app = app.clone();
                let nonce = expected_nonce.clone();
                thread::Builder::new()
                    .name("lumen-phone-cam-conn".into())
                    .spawn(move || handle_cam_proxy_conn(conn_app, stream, &nonce))
                    .ok();
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break,
        }
    }
}

fn handle_cam_proxy_conn(app: AppHandle, mut stream: TcpStream, expected_nonce: &str) {
    let Ok(read_clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let raw_target = request_line.split_whitespace().nth(1).unwrap_or("");
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
    }

    let (clean_path, qs) = raw_target
        .split_once('?')
        .map(|(p, q)| (p, Some(q)))
        .unwrap_or((raw_target, None));
    let segs: Vec<&str> = clean_path.trim_start_matches('/').split('/').collect();
    if segs.len() != 4 || segs[0] != "s" || segs[1] != expected_nonce || segs[2] != "cam" {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot found",
        );
        return;
    }
    let dev_id = segs[3];
    let Ok(cfg) = phone_companion::device_by_id_or_active(&app, Some(dev_id)) else {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 16\r\nConnection: close\r\n\r\nDevice not found",
        );
        return;
    };

    let upstream_path = match qs {
        Some(q) if !q.is_empty() => format!("/api/av/camera.mjpeg?{q}"),
        _ => "/api/av/camera.mjpeg".to_string(),
    };
    let Ok(client) = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .user_agent("Lumen")
        .build()
    else {
        return;
    };
    let Ok(mut upstream) = client
        .get(phone_companion::companion_url(
            &cfg.host,
            cfg.port,
            &upstream_path,
        ))
        .bearer_auth(&cfg.token)
        .send()
    else {
        let _ = stream.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 17\r\nConnection: close\r\n\r\nPhone unreachable",
        );
        return;
    };
    if !upstream.status().is_success() {
        let _ = stream.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 12\r\nConnection: close\r\n\r\nCamera error",
        );
        return;
    }

    let head = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let _ = stream.set_nodelay(true);
    let _ = std::io::copy(&mut upstream, &mut stream);
}

#[cfg(windows)]
fn resolve_target_devices(
    app: &AppHandle,
    device_id: Option<&str>,
) -> Result<Vec<phone_companion::PhoneCompanionConfig>, String> {
    if device_id.is_some_and(|id| id.eq_ignore_ascii_case("all")) {
        let all = phone_companion::paired_devices(app);
        if all.is_empty() {
            return Err("Нет привязанных телефонов".into());
        }
        Ok(all)
    } else {
        Ok(vec![phone_companion::device_by_id_or_active(
            app, device_id,
        )?])
    }
}

#[tauri::command]
pub async fn phone_av_status(app: AppHandle) -> Result<PhoneAvStatus, String> {
    off_ui(move || Ok(build_status(&app))).await?
}

#[tauri::command]
pub async fn phone_av_start_speaker(
    app: AppHandle,
    device_id: Option<String>,
    source_device_id: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        #[cfg(not(windows))]
        {
            let _ = (&app, &device_id, &source_device_id);
            return Err("Поток аудио с ПК поддерживается только на Windows".into());
        }
        #[cfg(windows)]
        {
            let targets = resolve_target_devices(&app, device_id.as_deref())?;
            let state = app
                .try_state::<PhoneAvState>()
                .ok_or_else(|| "PhoneAvState не инициализирован".to_string())?;
            *guard(&state.last_error) = None;

            let mut restart_capture = false;
            if let Some(src) = source_device_id {
                let clean = if src.trim().is_empty() {
                    None
                } else {
                    Some(src)
                };
                let mut cur = guard(&state.speaker_source_id);
                if *cur != clean {
                    *cur = clean;
                    restart_capture = true;
                }
            }

            for cfg in targets {
                // Останавливаем старый поток только для этого же устройства (другие телефоны продолжают играть!)
                if let Some(old) = guard(&state.speaker_targets).remove(&cfg.id) {
                    old.stop.store(true, Ordering::SeqCst);
                }
                let (tx, rx) = mpsc::sync_channel::<Arc<[u8]>>(8);
                let stop = Arc::new(AtomicBool::new(false));
                guard(&state.speaker_targets).insert(
                    cfg.id.clone(),
                    SpeakerTarget {
                        device_id: cfg.id.clone(),
                        device_name: cfg.device_name.clone(),
                        tx,
                        stop: Arc::clone(&stop),
                    },
                );
                let thread_app = app.clone();
                let did = cfg.id.clone();
                let dname = cfg.device_name.clone();
                thread::Builder::new()
                    .name(format!("lumen-phone-spk-{}", &did[..did.len().min(8)]))
                    .spawn(move || {
                        run_speaker_target_writer(
                            thread_app, did, dname, cfg.host, cfg.port, cfg.token, rx, stop,
                        )
                    })
                    .map_err(|e| format!("Не удалось запустить поток динамика: {e}"))?;
            }

            ensure_speaker_capture_running(&app, restart_capture)?;
            Ok(build_status(&app))
        }
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_stop_speaker(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            let stop_ids: Vec<String> = match device_id.as_deref() {
                Some(id) if !id.is_empty() && !id.eq_ignore_ascii_case("all") => {
                    let mut removed = Vec::new();
                    let empty = {
                        let mut map = guard(&state.speaker_targets);
                        if let Some(slot) = map.remove(id) {
                            slot.stop.store(true, Ordering::SeqCst);
                            removed.push(slot.device_id);
                        }
                        map.is_empty()
                    };
                    if empty {
                        stop_speaker_capture_inner(&state);
                    }
                    removed
                }
                _ => {
                    let ids: Vec<String> = guard(&state.speaker_targets).keys().cloned().collect();
                    stop_all_speakers_inner(&state);
                    ids
                }
            };
            for did in stop_ids {
                notify_phone_av_stop(&app, &did, "speaker");
            }
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_set_speaker_source(
    app: AppHandle,
    source_device_id: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        #[cfg(windows)]
        {
            if let Some(state) = app.try_state::<PhoneAvState>() {
                let clean = source_device_id
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                *guard(&state.speaker_source_id) = clean;
                let has_targets = !guard(&state.speaker_targets).is_empty();
                if has_targets {
                    ensure_speaker_capture_running(&app, true)?;
                }
            }
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_start_mic(
    app: AppHandle,
    device_id: Option<String>,
    output_device_id: Option<String>,
    gain: Option<f32>,
    monitor: Option<bool>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        #[cfg(not(windows))]
        {
            let _ = (&app, &device_id, &output_device_id, &gain, &monitor);
            return Err("Приём микрофона телефона поддерживается только на Windows".into());
        }
        #[cfg(windows)]
        {
            let targets = resolve_target_devices(&app, device_id.as_deref())?;
            let state = app
                .try_state::<PhoneAvState>()
                .ok_or_else(|| "PhoneAvState не инициализирован".to_string())?;
            *guard(&state.last_error) = None;

            if let Some(g) = gain {
                state
                    .mic_gain_bits
                    .store(g.clamp(0.0, 2.5).to_bits(), Ordering::Relaxed);
            }
            if let Some(mon) = monitor {
                state.mic_monitor.store(mon, Ordering::Relaxed);
            }

            // Выбираем виртуальный кабель (CABLE Input → CABLE Output в «Запись»).
            // НИКОГДА не подставляем наушники ПК по умолчанию!
            let topo = list_audio_topology();
            let chosen_render = match output_device_id {
                Some(ref raw) if !raw.trim().is_empty() => Some(raw.trim().to_string()),
                _ => guard(&state.mic_target_render_id)
                    .clone()
                    .or(topo.virtual_mic_render_id),
            };
            *guard(&state.mic_target_render_id) = chosen_render;

            for cfg in targets {
                if let Some(old) = guard(&state.mic_sources).remove(&cfg.id) {
                    old.stop.store(true, Ordering::SeqCst);
                }
                let stop = Arc::new(AtomicBool::new(false));
                let level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
                let ring = Arc::new(Mutex::new(VecDeque::with_capacity(MIC_RING_CAP_SAMPLES)));
                guard(&state.mic_sources).insert(
                    cfg.id.clone(),
                    MicSource {
                        device_id: cfg.id.clone(),
                        device_name: cfg.device_name.clone(),
                        stop: Arc::clone(&stop),
                        level_bits: Arc::clone(&level_bits),
                        ring: Arc::clone(&ring),
                    },
                );
                let thread_app = app.clone();
                let did = cfg.id.clone();
                let dname = cfg.device_name.clone();
                thread::Builder::new()
                    .name(format!("lumen-phone-mic-{}", &did[..did.len().min(8)]))
                    .spawn(move || {
                        run_mic_source_reader(
                            thread_app, did, dname, cfg.host, cfg.port, cfg.token, level_bits,
                            ring, stop,
                        )
                    })
                    .map_err(|e| format!("Не удалось запустить поток микрофона: {e}"))?;
            }

            ensure_mic_mixer_running(&app, false)?;
            Ok(build_status(&app))
        }
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_stop_mic(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            let stop_ids: Vec<String> = match device_id.as_deref() {
                Some(id) if !id.is_empty() && !id.eq_ignore_ascii_case("all") => {
                    let mut removed = Vec::new();
                    let empty = {
                        let mut map = guard(&state.mic_sources);
                        if let Some(src) = map.remove(id) {
                            src.stop.store(true, Ordering::SeqCst);
                            removed.push(src.device_id);
                        }
                        map.is_empty()
                    };
                    if empty {
                        stop_mic_mixer_inner(&state);
                        state
                            .mic_level_bits
                            .store(0.0f32.to_bits(), Ordering::Relaxed);
                    }
                    removed
                }
                _ => {
                    let ids: Vec<String> = guard(&state.mic_sources).keys().cloned().collect();
                    stop_all_mics_inner(&state);
                    ids
                }
            };
            for did in stop_ids {
                notify_phone_av_stop(&app, &did, "mic");
            }
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_set_mic_gain(app: AppHandle, gain: f32) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            state
                .mic_gain_bits
                .store(gain.clamp(0.0, 2.5).to_bits(), Ordering::Relaxed);
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_set_mic_monitor(
    app: AppHandle,
    enabled: bool,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            state.mic_monitor.store(enabled, Ordering::Relaxed);
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_set_windows_default_audio(
    app: AppHandle,
    device_id: String,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        audio::dock_set_output_device(device_id.trim())?;
        let _ = app.emit("audio-changed", ());
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_install_virtual_cable(
    app: AppHandle,
    kind: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        #[cfg(not(windows))]
        {
            let _ = (&app, &kind);
            return Err("Установка виртуального аудиокабеля доступна только на Windows".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let driver_kind = match kind.as_deref() {
                Some("hificable") => "hificable",
                _ => "vbcable",
            };
            let urls: &[&str] = if driver_kind == "hificable" {
                &["https://download.vb-audio.com/Download_CABLE/HiFiCableAsioBridgeSetup_v1007.zip"]
            } else {
                &[
                    "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip",
                    "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip",
                ]
            };

            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(60))
                .user_agent("Lumen")
                .build()
                .map_err(|e| format!("HTTP клиент: {e}"))?;

            let mut downloaded: Option<Vec<u8>> = None;
            let mut last_err = String::new();
            for url in urls {
                match client.get(*url).send() {
                    Ok(resp) if resp.status().is_success() => match resp.bytes() {
                        Ok(bytes) if bytes.len() > 100_000 => {
                            downloaded = Some(bytes.to_vec());
                            break;
                        }
                        Ok(_) => last_err = "Неполный архив драйвера".into(),
                        Err(e) => last_err = e.to_string(),
                    },
                    Ok(resp) => last_err = format!("HTTP {}", resp.status().as_u16()),
                    Err(e) => last_err = e.to_string(),
                }
            }
            let bytes = downloaded.ok_or_else(|| {
                format!("Не удалось скачать VB-Audio драйвер: {last_err}")
            })?;

            let work_dir = std::env::temp_dir().join(format!("lumen-{driver_kind}"));
            let _ = std::fs::remove_dir_all(&work_dir);
            std::fs::create_dir_all(&work_dir)
                .map_err(|e| format!("Не удалось создать папку установки: {e}"))?;
            let zip_path = work_dir.join("driver.zip");
            let extract_dir = work_dir.join("files");
            std::fs::write(&zip_path, &bytes)
                .map_err(|e| format!("Не удалось сохранить архив драйвера: {e}"))?;

            let ps_extract = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_path.display().to_string().replace('\'', "''"),
                extract_dir.display().to_string().replace('\'', "''")
            );
            let unzip = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_extract])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Не удалось распаковать архив: {e}"))?;
            if !unzip.success() {
                return Err("Ошибка распаковки архива драйвера".into());
            }

            let setup_exe: PathBuf = if driver_kind == "hificable" {
                extract_dir.join("HiFiCableAsioBridgeSetup.exe")
            } else {
                let x64 = extract_dir.join("VBCABLE_Setup_x64.exe");
                if x64.exists() {
                    x64
                } else {
                    extract_dir.join("VBCABLE_Setup.exe")
                }
            };
            if !setup_exe.exists() {
                return Err(format!("Установщик не найден: {}", setup_exe.display()));
            }

            // Запускаем установщик от администратора (появится стандартный запрос UAC Windows)
            let ps_install = format!(
                "$p = Start-Process -FilePath '{}' -WorkingDirectory '{}' -ArgumentList '-i','-h' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
                setup_exe.display().to_string().replace('\'', "''"),
                extract_dir.display().to_string().replace('\'', "''")
            );
            let status = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_install])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Не удалось запустить установщик: {e}"))?;
            if !status.success() {
                return Err(
                    "Установка отменена или завершилась с ошибкой (нужно подтвердить запрос UAC)"
                        .into(),
                );
            }

            // Ждём появления нового виртуального аудиоустройства в Windows (до 5 сек)
            for _ in 0..10 {
                let topo = list_audio_topology();
                let ready = if driver_kind == "hificable" {
                    topo.virtual_speaker_dedicated
                } else {
                    topo.virtual_mic_capture_id.is_some()
                };
                if ready {
                    if let Some(state) = app.try_state::<PhoneAvState>() {
                        if driver_kind == "vbcable" {
                            *guard(&state.mic_target_render_id) =
                                topo.virtual_mic_render_id.clone();
                        }
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(500));
            }

            let _ = app.emit("audio-changed", ());
            Ok(build_status(&app))
        }
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_start_camera(
    app: AppHandle,
    device_id: Option<String>,
    lens: Option<String>,
    torch: Option<bool>,
    fps: Option<u8>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        let cfg = phone_companion::device_by_id_or_active(&app, device_id.as_deref())?;
        let (port, nonce) = ensure_camera_proxy(&app)?;
        let lens_val = match lens.as_deref() {
            Some("front") => "front".to_string(),
            _ => "back".to_string(),
        };
        let torch_val = torch.unwrap_or(false) && lens_val != "front";
        let fps_val = fps.unwrap_or(15).clamp(5, 24);
        let url = format!(
            "http://127.0.0.1:{port}/s/{nonce}/cam/{}?lens={lens_val}&fps={fps_val}&q=72&torch={}",
            cfg.id,
            if torch_val { 1 } else { 0 }
        );
        if let Some(state) = app.try_state::<PhoneAvState>() {
            *guard(&state.last_error) = None;
            guard(&state.cameras).insert(
                cfg.id.clone(),
                CameraSlot {
                    device_id: cfg.id.clone(),
                    device_name: cfg.device_name.clone(),
                    lens: lens_val,
                    torch: torch_val,
                    url,
                },
            );
        }
        Ok(build_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_av_stop_camera(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<PhoneAvStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneAvState>() {
            let stop_ids: Vec<String> = match device_id.as_deref() {
                Some(id) if !id.is_empty() && !id.eq_ignore_ascii_case("all") => {
                    guard(&state.cameras)
                        .remove(id)
                        .map(|c| vec![c.device_id])
                        .unwrap_or_default()
                }
                _ => {
                    let mut map = guard(&state.cameras);
                    let ids: Vec<String> = map.keys().cloned().collect();
                    map.clear();
                    ids
                }
            };
            for did in stop_ids {
                notify_phone_av_stop(&app, &did, "camera");
            }
        }
        Ok(build_status(&app))
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str, selected: bool) -> audio::AudioDevice {
        audio::AudioDevice {
            id: id.into(),
            name: name.into(),
            form: "speakers".into(),
            selected,
        }
    }

    #[test]
    fn detects_virtual_audio_cable_names() {
        assert!(is_virtual_cable_name(
            "CABLE Input (VB-Audio Virtual Cable)"
        ));
        assert!(is_virtual_cable_name(
            "CABLE Output (VB-Audio Virtual Cable)"
        ));
        assert!(is_virtual_cable_name(
            "Hi-Fi Cable Input (VB-Audio Hi-Fi Cable)"
        ));
        assert!(is_virtual_cable_name(
            "VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"
        ));
        assert!(!is_virtual_cable_name(
            "Speakers (Realtek High Definition Audio)"
        ));
    }

    #[test]
    fn pairs_vb_cable_and_dedicated_hifi_cable_cleanly() {
        let render = vec![
            dev("hp", "Наушники (PRO X 2 LIGHTSPEED)", true),
            dev("vb-in", "CABLE Input (VB-Audio Virtual Cable)", false),
            dev("hifi-in", "Hi-Fi Cable Input (VB-Audio Hi-Fi Cable)", false),
        ];
        let capture = vec![
            dev("mic-hp", "Микрофон (PRO X 2 LIGHTSPEED)", true),
            dev("vb-out", "CABLE Output (VB-Audio Virtual Cable)", false),
            dev("hifi-out", "Hi-Fi Cable Output (VB-Audio Hi-Fi Cable)", false),
        ];

        let topo = detect_topology_from_lists(render, capture);
        assert_eq!(topo.virtual_mic_render_id.as_deref(), Some("vb-in"));
        assert_eq!(topo.virtual_mic_capture_id.as_deref(), Some("vb-out"));
        assert!(!topo.virtual_mic_is_default);
        assert_eq!(topo.virtual_speaker_render_id.as_deref(), Some("hifi-in"));
        assert!(topo.virtual_speaker_dedicated);
    }

    #[test]
    fn mixes_multiple_phone_mic_streams_with_clamping() {
        let a = [10_000i16, 25_000, -20_000, 0];
        let b = [5_000i16, 20_000, -20_000, 1_000];
        let (mixed, level) = mix_pcm_frames(&[&a, &b], 4, 1.0);
        assert_eq!(mixed, vec![15_000, 32_767, -32_768, 1_000]);
        assert!(level > 0.5 && level <= 1.0);
    }
}
