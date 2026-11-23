//! Battery levels for Logitech HID++ gear, Centurion headsets (PRO X 2), and Bluetooth audio.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use tauri::State;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;

use crate::state::AppState;

const LOGITECH_VID: u16 = 0x046d;
const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;
const SW_ID: u8 = 0x0b;
const TIMEOUT: Duration = Duration::from_millis(600);
const CENTURION_TIMEOUT: Duration = Duration::from_millis(800);

const BATTERY_STATUS: u16 = 0x1000;
const BATTERY_VOLTAGE: u16 = 0x1001;
const UNIFIED_BATTERY: u16 = 0x1004;
const ADC_MEASUREMENT: u16 = 0x1f20;
const DEVICE_NAME: u16 = 0x0005;

const RECEIVER_PIDS: &[u16] = &[
    0xc517, 0xc518, 0xc51a, 0xc51b, 0xc521, 0xc525, 0xc526, 0xc52b, 0xc52e, 0xc52f, 0xc531, 0xc532,
    0xc534, 0xc537, 0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc545, 0xc547, 0xc548, 0xc54d,
];

/// PRO X 2 LIGHTSPEED receiver — Centurion transport, not HID++.
const CENTURION_PIDS: &[u16] = &[0x0af7];

/// Same property Settings › Bluetooth shows for Hands-Free battery reports.
const BATTERY_LEVEL_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104e_a319_6ee2_4701_bd47_8ddb_f425_bbe5),
    pid: 2,
};
const CONNECTED_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da_6326_97a6_4088_9453_a192_3f57_3b29),
    pid: 15,
};
const CLASS_OF_DEVICE_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x2bd6_7d8b_8beb_48d5_87e0_6cda_3428_040a),
    pid: 4,
};
const FRIENDLY_NAME_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xa45c_254e_df1c_4efd_8020_67d1_46a8_50e0),
    pid: 14,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceBattery {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub percent: Option<u8>,
    pub charging: bool,
    pub source: String,
    #[serde(default = "connected_true")]
    pub connected: bool,
}

fn connected_true() -> bool {
    true
}

#[derive(Clone)]
struct Endpoint {
    pid: u16,
    iface: i32,
    product: String,
    short: Option<CString>,
    long: CString,
}

struct Link {
    short: Option<HidDevice>,
    long: HidDevice,
}

#[tauri::command]
pub fn devices_battery(state: State<'_, AppState>) -> Vec<DeviceBattery> {
    merge_and_store(&state.root, scan())
}

#[tauri::command]
pub fn devices_remove(state: State<'_, AppState>, id: String) -> Result<Vec<DeviceBattery>, String> {
    let mut stored = load_store(&state.root);
    let before = stored.len();
    stored.retain(|item| item.id != id);
    if stored.len() == before {
        return Err("Устройство не найдено".into());
    }
    write_store(&state.root, &stored)?;
    Ok(present(stored))
}

fn scan() -> Vec<DeviceBattery> {
    let mut out = Vec::new();
    if let Ok(api) = HidApi::new() {
        out.extend(scan_logitech(&api));
        out.extend(scan_centurion(&api));
    }
    out.extend(scan_bluetooth_audio());
    dedupe_by_id(out)
}

fn merge_and_store(root: &Path, live: Vec<DeviceBattery>) -> Vec<DeviceBattery> {
    let mut by_id: HashMap<String, DeviceBattery> = load_store(root)
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();

    let live_ids: HashSet<String> = live.iter().map(|item| item.id.clone()).collect();

    for device in live {
        let percent = device
            .percent
            .or_else(|| by_id.get(&device.id).and_then(|prev| prev.percent));
        by_id.insert(
            device.id.clone(),
            DeviceBattery {
                connected: true,
                percent,
                ..device
            },
        );
    }

    for device in by_id.values_mut() {
        if !live_ids.contains(&device.id) {
            device.connected = false;
            device.charging = false;
        }
    }

    let mut stored: Vec<DeviceBattery> = by_id.into_values().collect();
    sort_devices(&mut stored);
    let _ = write_store(root, &stored);
    present(stored)
}

fn present(mut devices: Vec<DeviceBattery>) -> Vec<DeviceBattery> {
    sort_devices(&mut devices);
    devices
}

