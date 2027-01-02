//! Управление воспроизведением медиа на ПК через Windows SMTC и WASAPI.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Media::{MediaPlaybackAutoRepeatMode, MediaPlaybackType};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};

use crate::features::audio::{self, AudioApp};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSessionInfo {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: String,
    pub playback_type: String,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub thumbnail: Option<String>,
    pub is_current: bool,
    pub audio_session_id: Option<String>,
    pub app_volume: Option<u8>,
    pub app_muted: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSnapshot {
    pub sessions: Vec<MediaSessionInfo>,
    pub active_id: Option<String>,
    pub audio_sessions: Vec<AudioApp>,
    pub master_volume: u8,
    pub master_muted: bool,
    pub updated_at_ms: i64,
}

type ThumbCacheEntry = (String, String, Option<String>);

fn thumb_cache() -> &'static Mutex<HashMap<String, ThumbCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, ThumbCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cache_stats() -> (usize, usize) {
    let Ok(cache) = thumb_cache().lock() else {
        return (0, 0);
    };
    let bytes = cache
        .iter()
        .map(|(k, (a, b, c))| k.len() + a.len() + b.len() + c.as_ref().map_or(0, String::len))
        .sum();
    (cache.len(), bytes)
}

pub(crate) fn clear_thumb_cache() {
    if let Ok(mut cache) = thumb_cache().lock() {
        cache.clear();
        cache.shrink_to_fit();
    }
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn enter() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(format!("COM init failed: {hr:?}"))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn ensure(app: &AppHandle) -> Result<(), String> {
    if crate::core::catalog::enabled(app, "media") {
        Ok(())
    } else {
        Err("Фича выключена".into())
    }
}

fn off_ui<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl std::future::Future<Output = Result<T, String>> {
    async move {
        tauri::async_runtime::spawn_blocking(work)
            .await
            .map_err(|err| err.to_string())?
    }
}

fn now_filetime_100ns() -> i64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    ((ft.dwHighDateTime as i64) << 32) | (ft.dwLowDateTime as i64 & 0xFFFF_FFFF)
}

fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn friendly_app_name(aumid: &str) -> String {
    let raw = aumid.trim();
    if raw.is_empty() {
        return "Медиа".into();
    }
    let base = raw.split('!').next().unwrap_or(raw);
    let file = base.rsplit(['\\', '/']).next().unwrap_or(base);
    let stem = file.strip_suffix(".exe").unwrap_or(file);
    let lower = stem.to_lowercase();
    if lower.contains("chrome") {
        return "Google Chrome".into();
    }
    if lower.contains("msedge") {
        return "Microsoft Edge".into();
    }
    if lower.contains("firefox") {
        return "Firefox".into();
    }
    if lower.contains("opera") {
        return "Opera".into();
    }
    if lower.contains("brave") {
        return "Brave".into();
    }
    if lower.contains("yandex") || lower.contains("browser") {
        return "Браузер".into();
    }
    if lower.contains("spotify") {
        return "Spotify".into();
    }
    if lower.contains("telegram") {
        return "Telegram".into();
    }
    if lower.contains("vlc") {
        return "VLC".into();
    }
    if lower.contains("mpv") {
        return "mpv".into();
    }
    if lower.contains("foobar") {
        return "foobar2000".into();
    }
    if lower.contains("music") || lower.contains("zune") {
        return "Медиаплеер".into();
    }
    if lower.contains("discord") {
        return "Discord".into();
    }
    if lower.contains("vk") {
        return "VK Музыка".into();
    }
    let clean = stem.trim_end_matches(".Root");
    if clean.is_empty() {
        "Медиа".into()
    } else {
        clean.to_string()
    }
}

fn match_audio_session<'a>(aumid: &str, app_name: &str, sessions: &'a [AudioApp]) -> Option<&'a AudioApp> {
    let aumid_lower = aumid.to_lowercase();
    let name_lower = app_name.to_lowercase();
    let stem = aumid_lower
        .split('!')
        .next()
        .unwrap_or(&aumid_lower)
        .trim_end_matches(".exe");

    sessions.iter().find(|s| {
        let s_name = s.name.to_lowercase();
        let s_id = s.id.to_lowercase();
        (!stem.is_empty() && (s_id.contains(stem) || s_name.contains(stem)))
            || (!name_lower.is_empty() && (s_name.contains(&name_lower) || name_lower.contains(&s_name)))
            || (aumid_lower.contains("chrome") && s_name.contains("chrome"))
            || (aumid_lower.contains("msedge") && s_name.contains("edge"))
            || (aumid_lower.contains("firefox") && s_name.contains("firefox"))
            || (aumid_lower.contains("spotify") && s_name.contains("spotify"))
            || (aumid_lower.contains("telegram") && s_name.contains("telegram"))
            || (aumid_lower.contains("vlc") && s_name.contains("vlc"))
            || (aumid_lower.contains("discord") && s_name.contains("discord"))
    })
}

