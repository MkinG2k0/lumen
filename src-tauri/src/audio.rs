//! Выходы воспроизведения и громкость приложений (WASAPI).
//! Устройство по умолчанию ставится через PolicyConfig — отдельного API в SDK нет.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{Interface, IUnknown, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
    ISimpleAudioVolume, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

use crate::state::{guard, AppState};

/// IUnknown (3) + 10 слотов до SetDefaultEndpoint.
/// У IUnknown этого CLSID тот же индекс — другой метод: S_OK, устройство не меняется.
const SET_DEFAULT_SLOT: usize = 13;
const CLSID_POLICY: windows::core::GUID =
    windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
/// IPolicyConfig (Windows 10/11).
const IID_POLICY: windows::core::GUID =
    windows::core::GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
const PKEY_FRIENDLY: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_DESC: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};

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
    pub follow_plug: bool,
}

struct RawApp {
    id: String,
    name: String,
    icon: String,
    volume: u8,
    muted: bool,
    active: bool,
}

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut known: Option<HashSet<String>> = None;
        loop {
            std::thread::sleep(Duration::from_millis(1400));
            if !crate::catalog::enabled(&app, "audio") {
                known = None;
                continue;
            }
            let follow = app
                .try_state::<AppState>()
                .is_some_and(|state| guard(&state.prefs).audio_follow_plug);
            let polled = with_audio(|| watch_once(known.as_ref(), follow));
            let Ok((ids, notify)) = polled else {
                crate::debug::event("аудио опрос не удался");
                continue;
            };
            crate::debug::event(format!(
                "аудио {} устр{}",
                ids.len(),
                if notify { " → событие" } else { "" }
            ));
            if notify {
                let _ = app.emit("audio-changed", ());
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

fn watch_once(
    known: Option<&HashSet<String>>,
    follow: bool,
) -> Result<(HashSet<String>, bool), String> {
    let devices = render_devices()?;
    let ids: HashSet<String> = devices.iter().map(|device| device.id.clone()).collect();
    let changed = known.is_some_and(|prev| prev != &ids);
    if let Some(target) = next_plug(known, &devices, follow) {
        if let Err(err) = set_default(&target.id) {
            crate::debug::note("warn", format!("аудио: {err}"));
        }
        return Ok((ids, true));
    }
    Ok((ids, changed))
}

fn com_init() {
    thread_local! {
        static READY: Cell<bool> = const { Cell::new(false) };
    }
    READY.with(|flag| {
        if flag.get() {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        flag.set(true);
    });
}

fn enumerator() -> Result<IMMDeviceEnumerator, String> {
    com_init();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| err.to_string()) }
}

fn render_devices() -> Result<Vec<AudioDevice>, String> {
    let enumerator = enumerator()?;
    let default_id = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|device| device_id(&device));
    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|err| err.to_string())?;
    let count = unsafe { collection.GetCount() }.map_err(|err| err.to_string())?;
    let mut devices = Vec::new();
    for index in 0..count {
        let Ok(device) = (unsafe { collection.Item(index) }) else {
            continue;
        };
        let Some(id) = device_id(&device) else {
            continue;
        };
        let name = device_name(&device);
        devices.push(AudioDevice {
            selected: default_id.as_deref() == Some(id.as_str()),
            form: device_form(&name).to_string(),
            name,
            id,
        });
    }
    Ok(devices)
}

fn device_id(device: &IMMDevice) -> Option<String> {
    let ptr = unsafe { device.GetId() }.ok()?;
    Some(take_pwstr(ptr))
}

fn device_name(device: &IMMDevice) -> String {
    let friendly = property(device, &PKEY_FRIENDLY);
    let desc = property(device, &PKEY_DESC);
    if friendly.is_empty() {
        return if desc.is_empty() {
            "Устройство".into()
        } else {
            desc
        };
    }
    if desc.is_empty() || friendly.eq_ignore_ascii_case(&desc) || friendly.contains(&desc) {
        friendly
    } else {
        format!("{friendly} ({desc})")
    }
}