fn sort_devices(devices: &mut [DeviceBattery]) {
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

fn store_path(root: &Path) -> PathBuf {
    root.join("devices.json")
}

fn load_store(root: &Path) -> Vec<DeviceBattery> {
    std::fs::read(store_path(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_store(root: &Path, devices: &[DeviceBattery]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(devices).map_err(|err| err.to_string())?;
    std::fs::write(store_path(root), bytes).map_err(|err| err.to_string())
}

fn dedupe_by_id(devices: Vec<DeviceBattery>) -> Vec<DeviceBattery> {
    let mut seen = HashSet::new();
    devices
        .into_iter()
        .filter(|device| seen.insert(device.id.clone()))
        .collect()
}

fn scan_logitech(api: &HidApi) -> Vec<DeviceBattery> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ep in endpoints(api) {
        let Ok(link) = Link::open(api, &ep) else {
            continue;
        };
        let receiver = is_receiver(&ep);
        let indices: Vec<u8> = if receiver {
            (1..=6).collect()
        } else {
            let mut list = vec![0xff, 0x00];
            list.extend(1..=6);
            list
        };
        for index in indices {
            let Some(device) = probe(&link, &ep, index, receiver || (1..=6).contains(&index)) else {
                continue;
            };
            if seen.insert(device.id.clone()) {
                out.push(device);
            }
        }
    }
    out
}

fn is_receiver(ep: &Endpoint) -> bool {
    RECEIVER_PIDS.contains(&ep.pid) || ep.product.to_ascii_lowercase().contains("receiver")
}

fn endpoints(api: &HidApi) -> Vec<Endpoint> {
    struct Partial {
        pid: u16,
        iface: i32,
        product: String,
        short: Option<CString>,
        long: Option<CString>,
    }
    let mut groups: Vec<Partial> = Vec::new();
    for info in api.device_list().filter(|d| d.vendor_id() == LOGITECH_VID) {
        if info.usage_page() < 0xff00 || info.usage_page() == 0xffa0 {
            continue;
        }
        let pid = info.product_id();
        let iface = info.interface_number();
        let product = info.product_string().unwrap_or_default().trim().to_string();
        let path = info.path().to_owned();
        let slot = match groups.iter().position(|g| g.pid == pid && g.iface == iface) {
            Some(i) => i,
            None => {
                groups.push(Partial {
                    pid,
                    iface,
                    product,
                    short: None,
                    long: None,
                });
                groups.len() - 1
            }
        };
        match info.usage() & 0xff {
            0x01 => groups[slot].short = Some(path),
            0x02 => groups[slot].long = Some(path),
            _ => {}
        }
    }
    groups
        .into_iter()
        .filter_map(|g| {
            Some(Endpoint {
                pid: g.pid,
                iface: g.iface,
                product: g.product,
                short: g.short,
                long: g.long?,
            })
        })
        .collect()
}

/// Centurion (usage page 0xffa0) — PRO X 2 LIGHTSPEED and similar.
fn scan_centurion(api: &HidApi) -> Vec<DeviceBattery> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for info in api.device_list().filter(|d| d.vendor_id() == LOGITECH_VID) {
        if info.usage_page() != 0xffa0 {
            continue;
        }
        let pid = info.product_id();
        if !CENTURION_PIDS.contains(&pid) && !looks_like_centurion_product(info.product_string()) {
            continue;
        }
        let path = info.path().to_owned();
        let product = info
            .product_string()
            .unwrap_or("PRO X 2 LIGHTSPEED")
            .trim()
            .to_string();
        let name = if product.is_empty() {
            "PRO X 2 LIGHTSPEED".into()
        } else {
            product
        };
        let id = format!("centurion:{pid:04x}");
        if !seen.insert(id.clone()) {
            continue;
        }

        let reading = api
            .open_path(&path)
            .ok()
            .and_then(|device| read_centurion_battery(&device));
        match reading {
            Some((_, _, false)) => continue,
            Some((percent, charging, true)) => out.push(DeviceBattery {
                id,
                name,
                kind: "headset".into(),
                percent: Some(percent.min(100)),
                charging,
                source: "logitech".into(),
                connected: true,
            }),
            // Dongle is present (G HUB may hold the HID exclusively) — keep in list.
            None => out.push(DeviceBattery {
                id,
                name,
                kind: "headset".into(),
                percent: None,
                charging: false,
                source: "logitech".into(),
                connected: true,
            }),
        }
    }
    out
}

fn looks_like_centurion_product(name: Option<&str>) -> bool {
    let lower = name.unwrap_or("").to_ascii_lowercase();
    lower.contains("pro x 2") || lower.contains("pro x2")
}

fn read_centurion_battery(device: &HidDevice) -> Option<(u8, bool, bool)> {
    let mut rx = [0u8; 64];
    for _ in 0..64 {
        if device.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
            break;
        }
    }

    let mut tx = [0u8; 64];
    tx[0] = 0x51;
    tx[1] = 0x08;
    tx[2] = 0x00;
    tx[3] = 0x03;
    tx[4] = 0x1a;
    tx[5] = 0x00;
    tx[6] = 0x03;
    tx[7] = 0x00;
    tx[8] = 0x04;
    tx[9] = 0x0a;
    device.write(&tx).ok()?;

    let deadline = Instant::now() + CENTURION_TIMEOUT;
    while Instant::now() < deadline {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(40))
            .as_millis() as i32;
        let n = device.read_timeout(&mut rx, wait.max(1)).unwrap_or(0);
        if n == 0 {
            continue;
        }
        // Unsolicited power event: headset off.
        if rx[0] == 0x51 && rx[1] == 0x05 && rx.get(6) == Some(&0x00) {
            return Some((0, false, false));
        }
        // Battery response after ACK (0x0b, feature tag 0x04 at byte 8).
        if rx[0] == 0x51 && rx[1] == 0x0b && rx.get(8) == Some(&0x04) {
            let percent = *rx.get(10)?;
            if percent == 0 || percent > 100 {
                continue;
            }
            let charging = rx.get(12).copied().unwrap_or(0) == 0x02;
            return Some((percent, charging, true));
        }
    }
    None
}