fn read_thumbnail(session: &GlobalSystemMediaTransportControlsSession, id: &str, title: &str, artist: &str) -> Option<String> {
    if let Ok(cache) = thumb_cache().lock() {
        if let Some((cached_title, cached_artist, cached_thumb)) = cache.get(id) {
            if cached_title == title && cached_artist == artist {
                return cached_thumb.clone();
            }
        }
    }

    let fetched = (|| -> Option<String> {
        let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let thumb_ref = props.Thumbnail().ok()?;
        let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > 2 * 1024 * 1024 {
            return None;
        }
        let input = stream.GetInputStreamAt(0).ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()?;
        if loaded == 0 {
            return None;
        }
        let mut buf = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut buf).ok()?;
        let mime = if buf.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
            "image/png"
        } else {
            "image/jpeg"
        };
        Some(format!("data:{mime};base64,{}", BASE64.encode(&buf)))
    })();

    if let Ok(mut cache) = thumb_cache().lock() {
        if cache.len() > 24 {
            cache.clear();
        }
        cache.insert(
            id.to_string(),
            (title.to_string(), artist.to_string(), fetched.clone()),
        );
    }

    fetched
}

fn status_label(status: GlobalSystemMediaTransportControlsSessionPlaybackStatus) -> &'static str {
    match status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => "playing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => "paused",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => "stopped",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed => "closed",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened => "opened",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => "changing",
        _ => "stopped",
    }
}

fn playback_type_label(kind: MediaPlaybackType) -> &'static str {
    match kind {
        MediaPlaybackType::Music => "music",
        MediaPlaybackType::Video => "video",
        MediaPlaybackType::Image => "image",
        _ => "unknown",
    }
}

fn repeat_label(mode: MediaPlaybackAutoRepeatMode) -> &'static str {
    match mode {
        MediaPlaybackAutoRepeatMode::Track => "track",
        MediaPlaybackAutoRepeatMode::List => "list",
        _ => "none",
    }
}