fn property(device: &IMMDevice, key: &PROPERTYKEY) -> String {
    unsafe {
        let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
            return String::new();
        };
        let Ok(mut value) = store.GetValue(key) else {
            return String::new();
        };
        let text = PropVariantToStringAlloc(&value)
            .ok()
            .map(take_pwstr)
            .unwrap_or_default();
        let _ = PropVariantClear(&mut value);
        text
    }
}

fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let text = unsafe { ptr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(ptr.as_ptr() as *const _)) };
    text
}

fn default_render() -> Result<IMMDevice, String> {
    let enumerator = enumerator()?;
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|err| err.to_string())
}

fn endpoint_volume(device: &IMMDevice) -> Result<IAudioEndpointVolume, String> {
    unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|err| err.to_string())
}

fn master_level(device: &IMMDevice) -> (u8, bool) {
    let Ok(volume) = endpoint_volume(device) else {
        return (0, false);
    };
    let level = unsafe { volume.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
    let muted = unsafe { volume.GetMute() }
        .map(|flag| flag.as_bool())
        .unwrap_or(false);
    (percent(level), muted)
}

fn sessions(device: &IMMDevice) -> Vec<AudioApp> {
    let Ok(manager) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
        return Vec::new();
    };
    let Ok(list) = (unsafe { manager.GetSessionEnumerator() }) else {
        return Vec::new();
    };
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    let mut grouped: Vec<RawApp> = Vec::new();
    for index in 0..count {
        let Ok(control) = (unsafe { list.GetSession(index) }) else {
            continue;
        };
        let Ok(state) = (unsafe { control.GetState() }) else {
            continue;
        };
        if state == AudioSessionStateExpired {
            continue;
        }
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(simple) = control.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        let system = unsafe { control2.IsSystemSoundsSession() } == HRESULT(0);
        let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
        if !system && pid == 0 {
            continue;
        }
        let icon_path = session_text(|| unsafe { control.GetIconPath() });
        let (name, icon) = if system {
            ("Системные звуки".to_string(), session_icon(&icon_path))
        } else {
            app_face(pid)
        };
        let level = unsafe { simple.GetMasterVolume() }.unwrap_or(0.0);
        let muted = unsafe { simple.GetMute() }
            .map(|flag| flag.as_bool())
            .unwrap_or(false);
        let row = RawApp {
            id: if system {
                "system".into()
            } else {
                pid.to_string()
            },
            name,
            icon,
            volume: percent(level),
            muted,
            active: state == AudioSessionStateActive,
        };
        if let Some(slot) = grouped.iter_mut().find(|item| item.id == row.id) {
            merge_app(slot, row);
        } else {
            grouped.push(row);
        }
    }
    grouped.sort_by(|left, right| {
        right
            .active
            .cmp(&left.active)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    grouped.truncate(8);
    grouped
        .into_iter()
        .map(|row| AudioApp {
            id: row.id,
            name: row.name,
            icon: row.icon,
            volume: row.volume,
            muted: row.muted,
        })
        .collect()
}

fn merge_app(slot: &mut RawApp, row: RawApp) {
    if (row.active && !slot.active) || (row.active == slot.active && row.volume > slot.volume) {
        slot.volume = row.volume;
    }
    slot.active = slot.active || row.active;
    if !row.muted {
        slot.muted = false;
    }
    if slot.icon.is_empty() {
        slot.icon = row.icon;
    }
}

fn session_text(read: impl FnOnce() -> windows::core::Result<PWSTR>) -> String {
    match read() {
        Ok(ptr) => take_pwstr(ptr),
        Err(_) => String::new(),
    }
}

fn app_face(pid: u32) -> (String, String) {
    let Some(path) = crate::dock::process_path(pid) else {
        return ("Приложение".into(), String::new());
    };
    let shown = visible_path(pid, &path);
    let icon = cached_icon(&shown);
    let stem = std::path::Path::new(&shown)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Приложение");
    let stem = stem.strip_suffix(".Root").unwrap_or(stem);
    (pretty_name(stem), icon)
}

/// Звук WebView2 идёт из msedgewebview2.exe. Имя и значок — у приложения-хозяина.
fn visible_path(pid: u32, path: &str) -> String {
    let mut current = pid;
    let mut shown = path.to_string();
    for _ in 0..6 {
        if !audio_host(&shown) {
            return shown;
        }
        let Some(parent) = crate::dock::parent_pid(current) else {
            break;
        };
        if parent == 0 || parent == current {
            break;
        }
        let Some(parent_path) = crate::dock::process_path(parent) else {
            break;
        };
        current = parent;
        shown = parent_path;
    }
    shown
}

fn audio_host(path: &str) -> bool {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("msedgewebview2.exe"))
}

fn session_icon(spec: &str) -> String {
    let Some((path, index)) = icon_location(spec) else {
        return String::new();
    };
    cached_icon_at(&path, index)
}

fn icon_location(spec: &str) -> Option<(String, i32)> {
    let spec = spec.trim().trim_start_matches('@');
    if spec.is_empty() {
        return None;
    }
    let spec = expand_system_root(spec);
    if let Some((path, index)) = spec.rsplit_once(',') {
        if let Ok(index) = index.trim().parse::<i32>() {
            let path = path.trim().trim_matches('"').to_string();
            if !path.is_empty() {
                return Some((path, index));
            }
        }
    }
    let path = spec.trim().trim_matches('"').to_string();
    if path.is_empty() {
        None
    } else {
        Some((path, 0))
    }
}

fn expand_system_root(path: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    path.replace("%SystemRoot%", &root)
        .replace("%systemroot%", &root)
}

fn cached_icon(path: &str) -> String {
    cached_icon_at(path, 0)
}

fn cached_icon_at(path: &str, index: i32) -> String {
    let key = if index == 0 {
        path.to_string()
    } else {
        format!("{path}|{index}")
    };
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(hit) = map.get(&key) {
            return hit.clone();
        }
    }
    let icon = crate::dock::icon_at(path, index).unwrap_or_default();
    if let Ok(mut map) = cache.lock() {
        map.insert(key, icon.clone());
    }
    icon
}

