use std::collections::HashMap;
use std::ffi::c_void;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::core::{BOOL, GUID, PCWSTR};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
    BluetoothSetServiceState, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    BLUETOOTH_SERVICE_DISABLE, BLUETOOTH_SERVICE_ENABLE,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_any, dot11_radio_state_off, dot11_radio_state_on, dot11_radio_state_unknown,
    wlan_connection_mode_profile, wlan_interface_state_connected, wlan_intf_opcode_radio_state,
    WlanCloseHandle, WlanConnect, WlanDeleteProfile, WlanDisconnect, WlanEnumInterfaces,
    WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan, WlanSetInterface,
    WlanSetProfile, DOT11_AUTH_ALGORITHM, DOT11_AUTH_ALGO_80211_OPEN,
    DOT11_AUTH_ALGO_80211_SHARED_KEY, DOT11_AUTH_ALGO_OWE, DOT11_AUTH_ALGO_RSNA,
    DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA, DOT11_AUTH_ALGO_WPA3, DOT11_AUTH_ALGO_WPA3_ENT,
    DOT11_AUTH_ALGO_WPA3_SAE, DOT11_AUTH_ALGO_WPA_PSK, DOT11_CIPHER_ALGORITHM,
    DOT11_CIPHER_ALGO_CCMP, DOT11_CIPHER_ALGO_TKIP, DOT11_CIPHER_ALGO_WEP, DOT11_CIPHER_ALGO_WEP104,
    DOT11_CIPHER_ALGO_WEP40, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
    WLAN_PHY_RADIO_STATE, WLAN_PROFILE_USER,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_READ,
    KEY_WRITE, REG_BINARY, REG_VALUE_TYPE,
};

use super::win32::{com_init, volume_state};
use crate::features::audio::{
    dock_audio_devices, dock_mic_state, dock_set_master_muted, dock_set_master_volume,
    dock_set_output_device, dock_toggle_mic_mute, AudioDevice,
};
use crate::features::devices::bluetooth::{self, BtNode};

const NIGHT_LIGHT_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate";

const UUID_AUDIO_SINK: GUID = GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
const UUID_HANDSFREE: GUID = GUID::from_u128(0x0000111e_0000_1000_8000_00805f9b34fb);
const UUID_HID: GUID = GUID::from_u128(0x00001124_0000_1000_8000_00805f9b34fb);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockQuickState {
    pub wifi_available: bool,
    pub wifi_enabled: bool,
    pub wifi_ssid: String,
    pub bt_available: bool,
    pub bt_enabled: bool,
    pub bt_label: String,
    pub night_light: bool,
    pub volume: u8,
    pub muted: bool,
    pub output_name: String,
    pub mic_available: bool,
    pub mic_volume: u8,
    pub mic_muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockWifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    pub has_profile: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockBtDevice {
    pub id: String,
    pub address: String,
    pub name: String,
    pub kind: String,
    pub connected: bool,
    pub battery: Option<u8>,
}

struct WlanClient(HANDLE);

impl Drop for WlanClient {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }
}

struct WlanMem<T>(*mut T);

impl<T> Drop for WlanMem<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WlanFreeMemory(self.0 as *mut c_void);
            }
        }
    }
}

fn open_wlan() -> Option<WlanClient> {
    let mut ver = 0u32;
    let mut handle = HANDLE::default();
    let code = unsafe { WlanOpenHandle(2, None, &mut ver, &mut handle) };
    if code != 0 || handle.is_invalid() {
        return None;
    }
    Some(WlanClient(handle))
}

fn first_wlan_interface(handle: HANDLE) -> Option<(GUID, bool)> {
    let mut ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    let code = unsafe { WlanEnumInterfaces(handle, None, &mut ptr) };
    if code != 0 || ptr.is_null() {
        return None;
    }
    let _guard = WlanMem(ptr);
    let count = unsafe { (*ptr).dwNumberOfItems } as usize;
    if count == 0 {
        return None;
    }
    let items = unsafe { std::slice::from_raw_parts((*ptr).InterfaceInfo.as_ptr(), count) };
    let picked = items
        .iter()
        .find(|i| i.isState == wlan_interface_state_connected)
        .unwrap_or(&items[0]);
    Some((
        picked.InterfaceGuid,
        picked.isState == wlan_interface_state_connected,
    ))
}

fn read_radio_state(target: RadioKind) -> Option<bool> {
    com_init();
    let op = Radio::GetRadiosAsync().ok()?;
    let list = op.get().ok()?;
    for radio in &list {
        if radio.Kind().ok() == Some(target) {
            return Some(radio.State().ok() == Some(RadioState::On));
        }
    }
    None
}

