//! Выходы воспроизведения и громкость приложений (WASAPI).

pub mod popup;
pub mod volume_osd;
mod wasapi;

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::state::{guard, AppState};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub form: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSnapshot {
    pub devices: Vec<AudioDevice>,
    pub sessions: Vec<AudioApp>,
    pub master: u8,
    pub master_muted: bool,
    pub input_devices: Vec<AudioDevice>,
    pub mic_level: u8,
    pub mic_muted: bool,
    pub follow_plug: bool,
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut known: Option<HashSet<String>> = None;
        loop {
            std::thread::sleep(Duration::from_millis(1400));
            if !crate::core::catalog::enabled(&app, "audio") {
                known = None;
                continue;
            }
            let follow = app
                .try_state::<AppState>()
                .is_some_and(|state| guard(&state.prefs).audio_follow_plug);
            let polled = with_audio(|| watch_once(known.as_ref(), follow));
            let Ok((ids, notify)) = polled else {
                crate::core::debug::event("аудио опрос не удался");
                continue;
            };
            crate::core::debug::event(format!(
                "аудио {} устр{}",
                ids.len(),
                if notify { " → событие" } else { "" }
            ));
            if notify {
                let _ = app.emit("audio-changed", ());
                popup::refresh_if_open(&app);
            }
            known = Some(ids);
        }
    });
}

pub fn device_form(name: &str) -> &'static str {
    let value = name.to_lowercase();
    if value.contains("headphone")
        || value.contains("headset")
        || value.contains("airpod")
        || value.contains("earpod")
        || value.contains("buds")
        || value.contains("hands-free")
        || value.contains("науш")
    {
        "headphones"
    } else if value.contains("hdmi")
        || value.contains("display")
        || value.contains("monitor")
        || value.contains("nvidia")
        || value.contains("телевиз")
    {
        "display"
    } else {
        "speakers"
    }
}

pub fn next_plug<'a>(
    known: Option<&HashSet<String>>,
    devices: &'a [AudioDevice],
    follow: bool,
) -> Option<&'a AudioDevice> {
    if !follow {
        return None;
    }
    let prev = known?;
    let fresh: Vec<&AudioDevice> = devices
        .iter()
        .filter(|device| !prev.contains(&device.id))
        .collect();
    fresh
        .into_iter()
        .max_by_key(|device| plug_rank(device))
        .filter(|device| !device.selected)
}

fn plug_rank(device: &AudioDevice) -> u8 {
    let free = hands_free(&device.name);
    match (device.form.as_str(), free) {
        ("headphones", false) => 3,
        ("headphones", true) => 2,
        ("speakers", _) => 1,
        _ => 0,
    }
}

fn hands_free(name: &str) -> bool {
    let value = name.to_lowercase();
    value.contains("hands-free") || (value.contains("headset") && value.contains("ag"))
}

/// Один замок на все вызовы WASAPI: опрос и команды не заходят в аудиосистему вместе.
fn audio_gate() -> &'static Mutex<()> {
    static GATE: OnceLock<Mutex<()>> = OnceLock::new();
    GATE.get_or_init(|| Mutex::new(()))
}

fn with_audio<T>(work: impl FnOnce() -> T) -> T {
    let _hold = audio_gate().lock().unwrap_or_else(|err| err.into_inner());
    work()
}

pub fn master_volume_state() -> Option<(u8, bool)> {
    with_audio(|| {
        let device = wasapi::default_render().ok()?;
        Some(wasapi::master_level(&device))
    })
}

fn watch_once(
    known: Option<&HashSet<String>>,
    follow: bool,
) -> Result<(HashSet<String>, bool), String> {
    let devices = wasapi::render_devices()?;
    let captures = wasapi::capture_devices().unwrap_or_default();
    let mut ids: HashSet<String> = devices.iter().map(|device| device.id.clone()).collect();
    for cap in &captures {
        ids.insert(format!("in:{}", cap.id));
    }
    let changed = known.is_some_and(|prev| prev != &ids);
    if let Some(target) = next_plug(known, &devices, follow) {
        if let Err(err) = wasapi::set_default(&target.id) {
            crate::core::debug::note("warn", format!("аудио: {err}"));
        }
        return Ok((ids, true));
    }
    Ok((ids, changed))
}