fn pretty_name(stem: &str) -> String {
    match stem.to_lowercase().as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "firefox" => "Firefox".into(),
        "telegram" => "Telegram".into(),
        "discord" => "Discord".into(),
        "spotify" => "Spotify".into(),
        "cursor" => "Cursor".into(),
        "whatsapp" => "WhatsApp".into(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "Приложение".into(),
            }
        }
    }
}

fn percent(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn scalar(level: u8) -> f32 {
    f32::from(level.min(100)) / 100.0
}

pub fn set_default(id: &str) -> Result<(), String> {
    com_init();
    unsafe {
        let unknown: IUnknown =
            CoCreateInstance(&CLSID_POLICY, None, CLSCTX_ALL).map_err(|err| err.to_string())?;
        let mut raw = std::ptr::null_mut();
        unknown
            .query(&IID_POLICY, &mut raw)
            .ok()
            .map_err(|err| err.to_string())?;
        if raw.is_null() {
            return Err("PolicyConfig".into());
        }
        // QueryInterface уже сделал AddRef.
        let policy = IUnknown::from_raw(raw);
        let this = Interface::as_raw(&policy);
        let vtbl = *(this as *const *const usize);
        let slot = *vtbl.add(SET_DEFAULT_SLOT);
        let set_default: unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32) -> HRESULT =
            std::mem::transmute(slot);
        let mut wide: Vec<u16> = id.encode_utf16().collect();
        wide.push(0);
        let name = PCWSTR(wide.as_ptr());
        for role in [eConsole.0, eMultimedia.0, eCommunications.0] {
            set_default(this, name, role)
                .ok()
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn each_session(id: &str, apply: impl Fn(&ISimpleAudioVolume) -> Result<(), String>) -> Result<(), String> {
    let device = default_render()?;
    if id == "master" {
        return Ok(());
    }
    let manager: IAudioSessionManager2 =
        unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|err| err.to_string())?;
    let list = unsafe { manager.GetSessionEnumerator() }.map_err(|err| err.to_string())?;
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    let mut matched = false;
    for index in 0..count {
        let Ok(control) = (unsafe { list.GetSession(index) }) else {
            continue;
        };
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let system = unsafe { control2.IsSystemSoundsSession() } == HRESULT(0);
        let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
        let hit = if id == "system" {
            system
        } else {
            !system && pid.to_string() == id
        };
        if !hit {
            continue;
        }
        let simple: ISimpleAudioVolume = control.cast().map_err(|err| err.to_string())?;
        apply(&simple)?;
        matched = true;
    }
    if matched {
        Ok(())
    } else {
        Err("Приложение уже не играет".into())
    }
}

fn read_snapshot(follow: bool) -> Result<AudioSnapshot, String> {
    let devices = render_devices()?;
    let device = default_render().ok();
    let (master, master_muted) = device.as_ref().map(master_level).unwrap_or((0, false));
    let sessions = device.as_ref().map(sessions).unwrap_or_default();
    Ok(AudioSnapshot {
        devices,
        sessions,
        master,
        master_muted,
        follow_plug: follow,
    })
}

fn follow_flag(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| guard(&state.prefs).audio_follow_plug)
}

fn ensure(app: &AppHandle) -> Result<(), String> {
    if crate::catalog::enabled(app, "audio") {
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
        with_audio(|| read_snapshot(follow_flag(&app)))
    })
    .await
}