fn set_radio_state(target: RadioKind, enabled: bool) -> Result<(), String> {
    com_init();
    let op = Radio::GetRadiosAsync().map_err(|e| e.to_string())?;
    let list = op.get().map_err(|e| e.to_string())?;
    let next = if enabled {
        RadioState::On
    } else {
        RadioState::Off
    };
    let mut found = false;
    for radio in &list {
        if radio.Kind().ok() == Some(target) {
            found = true;
            let set_op = radio.SetStateAsync(next).map_err(|e| e.to_string())?;
            let _ = set_op.get().map_err(|e| e.to_string())?;
        }
    }
    if found {
        Ok(())
    } else {
        Err("Радиомодуль не найден".into())
    }
}

pub(crate) fn dedup_and_sort_wifi(raw: Vec<DockWifiNetwork>) -> Vec<DockWifiNetwork> {
    let mut map: HashMap<String, DockWifiNetwork> = HashMap::new();
    for item in raw {
        let name = item.ssid.trim().to_string();
        if name.is_empty() {
            continue;
        }
        map.entry(name.clone())
            .and_modify(|existing| {
                existing.connected = existing.connected || item.connected;
                existing.has_profile = existing.has_profile || item.has_profile;
                existing.secured = existing.secured || item.secured;
                if item.signal > existing.signal {
                    existing.signal = item.signal;
                }
            })
            .or_insert(DockWifiNetwork {
                ssid: name,
                ..item
            });
    }
    let mut out: Vec<DockWifiNetwork> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    out
}

fn scan_wifi_networks(trigger_scan: bool) -> (bool, Vec<DockWifiNetwork>) {
    let Some(client) = open_wlan() else {
        return (false, Vec::new());
    };
    let Some((guid, _)) = first_wlan_interface(client.0) else {
        return (false, Vec::new());
    };
    if trigger_scan {
        unsafe {
            let _ = WlanScan(client.0, &guid, None, None, None);
        }
    }
    let mut list_ptr = std::ptr::null_mut();
    let code = unsafe { WlanGetAvailableNetworkList(client.0, &guid, 0, None, &mut list_ptr) };
    if code != 0 || list_ptr.is_null() {
        return (true, Vec::new());
    }
    let _guard = WlanMem(list_ptr);
    let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
    let nets: &[WLAN_AVAILABLE_NETWORK] =
        unsafe { std::slice::from_raw_parts((*list_ptr).Network.as_ptr(), count) };

    let mut raw = Vec::with_capacity(count);
    for net in nets {
        let len = (net.dot11Ssid.uSSIDLength as usize).min(32);
        let ssid = String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..len]).to_string();
        raw.push(DockWifiNetwork {
            ssid,
            signal: (net.wlanSignalQuality.min(100)) as u8,
            secured: net.bSecurityEnabled.as_bool(),
            connected: (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0,
            has_profile: (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0,
        });
    }
    (true, dedup_and_sort_wifi(raw))
}

fn wifi_status() -> (bool, bool, String) {
    let radio = read_radio_state(RadioKind::WiFi);
    let (iface_ok, nets) = scan_wifi_networks(false);
    let available = radio.is_some() || iface_ok;
    let enabled = radio.unwrap_or(iface_ok);
    let ssid = if enabled {
        nets.into_iter()
            .find(|n| n.connected)
            .map(|n| n.ssid)
            .unwrap_or_default()
    } else {
        String::new()
    };
    (available, enabled, ssid)
}

