//! AirPods battery via Apple Continuity proximity-pairing BLE ads (same source as MagicPods).
//!
//! Keeps a long-lived Active watcher so lid-open case ads land immediately. Other apps feel
//! "instant" because they already listen — Lumen used to block ~4.5s per devices scan.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::Result as WinResult;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementFilter, BluetoothLEAdvertisementReceivedEventArgs,
    BluetoothLEAdvertisementWatcher, BluetoothLEAdvertisementWatcherStatus,
    BluetoothLEManufacturerData, BluetoothLEScanningMode,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const APPLE_COMPANY_ID: u16 = 0x004C;
const PROXIMITY_TYPE: u8 = 0x07;
const PROXIMITY_LEN: u8 = 0x19;
/// Only used on cold start when the background watcher has not heard anything yet.
const COLD_SCAN_FOR: Duration = Duration::from_millis(900);
const STALE_AFTER: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
pub struct AirPodsReading {
    pub product_id: u16,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
    pub case_charging: bool,
    pub rssi: i16,
}

impl AirPodsReading {
    fn completeness(&self) -> u8 {
        (self.left.is_some() as u8) + (self.right.is_some() as u8) + (self.case.is_some() as u8)
    }

    fn merge_from(&mut self, other: &AirPodsReading) {
        if other.left.is_some() {
            self.left = other.left;
            self.left_charging = other.left_charging;
        }
        if other.right.is_some() {
            self.right = other.right;
            self.right_charging = other.right_charging;
        }
        if other.case.is_some() {
            self.case = other.case;
            self.case_charging = other.case_charging;
        }
        if other.rssi > self.rssi {
            self.rssi = other.rssi;
        }
    }

    fn better_than(&self, other: &AirPodsReading) -> bool {
        let c = self.completeness();
        let o = other.completeness();
        if c != o {
            return c > o;
        }
        match (self.case.is_some(), other.case.is_some()) {
            (true, false) => true,
            (false, true) => false,
            _ => self.rssi > other.rssi,
        }
    }

    fn same_levels(&self, other: &AirPodsReading) -> bool {
        self.product_id == other.product_id
            && self.left == other.left
            && self.right == other.right
            && self.case == other.case
            && self.left_charging == other.left_charging
            && self.right_charging == other.right_charging
            && self.case_charging == other.case_charging
    }
}

#[derive(Clone)]
struct CacheEntry {
    at: Instant,
    reading: AirPodsReading,
}

type UpdateHook = Box<dyn Fn(&AirPodsReading) + Send + Sync>;

fn cache() -> &'static Mutex<Option<CacheEntry>> {
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn update_hook() -> &'static Mutex<Option<UpdateHook>> {
    static HOOK: OnceLock<Mutex<Option<UpdateHook>>> = OnceLock::new();
    HOOK.get_or_init(|| Mutex::new(None))
}

fn listening() -> &'static AtomicBool {
    static FLAG: AtomicBool = AtomicBool::new(false);
    &FLAG
}

fn watcher_slot() -> &'static Mutex<Option<BluetoothLEAdvertisementWatcher>> {
    static SLOT: OnceLock<Mutex<Option<BluetoothLEAdvertisementWatcher>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Register a callback for meaningful battery changes (case appearing, % change, …).
pub fn on_update(hook: impl Fn(&AirPodsReading) + Send + Sync + 'static) {
    if let Ok(mut guard) = update_hook().lock() {
        *guard = Some(Box::new(hook));
    }
}

/// Start the background Active BLE watcher once (MagicPods-style). Safe to call repeatedly.
pub fn ensure_listening() {
    if listening().swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        if let Err(err) = run_watcher() {
            crate::core::debug::note("error", format!("airpods: {err}"));
            listening().store(false, Ordering::SeqCst);
        }
    });
}

/// Instant read from the live cache. Starts the watcher if needed. Blocks ~0.9s only on cold start.
pub fn scan_proximity(paired_pids: &HashSet<u16>) -> Option<AirPodsReading> {
    ensure_listening();

    if let Some(reading) = latest(paired_pids) {
        return Some(reading);
    }

    // Cold start: brief burst so the first devices open is not empty.
    let fresh = burst_scan(paired_pids, COLD_SCAN_FOR)?;
    ingest(fresh.clone());
    Some(fresh)
}