impl Link {
    fn open(api: &HidApi, ep: &Endpoint) -> Result<Self, hidapi::HidError> {
        let long = api.open_path(&ep.long)?;
        let short = ep.short.as_ref().and_then(|path| api.open_path(path).ok());
        Ok(Self { short, long })
    }

    fn request(&self, index: u8, feature: u8, function: u8, params: &[u8]) -> Result<[u8; 16], ()> {
        let func_sw = (function << 4) | SW_ID;
        let mut tx = [0u8; 20];
        tx[0] = REPORT_LONG;
        tx[1] = index;
        tx[2] = feature;
        tx[3] = func_sw;
        let n = params.len().min(16);
        tx[4..4 + n].copy_from_slice(&params[..n]);

        let mut rx = [0u8; 64];
        for device in self.short.iter().chain(std::iter::once(&self.long)) {
            for _ in 0..64 {
                if device.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                    break;
                }
            }
        }
        self.long.write(&tx).map_err(|_| ())?;

        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(short) = &self.short {
                loop {
                    let n = short.read_timeout(&mut rx, 0).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    if let Some(result) = match_reply(&rx[..n], index, feature, func_sw) {
                        return result;
                    }
                }
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(());
            }
            let wait = left.min(Duration::from_millis(10)).as_millis() as i32;
            let n = self.long.read_timeout(&mut rx, wait).unwrap_or(0);
            if n > 0 {
                if let Some(result) = match_reply(&rx[..n], index, feature, func_sw) {
                    return result;
                }
            }
        }
    }

    fn feature_index(&self, index: u8, feature_id: u16) -> Result<Option<u8>, ()> {
        let reply = self.request(index, 0x00, 0x00, &feature_id.to_be_bytes())?;
        Ok((reply[0] != 0).then_some(reply[0]))
    }
}

fn match_reply(
    rx: &[u8],
    index: u8,
    feature: u8,
    func_sw: u8,
) -> Option<Result<[u8; 16], ()>> {
    if rx.len() < 6 || (rx[0] != REPORT_SHORT && rx[0] != REPORT_LONG) || rx[1] != index {
        return None;
    }
    if (rx[2] == 0xff || rx[2] == 0x8f) && rx[3] == feature && rx[4] == func_sw {
        return Some(Err(()));
    }
    if rx[2] == feature && rx[3] == func_sw {
        let mut out = [0u8; 16];
        let take = (rx.len() - 4).min(16);
        out[..take].copy_from_slice(&rx[4..4 + take]);
        return Some(Ok(out));
    }
    None
}