fn read_snapshot_inner() -> Result<MediaSnapshot, String> {
    let _com = ComGuard::enter()?;
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| format!("SMTC RequestAsync: {e}"))?
        .get()
        .map_err(|e| format!("SMTC Manager: {e}"))?;

    let current_aumid = manager
        .GetCurrentSession()
        .ok()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|h| h.to_string());

    let raw_sessions = manager
        .GetSessions()
        .map_err(|e| format!("SMTC GetSessions: {e}"))?;

    let (master_volume, master_muted, audio_sessions) =
        audio::read_media_audio_state().unwrap_or((100, false, Vec::new()));

    let mut sessions = Vec::new();
    let count = raw_sessions.Size().unwrap_or(0);
    let mut seen_ids: HashMap<String, usize> = HashMap::new();

    for i in 0..count {
        let Ok(session) = raw_sessions.GetAt(i) else {
            continue;
        };
        let aumid = session
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let effective_aumid = if aumid.is_empty() {
            format!("session#{i}")
        } else {
            aumid.clone()
        };
        let seq = seen_ids.entry(effective_aumid.clone()).or_insert(0);
        let id = if *seq == 0 {
            effective_aumid.clone()
        } else {
            format!("{effective_aumid}#{seq}")
        };
        *seq += 1;

        let is_current = !aumid.is_empty()
            && current_aumid.as_deref() == Some(aumid.as_str())
            && *seq == 1;
        let app_name = friendly_app_name(&aumid);

        let (title, artist, album) = match session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
            Ok(props) => (
                props.Title().map(|h| h.to_string()).unwrap_or_default(),
                props.Artist().map(|h| h.to_string()).unwrap_or_default(),
                props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
            ),
            Err(_) => (String::new(), String::new(), String::new()),
        };

        let playback_info = session.GetPlaybackInfo().ok();
        let status = playback_info
            .as_ref()
            .and_then(|p| p.PlaybackStatus().ok())
            .map(status_label)
            .unwrap_or("stopped")
            .to_string();

        let playback_type = playback_info
            .as_ref()
            .and_then(|p| p.PlaybackType().ok())
            .and_then(|r| r.Value().ok())
            .map(playback_type_label)
            .unwrap_or("unknown")
            .to_string();

        let controls = playback_info.as_ref().and_then(|p| p.Controls().ok());
        let can_play = controls.as_ref().and_then(|c| c.IsPlayEnabled().ok()).unwrap_or(false);
        let can_pause = controls.as_ref().and_then(|c| c.IsPauseEnabled().ok()).unwrap_or(false);
        let can_next = controls.as_ref().and_then(|c| c.IsNextEnabled().ok()).unwrap_or(false);
        let can_prev = controls.as_ref().and_then(|c| c.IsPreviousEnabled().ok()).unwrap_or(false);
        let can_seek = controls
            .as_ref()
            .and_then(|c| c.IsPlaybackPositionEnabled().ok())
            .unwrap_or(false);
        let can_shuffle = controls
            .as_ref()
            .and_then(|c| c.IsShuffleEnabled().ok())
            .unwrap_or(false);
        let can_repeat = controls
            .as_ref()
            .and_then(|c| c.IsRepeatEnabled().ok())
            .unwrap_or(false);

        let shuffle = playback_info
            .as_ref()
            .and_then(|p| p.IsShuffleActive().ok())
            .and_then(|r| r.Value().ok())
            .unwrap_or(false);

        let repeat = playback_info
            .as_ref()
            .and_then(|p| p.AutoRepeatMode().ok())
            .and_then(|r| r.Value().ok())
            .map(repeat_label)
            .unwrap_or("none")
            .to_string();

        let (start_ms, end_ms, duration_ms, position_ms) = match session.GetTimelineProperties() {
            Ok(tl) => {
                let start = tl.StartTime().map(|t| t.Duration / 10_000).unwrap_or(0);
                let end = tl.EndTime().map(|t| t.Duration / 10_000).unwrap_or(0);
                let mut pos = tl.Position().map(|t| t.Duration / 10_000).unwrap_or(0);
                let last_upd = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
                if status == "playing" && last_upd > 0 {
                    let now_ft = now_filetime_100ns();
                    let elapsed_ms = ((now_ft - last_upd) / 10_000).clamp(0, 86_400_000);
                    pos = pos.saturating_add(elapsed_ms);
                }
                if end > start {
                    pos = pos.clamp(start, end);
                } else {
                    pos = pos.max(0);
                }
                let dur = (end - start).max(0);
                (start, end, dur, pos)
            }
            Err(_) => (0, 0, 0, 0),
        };

        let thumbnail = read_thumbnail(&session, &id, &title, &artist);
        let matched_audio = match_audio_session(&aumid, &app_name, &audio_sessions);

        sessions.push(MediaSessionInfo {
            id,
            app_name,
            title,
            artist,
            album,
            status,
            playback_type,
            position_ms,
            duration_ms,
            start_ms,
            end_ms,
            can_play,
            can_pause,
            can_next,
            can_prev,
            can_seek,
            can_shuffle,
            can_repeat,
            shuffle,
            repeat,
            thumbnail,
            is_current,
            audio_session_id: matched_audio.map(|a| a.id.clone()),
            app_volume: matched_audio.map(|a| a.volume),
            app_muted: matched_audio.map(|a| a.muted),
        });
    }

    let active_id = sessions
        .iter()
        .find(|s| s.is_current)
        .or_else(|| sessions.iter().find(|s| s.status == "playing"))
        .or_else(|| sessions.first())
        .map(|s| s.id.clone());

    Ok(MediaSnapshot {
        sessions,
        active_id,
        audio_sessions,
        master_volume,
        master_muted,
        updated_at_ms: now_unix_ms(),
    })
}