/// Non-blocking cache peek (no cold burst).
pub fn latest(paired_pids: &HashSet<u16>) -> Option<AirPodsReading> {
    let guard = cache().lock().ok()?;
    let entry = guard.as_ref()?;
    if entry.at.elapsed() > STALE_AFTER {
        return None;
    }
    if !paired_pids.is_empty() && !paired_pids.contains(&entry.reading.product_id) {
        return None;
    }
    Some(entry.reading.clone())
}

fn ingest(mut incoming: AirPodsReading) -> bool {
    let mut changed = false;
    if let Ok(mut guard) = cache().lock() {
        match guard.as_mut() {
            None => {
                *guard = Some(CacheEntry {
                    at: Instant::now(),
                    reading: incoming.clone(),
                });
                changed = true;
            }
            Some(prev) if prev.reading.product_id == incoming.product_id => {
                let before = prev.reading.clone();
                prev.reading.merge_from(&incoming);
                prev.at = Instant::now();
                incoming = prev.reading.clone();
                changed = !before.same_levels(&incoming);
            }
            Some(prev) if incoming.better_than(&prev.reading) => {
                *guard = Some(CacheEntry {
                    at: Instant::now(),
                    reading: incoming.clone(),
                });
                changed = true;
            }
            Some(prev) => {
                // Weaker different model — ignore, but refresh timestamp if same pid somehow missed.
                let _ = prev;
            }
        }
    }
    if changed {
        if let Ok(hook) = update_hook().lock() {
            if let Some(cb) = hook.as_ref() {
                cb(&incoming);
            }
        }
    }
    changed
}

fn run_watcher() -> WinResult<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;

    let filter = BluetoothLEAdvertisementFilter::new()?;
    let advertisement = filter.Advertisement()?;
    let manufacturer = BluetoothLEManufacturerData::new()?;
    manufacturer.SetCompanyId(APPLE_COMPANY_ID)?;
    advertisement.ManufacturerData()?.Append(&manufacturer)?;
    filter.SetAdvertisement(&advertisement)?;
    watcher.SetAdvertisementFilter(&filter)?;

    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_sender, args| {
        let Some(args) = args.as_ref() else {
            return Ok(());
        };
        let Ok(rssi) = args.RawSignalStrengthInDBm() else {
            return Ok(());
        };
        if rssi < -90 {
            return Ok(());
        }
        let Ok(ad) = args.Advertisement() else {
            return Ok(());
        };
        let Ok(sections) = ad.ManufacturerData() else {
            return Ok(());
        };
        let count = sections.Size().unwrap_or(0);
        for i in 0..count {
            let Ok(section) = sections.GetAt(i) else {
                continue;
            };
            if section.CompanyId().unwrap_or(0) != APPLE_COMPANY_ID {
                continue;
            }
            let Some(payload) = manufacturer_payload(&section) else {
                continue;
            };
            let Some(mut reading) = parse_proximity(&payload) else {
                continue;
            };
            reading.rssi = rssi;
            ingest(reading);
        }
        Ok(())
    });
    watcher.Received(&handler)?;
    watcher.Start()?;
    crate::core::debug::event("airpods слушает");

    if let Ok(mut slot) = watcher_slot().lock() {
        *slot = Some(watcher);
    }

    // Keep the thread alive; WinRT callbacks run on the thread pool.
    loop {
        std::thread::sleep(Duration::from_secs(60));
        let ok = watcher_slot()
            .lock()
            .ok()
            .and_then(|guard| {
                let watcher = guard.as_ref()?;
                watcher.Status().ok()
            })
            .is_some_and(|status| {
                status == BluetoothLEAdvertisementWatcherStatus::Started
                    || status == BluetoothLEAdvertisementWatcherStatus::Created
            });
        if !ok {
            listening().store(false, Ordering::SeqCst);
            crate::core::debug::event("airpods слушатель остановился");
            break;
        }
    }
    Ok(())
}

