//! Battery levels for Logitech HID++ gear, Centurion headsets (PRO X 2), and Bluetooth audio.

pub mod airpods;
pub(crate) mod bluetooth;
mod hid;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use hidapi::HidApi;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::state::AppState;

/// How long a live scan result is considered fresh enough to skip another UI-triggered scan.
const LIVE_CACHE_FOR: Duration = Duration::from_secs(12);
/// Background poll for Logitech / Centurion / BT (AirPods also push via BLE watcher).
const POLL_EVERY: Duration = Duration::from_secs(8);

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_percent: Option<u8>,
}

fn connected_true() -> bool {
    true
}

struct LiveCache {
    at: Instant,
    devices: Vec<DeviceBattery>,
}

fn live_cache() -> &'static Mutex<Option<LiveCache>> {
    static CACHE: OnceLock<Mutex<Option<LiveCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn scanning() -> &'static AtomicBool {
    static FLAG: AtomicBool = AtomicBool::new(false);
    &FLAG
}

/// Снимок заряда для панели (без нового скана).
pub fn peek(root: &Path) -> Vec<DeviceBattery> {
    read_cached(root)
}

#[tauri::command]
pub fn devices_snapshot(app: AppHandle) -> Option<Vec<DeviceBattery>> {
    snapshot(&app)
}

/// Порт панели: пусто, когда фича устройств выключена.
pub fn snapshot(app: &AppHandle) -> Option<Vec<DeviceBattery>> {
    if !crate::core::catalog::enabled(app, "devices") {
        return None;
    }
    app.try_state::<AppState>().map(|state| peek(&state.root))
}

fn read_cached(root: &Path) -> Vec<DeviceBattery> {
    if let Ok(guard) = live_cache().lock() {
        if let Some(entry) = guard.as_ref() {
            return present(entry.devices.clone());
        }
    }
    present(load_store(root))
}

fn write_live_cache(devices: &[DeviceBattery]) {
    if let Ok(mut guard) = live_cache().lock() {
        *guard = Some(LiveCache {
            at: Instant::now(),
            devices: devices.to_vec(),
        });
    }
}

fn cache_is_fresh() -> bool {
    live_cache()
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .map(|entry| entry.at.elapsed() < LIVE_CACHE_FOR)
        })
        .unwrap_or(false)
}

