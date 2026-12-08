//! Read-only телеметрия клавиатур: NuPhy 2.4G dongle (VID 0x19F5) и BLE GATT 0x180F.
//! Ремаппинг и запись в клавиатуры не выполняются по требованиям проекта.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use hidapi::HidApi;

use super::bluetooth::{self, BtNode};
use super::types::{
    DeviceCapabilities, PeripheralInfo, PeripheralKind, PeripheralTelemetry, TransportKind,
};
use super::DeviceBattery;

pub const NUPHY_VID: u16 = 0x19f5;
const NUPHY_USAGE_PAGE: u16 = 0xff31;
const NUPHY_USAGE: u16 = 0x0074;
const NUPHY_READ_TIMEOUT: Duration = Duration::from_millis(220);

pub fn encode_nuphy_battery_query() -> [u8; 64] {
    let mut tx = [0u8; 64];
    tx[0] = 0x55;
    tx[1] = 0x05;
    tx[2] = 0x00;
    tx[3] = 0x21;
    tx[4] = 0x01;
    tx[5] = 0x20;
    tx
}

pub fn parse_nuphy_battery_reply(rx: &[u8]) -> Option<(u8, bool)> {
    if rx.len() < 9 || rx[0] != 0xaa || rx[1] != 0x05 {
        return None;
    }
    let end = rx.len().min(64);
    let checksum = (rx[4..end]
        .iter()
        .map(|&b| u32::from(b))
        .sum::<u32>()
        & 0xff) as u8;
    if checksum != rx[3] {
        return None;
    }
    let raw = rx[8];
    let charging = (raw & 0x80) != 0;
    let percent = raw & 0x7f;
    (percent <= 100).then_some((percent, charging))
}

fn friendly_nuphy_name(raw: &str, pid: u16) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return format!("NuPhy ({pid:04x})");
    }
    trimmed
        .strip_suffix(" Dongle")
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

pub fn scan_nuphy(api: &HidApi) -> (Vec<DeviceBattery>, Vec<PeripheralInfo>) {
    let mut batteries = Vec::new();
    let mut peripherals = Vec::new();
    let mut seen = HashSet::new();

    let mut candidates: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == NUPHY_VID && d.usage_page() >= 0xff00)
        .collect();
    candidates.sort_by_key(|d| {
        !(d.usage_page() == NUPHY_USAGE_PAGE && d.usage() == NUPHY_USAGE)
    });

    for info in candidates {
        let pid = info.product_id();
        let id = format!("nuphy:{pid:04x}");
        if !seen.insert(id.clone()) {
            continue;
        }
        let raw_prod = info.product_string().unwrap_or("NuPhy").to_string();
        let name = friendly_nuphy_name(&raw_prod, pid);

        let reading = api.open_path(info.path()).ok().and_then(|dev| {
            let mut rx = [0u8; 64];
            for _ in 0..16 {
                if dev.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                    break;
                }
            }
            let tx = encode_nuphy_battery_query();
            dev.write(&tx).ok()?;
            let deadline = Instant::now() + NUPHY_READ_TIMEOUT;
            while Instant::now() < deadline {
                let left = deadline.saturating_duration_since(Instant::now());
                let wait = left.min(Duration::from_millis(35)).as_millis() as i32;
                let n = dev.read_timeout(&mut rx, wait.max(1)).unwrap_or(0);
                if n > 0 {
                    if let Some(parsed) = parse_nuphy_battery_reply(&rx[..n]) {
                        return Some(parsed);
                    }
                }
            }
            None
        });

        let (percent, charging, wireless_active) = match reading {
            Some((pct, chg)) => (Some(pct), chg, true),
            None => (None, false, false),
        };

        batteries.push(DeviceBattery {
            id: id.clone(),
            name: name.clone(),
            kind: "keyboard".into(),
            percent,
            charging,
            source: "vendor_hid".into(),
            connected: true,
            left_percent: None,
            right_percent: None,
            case_percent: None,
        });

        peripherals.push(PeripheralInfo {
            id,
            legacy_ids: Vec::new(),
            name,
            vendor_id: Some(NUPHY_VID),
            product_id: Some(pid),
            model_id: None,
            unit_id: None,
            firmware: None,
            kind: PeripheralKind::Keyboard,
            transport: TransportKind::VendorHid,
            device_index: None,
            endpoint_key: None,
            protocol_version: Some("NuPhyIO".into()),
            features: Vec::new(),
            capabilities: DeviceCapabilities {
                battery: percent.is_some(),
                read_only: true,
                ..DeviceCapabilities::default()
            },
            telemetry: PeripheralTelemetry {
                percent,
                charging,
                charging_status: None,
                voltage_mv: None,
                connected: true,
                wireless_active,
                left_percent: None,
                right_percent: None,
                case_percent: None,
            },
        });
    }

    (batteries, peripherals)
}