fn follow_flag(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).audio_follow_plug)
}

fn ensure(app: &AppHandle) -> Result<(), String> {
    if crate::core::catalog::enabled(app, "audio") {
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

#[tauri::command]
pub async fn audio_snapshot(app: AppHandle) -> Result<AudioSnapshot, String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::read_snapshot(follow_flag(&app)))
    })
    .await
}

#[tauri::command]
pub async fn audio_set_device(app: AppHandle, id: String) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::set_default(&id))?;
        let _ = app.emit("audio-changed", ());
        popup::refresh_if_open(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn audio_set_level(app: AppHandle, id: String, level: u8) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::write_level(&id, level))
    })
    .await
}

#[tauri::command]
pub async fn audio_set_muted(app: AppHandle, id: String, muted: bool) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::write_muted(&id, muted))
    })
    .await
}

pub(crate) fn read_media_audio_state() -> Result<(u8, bool, Vec<AudioApp>), String> {
    with_audio(|| {
        let device = wasapi::default_render()?;
        let (master, master_muted) = wasapi::master_level(&device);
        let sessions = wasapi::sessions(&device);
        Ok((master, master_muted, sessions))
    })
}

pub(crate) fn write_level_direct(id: &str, level: u8) -> Result<(), String> {
    with_audio(|| wasapi::write_level(id, level))
}

pub(crate) fn write_muted_direct(id: &str, muted: bool) -> Result<(), String> {
    with_audio(|| wasapi::write_muted(id, muted))
}

#[tauri::command]
pub async fn audio_set_input_device(app: AppHandle, id: String) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::set_default(&id))?;
        let _ = app.emit("audio-changed", ());
        popup::refresh_if_open(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn audio_set_mic_level(app: AppHandle, level: u8) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::write_mic_level(None, level.min(100)))?;
        let _ = app.emit("audio-changed", ());
        popup::refresh_if_open(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn audio_set_mic_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| wasapi::write_mic_muted(None, muted))?;
        let _ = app.emit("audio-changed", ());
        popup::refresh_if_open(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn audio_toggle_mic_mute(app: AppHandle) -> Result<(u8, bool), String> {
    off_ui(move || {
        ensure(&app)?;
        let (level, muted) = with_audio(wasapi::toggle_default_mic_mute)?;
        let _ = app.emit("audio-changed", ());
        popup::refresh_if_open(&app);
        Ok((level, muted))
    })
    .await
}

pub fn toggle_mic_hotkey(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let Ok((level, muted)) = with_audio(wasapi::toggle_default_mic_mute) else {
            return;
        };
        volume_osd::present_mic(&handle, level, muted);
        let _ = handle.emit("audio-changed", ());
        popup::refresh_if_open(&handle);
    });
}

pub(crate) fn dock_mic_state() -> (bool, u8, bool) {
    with_audio(|| match wasapi::read_mic_state(None) {
        Ok((_name, level, muted)) => (true, level, muted),
        Err(_) => (false, 0, false),
    })
}

pub(crate) fn dock_toggle_mic_mute(app: &AppHandle) -> Result<(u8, bool), String> {
    let (level, muted) = with_audio(wasapi::toggle_default_mic_mute)?;
    let _ = app.emit("audio-changed", ());
    Ok((level, muted))
}

pub(crate) fn dock_audio_devices() -> Result<Vec<AudioDevice>, String> {
    with_audio(wasapi::render_devices)
}

pub(crate) fn dock_input_devices() -> Result<Vec<AudioDevice>, String> {
    with_audio(wasapi::capture_devices)
}

pub(crate) fn dock_set_master_volume(level: u8) -> Result<(), String> {
    with_audio(|| wasapi::write_level("master", level))
}

pub(crate) fn dock_set_master_muted(muted: bool) -> Result<(), String> {
    with_audio(|| wasapi::write_muted("master", muted))
}