fn snapshot_sig(
    devices: &[DeviceBattery],
) -> Vec<(
    String,
    Option<u8>,
    Option<u8>,
    Option<u8>,
    Option<u8>,
    bool,
    bool,
)> {
    let mut rows: Vec<_> = devices
        .iter()
        .map(|d| {
            (
                d.id.clone(),
                d.percent,
                d.left_percent,
                d.right_percent,
                d.case_percent,
                d.charging,
                d.connected,
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

/// Instant reply from memory/disk; kicks a scan only when cache is empty/stale.
#[tauri::command]
pub fn devices_battery(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<DeviceBattery>, String> {
    crate::core::catalog::require(&state, "devices")?;
    let devices = read_cached(&state.root);
    if !schedule_scan(app.clone(), state.root.clone(), devices.is_empty()) {
        let _ = app.emit("devices-scanning", false);
    }
    Ok(devices)
}

#[tauri::command]
pub fn devices_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<DeviceBattery>, String> {
    crate::core::catalog::require(&state, "devices")?;
    let mut stored = load_store(&state.root);
    let before = stored.len();
    stored.retain(|item| item.id != id);
    if stored.len() == before {
        return Err("Устройство не найдено".into());
    }
    write_store(&state.root, &stored)?;
    let devices = present(stored);
    write_live_cache(&devices);
    let _ = app.emit("devices-updated", &devices);
    crate::core::debug::event(battery_log("батарея", &devices));
    Ok(devices)
}

/// Background battery poll for every source + continuous AirPods BLE listener.
pub fn spawn(app: AppHandle, root: PathBuf) {
    airpods::on_update({
        let app = app.clone();
        let root = root.clone();
        move |reading| {
            apply_airpods_reading(&root, reading, &app);
        }
    });

    std::thread::spawn(move || {
        let mut listening = false;
        loop {
            if !crate::core::catalog::enabled(&app, "devices") {
                std::thread::sleep(POLL_EVERY);
                continue;
            }
            if !listening {
                airpods::ensure_listening();
                listening = true;
            }
            run_scan(&app, &root, false);
            std::thread::sleep(POLL_EVERY);
        }
    });
}

fn apply_airpods_reading(root: &Path, reading: &airpods::AirPodsReading, app: &AppHandle) {
    if !crate::core::catalog::enabled(app, "devices") {
        return;
    }
    let id = airpods_storage_id(reading.product_id);
    let mut devices = read_cached(root);
    let before = snapshot_sig(&devices);
    if let Some(device) = devices
        .iter_mut()
        .find(|d| d.id == id || is_airpods_device(d))
    {
        paint_airpods(device, reading, true);
        device.id = id.clone();
    } else {
        devices.push(fresh_airpods(reading));
    }
    retain_one_airpods(&mut devices, &id);
    let _ = persist_airpods_store(root, reading);
    if snapshot_sig(&devices) == before {
        return;
    }
    write_live_cache(&devices);
    let _ = app.emit("devices-updated", &devices);
    crate::core::debug::event(battery_log("батарея ble", &devices));
}

/// Returns `true` when a scan is running or was just started.
fn schedule_scan(app: AppHandle, root: PathBuf, force: bool) -> bool {
    airpods::ensure_listening();
    if !force && cache_is_fresh() {
        return false;
    }
    if scanning().load(Ordering::SeqCst) {
        return true;
    }
    std::thread::spawn(move || {
        run_scan(&app, &root, true);
    });
    true
}

/// `announce` shows the devices-tab spinner; background polls stay quiet and only emit on change.
fn run_scan(app: &AppHandle, root: &Path, announce: bool) {
    if scanning()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    if announce {
        let _ = app.emit("devices-scanning", true);
    }
    let before = live_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|entry| snapshot_sig(&entry.devices)));
    let devices = merge_and_store(root, scan());
    let after = snapshot_sig(&devices);
    let changed = before.as_ref() != Some(&after);
    write_live_cache(&devices);
    scanning().store(false, Ordering::SeqCst);
    if announce {
        let _ = app.emit("devices-scanning", false);
    }
    if changed || announce {
        let _ = app.emit("devices-updated", &devices);
    }
    crate::core::debug::event(battery_log("батарея", &devices));
}

fn battery_log(prefix: &str, devices: &[DeviceBattery]) -> String {
    if devices.is_empty() {
        return format!("{prefix} 0");
    }
    let parts: Vec<String> = devices
        .iter()
        .map(|device| {
            let name: String = device.name.chars().take(24).collect();
            let level = match (device.left_percent, device.right_percent, device.case_percent) {
                (Some(left), Some(right), Some(case)) => format!("L{left}/R{right}/C{case}"),
                _ => device
                    .percent
                    .map(|pct| format!("{pct}%"))
                    .unwrap_or_else(|| "—".into()),
            };
            let charge = if device.charging { "+" } else { "" };
            let link = if device.connected { "" } else { " offline" };
            format!("{name} {level}{charge}{link}")
        })
        .collect();
    format!("{prefix} {}: {}", devices.len(), parts.join(", "))
}

fn scan() -> Vec<DeviceBattery> {
    let mut out = Vec::new();
    if let Ok(api) = HidApi::new() {
        out.extend(hid::scan_logitech(&api));
        out.extend(hid::scan_centurion(&api));
    }
    let nodes = bluetooth::bluetooth_nodes();
    out.extend(scan_bluetooth_audio(&nodes));
    enrich_airpods_ble(&mut out, &nodes);
    dedupe_by_id(out)
}

fn enrich_airpods_ble(devices: &mut Vec<DeviceBattery>, nodes: &[bluetooth::BtNode]) {
    let paired: HashSet<u16> = nodes
        .iter()
        .filter_map(|node| airpods::paired_product_ids_from_instance(&node.id))
        .collect();
    let wants_scan = !paired.is_empty()
        || devices
            .iter()
            .any(|d| d.kind == "earbuds" || d.name.to_ascii_lowercase().contains("airpod"));
    if !wants_scan {
        return;
    }
    let Some(reading) = airpods::scan_proximity(&paired) else {
        return;
    };

    let id = if let Some(existing) = devices.iter().find(|d| is_canonical_airpods_id(&d.id)) {
        existing.id.clone()
    } else if paired.len() == 1 {
        airpods_storage_id(*paired.iter().next().expect("len checked"))
    } else {
        airpods_storage_id(reading.product_id)
    };

    if let Some(device) = devices
        .iter_mut()
        .find(|d| d.id == id || is_airpods_device(d))
    {
        paint_airpods(device, &reading, true);
        device.id = id.clone();
    } else {
        let mut device = fresh_airpods(&reading);
        device.id = id.clone();
        devices.push(device);
    }
    retain_one_airpods(devices, &id);
}

fn merge_and_store(root: &Path, live: Vec<DeviceBattery>) -> Vec<DeviceBattery> {
    let mut by_id: HashMap<String, DeviceBattery> = load_store(root)
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();

    let mut live_ids: HashSet<String> = live.iter().map(|item| item.id.clone()).collect();

    for device in live {
        let prev = by_id.get(&device.id).cloned();
        let percent = device
            .percent
            .or_else(|| prev.as_ref().and_then(|item| item.percent));
        let left_percent = device
            .left_percent
            .or_else(|| prev.as_ref().and_then(|item| item.left_percent));
        let right_percent = device
            .right_percent
            .or_else(|| prev.as_ref().and_then(|item| item.right_percent));
        let case_percent = device
            .case_percent
            .or_else(|| prev.as_ref().and_then(|item| item.case_percent));
        by_id.insert(
            device.id.clone(),
            DeviceBattery {
                connected: true,
                percent,
                left_percent,
                right_percent,
                case_percent,
                ..device
            },
        );
    }

    // `bt:{mac}` and `airpods:{pid}` are the same pair — Windows address and BLE model.
    collapse_legacy_airpods(&mut by_id, &mut live_ids);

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
        b.connected.cmp(&a.connected).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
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

pub(super) fn kind_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if ["earbud", "buds", "airpod"]
        .iter()
        .any(|word| lower.contains(word))
    {
        return "earbuds";
    }
    if lower.contains("pro x") && !lower.contains("mouse") && !lower.contains("keyboard") {
        return "headset";
    }
    if [
        "headset",
        "headphone",
        "zone",
        "g733",
        "g435",
        "g pro",
        "astro",
    ]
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

fn is_airpods_device(device: &DeviceBattery) -> bool {
    device.source == "airpods"
        || device.id.starts_with("airpods:")
        || device.name.to_ascii_lowercase().contains("airpod")
}

/// `airpods:2024` — stable. `airpods:mac:…` and `bt:…` are legacy aliases.
fn is_canonical_airpods_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("airpods:") else {
        return false;
    };
    rest.len() == 4 && rest.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn airpods_storage_id(product_id: u16) -> String {
    format!("airpods:{product_id:04x}")
}

fn apple_product_by_addr(nodes: &[bluetooth::BtNode]) -> HashMap<u64, u16> {
    let mut map = HashMap::new();
    for node in nodes {
        let Some(pid) = airpods::paired_product_ids_from_instance(&node.id) else {
            continue;
        };
        let Some(addr) = bluetooth::node_address(&node.id) else {
            continue;
        };
        map.entry(addr).or_insert(pid);
    }
    map
}

fn paint_airpods(device: &mut DeviceBattery, reading: &airpods::AirPodsReading, keep_name: bool) {
    let charging = reading.left_charging || reading.right_charging || reading.case_charging;
    let percent = [reading.left, reading.right].into_iter().flatten().min();
    if !keep_name || !device.name.to_ascii_lowercase().contains("airpod") {
        device.name = airpods::model_name(reading.product_id).into();
    }
    device.kind = if airpods::model_name(reading.product_id).contains("Max") {
        "headset".into()
    } else {
        "earbuds".into()
    };
    device.source = "airpods".into();
    device.connected = true;
    device.charging = charging;
    device.left_percent = reading.left;
    device.right_percent = reading.right;
    device.case_percent = reading.case;
    if percent.is_some() {
        device.percent = percent;
    }
}

fn fresh_airpods(reading: &airpods::AirPodsReading) -> DeviceBattery {
    let mut device = DeviceBattery {
        id: airpods_storage_id(reading.product_id),
        name: String::new(),
        kind: "earbuds".into(),
        percent: None,
        charging: false,
        source: "airpods".into(),
        connected: true,
        left_percent: None,
        right_percent: None,
        case_percent: None,
    };
    paint_airpods(&mut device, reading, false);
    device
}

/// One card per pair. Other `airpods:{pid}` models stay; `bt:` / `airpods:mac:` copies go.
fn retain_one_airpods(devices: &mut Vec<DeviceBattery>, id: &str) {
    let mut kept = false;
    devices.retain(|device| {
        if device.id == id {
            if kept {
                return false;
            }
            kept = true;
            return true;
        }
        is_canonical_airpods_id(&device.id) || !is_airpods_device(device)
    });
}

fn fill_unset(slot: &mut Option<u8>, incoming: Option<u8>) {
    if slot.is_none() {
        *slot = incoming;
    }
}

fn collapse_legacy_airpods(
    by_id: &mut HashMap<String, DeviceBattery>,
    live_ids: &mut HashSet<String>,
) {
    let canonical: Vec<String> = by_id
        .keys()
        .filter(|id| is_canonical_airpods_id(id))
        .cloned()
        .collect();
    if canonical.is_empty() {
        return;
    }
    if canonical.len() != 1 {
        by_id.retain(|key, device| is_canonical_airpods_id(key) || !is_airpods_device(device));
        return;
    }
    let id = canonical[0].clone();
    let legacy: Vec<DeviceBattery> = by_id
        .iter()
        .filter(|(key, device)| !is_canonical_airpods_id(key) && is_airpods_device(device))
        .map(|(_, device)| device.clone())
        .collect();
    let legacy_is_live = legacy.iter().any(|device| live_ids.contains(&device.id));
    if let Some(slot) = by_id.get_mut(&id) {
        for old in &legacy {
            let live_alias = live_ids.contains(&old.id) && !live_ids.contains(&id);
            if live_alias {
                slot.percent = old.percent.or(slot.percent);
                slot.left_percent = old.left_percent.or(slot.left_percent);
                slot.right_percent = old.right_percent.or(slot.right_percent);
                slot.case_percent = old.case_percent.or(slot.case_percent);
                slot.charging = old.charging;
                if old.name.to_ascii_lowercase().contains("airpod") {
                    slot.name = old.name.clone();
                }
            } else {
                fill_unset(&mut slot.left_percent, old.left_percent);
                fill_unset(&mut slot.right_percent, old.right_percent);
                fill_unset(&mut slot.case_percent, old.case_percent);
                fill_unset(&mut slot.percent, old.percent);
            }
        }
        if legacy_is_live {
            slot.connected = true;
            live_ids.insert(id.clone());
        }
    }
    by_id.retain(|key, device| is_canonical_airpods_id(key) || !is_airpods_device(device));
}

fn persist_airpods_store(root: &Path, reading: &airpods::AirPodsReading) -> Result<(), String> {
    let id = airpods_storage_id(reading.product_id);
    let stored = load_store(root);
    let remembered = stored
        .iter()
        .find(|device| {
            is_airpods_device(device) && device.name.to_ascii_lowercase().contains("airpod")
        })
        .map(|device| device.name.clone());
    let mut by_id: HashMap<String, DeviceBattery> = stored
        .into_iter()
        .map(|device| (device.id.clone(), device))
        .collect();
    by_id.retain(|key, device| {
        key == &id || is_canonical_airpods_id(key) || !is_airpods_device(device)
    });
    let slot = by_id
        .entry(id.clone())
        .or_insert_with(|| fresh_airpods(reading));
    paint_airpods(slot, reading, true);
    slot.id = id;
    if let Some(name) = remembered {
        slot.name = name;
    }
    let mut devices: Vec<_> = by_id.into_values().collect();
    sort_devices(&mut devices);
    write_store(root, &devices)
}

fn scan_bluetooth_audio(nodes: &[bluetooth::BtNode]) -> Vec<DeviceBattery> {
    let apple = apple_product_by_addr(nodes);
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
    let mut out = Vec::new();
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
        let name = node.name.clone().unwrap_or_else(|| "Bluetooth".into());
        let class = node.class.unwrap_or(0);
        let major = (class >> 8) & 0x1f;
        let kind = if major == 0x04 || looks_like_audio(&name) {
            kind_from_name(&name)
        } else {
            continue;
        };
        let named_airpods = name.to_ascii_lowercase().contains("airpod");
        let pid = apple.get(&addr).copied();
        let id = if let Some(pid) = pid {
            airpods_storage_id(pid)
        } else if named_airpods {
            format!("airpods:mac:{addr:012x}")
        } else {
            format!("bt:{addr:012x}")
        };
        let kind = if named_airpods || pid.is_some() {
            if pid.is_some_and(|value| airpods::model_name(value).contains("Max")) {
                "headset"
            } else {
                "earbuds"
            }
        } else {
            kind
        };
        out.push(DeviceBattery {
            id,
            name,
            kind: kind.into(),
            // Windows often omits HFP battery for AirPods — still list the device.
            percent: levels.get(&addr).copied().map(|value| value.min(100)),
            charging: false,
            source: if named_airpods || pid.is_some() {
                "airpods"
            } else {
                "bluetooth"
            }
            .into(),
            connected: true,
            left_percent: None,
            right_percent: None,
            case_percent: None,
        });
    }
    out
}

fn looks_like_audio(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "headset",
        "headphone",
        "earbud",
        "airpod",
        "buds",
        "beats",
        "zone",
        "astro",
        "logitech",
        "g733",
        "g435",
        "pro x",
        "науш",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

#[cfg(test)]
mod tests {
    use super::bluetooth::{address_from_profile, device_address, BtNode};
    use super::*;

    fn sample(id: &str, name: &str, source: &str, connected: bool) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: name.into(),
            kind: "earbuds".into(),
            percent: Some(50),
            charging: false,
            source: source.into(),
            connected,
            left_percent: Some(50),
            right_percent: Some(40),
            case_percent: Some(80),
        }
    }

    #[test]
    fn kind_labels() {
        assert_eq!(kind_from_name("MX Master 4"), "mouse");
        assert_eq!(kind_from_name("Zone Wireless"), "headset");
        assert_eq!(kind_from_name("PRO X 2 LIGHTSPEED"), "headset");
        assert_eq!(kind_from_name("AirPods Pro"), "earbuds");
        assert!(looks_like_audio("AirPods Pro"));
    }

    #[test]
    fn airpods_keep_one_id_from_paired_pid() {
        let nodes = [
            BtNode {
                id: r"BTHENUM\DEV_981CA2D97BE9\7&A0D1144&2&BLUETOOTHDEVICE_981CA2D97BE9".into(),
                level: Some(90),
                connected: Some(true),
                name: Some("AirPods Pro".into()),
                class: Some(0),
                category: None,
            },
            BtNode {
                id: r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2024\7&A0D1144&2&981CA2D97BE9_C00000000".into(),
                level: None,
                connected: None,
                name: Some("AirPods Pro".into()),
                class: None,
                category: None,
            },
        ];
        let devices = scan_bluetooth_audio(&nodes);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "airpods:2024");
        assert_eq!(devices[0].name, "AirPods Pro");
        assert_eq!(devices[0].kind, "earbuds");
        assert_eq!(devices[0].source, "airpods");
    }

    #[test]
    fn same_pair_does_not_stay_as_a_second_card() {
        let mut by_id = HashMap::new();
        by_id.insert(
            "bt:981ca2d97be9".into(),
            sample("bt:981ca2d97be9", "AirPods Pro", "airpods", true),
        );
        by_id.insert(
            "airpods:2024".into(),
            sample("airpods:2024", "AirPods Pro 2", "airpods", false),
        );
        by_id.insert(
            "logi:c548:2:02".into(),
            DeviceBattery {
                kind: "mouse".into(),
                ..sample("logi:c548:2:02", "MX Master 4", "logitech", true)
            },
        );
        let mut live_ids = HashSet::from(["airpods:2024".into()]);
        collapse_legacy_airpods(&mut by_id, &mut live_ids);
        assert!(by_id.contains_key("airpods:2024"));
        assert!(!by_id.contains_key("bt:981ca2d97be9"));
        assert!(by_id.contains_key("logi:c548:2:02"));
        assert_eq!(by_id.len(), 2);
        assert_eq!(by_id["airpods:2024"].left_percent, Some(50));
    }

    #[test]
    fn parses_bt_addresses() {
        assert_eq!(
            device_address(r"BTHENUM\DEV_981CA2D97BE9\7&A0D1144&2&BLUETOOTHDEVICE_981CA2D97BE9"),
            Some(0x981c_a2d9_7be9)
        );
        assert_eq!(
            address_from_profile(
                r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2024\7&A0D1144&2&981CA2D97BE9_C00000000"
            ),
            Some(0x981c_a2d9_7be9)
        );
        assert_eq!(
            device_address(r"BTHLE\DEV_DBC173FA7A1E\7&1AD86F5B&2&DBC173FA7A1E"),
            Some(0xdbc1_73fa_7a1e)
        );
    }

    #[test]
    fn scan_does_not_panic() {
        let devices = scan();
        for device in &devices {
            println!(
                "{} | {:?} | L={:?} R={:?} case={:?} | charging={} | connected={} | {} | {}",
                device.name,
                device.percent,
                device.left_percent,
                device.right_percent,
                device.case_percent,
                device.charging,
                device.connected,
                device.kind,
                device.source
            );
        }
        assert!(devices.iter().all(|d| d.percent.is_none_or(|p| p <= 100)));
    }
}