fn find_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    session_id: &str,
) -> Result<GlobalSystemMediaTransportControlsSession, String> {
    let raw_sessions = manager
        .GetSessions()
        .map_err(|e| format!("SMTC GetSessions: {e}"))?;
    let count = raw_sessions.Size().unwrap_or(0);
    let mut seen_ids: HashMap<String, usize> = HashMap::new();

    for i in 0..count {
        let Ok(session) = raw_sessions.GetAt(i) else {
            continue;
        };
        let aumid = session
            .SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default();
        if aumid.is_empty() {
            continue;
        }
        let seq = seen_ids.entry(aumid.clone()).or_insert(0);
        let id = if *seq == 0 {
            aumid.clone()
        } else {
            format!("{aumid}#{seq}")
        };
        *seq += 1;
        if id == session_id {
            return Ok(session);
        }
    }

    manager
        .GetCurrentSession()
        .map_err(|_| "Активная медиа-сессия не найдена".into())
}

fn send_media_vk(vk: VIRTUAL_KEY) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: Default::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn perform_action_inner(session_id: &str, action: &str) -> Result<(), String> {
    if session_id == "global" {
        match action {
            "toggle" | "play" | "pause" => send_media_vk(VK_MEDIA_PLAY_PAUSE),
            "next" => send_media_vk(VK_MEDIA_NEXT_TRACK),
            "prev" => send_media_vk(VK_MEDIA_PREV_TRACK),
            other => return Err(format!("Действие {other} недоступно без SMTC")),
        }
        return Ok(());
    }
    let _com = ComGuard::enter()?;
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| format!("SMTC RequestAsync: {e}"))?
        .get()
        .map_err(|e| format!("SMTC Manager: {e}"))?;
    let session = find_session(&manager, session_id)?;

    match action {
        "toggle" => {
            session
                .TryTogglePlayPauseAsync()
                .map_err(|e| format!("toggle: {e}"))?
                .get()
                .map_err(|e| format!("toggle: {e}"))?;
        }
        "play" => {
            session
                .TryPlayAsync()
                .map_err(|e| format!("play: {e}"))?
                .get()
                .map_err(|e| format!("play: {e}"))?;
        }
        "pause" => {
            session
                .TryPauseAsync()
                .map_err(|e| format!("pause: {e}"))?
                .get()
                .map_err(|e| format!("pause: {e}"))?;
        }
        "next" => {
            session
                .TrySkipNextAsync()
                .map_err(|e| format!("next: {e}"))?
                .get()
                .map_err(|e| format!("next: {e}"))?;
        }
        "prev" => {
            session
                .TrySkipPreviousAsync()
                .map_err(|e| format!("prev: {e}"))?
                .get()
                .map_err(|e| format!("prev: {e}"))?;
        }
        "shuffle" => {
            let current = session
                .GetPlaybackInfo()
                .ok()
                .and_then(|p| p.IsShuffleActive().ok())
                .and_then(|r| r.Value().ok())
                .unwrap_or(false);
            session
                .TryChangeShuffleActiveAsync(!current)
                .map_err(|e| format!("shuffle: {e}"))?
                .get()
                .map_err(|e| format!("shuffle: {e}"))?;
        }
        "repeat" => {
            let current = session
                .GetPlaybackInfo()
                .ok()
                .and_then(|p| p.AutoRepeatMode().ok())
                .and_then(|r| r.Value().ok())
                .unwrap_or(MediaPlaybackAutoRepeatMode::None);
            let next = match current {
                MediaPlaybackAutoRepeatMode::None => MediaPlaybackAutoRepeatMode::List,
                MediaPlaybackAutoRepeatMode::List => MediaPlaybackAutoRepeatMode::Track,
                _ => MediaPlaybackAutoRepeatMode::None,
            };
            session
                .TryChangeAutoRepeatModeAsync(next)
                .map_err(|e| format!("repeat: {e}"))?
                .get()
                .map_err(|e| format!("repeat: {e}"))?;
        }
        "seek_back_10" | "seek_fwd_10" => {
            let tl = session
                .GetTimelineProperties()
                .map_err(|e| format!("timeline: {e}"))?;
            let start = tl.StartTime().map(|t| t.Duration / 10_000).unwrap_or(0);
            let end = tl.EndTime().map(|t| t.Duration / 10_000).unwrap_or(0);
            let mut pos = tl.Position().map(|t| t.Duration / 10_000).unwrap_or(0);
            let status = session
                .GetPlaybackInfo()
                .ok()
                .and_then(|p| p.PlaybackStatus().ok())
                .map(status_label)
                .unwrap_or("stopped");
            let last_upd = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            if status == "playing" && last_upd > 0 {
                let elapsed_ms = ((now_filetime_100ns() - last_upd) / 10_000).clamp(0, 86_400_000);
                pos = pos.saturating_add(elapsed_ms);
            }
            let delta = if action == "seek_fwd_10" { 10_000 } else { -10_000 };
            let target = if end > start {
                (pos + delta).clamp(start, end)
            } else {
                (pos + delta).max(0)
            };
            session
                .TryChangePlaybackPositionAsync(target * 10_000)
                .map_err(|e| format!("seek: {e}"))?
                .get()
                .map_err(|e| format!("seek: {e}"))?;
        }
        other => return Err(format!("Неизвестное действие медиа: {other}")),
    }
    Ok(())
}