pub(crate) fn dock_set_output_device(id: &str) -> Result<(), String> {
    with_audio(|| wasapi::set_default(id))
}

pub(crate) fn mic_state(hint: Option<&str>) -> Result<(String, u8, bool), String> {
    with_audio(|| wasapi::read_mic_state(hint))
}

pub(crate) fn set_mic_level(hint: Option<&str>, level: u8) -> Result<(), String> {
    with_audio(|| wasapi::write_mic_level(hint, level))
}

pub(crate) fn set_mic_muted(hint: Option<&str>, muted: bool) -> Result<(), String> {
    with_audio(|| wasapi::write_mic_muted(hint, muted))
}

#[cfg(test)]
mod tests {
    use super::{device_form, next_plug, wasapi, AudioDevice};
    use std::collections::HashSet;

    fn device(id: &str, name: &str, form: &str, selected: bool) -> AudioDevice {
        AudioDevice {
            id: id.into(),
            name: name.into(),
            form: form.into(),
            selected,
        }
    }

    #[test]
    fn unknown_endpoint_is_rejected_without_moving_the_default() {
        use windows::Win32::Media::Audio::{eConsole, eRender};

        fn console_id() -> Option<String> {
            let enumerator = wasapi::enumerator().ok()?;
            Some(
                unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
                    .ok()
                    .and_then(|device| wasapi::device_id(&device))
                    .unwrap_or_default(),
            )
        }

        let Some(before) = console_id() else {
            return;
        };
        let result =
            wasapi::set_default("{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}");
        let after = console_id().unwrap_or_default();
        if after != before && !before.is_empty() {
            let _ = wasapi::set_default(&before);
        }
        assert!(result.is_err(), "чужой id не становится выходом: {result:?}");
        assert_eq!(after, before);
    }

    #[test]
    fn endpoints_can_be_listed() {
        let Ok(devices) = wasapi::render_devices() else {
            return;
        };
        assert!(devices.iter().filter(|device| device.selected).count() <= 1);
        if let Ok(device) = wasapi::default_render() {
            let _ = wasapi::master_level(&device);
            let rows = wasapi::sessions(&device);
            for row in &rows {
                assert_ne!(row.name, "Msedgewebview2");
                if row.id == "system" {
                    assert!(!row.icon.is_empty(), "у системных звуков есть значок");
                }
            }
        }
    }

    #[test]
    fn icon_location_reads_a_resource_index() {
        let (path, index) =
            wasapi::icon_location(r"@%SystemRoot%\System32\AudioSrv.Dll,-203").expect("path");
        assert!(path.ends_with(r"System32\AudioSrv.Dll"));
        assert_eq!(index, -203);
        assert!(wasapi::icon_location("").is_none());
    }

    #[test]
    fn webview_host_is_not_the_app() {
        assert!(wasapi::audio_host(
            r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\msedgewebview2.exe"
        ));
        assert!(!wasapi::audio_host(
            r"C:\Program Files\WindowsApps\WhatsApp.Root.exe"
        ));
    }

    #[test]
    fn form_follows_the_name() {
        assert_eq!(device_form("Наушники (AirPods Pro)"), "headphones");
        assert_eq!(
            device_form("Odyssey G93SC (NVIDIA High Definition Audio)"),
            "display"
        );
        assert_eq!(device_form("Динамики"), "speakers");
    }

    #[test]
    fn plug_switch_waits_for_a_new_device_and_skips_hands_free() {
        let known = HashSet::from(["speakers".to_string()]);
        let devices = vec![
            device("speakers", "Динамики", "speakers", true),
            device("ag", "Headset Hands-Free AG", "headphones", false),
            device("buds", "Наушники (AirPods Pro)", "headphones", false),
        ];
        let picked = next_plug(Some(&known), &devices, true).expect("new");
        assert_eq!(picked.id, "buds");
        assert!(next_plug(None, &devices, true).is_none());
        assert!(next_plug(Some(&known), &devices, false).is_none());
        let already = vec![device("buds", "Наушники", "headphones", true)];
        let prev = HashSet::new();
        assert!(next_plug(Some(&prev), &already, true).is_none());
    }
}