#[allow(dead_code)]
pub fn inspect_nuphy(api: &HidApi) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for info in api
        .device_list()
        .filter(|d| d.vendor_id() == NUPHY_VID && d.usage_page() >= 0xff00)
    {
        let label = format!(
            "{:04x}:{:04x} MI_{:02} up=0x{:04x} u=0x{:04x}",
            info.vendor_id(),
            info.product_id(),
            info.interface_number(),
            info.usage_page(),
            info.usage()
        );
        match api.open_path(info.path()) {
            Ok(dev) => {
                let mut rx = [0u8; 64];
                for _ in 0..16 {
                    if dev.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                        break;
                    }
                }
                let tx = encode_nuphy_battery_query();
                if let Err(err) = dev.write(&tx) {
                    out.push((format!("{label} write_err"), err.to_string().into_bytes()));
                    continue;
                }
                let mut got_any = false;
                for i in 0..8 {
                    let n = dev.read_timeout(&mut rx, 35).unwrap_or(0);
                    if n > 0 {
                        got_any = true;
                        out.push((format!("{label} rx#{i}"), rx[..n].to_vec()));
                    }
                }
                if !got_any {
                    out.push((format!("{label} timeout"), Vec::new()));
                }
            }
            Err(err) => {
                out.push((format!("{label} open_err"), err.to_string().into_bytes()));
            }
        }
    }
    out
}

pub fn scan_bluetooth_keyboards(nodes: &[BtNode]) -> (Vec<DeviceBattery>, Vec<PeripheralInfo>) {
    let mut levels: HashMap<u64, u8> = HashMap::new();
    for node in nodes {
        let Some(level) = node.level else {
            continue;
        };
        let Some(addr) = bluetooth::node_address(&node.id) else {
            continue;
        };
        levels
            .entry(addr)
            .and_modify(|prev| *prev = (*prev).max(level))
            .or_insert(level);
    }

    let mut seen = HashSet::new();
    let mut batteries = Vec::new();
    let mut peripherals = Vec::new();

    for node in nodes {
        let Some(addr) = bluetooth::device_address(&node.id) else {
            continue;
        };
        if !seen.insert(addr) {
            continue;
        }
        if node.connected != Some(true) {
            continue;
        }
        let name = node.name.clone().unwrap_or_else(|| "Keyboard".into());
        if !looks_like_bt_keyboard(node, &name) {
            continue;
        }
        let percent = levels.get(&addr).copied().map(|v| v.min(100));
        let id = format!("bt:{addr:012x}");
        let is_ble = node.id.to_ascii_uppercase().starts_with("BTHLE\\");

        batteries.push(DeviceBattery {
            id: id.clone(),
            name: name.clone(),
            kind: "keyboard".into(),
            percent,
            charging: false,
            source: "bluetooth".into(),
            connected: true,
            left_percent: None,
            right_percent: None,
            case_percent: None,
        });

        peripherals.push(PeripheralInfo {
            id,
            legacy_ids: Vec::new(),
            name,
            vendor_id: None,
            product_id: None,
            model_id: None,
            unit_id: None,
            firmware: None,
            kind: PeripheralKind::Keyboard,
            transport: if is_ble {
                TransportKind::BluetoothBle
            } else {
                TransportKind::BluetoothClassic
            },
            device_index: None,
            endpoint_key: None,
            protocol_version: Some(if is_ble { "BLE GATT 0x180F" } else { "Bluetooth" }.into()),
            features: Vec::new(),
            capabilities: DeviceCapabilities {
                battery: percent.is_some(),
                read_only: true,
                ..DeviceCapabilities::default()
            },
            telemetry: PeripheralTelemetry {
                percent,
                charging: false,
                charging_status: None,
                voltage_mv: None,
                connected: true,
                wireless_active: true,
                left_percent: None,
                right_percent: None,
                case_percent: None,
            },
        });
    }

    (batteries, peripherals)
}