fn burst_scan(paired_pids: &HashSet<u16>, for_ms: Duration) -> Option<AirPodsReading> {
    let best = Arc::new(Mutex::new(None::<AirPodsReading>));
    let wanted = paired_pids.clone();
    let best_cb = Arc::clone(&best);

    let result = (|| -> WinResult<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;

        let filter = BluetoothLEAdvertisementFilter::new()?;
        let advertisement = filter.Advertisement()?;
        let manufacturer = BluetoothLEManufacturerData::new()?;
        manufacturer.SetCompanyId(APPLE_COMPANY_ID)?;
        advertisement.ManufacturerData()?.Append(&manufacturer)?;
        filter.SetAdvertisement(&advertisement)?;
        watcher.SetAdvertisementFilter(&filter)?;

        let handler = TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let Ok(rssi) = args.RawSignalStrengthInDBm() else {
                return Ok(());
            };
            let Ok(ad) = args.Advertisement() else {
                return Ok(());
            };
            let Ok(sections) = ad.ManufacturerData() else {
                return Ok(());
            };
            let count = sections.Size().unwrap_or(0);
            for i in 0..count {
                let Ok(section) = sections.GetAt(i) else {
                    continue;
                };
                if section.CompanyId().unwrap_or(0) != APPLE_COMPANY_ID {
                    continue;
                }
                let Some(payload) = manufacturer_payload(&section) else {
                    continue;
                };
                let Some(mut reading) = parse_proximity(&payload) else {
                    continue;
                };
                reading.rssi = rssi;
                if !wanted.is_empty() && !wanted.contains(&reading.product_id) {
                    continue;
                }
                if rssi < -90 {
                    continue;
                }
                if let Ok(mut slot) = best_cb.lock() {
                    match slot.as_mut() {
                        None => *slot = Some(reading),
                        Some(prev) if prev.product_id == reading.product_id => {
                            prev.merge_from(&reading);
                        }
                        Some(prev) if reading.better_than(prev) => {
                            *slot = Some(reading);
                        }
                        Some(_) => {}
                    }
                }
            }
            Ok(())
        });
        watcher.Received(&handler)?;
        watcher.Start()?;

        let deadline = Instant::now() + for_ms;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(40));
        }

        if watcher.Status()? == BluetoothLEAdvertisementWatcherStatus::Started {
            let _ = watcher.Stop();
        }
        Ok(())
    })();

    if result.is_err() {
        return None;
    }
    best.lock().ok().and_then(|guard| guard.clone())
}

fn manufacturer_payload(data: &BluetoothLEManufacturerData) -> Option<Vec<u8>> {
    let buffer = data.Data().ok()?;
    let reader = DataReader::FromBuffer(&buffer).ok()?;
    let len = reader.UnconsumedBufferLength().ok()? as usize;
    if len == 0 {
        return None;
    }
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// Parse company-id-stripped Continuity payload (type 0x07 / len 0x19).
pub fn parse_proximity(data: &[u8]) -> Option<AirPodsReading> {
    if data.len() < 8 {
        return None;
    }
    let mut i = 0;
    while i + 2 <= data.len() {
        let kind = data[i];
        let len = data[i + 1] as usize;
        if kind == PROXIMITY_TYPE && len == PROXIMITY_LEN as usize {
            let start = i;
            if start + 8 > data.len() {
                return None;
            }
            return decode_proximity_at(&data[start..]);
        }
        if kind == PROXIMITY_TYPE && data.get(i + 1) == Some(&PROXIMITY_LEN) {
            return decode_proximity_at(&data[i..]);
        }
        if len == 0 {
            break;
        }
        i += 2 + len;
    }
    if data[0] == PROXIMITY_TYPE && data[1] == PROXIMITY_LEN {
        return decode_proximity_at(data);
    }
    None
}

fn decode_proximity_at(data: &[u8]) -> Option<AirPodsReading> {
    if data.len() < 8 || data[0] != PROXIMITY_TYPE || data[1] != PROXIMITY_LEN {
        return None;
    }
    let product_id = u16::from_le_bytes([data[3], data[4]]);
    let status = data[5];
    let pods = data[6];
    let case_flags = data[7];

    let primary_left = status & 0x20 != 0;
    let primary = pods & 0x0f;
    let secondary = (pods >> 4) & 0x0f;
    let (left_n, right_n) = if primary_left {
        (primary, secondary)
    } else {
        (secondary, primary)
    };

    let case_n = case_flags & 0x0f;
    let flags = (case_flags >> 4) & 0x0f;
    let (left_chg, right_chg) = if primary_left {
        (flags & 0x01 != 0, flags & 0x02 != 0)
    } else {
        (flags & 0x02 != 0, flags & 0x01 != 0)
    };

    Some(AirPodsReading {
        product_id,
        left: battery_nibble(left_n),
        right: battery_nibble(right_n),
        case: battery_nibble(case_n),
        left_charging: left_chg,
        right_charging: right_chg,
        case_charging: flags & 0x04 != 0,
        rssi: i16::MIN,
    })
}

fn battery_nibble(nibble: u8) -> Option<u8> {
    match nibble & 0x0f {
        n @ 0..=9 => Some((n * 10).saturating_add(5).min(100)),
        10 => Some(100),
        _ => None,
    }
}

pub fn model_name(product_id: u16) -> &'static str {
    match product_id {
        0x2002 => "AirPods",
        0x200f => "AirPods 2",
        0x2013 => "AirPods 3",
        0x2019 => "AirPods 4",
        0x201b => "AirPods 4 ANC",
        0x200e => "AirPods Pro",
        0x2014 => "AirPods Pro 2",
        0x2024 => "AirPods Pro 2",
        0x2027 => "AirPods Pro 3",
        0x200a | 0x201f | 0x202d => "AirPods Max",
        0x2012 => "Beats Fit Pro",
        _ => "AirPods",
    }
}