#[tauri::command]
pub async fn audio_set_device(app: AppHandle, id: String) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| set_default(&id))?;
        let _ = app.emit("audio-changed", ());
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn audio_set_level(app: AppHandle, id: String, level: u8) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| write_level(&id, level))
    })
    .await
}

fn write_level(id: &str, level: u8) -> Result<(), String> {
    let gain = scalar(level);
    if id == "master" {
        let device = default_render()?;
        let volume = endpoint_volume(&device)?;
        unsafe {
            volume
                .SetMasterVolumeLevelScalar(gain, std::ptr::null())
                .map_err(|err| err.to_string())?;
            if level > 0 {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
        return Ok(());
    }
    each_session(id, |simple| {
        unsafe {
            simple
                .SetMasterVolume(gain, std::ptr::null())
                .map_err(|err| err.to_string())?;
            if level > 0 {
                let _ = simple.SetMute(false, std::ptr::null());
            }
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn audio_set_muted(app: AppHandle, id: String, muted: bool) -> Result<(), String> {
    off_ui(move || {
        ensure(&app)?;
        with_audio(|| write_muted(&id, muted))
    })
    .await
}

fn write_muted(id: &str, muted: bool) -> Result<(), String> {
    if id == "master" {
        let device = default_render()?;
        let volume = endpoint_volume(&device)?;
        unsafe {
            volume
                .SetMute(muted, std::ptr::null())
                .map_err(|err| err.to_string())?;
        }
        return Ok(());
    }
    each_session(id, |simple| {
        unsafe {
            simple
                .SetMute(muted, std::ptr::null())
                .map_err(|err| err.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{device_form, next_plug, AudioDevice};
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

        fn console_id() -> String {
            let enumerator = super::enumerator().expect("enum");
            unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
                .ok()
                .and_then(|device| super::device_id(&device))
                .unwrap_or_default()
        }

        let before = console_id();
        let result = super::set_default("{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}");
        let after = console_id();
        if after != before {
            let _ = super::set_default(&before);
        }
        assert!(result.is_err(), "чужой id не становится выходом: {result:?}");
        assert_eq!(console_id(), before);
    }

    #[test]
    fn endpoints_can_be_listed() {
        let devices = super::render_devices().expect("выходы");
        assert!(devices.iter().filter(|device| device.selected).count() <= 1);
        if let Ok(device) = super::default_render() {
            let _ = super::master_level(&device);
            let rows = super::sessions(&device);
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
            super::icon_location(r"@%SystemRoot%\System32\AudioSrv.Dll,-203").expect("path");
        assert!(path.ends_with(r"System32\AudioSrv.Dll"));
        assert_eq!(index, -203);
        assert!(super::icon_location("").is_none());
    }

    #[test]
    fn webview_host_is_not_the_app() {
        assert!(super::audio_host(
            r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\msedgewebview2.exe"
        ));
        assert!(!super::audio_host(
            r"C:\Program Files\WindowsApps\WhatsApp.Root.exe"
        ));
    }

    #[test]
    fn form_follows_the_name() {
        assert_eq!(device_form("Наушники (AirPods Pro)"), "headphones");
        assert_eq!(device_form("Odyssey G93SC (NVIDIA High Definition Audio)"), "display");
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