fn probe(link: &Link, ep: &Endpoint, index: u8, via_receiver: bool) -> Option<DeviceBattery> {
    let (percent, charging) = read_battery(link, index)?;
    let (name, kind) = identify(link, index, ep, via_receiver);
    Some(DeviceBattery {
        id: format!("logi:{:04x}:{}:{:02x}", ep.pid, ep.iface, index),
        name,
        kind,
        percent: Some(percent.min(100)),
        charging,
        source: "logitech".into(),
        connected: true,
    })
}

fn read_battery(link: &Link, index: u8) -> Option<(u8, bool)> {
    if let Ok(Some(feature)) = link.feature_index(index, UNIFIED_BATTERY) {
        let reply = link.request(index, feature, 0x01, &[]).ok()?;
        return Some((reply[0], matches!(reply[2], 1 | 2)));
    }
    if let Ok(Some(feature)) = link.feature_index(index, BATTERY_STATUS) {
        let reply = link.request(index, feature, 0x00, &[]).ok()?;
        return Some((reply[0], matches!(reply[2], 1 | 2 | 4)));
    }
    if let Ok(Some(feature)) = link.feature_index(index, BATTERY_VOLTAGE) {
        let reply = link.request(index, feature, 0x00, &[]).ok()?;
        let mv = u16::from_be_bytes([reply[0], reply[1]]);
        return Some((mv_to_percent(mv), reply[2] & 0x80 != 0));
    }
    if let Ok(Some(feature)) = link.feature_index(index, ADC_MEASUREMENT) {
        let reply = link.request(index, feature, 0x00, &[]).ok()?;
        if reply[2] & 0x01 == 0 {
            return None;
        }
        let mv = u16::from_be_bytes([reply[0], reply[1]]);
        return Some((mv_to_percent(mv), reply[2] & 0x02 != 0));
    }
    None
}

fn identify(link: &Link, index: u8, ep: &Endpoint, via_receiver: bool) -> (String, String) {
    let mut name = None;
    let mut kind = None;
    if let Ok(Some(feature)) = link.feature_index(index, DEVICE_NAME) {
        if let Ok(length_reply) = link.request(index, feature, 0x00, &[]) {
            let len = length_reply[0] as usize;
            let mut bytes = Vec::with_capacity(len);
            while bytes.len() < len {
                let Ok(chunk) = link.request(index, feature, 0x01, &[bytes.len() as u8]) else {
                    break;
                };
                let take = (len - bytes.len()).min(16);
                bytes.extend_from_slice(&chunk[..take]);
            }
            let text = String::from_utf8_lossy(&bytes)
                .trim_matches(char::from(0))
                .trim()
                .to_string();
            if !text.is_empty() {
                name = Some(text);
            }
        }
        if let Ok(type_reply) = link.request(index, feature, 0x02, &[]) {
            kind = Some(match type_reply[0] {
                0 | 2 => "keyboard",
                3..=5 => "mouse",
                8 => "headset",
                10..=12 => "gamepad",
                _ => "device",
            });
        }
    }
    let fallback = if via_receiver {
        "Logitech".to_string()
    } else {
        ep.product.clone()
    };
    let name = name.unwrap_or(fallback);
    let kind = kind
        .unwrap_or_else(|| kind_from_name(&name))
        .to_string();
    (name, kind)
}

fn mv_to_percent(mv: u16) -> u8 {
    let pct = ((i32::from(mv) - 3500) * 100) / (4200 - 3500);
    pct.clamp(0, 100) as u8
}

fn kind_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if ["earbud", "buds", "airpod"].iter().any(|word| lower.contains(word)) {
        return "earbuds";
    }
    if lower.contains("pro x") && !lower.contains("mouse") && !lower.contains("keyboard") {
        return "headset";
    }
    if ["headset", "headphone", "zone", "g733", "g435", "g pro", "astro"]
        .iter()
        .any(|word| lower.contains(word))
        || lower.contains("науш")
    {
        return "headset";
    }
    if lower.contains("mouse") || lower.contains("mx master") || lower.contains("мышь") {
        return "mouse";
    }
    if lower.contains("keyboard") || lower.contains("клавиат") {
        return "keyboard";
    }
    "device"
}

