//! Низкоуровневый слой WASAPI: COM-перечислитель, IPolicyConfig, сессии и иконки.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::core::{Interface, IUnknown, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

use super::{device_form, AudioApp, AudioDevice, AudioSnapshot};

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

struct RawApp {
    id: String,
    name: String,
    icon: String,
    volume: u8,
    muted: bool,
    active: bool,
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

pub(super) fn enumerator() -> Result<IMMDeviceEnumerator, String> {
    com_init();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| err.to_string()) }
}

pub(super) fn render_devices() -> Result<Vec<AudioDevice>, String> {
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

pub(super) fn capture_devices() -> Result<Vec<AudioDevice>, String> {
    let enumerator = enumerator()?;
    let default_id = unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }
        .or_else(|_| unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) })
        .ok()
        .and_then(|device| device_id(&device));
    let collection = unsafe { enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) }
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
            form: if device_form(&name) == "headphones" {
                "headphones".to_string()
            } else {
                "mic".to_string()
            },
            name,
            id,
        });
    }
    Ok(devices)
}

pub(super) fn device_id(device: &IMMDevice) -> Option<String> {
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

pub(super) fn default_render() -> Result<IMMDevice, String> {
    let enumerator = enumerator()?;
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|err| err.to_string())
}

fn endpoint_volume(device: &IMMDevice) -> Result<IAudioEndpointVolume, String> {
    unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|err| err.to_string())
}

pub(super) fn master_level(device: &IMMDevice) -> (u8, bool) {
    let Ok(volume) = endpoint_volume(device) else {
        return (0, false);
    };
    let level = unsafe { volume.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
    let muted = unsafe { volume.GetMute() }
        .map(|flag| flag.as_bool())
        .unwrap_or(false);
    (percent(level), muted)
}

pub(super) fn sessions(device: &IMMDevice) -> Vec<AudioApp> {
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
    let Some(path) = crate::shell::dock::process_path(pid) else {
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
        let Some(parent) = crate::shell::dock::parent_pid(current) else {
            break;
        };
        if parent == 0 || parent == current {
            break;
        }
        let Some(parent_path) = crate::shell::dock::process_path(parent) else {
            break;
        };
        current = parent;
        shown = parent_path;
    }
    shown
}

pub(super) fn audio_host(path: &str) -> bool {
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

pub(super) fn icon_location(spec: &str) -> Option<(String, i32)> {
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
    let icon = crate::shell::dock::icon_at(path, index).unwrap_or_default();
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

pub(super) fn set_default(id: &str) -> Result<(), String> {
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

fn each_session(
    id: &str,
    apply: impl Fn(&ISimpleAudioVolume) -> Result<(), String>,
) -> Result<(), String> {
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

pub(super) fn read_snapshot(follow: bool) -> Result<AudioSnapshot, String> {
    let devices = render_devices()?;
    let device = default_render().ok();
    let (master, master_muted) = device.as_ref().map(master_level).unwrap_or((0, false));
    let sessions = device.as_ref().map(sessions).unwrap_or_default();
    let input_devices = capture_devices().unwrap_or_default();
    let (mic_level, mic_muted) = default_capture()
        .ok()
        .as_ref()
        .map(master_level)
        .unwrap_or((0, false));
    Ok(AudioSnapshot {
        devices,
        sessions,
        master,
        master_muted,
        input_devices,
        mic_level,
        mic_muted,
        follow_plug: follow,
    })
}

pub(super) fn write_level(id: &str, level: u8) -> Result<(), String> {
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

pub(super) fn write_muted(id: &str, muted: bool) -> Result<(), String> {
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

pub(super) fn step_master(delta: i8) -> Result<(u8, bool), String> {
    let device = default_render()?;
    let volume = endpoint_volume(&device)?;
    let (cur, _muted) = master_level(&device);
    let next = (cur as i16 + delta as i16).clamp(0, 100) as u8;
    unsafe {
        volume
            .SetMasterVolumeLevelScalar(scalar(next), std::ptr::null())
            .map_err(|err| err.to_string())?;
        let _ = volume.SetMute(false, std::ptr::null());
    }
    Ok((next, false))
}

pub(super) fn toggle_master_mute() -> Result<(u8, bool), String> {
    let device = default_render()?;
    let volume = endpoint_volume(&device)?;
    let (cur, muted) = master_level(&device);
    let next_muted = !muted;
    unsafe {
        volume
            .SetMute(next_muted, std::ptr::null())
            .map_err(|err| err.to_string())?;
    }
    Ok((cur, next_muted))
}

fn find_capture_endpoint(hint: Option<&str>) -> Result<(String, IMMDevice), String> {
    let enumerator = enumerator()?;
    let hint_lower = hint
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if let Some(ref needle) = hint_lower {
        if let Ok(collection) = unsafe { enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) } {
            let count = unsafe { collection.GetCount() }.unwrap_or(0);
            for index in 0..count {
                let Ok(dev) = (unsafe { collection.Item(index) }) else {
                    continue;
                };
                let name = device_name(&dev);
                let lower = name.to_ascii_lowercase();
                if lower.contains(needle)
                    || (needle.contains("pro x 2") && lower.contains("pro x 2"))
                    || (needle.contains("logitech") && lower.contains("logitech"))
                {
                    return Ok((name, dev));
                }
            }
        }
    }

    let dev = unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }
        .or_else(|_| unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) })
        .map_err(|err| err.to_string())?;
    let name = device_name(&dev);
    Ok((name, dev))
}

pub(super) fn default_capture() -> Result<IMMDevice, String> {
    let enumerator = enumerator()?;
    unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }
        .or_else(|_| unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) })
        .map_err(|err| err.to_string())
}

pub(super) fn read_mic_state(hint: Option<&str>) -> Result<(String, u8, bool), String> {
    let (name, device) = find_capture_endpoint(hint)?;
    let (level, muted) = master_level(&device);
    Ok((name, level, muted))
}

pub(super) fn toggle_default_mic_mute() -> Result<(u8, bool), String> {
    let device = default_capture()?;
    let volume = endpoint_volume(&device)?;
    let (level, muted) = master_level(&device);
    let next_muted = !muted;
    unsafe {
        volume
            .SetMute(next_muted, std::ptr::null())
            .map_err(|err| err.to_string())?;
    }
    Ok((level, next_muted))
}

pub(super) fn write_mic_level(hint: Option<&str>, level: u8) -> Result<(), String> {
    let (_name, device) = find_capture_endpoint(hint)?;
    let volume = endpoint_volume(&device)?;
    let gain = scalar(level);
    unsafe {
        volume
            .SetMasterVolumeLevelScalar(gain, std::ptr::null())
            .map_err(|err| err.to_string())?;
        if level > 0 {
            let _ = volume.SetMute(false, std::ptr::null());
        }
    }
    Ok(())
}

pub(super) fn write_mic_muted(hint: Option<&str>, muted: bool) -> Result<(), String> {
    let (_name, device) = find_capture_endpoint(hint)?;
    let volume = endpoint_volume(&device)?;
    unsafe {
        volume
            .SetMute(muted, std::ptr::null())
            .map_err(|err| err.to_string())
    }
}