fn looks_like_bt_keyboard(node: &BtNode, name: &str) -> bool {
    if let Some(class) = node.class {
        let major = (class >> 8) & 0x1f;
        let minor = class & 0xff;
        if major == 0x05 && (minor & 0x40) != 0 {
            return true;
        }
    }
    if node
        .category
        .as_deref()
        .is_some_and(|c| c.to_ascii_lowercase().contains("keyboard"))
    {
        return true;
    }
    is_keyboard_name(name)
}

pub fn is_keyboard_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "keyboard",
        "клавиат",
        "nuphy",
        "air60",
        "air75",
        "air96",
        "halo",
        "keychron",
        "hhkb",
        "mx keys",
        "mx mechanical",
        "k380",
        "k780",
        "g915",
        "magic keyboard",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_nuphy_battery_query_correctly() {
        let tx = encode_nuphy_battery_query();
        assert_eq!(&tx[..8], &[0x55, 0x05, 0x00, 0x21, 0x01, 0x20, 0x00, 0x00]);
        assert!(tx[8..].iter().all(|b| *b == 0));
    }

    #[test]
    fn parses_nuphy_battery_reply_and_rejects_bad_checksum() {
        let mut rx = [0u8; 64];
        rx[0] = 0xaa;
        rx[1] = 0x05;
        rx[4] = 0x01;
        rx[5] = 0x20;
        rx[8] = 0x80 | 84; // charging + 84%
        let sum: u32 = rx[4..64].iter().map(|&b| u32::from(b)).sum();
        rx[3] = (sum & 0xff) as u8;

        assert_eq!(parse_nuphy_battery_reply(&rx), Some((84, true)));

        rx[8] = 52; // discharging + 52%
        let sum2: u32 = rx[4..64].iter().map(|&b| u32::from(b)).sum();
        rx[3] = (sum2 & 0xff) as u8;
        assert_eq!(parse_nuphy_battery_reply(&rx), Some((52, false)));

        rx[3] ^= 0x01;
        assert_eq!(parse_nuphy_battery_reply(&rx), None);

        rx[0] = 0x55;
        assert_eq!(parse_nuphy_battery_reply(&rx), None);
    }

    #[test]
    fn scans_ble_gatt_keyboard_read_only() {
        let nodes = [
            BtNode {
                id: r"BTHLE\DEV_AABBCCDDEEFF\7&1AD86F5B&2&AABBCCDDEEFF".into(),
                level: None,
                connected: Some(true),
                name: Some("NuPhy Air60 V2-1".into()),
                class: Some(0x0540),
                category: Some("Keyboard".into()),
            },
            BtNode {
                id: r"BTHLE\{0000180F-0000-1000-8000-00805F9B34FB}_DEV_AABBCCDDEEFF\8&1AD86F5B&2&AABBCCDDEEFF".into(),
                level: Some(78),
                connected: None,
                name: Some("Battery Service".into()),
                class: None,
                category: None,
            },
        ];

        let (bats, periphs) = scan_bluetooth_keyboards(&nodes);
        assert_eq!(bats.len(), 1);
        assert_eq!(bats[0].percent, Some(78));
        assert_eq!(bats[0].kind, "keyboard");
        assert_eq!(periphs.len(), 1);
        assert_eq!(periphs[0].kind, PeripheralKind::Keyboard);
        assert!(periphs[0].capabilities.read_only);
        assert!(periphs[0].capabilities.battery);
        assert_eq!(periphs[0].telemetry.percent, Some(78));
    }
}