pub(crate) fn bt_device_kind(cod: u32, category: Option<&str>, name: &str) -> &'static str {
    if cod != 0 {
        let major = (cod >> 8) & 0x1F;
        let minor = (cod >> 2) & 0x3F;
        if major == 0x02 {
            return "phone";
        }
        if major == 0x04 {
            return "headphones";
        }
        if major == 0x05 {
            if (minor & 0x3C) == 0x10 || (minor & 0x3C) == 0x30 {
                return "keyboard";
            }
            if (minor & 0x3C) == 0x20 {
                return "mouse";
            }
            if (minor & 0x03) == 0x01 || (minor & 0x03) == 0x02 {
                return "gamepad";
            }
        }
    }
    if let Some(cat) = category {
        let cat_lower = cat.to_lowercase();
        if cat_lower.contains("mouse") {
            return "mouse";
        }
        if cat_lower.contains("keyboard") {
            return "keyboard";
        }
        if cat_lower.contains("headphone")
            || cat_lower.contains("headset")
            || cat_lower.contains("audio")
        {
            return "headphones";
        }
        if cat_lower.contains("phone") {
            return "phone";
        }
        if cat_lower.contains("game") || cat_lower.contains("controller") {
            return "gamepad";
        }
    }
    let lower = name.to_lowercase();
    if lower.contains("airpod")
        || lower.contains("head")
        || lower.contains("buds")
        || lower.contains("wh-")
        || lower.contains("wf-")
        || lower.contains("науш")
    {
        "headphones"
    } else if lower.contains("mouse")
        || lower.contains("mx master")
        || lower.contains("mx anywhere")
        || lower.contains("мыш")
    {
        "mouse"
    } else if lower.contains("key") || lower.contains("клав") {
        "keyboard"
    } else if lower.contains("xbox") || lower.contains("controller") || lower.contains("dualsense") {
        "gamepad"
    } else if lower.contains("pixel")
        || lower.contains("iphone")
        || lower.contains("galaxy")
        || lower.contains("phone")
        || lower.contains("телефон")
    {
        "phone"
    } else {
        "device"
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ClassicBt {
    pub addr: u64,
    pub name: String,
    pub cod: u32,
    pub connected: bool,
}

#[derive(Clone, Debug)]
struct MergedBt {
    name: String,
    cod: u32,
    category: Option<String>,
    connected: bool,
    battery: Option<u8>,
}

pub(crate) fn merge_bt_devices(classic: Vec<ClassicBt>, nodes: &[BtNode]) -> Vec<DockBtDevice> {
    let mut by_addr: HashMap<u64, MergedBt> = HashMap::new();
    for item in classic {
        if item.addr == 0 {
            continue;
        }
        by_addr.insert(
            item.addr,
            MergedBt {
                name: item.name.trim().to_string(),
                cod: item.cod,
                category: None,
                connected: item.connected,
                battery: None,
            },
        );
    }

    for node in nodes {
        let Some(addr) = bluetooth::device_address(&node.id) else {
            continue;
        };
        if addr == 0 {
            continue;
        }
        let node_name = node
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let entry = by_addr.entry(addr).or_insert_with(|| MergedBt {
            name: String::new(),
            cod: 0,
            category: None,
            connected: false,
            battery: None,
        });
        entry.connected |= node.connected.unwrap_or(false);
        if entry.name.is_empty() {
            if let Some(name) = node_name {
                entry.name = name;
            }
        }
        if entry.cod == 0 {
            if let Some(cod) = node.class {
                entry.cod = cod;
            }
        }
        if entry.category.is_none() {
            entry.category = node.category.clone();
        }
        if node.level.is_some() {
            entry.battery = node.level;
        }
    }

    for node in nodes {
        if bluetooth::device_address(&node.id).is_some() {
            continue;
        }
        let Some(addr) = bluetooth::address_from_profile(&node.id) else {
            continue;
        };
        if let Some(entry) = by_addr.get_mut(&addr) {
            entry.connected |= node.connected.unwrap_or(false);
            if entry.battery.is_none() {
                entry.battery = node.level;
            }
        }
    }

    let mut out: Vec<DockBtDevice> = by_addr
        .into_iter()
        .map(|(addr, entry)| {
            let addr_hex = format!("{addr:012X}");
            let display = if entry.name.is_empty() {
                addr_hex.clone()
            } else {
                entry.name
            };
            let kind = bt_device_kind(entry.cod, entry.category.as_deref(), &display).to_string();
            DockBtDevice {
                id: addr_hex.clone(),
                address: addr_hex,
                name: display,
                kind,
                connected: entry.connected,
                battery: if entry.connected { entry.battery } else { None },
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

fn list_bt_devices() -> Vec<DockBtDevice> {
    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: BOOL(1),
        fReturnRemembered: BOOL(1),
        fReturnUnknown: BOOL(0),
        fReturnConnected: BOOL(1),
        fIssueInquiry: BOOL(0),
        cTimeoutMultiplier: 0,
        hRadio: HANDLE::default(),
    };
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    let mut classic = Vec::new();
    unsafe {
        if let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) {
            loop {
                let end = info
                    .szName
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(info.szName.len());
                let name = String::from_utf16_lossy(&info.szName[..end])
                    .trim()
                    .to_string();
                classic.push(ClassicBt {
                    addr: info.Address.Anonymous.ullLong,
                    name,
                    cod: info.ulClassofDevice,
                    connected: info.fConnected.as_bool(),
                });
                if BluetoothFindNextDevice(find, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
    }
    let nodes = bluetooth::bluetooth_nodes();
    merge_bt_devices(classic, &nodes)
}

fn bt_status() -> (bool, bool, String) {
    let radio = read_radio_state(RadioKind::Bluetooth);
    let available = radio.is_some();
    let enabled = radio.unwrap_or(false);
    if !enabled {
        return (available, false, if available { "Выкл." } else { "Недоступно" }.into());
    }
    let devices = list_bt_devices();
    let connected: Vec<String> = devices
        .into_iter()
        .filter(|d| d.connected)
        .map(|d| d.name)
        .collect();
    let label = match connected.len() {
        0 => "Не подключено".into(),
        1 => connected.into_iter().next().unwrap_or_default(),
        n => format!("Подключено ({n})"),
    };
    (available, true, label)
}

pub(crate) fn night_light_enabled(bytes: &[u8]) -> bool {
    bytes.len() > 18 && bytes[18] == 0x15
}

pub(crate) fn toggle_night_light_bytes(bytes: &[u8], enable: bool) -> Option<Vec<u8>> {
    if bytes.len() < 25 {
        return None;
    }
    let currently = night_light_enabled(bytes);
    if currently == enable {
        return Some(bytes.to_vec());
    }
    let mut next = if enable {
        let mut out = Vec::with_capacity(bytes.len() + 2);
        out.extend_from_slice(&bytes[..23]);
        out[18] = 0x15;
        out.push(0x10);
        out.push(0x00);
        out.extend_from_slice(&bytes[23..]);
        out
    } else {
        if bytes.len() < 27 {
            return None;
        }
        let mut out = Vec::with_capacity(bytes.len() - 2);
        out.extend_from_slice(&bytes[..23]);
        out[18] = 0x13;
        out.extend_from_slice(&bytes[25..]);
        out
    };
    if next.len() > 14 {
        for byte in &mut next[10..15] {
            let bumped = byte.wrapping_add(1);
            *byte = bumped;
            if bumped != 0 {
                break;
            }
        }
    }
    Some(next)
}

fn read_night_light_bytes() -> Option<Vec<u8>> {
    let subkey: Vec<u16> = format!("{NIGHT_LIGHT_SUBKEY}\0").encode_utf16().collect();
    let val_name: Vec<u16> = "Data\0".encode_utf16().collect();
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut size = 0u32;
        let ok_len = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
        .is_ok();
        if !ok_len || kind != REG_BINARY || size == 0 || size > 4096 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok {
            buf.truncate(size as usize);
            Some(buf)
        } else {
            None
        }
    }
}

fn write_night_light_bytes(bytes: &[u8]) -> Result<(), String> {
    let subkey: Vec<u16> = format!("{NIGHT_LIGHT_SUBKEY}\0").encode_utf16().collect();
    let val_name: Vec<u16> = "Data\0".encode_utf16().collect();
    unsafe {
        let mut hkey = Default::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_WRITE,
            &mut hkey,
        )
        .ok()
        .map_err(|_| "Нет доступа к параметру «Ночной свет»".to_string())?;
        let res = RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), Some(0), REG_BINARY, Some(bytes));
        let _ = RegCloseKey(hkey);
        res.ok()
            .map_err(|_| "Не удалось обновить «Ночной свет»".to_string())
    }
}

fn night_light_state() -> bool {
    read_night_light_bytes().is_some_and(|bytes| night_light_enabled(&bytes))
}

fn quick_state_sync() -> DockQuickState {
    let (wifi_available, wifi_enabled, wifi_ssid) = wifi_status();
    let (bt_available, bt_enabled, bt_label) = bt_status();
    let night_light = night_light_state();
    let (volume, muted) = volume_state();
    let (mic_available, mic_volume, mic_muted) = dock_mic_state();
    let output_name = dock_audio_devices()
        .ok()
        .and_then(|list| list.into_iter().find(|d| d.selected).map(|d| d.name))
        .unwrap_or_default();
    DockQuickState {
        wifi_available,
        wifi_enabled,
        wifi_ssid,
        bt_available,
        bt_enabled,
        bt_label,
        night_light,
        volume,
        muted,
        output_name,
        mic_available,
        mic_volume,
        mic_muted,
    }
}

async fn off_ui<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn dock_quick_state() -> Result<DockQuickState, String> {
    off_ui(|| Ok(quick_state_sync())).await
}

#[tauri::command]
pub async fn dock_wifi_toggle(enabled: bool) -> Result<DockQuickState, String> {
    off_ui(move || {
        if set_radio_state(RadioKind::WiFi, enabled).is_err() {
            let client = open_wlan().ok_or_else(|| "Wi-Fi адаптер не найден".to_string())?;
            let (guid, _) =
                first_wlan_interface(client.0).ok_or_else(|| "Wi-Fi интерфейс не найден".to_string())?;
            let state = WLAN_PHY_RADIO_STATE {
                dwPhyIndex: 0,
                dot11SoftwareRadioState: if enabled {
                    dot11_radio_state_on
                } else {
                    dot11_radio_state_off
                },
                dot11HardwareRadioState: dot11_radio_state_unknown,
            };
            let code = unsafe {
                WlanSetInterface(
                    client.0,
                    &guid,
                    wlan_intf_opcode_radio_state,
                    std::mem::size_of::<WLAN_PHY_RADIO_STATE>() as u32,
                    &state as *const _ as *const c_void,
                    None,
                )
            };
            if code != 0 {
                return Err("Не удалось переключить Wi-Fi".into());
            }
        }
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_wifi_list(scan: Option<bool>) -> Result<Vec<DockWifiNetwork>, String> {
    let trigger = scan.unwrap_or(true);
    off_ui(move || Ok(scan_wifi_networks(trigger).1)).await
}

pub(crate) fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn ssid_hex(ssid: &str) -> String {
    let mut out = String::with_capacity(ssid.len() * 2);
    for b in ssid.as_bytes() {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

pub(crate) fn wlan_security_spec(
    auth: DOT11_AUTH_ALGORITHM,
    cipher: DOT11_CIPHER_ALGORITHM,
    secured: bool,
) -> Result<(&'static str, &'static str, Option<&'static str>), &'static str> {
    if auth == DOT11_AUTH_ALGO_RSNA
        || auth == DOT11_AUTH_ALGO_WPA
        || auth == DOT11_AUTH_ALGO_WPA3
        || auth == DOT11_AUTH_ALGO_WPA3_ENT
    {
        return Err("NEEDS_SETTINGS");
    }
    if auth == DOT11_AUTH_ALGO_OWE {
        return Ok(("OWE", "AES", None));
    }
    let is_wep = cipher == DOT11_CIPHER_ALGO_WEP
        || cipher == DOT11_CIPHER_ALGO_WEP40
        || cipher == DOT11_CIPHER_ALGO_WEP104;
    if !secured || (auth == DOT11_AUTH_ALGO_80211_OPEN && !is_wep) {
        return Ok(("open", "none", None));
    }
    if auth == DOT11_AUTH_ALGO_80211_OPEN && is_wep {
        return Ok(("open", "WEP", Some("networkKey")));
    }
    if auth == DOT11_AUTH_ALGO_80211_SHARED_KEY {
        return Ok(("shared", "WEP", Some("networkKey")));
    }
    let enc = if cipher == DOT11_CIPHER_ALGO_TKIP {
        "TKIP"
    } else {
        "AES"
    };
    if auth == DOT11_AUTH_ALGO_WPA_PSK {
        return Ok(("WPAPSK", enc, Some("passPhrase")));
    }
    if auth == DOT11_AUTH_ALGO_WPA3_SAE {
        return Ok(("WPA3SAE", "AES", Some("passPhrase")));
    }
    let _ = DOT11_AUTH_ALGO_RSNA_PSK;
    Ok(("WPA2PSK", enc, Some("passPhrase")))
}

pub(crate) fn build_wifi_profile_xml(
    ssid: &str,
    auth: &str,
    encryption: &str,
    key_type: Option<&str>,
    password: Option<&str>,
    auto_connect: bool,
) -> Result<String, String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err("Некорректное имя сети".into());
    }
    let shared_xml = if let Some(kt) = key_type {
        let pwd = password.unwrap_or("");
        if kt == "passPhrase" {
            let chars = pwd.chars().count();
            if chars < 8 || chars > 64 {
                return Err("Ключ безопасности должен содержать от 8 до 63 символов".into());
            }
        } else if pwd.is_empty() {
            return Err("Введите ключ безопасности сети".into());
        }
        format!(
            "\n\t\t\t<sharedKey>\n\t\t\t\t<keyType>{kt}</keyType>\n\t\t\t\t<protected>false</protected>\n\t\t\t\t<keyMaterial>{}</keyMaterial>\n\t\t\t</sharedKey>",
            xml_escape(pwd)
        )
    } else {
        String::new()
    };
    let escaped_ssid = xml_escape(ssid);
    let hex = ssid_hex(ssid);
    let mode = if auto_connect { "auto" } else { "manual" };
    Ok(format!(
        "<?xml version=\"1.0\"?>\n<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\n\t<name>{escaped_ssid}</name>\n\t<SSIDConfig>\n\t\t<SSID>\n\t\t\t<hex>{hex}</hex>\n\t\t\t<name>{escaped_ssid}</name>\n\t\t</SSID>\n\t</SSIDConfig>\n\t<connectionType>ESS</connectionType>\n\t<connectionMode>{mode}</connectionMode>\n\t<MSM>\n\t\t<security>\n\t\t\t<authEncryption>\n\t\t\t\t<authentication>{auth}</authentication>\n\t\t\t\t<encryption>{encryption}</encryption>\n\t\t\t\t<useOneX>false</useOneX>\n\t\t\t</authEncryption>{shared_xml}\n\t\t</security>\n\t</MSM>\n</WLANProfile>"
    ))
}

#[tauri::command]
pub async fn dock_wifi_connect(
    ssid: String,
    password: Option<String>,
    auto_connect: Option<bool>,
) -> Result<DockQuickState, String> {
    off_ui(move || {
        let client = open_wlan().ok_or_else(|| "Wi-Fi адаптер не найден".to_string())?;
        let (guid, _) =
            first_wlan_interface(client.0).ok_or_else(|| "Wi-Fi интерфейс не найден".to_string())?;

        let mut list_ptr = std::ptr::null_mut();
        let code = unsafe { WlanGetAvailableNetworkList(client.0, &guid, 0, None, &mut list_ptr) };
        if code != 0 || list_ptr.is_null() {
            return Err("Не удалось получить список сетей".into());
        }
        let _guard = WlanMem(list_ptr);
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        let nets = unsafe { std::slice::from_raw_parts((*list_ptr).Network.as_ptr(), count) };

        let matching: Vec<&WLAN_AVAILABLE_NETWORK> = nets
            .iter()
            .filter(|net| {
                let len = (net.dot11Ssid.uSSIDLength as usize).min(32);
                String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..len]) == ssid
            })
            .collect();

        let net_with_profile = matching
            .iter()
            .copied()
            .find(|net| (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0);
        let net_any = net_with_profile.or_else(|| matching.first().copied());

        let had_profile = net_with_profile.is_some();
        let (auth_algo, cipher_algo, secured) = match net_any {
            Some(net) => (
                net.dot11DefaultAuthAlgorithm,
                net.dot11DefaultCipherAlgorithm,
                net.bSecurityEnabled.as_bool(),
            ),
            None => (DOT11_AUTH_ALGO_RSNA_PSK, DOT11_CIPHER_ALGO_CCMP, true),
        };

        let auto = auto_connect.unwrap_or(true);
        let profile_name = if let Some(ref pwd) = password {
            let (auth, enc, key_type) =
                wlan_security_spec(auth_algo, cipher_algo, secured).map_err(str::to_string)?;
            let xml = build_wifi_profile_xml(&ssid, auth, enc, key_type, Some(pwd), auto)?;
            let xml_wide: Vec<u16> = xml.encode_utf16().chain(std::iter::once(0)).collect();
            let mut reason = 0u32;
            let mut set_code = unsafe {
                WlanSetProfile(
                    client.0,
                    &guid,
                    0,
                    PCWSTR(xml_wide.as_ptr()),
                    PCWSTR::null(),
                    true,
                    None,
                    &mut reason,
                )
            };
            if set_code != 0 {
                set_code = unsafe {
                    WlanSetProfile(
                        client.0,
                        &guid,
                        WLAN_PROFILE_USER,
                        PCWSTR(xml_wide.as_ptr()),
                        PCWSTR::null(),
                        true,
                        None,
                        &mut reason,
                    )
                };
            }
            if set_code != 0 {
                return Err("Неверный ключ безопасности сети".into());
            }
            ssid.clone()
        } else if let Some(net) = net_with_profile {
            let end = net
                .strProfileName
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(net.strProfileName.len());
            String::from_utf16_lossy(&net.strProfileName[..end])
        } else {
            let (auth, enc, key_type) =
                wlan_security_spec(auth_algo, cipher_algo, secured).map_err(str::to_string)?;
            if key_type.is_some() {
                return Err("NEEDS_PASSWORD".into());
            }
            let xml = build_wifi_profile_xml(&ssid, auth, enc, None, None, auto)?;
            let xml_wide: Vec<u16> = xml.encode_utf16().chain(std::iter::once(0)).collect();
            let mut reason = 0u32;
            let mut set_code = unsafe {
                WlanSetProfile(
                    client.0,
                    &guid,
                    0,
                    PCWSTR(xml_wide.as_ptr()),
                    PCWSTR::null(),
                    true,
                    None,
                    &mut reason,
                )
            };
            if set_code != 0 {
                set_code = unsafe {
                    WlanSetProfile(
                        client.0,
                        &guid,
                        WLAN_PROFILE_USER,
                        PCWSTR(xml_wide.as_ptr()),
                        PCWSTR::null(),
                        true,
                        None,
                        &mut reason,
                    )
                };
            }
            if set_code != 0 {
                return Err("NEEDS_SETTINGS".into());
            }
            ssid.clone()
        };

        let mut wide: Vec<u16> = profile_name.encode_utf16().collect();
        wide.push(0);

        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(wide.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };
        let res = unsafe { WlanConnect(client.0, &guid, &params, None) };
        if res != 0 {
            if password.is_some() && !had_profile {
                unsafe {
                    let _ = WlanDeleteProfile(client.0, &guid, PCWSTR(wide.as_ptr()), None);
                }
            }
            if password.is_some() {
                return Err("Не удалось подключиться. Проверьте ключ безопасности сети.".into());
            }
            return Err("NEEDS_SETTINGS".into());
        }

        for _ in 0..18 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let (_, current) = scan_wifi_networks(false);
            if current.iter().any(|n| n.ssid == ssid && n.connected) {
                return Ok(quick_state_sync());
            }
        }

        if password.is_some() && !had_profile {
            unsafe {
                let _ = WlanDeleteProfile(client.0, &guid, PCWSTR(wide.as_ptr()), None);
            }
        }
        if password.is_some() {
            Err("Не удалось подключиться. Проверьте ключ безопасности сети.".into())
        } else if had_profile {
            Err("NEEDS_PASSWORD".into())
        } else {
            Err("Не удалось подключиться к сети.".into())
        }
    })
    .await
}

#[tauri::command]
pub async fn dock_wifi_disconnect() -> Result<DockQuickState, String> {
    off_ui(|| {
        if let Some(client) = open_wlan() {
            if let Some((guid, _)) = first_wlan_interface(client.0) {
                unsafe {
                    let _ = WlanDisconnect(client.0, &guid, None);
                }
            }
        }
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_bt_toggle(enabled: bool) -> Result<DockQuickState, String> {
    off_ui(move || {
        set_radio_state(RadioKind::Bluetooth, enabled)?;
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_bt_list() -> Result<Vec<DockBtDevice>, String> {
    off_ui(|| Ok(list_bt_devices())).await
}

#[tauri::command]
pub async fn dock_bt_toggle_device(address: String, connect: bool) -> Result<DockQuickState, String> {
    off_ui(move || {
        let target = u64::from_str_radix(address.trim(), 16)
            .map_err(|_| "Некорректный адрес устройства".to_string())?;
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(0),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(0),
            cTimeoutMultiplier: 0,
            hRadio: HANDLE::default(),
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let mut matched = None;
        unsafe {
            if let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) {
                loop {
                    if info.Address.Anonymous.ullLong == target {
                        matched = Some(info);
                        break;
                    }
                    if BluetoothFindNextDevice(find, &mut info).is_err() {
                        break;
                    }
                }
                let _ = BluetoothFindDeviceClose(find);
            }
        }
        let Some(dev) = matched else {
            return Err("NEEDS_SETTINGS".into());
        };
        let flag = if connect {
            BLUETOOTH_SERVICE_ENABLE
        } else {
            BLUETOOTH_SERVICE_DISABLE
        };
        let mut any_ok = false;
        for service in [UUID_AUDIO_SINK, UUID_HANDSFREE, UUID_HID] {
            let code = unsafe { BluetoothSetServiceState(None, &dev, &service, flag) };
            if code == 0 {
                any_ok = true;
            }
        }
        if !any_ok {
            return Err("NEEDS_SETTINGS".into());
        }
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_night_light_toggle(enabled: bool) -> Result<DockQuickState, String> {
    off_ui(move || {
        let Some(bytes) = read_night_light_bytes() else {
            return Err("NEEDS_SETTINGS".into());
        };
        let Some(next) = toggle_night_light_bytes(&bytes, enabled) else {
            return Err("NEEDS_SETTINGS".into());
        };
        write_night_light_bytes(&next)?;
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_volume_set(app: AppHandle, level: u8) -> Result<(), String> {
    off_ui(move || {
        dock_set_master_volume(level)?;
        let _ = app.emit("audio-changed", ());
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn dock_volume_mute(app: AppHandle, muted: bool) -> Result<(), String> {
    off_ui(move || {
        dock_set_master_muted(muted)?;
        let _ = app.emit("audio-changed", ());
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn dock_audio_outputs() -> Result<Vec<AudioDevice>, String> {
    off_ui(dock_audio_devices).await
}

#[tauri::command]
pub async fn dock_audio_select(app: AppHandle, id: String) -> Result<DockQuickState, String> {
    off_ui(move || {
        dock_set_output_device(&id)?;
        let _ = app.emit("audio-changed", ());
        Ok(quick_state_sync())
    })
    .await
}

#[tauri::command]
pub async fn dock_mic_mute(app: AppHandle) -> Result<DockQuickState, String> {
    off_ui(move || {
        dock_toggle_mic_mute(&app)?;
        Ok(quick_state_sync())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        build_wifi_profile_xml, dedup_and_sort_wifi, merge_bt_devices, night_light_enabled,
        toggle_night_light_bytes, wlan_security_spec, BtNode, ClassicBt, DockWifiNetwork,
        DOT11_AUTH_ALGO_80211_OPEN, DOT11_AUTH_ALGO_80211_SHARED_KEY, DOT11_AUTH_ALGO_OWE,
        DOT11_AUTH_ALGO_RSNA, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA3_SAE,
        DOT11_AUTH_ALGO_WPA_PSK, DOT11_CIPHER_ALGO_CCMP, DOT11_CIPHER_ALGO_TKIP,
        DOT11_CIPHER_ALGO_WEP,
    };
    use windows::Win32::NetworkManagement::WiFi::DOT11_CIPHER_ALGO_NONE;

    #[test]
    fn night_light_roundtrips_off_to_on_and_back() {
        let mut off = vec![0u8; 41];
        off[18] = 0x13;
        off[10] = 0x42;
        assert!(!night_light_enabled(&off));

        let on = toggle_night_light_bytes(&off, true).expect("enable");
        assert!(night_light_enabled(&on));
        assert_eq!(on.len(), off.len() + 2);
        assert_eq!(on[23], 0x10);
        assert_eq!(on[24], 0x00);
        assert_eq!(on[10], 0x43);

        let back = toggle_night_light_bytes(&on, false).expect("disable");
        assert!(!night_light_enabled(&back));
        assert_eq!(back.len(), off.len());
        assert_eq!(back[10], 0x44);
    }

    #[test]
    fn wifi_list_deduplicates_and_sorts_connected_first() {
        let list = dedup_and_sort_wifi(vec![
            DockWifiNetwork {
                ssid: "Office".into(),
                signal: 45,
                secured: true,
                connected: false,
                has_profile: false,
            },
            DockWifiNetwork {
                ssid: "Office".into(),
                signal: 82,
                secured: true,
                connected: false,
                has_profile: true,
            },
            DockWifiNetwork {
                ssid: "TP-Link_5G".into(),
                signal: 70,
                secured: true,
                connected: true,
                has_profile: true,
            },
            DockWifiNetwork {
                ssid: "".into(),
                signal: 90,
                secured: false,
                connected: false,
                has_profile: false,
            },
        ]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].ssid, "TP-Link_5G");
        assert!(list[0].connected);
        assert_eq!(list[1].ssid, "Office");
        assert_eq!(list[1].signal, 82);
        assert!(list[1].has_profile);
    }

    #[test]
    fn merge_bt_devices_includes_ble_dedupes_dual_mode_and_ignores_profile_nodes() {
        let classic = vec![
            ClassicBt {
                addr: 0xD43A_2C55_C426,
                name: "Pixel 8".into(),
                cod: 0x5A420C,
                connected: false,
            },
            ClassicBt {
                addr: 0x981C_A2D9_7BE9,
                name: "AirPods Pro (Камал) - Find My".into(),
                cod: 0x240418,
                connected: false,
            },
        ];
        let nodes = vec![
            BtNode {
                id: r"BTHENUM\{0000111F-0000-1000-8000-00805F9B34FB}_VID&000100E0_PID&410E\7&A0D1144&2&D43A2C55C426_C00000000".into(),
                level: Some(40),
                connected: Some(false),
                name: Some("Pixel 8 Hands-Free HF".into()),
                class: Some(0x5A420C),
                category: None,
            },
            BtNode {
                id: r"BTHLE\DEV_D43A2C55C426\7&1AD86F5B&2&D43A2C55C426".into(),
                level: None,
                connected: Some(false),
                name: Some("Pixel 8".into()),
                class: None,
                category: Some("Phone".into()),
            },
            BtNode {
                id: r"BTHLE\DEV_DBC173FA7A1E\7&1AD86F5B&2&DBC173FA7A1E".into(),
                level: Some(45),
                connected: Some(true),
                name: Some("MX Master 4".into()),
                class: None,
                category: Some("Input.Mouse".into()),
            },
        ];

        let merged = merge_bt_devices(classic, &nodes);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].name, "MX Master 4");
        assert_eq!(merged[0].kind, "mouse");
        assert!(merged[0].connected);
        assert_eq!(merged[0].battery, Some(45));

        assert_eq!(merged[1].name, "AirPods Pro (Камал) - Find My");
        assert_eq!(merged[1].kind, "headphones");
        assert!(!merged[1].connected);

        assert_eq!(merged[2].name, "Pixel 8");
        assert_eq!(merged[2].kind, "phone");
        assert!(!merged[2].connected);
        assert_eq!(merged[2].battery, None);
    }

    #[test]
    fn build_wifi_profile_xml_handles_wpa2_wpa3_open_and_escapes_xml() {
        let xml = build_wifi_profile_xml(
            "A&B<\"Net",
            "WPA2PSK",
            "AES",
            Some("passPhrase"),
            Some("p&s<word\"1"),
            true,
        )
        .expect("wpa2 xml");
        assert!(xml.contains("<name>A&amp;B&lt;&quot;Net</name>"));
        assert!(xml.contains("<hex>4126423C224E6574</hex>"));
        assert!(xml.contains("<connectionMode>auto</connectionMode>"));
        assert!(xml.contains("<authentication>WPA2PSK</authentication>"));
        assert!(xml.contains("<encryption>AES</encryption>"));
        assert!(xml.contains("<keyMaterial>p&amp;s&lt;word&quot;1</keyMaterial>"));

        let wpa3 = build_wifi_profile_xml(
            "Home6G",
            "WPA3SAE",
            "AES",
            Some("passPhrase"),
            Some("12345678"),
            false,
        )
        .expect("wpa3 xml");
        assert!(wpa3.contains("<connectionMode>manual</connectionMode>"));
        assert!(wpa3.contains("<authentication>WPA3SAE</authentication>"));

        let open = build_wifi_profile_xml("Cafe", "open", "none", None, None, false)
            .expect("open xml");
        assert!(open.contains("<authentication>open</authentication>"));
        assert!(!open.contains("<sharedKey>"));

        assert!(build_wifi_profile_xml(
            "Home",
            "WPA2PSK",
            "AES",
            Some("passPhrase"),
            Some("short"),
            true
        )
        .is_err());
    }

    #[test]
    fn wlan_security_spec_maps_personal_open_and_enterprise() {
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_80211_OPEN, DOT11_CIPHER_ALGO_NONE, false),
            Ok(("open", "none", None))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_OWE, DOT11_CIPHER_ALGO_CCMP, true),
            Ok(("OWE", "AES", None))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_80211_SHARED_KEY, DOT11_CIPHER_ALGO_WEP, true),
            Ok(("shared", "WEP", Some("networkKey")))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_WPA_PSK, DOT11_CIPHER_ALGO_TKIP, true),
            Ok(("WPAPSK", "TKIP", Some("passPhrase")))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_RSNA_PSK, DOT11_CIPHER_ALGO_CCMP, true),
            Ok(("WPA2PSK", "AES", Some("passPhrase")))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_WPA3_SAE, DOT11_CIPHER_ALGO_CCMP, true),
            Ok(("WPA3SAE", "AES", Some("passPhrase")))
        );
        assert_eq!(
            wlan_security_spec(DOT11_AUTH_ALGO_RSNA, DOT11_CIPHER_ALGO_CCMP, true),
            Err("NEEDS_SETTINGS")
        );
    }
}