/// Product ids from paired classic BT nodes (`…_VID&0001004C_PID&2024…`).
pub fn paired_product_ids_from_instance(id: &str) -> Option<u16> {
    let upper = id.to_ascii_uppercase();
    let marker = "VID&0001004C_PID&";
    let start = upper.find(marker)? + marker.len();
    let hex = upper.get(start..start + 4)?;
    u16::from_str_radix(hex, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_poddeck_sample() {
        let payload = [
            0x07, 0x19, 0x01, 0x27, 0x20, 0x02, 0xf7, 0x8f, 0x11, 0x00, 0x05, 0x84, 0x7c, 0x97,
            0x6e, 0x73, 0x43, 0x3a, 0x3a, 0x56, 0xe0, 0x5d, 0x87, 0x69, 0x54, 0x37, 0x90,
        ];
        let reading = parse_proximity(&payload).expect("parse");
        assert_eq!(reading.product_id, 0x2027);
        assert_eq!(reading.right, Some(75));
        assert_eq!(reading.left, None);
        assert_eq!(reading.case, None);
    }

    #[test]
    fn parses_halobattery_capture() {
        let payload = [
            0x07, 0x19, 0x01, 0x13, 0x20, 0x2b, 0x98, 0x82, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let reading = parse_proximity(&payload).expect("parse");
        assert_eq!(reading.product_id, 0x2013);
        assert_eq!(reading.left, Some(85));
        assert_eq!(reading.right, Some(95));
        assert_eq!(reading.case, Some(25));
    }

    #[test]
    fn merges_case_from_lid_packet() {
        let mut pods = AirPodsReading {
            product_id: 0x2024,
            left: Some(65),
            right: Some(65),
            case: None,
            left_charging: false,
            right_charging: false,
            case_charging: false,
            rssi: -55,
        };
        let case_ad = AirPodsReading {
            product_id: 0x2024,
            left: None,
            right: None,
            case: Some(85),
            left_charging: false,
            right_charging: false,
            case_charging: true,
            rssi: -70,
        };
        pods.merge_from(&case_ad);
        assert_eq!(pods.left, Some(65));
        assert_eq!(pods.right, Some(65));
        assert_eq!(pods.case, Some(85));
        assert!(pods.case_charging);
        assert_eq!(pods.rssi, -55);
    }

    #[test]
    fn extracts_paired_pid() {
        let id = r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2024\7&A0D1144&2&981CA2D97BE9_C00000000";
        assert_eq!(paired_product_ids_from_instance(id), Some(0x2024));
    }
}