fn scan_bluetooth_audio() -> Vec<DeviceBattery> {
    let nodes = bluetooth_nodes();
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for node in &nodes {
        let (Some(percent), Some(addr)) = (node.level, address_from_profile(&node.id)) else {
            continue;
        };
        if !seen.insert(addr) {
            continue;
        }
        let Some(device) = nodes.iter().find(|item| device_address(&item.id) == Some(addr)) else {
            continue;
        };
        if device.connected != Some(true) {
            continue;
        }
        let name = device.name.clone().unwrap_or_else(|| "Bluetooth".into());
        let class = device.class.unwrap_or(0);
        let major = (class >> 8) & 0x1f;
        let kind = if major == 0x04 {
            kind_from_name(&name)
        } else if looks_like_audio(&name) {
            kind_from_name(&name)
        } else {
            continue;
        };
        out.push(DeviceBattery {
            id: format!("bt:{addr:012x}"),
            name,
            kind: kind.into(),
            percent: Some(percent.min(100)),
            charging: false,
            source: "bluetooth".into(),
            connected: true,
        });
    }
    out
}

fn looks_like_audio(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "headset", "headphone", "earbud", "buds", "zone", "astro", "logitech", "g733", "g435",
        "pro x", "науш",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

struct BtNode {
    id: String,
    level: Option<u8>,
    connected: Option<bool>,
    name: Option<String>,
    class: Option<u32>,
}

fn bluetooth_nodes() -> Vec<BtNode> {
    let mut out = Vec::new();
    unsafe {
        let enumerator: Vec<u16> = "BTHENUM\0".encode_utf16().collect();
        let set = SetupDiGetClassDevsW(
            None,
            PCWSTR(enumerator.as_ptr()),
            None,
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        );
        let Ok(set) = set else {
            return out;
        };
        let mut index = 0u32;
        loop {
            let mut data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ClassGuid: GUID::zeroed(),
                DevInst: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInfo(set, index, &mut data).is_err() {
                break;
            }
            index += 1;
            let mut id = [0u16; 512];
            let mut needed = 0u32;
            if SetupDiGetDeviceInstanceIdW(set, &data, Some(&mut id), Some(&mut needed)).is_err() {
                continue;
            }
            let level = property_bytes(set, &data, &BATTERY_LEVEL_KEY).and_then(|b| b.first().copied());
            let connected = property_bytes(set, &data, &CONNECTED_KEY)
                .and_then(|b| b.first().map(|value| *value != 0));
            let class = property_bytes(set, &data, &CLASS_OF_DEVICE_KEY)
                .and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
            let name = property_bytes(set, &data, &FRIENDLY_NAME_KEY).map(|bytes| {
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
                    .take_while(|unit| *unit != 0)
                    .collect();
                String::from_utf16_lossy(&units)
            });
            let end = id.iter().position(|unit| *unit == 0).unwrap_or(id.len());
            out.push(BtNode {
                id: String::from_utf16_lossy(&id[..end]),
                level,
                connected,
                name,
                class,
            });
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

unsafe fn property_bytes(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<Vec<u8>> {
    let mut buffer = [0u8; 512];
    let mut property_type = DEVPROPTYPE(0);
    let mut size = 0u32;
    SetupDiGetDevicePropertyW(
        set,
        data,
        key,
        &mut property_type,
        Some(&mut buffer),
        Some(&mut size),
        0,
    )
    .ok()?;
    Some(buffer[..(size as usize).min(buffer.len())].to_vec())
}

fn device_address(id: &str) -> Option<u64> {
    let mac = id.split('\\').nth(1)?.strip_prefix("DEV_")?;
    (mac.len() == 12)
        .then(|| u64::from_str_radix(mac, 16).ok())
        .flatten()
}

fn address_from_profile(id: &str) -> Option<u64> {
    let last = id.rsplit('\\').next()?;
    let mac = last.rsplit('&').next()?.split('_').next()?;
    (mac.len() == 12)
        .then(|| u64::from_str_radix(mac, 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_labels() {
        assert_eq!(kind_from_name("MX Master 4"), "mouse");
        assert_eq!(kind_from_name("Zone Wireless"), "headset");
        assert_eq!(kind_from_name("PRO X 2 LIGHTSPEED"), "headset");
    }

    #[test]
    fn scan_does_not_panic() {
        let devices = scan();
        for device in &devices {
            println!(
                "{} | {:?} | charging={} | connected={} | {} | {}",
                device.name,
                device.percent,
                device.charging,
                device.connected,
                device.kind,
                device.source
            );
        }
        assert!(devices
            .iter()
            .all(|d| d.percent.is_none_or(|p| p <= 100)));
    }
}
