//! Logitech HID++ 2.0 и Centurion (PRO X 2) сканеры батареи.

use std::collections::HashSet;
use std::ffi::CString;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use super::{kind_from_name, DeviceBattery};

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

pub(super) fn scan_logitech(api: &HidApi) -> Vec<DeviceBattery> {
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
            let Some(device) = probe(&link, &ep, index, receiver || (1..=6).contains(&index))
            else {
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
pub(super) fn scan_centurion(api: &HidApi) -> Vec<DeviceBattery> {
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
                left_percent: None,
                right_percent: None,
                case_percent: None,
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
                left_percent: None,
                right_percent: None,
                case_percent: None,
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

fn match_reply(rx: &[u8], index: u8, feature: u8, func_sw: u8) -> Option<Result<[u8; 16], ()>> {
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
        left_percent: None,
        right_percent: None,
        case_percent: None,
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
    let kind = kind.unwrap_or_else(|| kind_from_name(&name)).to_string();
    (name, kind)
}

fn mv_to_percent(mv: u16) -> u8 {
    let pct = ((i32::from(mv) - 3500) * 100) / (4200 - 3500);
    pct.clamp(0, 100) as u8
}