fn seek_inner(session_id: &str, position_ms: i64) -> Result<(), String> {
    let _com = ComGuard::enter()?;
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| format!("SMTC RequestAsync: {e}"))?
        .get()
        .map_err(|e| format!("SMTC Manager: {e}"))?;
    let session = find_session(&manager, session_id)?;
    let clamped = position_ms.max(0);
    session
        .TryChangePlaybackPositionAsync(clamped * 10_000)
        .map_err(|e| format!("seek: {e}"))?
        .get()
        .map_err(|e| format!("seek: {e}"))?;
    Ok(())
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_sig: Option<String> = None;
        loop {
            std::thread::sleep(Duration::from_millis(1200));
            if !crate::core::catalog::enabled(&app, "media") {
                last_sig = None;
                continue;
            }
            let Ok(snap) = read_snapshot_inner() else {
                continue;
            };
            let sig = format!(
                "{:?}:{}:{}:{}",
                snap.active_id,
                snap.master_volume,
                snap.master_muted,
                snap.sessions
                    .iter()
                    .map(|s| format!(
                        "{}|{}|{}|{}|{}|{:?}",
                        s.id, s.title, s.artist, s.status, s.duration_ms, s.app_volume
                    ))
                    .collect::<Vec<_>>()
                    .join(";")
            );
            if last_sig.as_ref() != Some(&sig) {
                last_sig = Some(sig);
                let _ = app.emit("media-changed", ());
            }
        }
    });
}

pub(crate) fn read_snapshot_direct() -> Result<MediaSnapshot, String> {
    read_snapshot_inner()
}

pub(crate) fn perform_action_direct(session_id: &str, action: &str) -> Result<(), String> {
    perform_action_inner(session_id, action)
}

pub(crate) fn seek_direct(session_id: &str, position_ms: i64) -> Result<(), String> {
    seek_inner(session_id, position_ms)
}

#[tauri::command]
pub async fn media_snapshot(app: AppHandle) -> Result<MediaSnapshot, String> {
    off_ui(move || {
        ensure(&app)?;
        read_snapshot_inner()
    })
    .await
}

#[tauri::command]
pub async fn media_action(
    app: AppHandle,
    session_id: String,
    action: String,
) -> Result<MediaSnapshot, String> {
    off_ui(move || {
        ensure(&app)?;
        perform_action_inner(&session_id, &action)?;
        std::thread::sleep(Duration::from_millis(60));
        let snap = read_snapshot_inner()?;
        let _ = app.emit("media-changed", ());
        Ok(snap)
    })
    .await
}

#[tauri::command]
pub async fn media_seek(
    app: AppHandle,
    session_id: String,
    position_ms: i64,
) -> Result<MediaSnapshot, String> {
    off_ui(move || {
        ensure(&app)?;
        seek_inner(&session_id, position_ms)?;
        std::thread::sleep(Duration::from_millis(60));
        let snap = read_snapshot_inner()?;
        let _ = app.emit("media-changed", ());
        Ok(snap)
    })
    .await
}

#[tauri::command]
pub async fn media_set_volume(
    app: AppHandle,
    target: String,
    level: u8,
) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        audio::write_level_direct(&target, level)?;
        let _ = app.emit("media-changed", ());
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn media_set_muted(
    app: AppHandle,
    target: String,
    muted: bool,
) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        audio::write_muted_direct(&target, muted)?;
        let _ = app.emit("media-changed", ());
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::friendly_app_name;

    #[test]
    fn friendly_app_name_maps_common_players() {
        assert_eq!(friendly_app_name("chrome.exe"), "Google Chrome");
        assert_eq!(friendly_app_name("Spotify.exe"), "Spotify");
        assert_eq!(friendly_app_name("browser.exe"), "Браузер");
        assert_eq!(friendly_app_name(""), "Медиа");
    }
}
