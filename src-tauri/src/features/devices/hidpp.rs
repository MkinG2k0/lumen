//! Протокол Logitech HID++ 2.0: фрейминг, классификация пакетов, discovery фич и capabilities.

use super::types::{
    ButtonControlInfo, ButtonsCapability, CidDump, DeviceCapabilities, DpiCapability,
    FeatureRecord, ForceSensingCapability, HapticsCapability, OnboardProfilesCapability,
    PeripheralKind, SmartShiftCapability, ThumbWheelCapability,
};

pub const LOGITECH_VID: u16 = 0x046d;
pub const REPORT_SHORT: u8 = 0x10;
pub const REPORT_LONG: u8 = 0x11;
pub const REPORT_VERY_LONG: u8 = 0x12;
pub const SW_ID: u8 = 0x0b;

pub const FEAT_IROOT: u16 = 0x0000;
pub const FEAT_IFEATURE_SET: u16 = 0x0001;
pub const FEAT_DEVICE_FW_VERSION: u16 = 0x0003;
pub const FEAT_DEVICE_NAME: u16 = 0x0005;
pub const FEAT_DEVICE_FRIENDLY_NAME: u16 = 0x0007;
pub const FEAT_PROPERTY_ACCESS: u16 = 0x0011;
pub const FEAT_DFU_RESUMABLE: u16 = 0x00d1;
pub const FEAT_BATTERY_STATUS: u16 = 0x1000;
pub const FEAT_BATTERY_VOLTAGE: u16 = 0x1001;
pub const FEAT_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEAT_CHANGE_HOST: u16 = 0x1814;
pub const FEAT_HOSTS_INFO: u16 = 0x1815;
pub const FEAT_HAPTICS: u16 = 0x19b0;
pub const FEAT_FORCE_SENSING_BUTTON: u16 = 0x19c0;
pub const FEAT_REPROG_CONTROLS_V4: u16 = 0x1b04;
pub const FEAT_WIRELESS_DEVICE_STATUS: u16 = 0x1d4b;
pub const FEAT_ADC_MEASUREMENT: u16 = 0x1f20;
pub const FEAT_SMART_SHIFT: u16 = 0x2110;
pub const FEAT_SMART_SHIFT_ENHANCED: u16 = 0x2111;
pub const FEAT_HIRES_WHEEL: u16 = 0x2121;
pub const FEAT_THUMB_WHEEL: u16 = 0x2150;
pub const FEAT_ADJUSTABLE_DPI: u16 = 0x2201;
pub const FEAT_EXTENDED_ADJUSTABLE_DPI: u16 = 0x2202;
pub const FEAT_WHEEL_STATS: u16 = 0x2251;
pub const FEAT_FN_INVERSION: u16 = 0x40a3;
pub const FEAT_DISABLE_KEYS: u16 = 0x4521;
pub const FEAT_DISABLE_KEYS_BY_USAGE: u16 = 0x4522;
pub const FEAT_REPORT_RATE: u16 = 0x8060;
pub const FEAT_EXTENDED_REPORT_RATE: u16 = 0x8061;
pub const FEAT_RGB_EFFECTS: u16 = 0x8070;
pub const FEAT_RGB_EFFECTS_V2: u16 = 0x8071;
pub const FEAT_ONBOARD_PROFILES: u16 = 0x8100;
pub const FEAT_MOUSE_BUTTON_SPY: u16 = 0x8110;

pub const BOLT_PIDS: &[u16] = &[0xc548];
pub const LIGHTSPEED_PIDS: &[u16] = &[
    0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc545, 0xc547, 0xc54d,
];
pub const RECEIVER_PIDS: &[u16] = &[
    0xc517, 0xc518, 0xc51a, 0xc51b, 0xc521, 0xc525, 0xc526, 0xc52b, 0xc52e, 0xc52f, 0xc531, 0xc532,
    0xc534, 0xc537, 0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc545, 0xc547, 0xc548, 0xc54d,
];

pub fn feature_name(id: u16) -> &'static str {
    match id {
        FEAT_IROOT => "IRoot",
        FEAT_IFEATURE_SET => "IFeatureSet",
        0x0002 => "FeatureInfo",
        FEAT_DEVICE_FW_VERSION => "DeviceFwVersion",
        FEAT_DEVICE_NAME => "DeviceName",
        FEAT_DEVICE_FRIENDLY_NAME => "DeviceFriendlyName",
        FEAT_PROPERTY_ACCESS => "PropertyAccess",
        0x0020 => "ConfigChange",
        0x0021 => "UniqueIdentifier",
        0x00d0 => "DfuControl",
        FEAT_DFU_RESUMABLE => "DfuResumable",
        FEAT_BATTERY_STATUS => "BatteryStatus",
        FEAT_BATTERY_VOLTAGE => "BatteryVoltage",
        FEAT_UNIFIED_BATTERY => "UnifiedBattery",
        0x1802 => "DeviceReset",
        0x1803 => "GpioAccess",
        0x1805 => "OobState",
        0x1806 => "ConfigurableDeviceProperties",
        FEAT_CHANGE_HOST => "ChangeHost",
        FEAT_HOSTS_INFO => "HostsInfo",
        0x1816 => "BleProPrePairing",
        0x1830 => "PowerModes",
        0x1861 => "BatteryLevelsCalibration",
        0x1890 => "RfTest",
        0x18b0 => "MonitorMode",
        FEAT_HAPTICS => "Haptics",
        FEAT_FORCE_SENSING_BUTTON => "ForceSensingButton",
        0x1b00 => "ReprogControls",
        0x1b01 => "ReprogControlsV2",
        0x1b02 => "ReprogControlsV2_2",
        0x1b03 => "ReprogControlsV3",
        FEAT_REPROG_CONTROLS_V4 => "ReprogControlsV4",
        FEAT_WIRELESS_DEVICE_STATUS => "WirelessDeviceStatus",
        0x1e00 => "EnableHiddenFeatures",
        FEAT_ADC_MEASUREMENT => "AdcMeasurement",
        0x2100 => "VerticalScrolling",
        FEAT_SMART_SHIFT => "SmartShift",
        FEAT_SMART_SHIFT_ENHANCED => "SmartShiftEnhanced",
        0x2120 => "HiResWheelLegacy",
        FEAT_HIRES_WHEEL => "HiResWheel",
        0x2130 => "LowResWheel",
        FEAT_THUMB_WHEEL => "ThumbWheel",
        0x2200 => "MousePointer",
        FEAT_ADJUSTABLE_DPI => "AdjustableDpi",
        FEAT_EXTENDED_ADJUSTABLE_DPI => "ExtendedAdjustableDpi",
        0x2205 => "PointerSpeed",
        0x2230 => "AngleSnapping",
        0x2240 => "SurfaceTuning",
        0x2250 => "AnalysisMode",
        FEAT_WHEEL_STATS => "WheelStats",
        0x40a0 => "FnInversion",
        0x40a2 => "NewFnInversion",
        FEAT_FN_INVERSION => "K375sFnInversion",
        0x4220 => "LockKeyState",
        FEAT_DISABLE_KEYS => "DisableKeys",
        FEAT_DISABLE_KEYS_BY_USAGE => "DisableKeysByUsage",
        0x4530 => "DualPlatform",
        0x4540 => "KeyboardLayout",
        FEAT_REPORT_RATE => "ReportRate",
        FEAT_EXTENDED_REPORT_RATE => "ExtendedReportRate",
        FEAT_RGB_EFFECTS => "RgbEffects",
        FEAT_RGB_EFFECTS_V2 => "RgbEffectsV2",
        0x8081 => "PerKeyLighting",
        FEAT_ONBOARD_PROFILES => "OnboardProfiles",
        FEAT_MOUSE_BUTTON_SPY => "MouseButtonSpy",
        _ => "Unknown",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidppError {
    Io(String),
    Timeout,
    Protocol(u8),
    Hidpp10Error(u8),
    Disconnected,
    Unsupported,
}

impl std::fmt::Display for HidppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "HID IO error: {msg}"),
            Self::Timeout => write!(f, "HID++ request timed out"),
            Self::Protocol(code) => write!(f, "HID++ 2.0 error 0x{code:02x}"),
            Self::Hidpp10Error(code) => write!(f, "HID++ 1.0 error 0x{code:02x}"),
            Self::Disconnected => write!(f, "HID endpoint disconnected"),
            Self::Unsupported => write!(f, "Unsupported HID++ feature"),
        }
    }
}

impl std::error::Error for HidppError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidppPacket {
    Response {
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        sw_id: u8,
        payload: [u8; 16],
    },
    Error {
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        sw_id: u8,
        code: u8,
    },
    Hidpp10Error {
        dev_idx: u8,
        sub_id: u8,
        addr: u8,
        code: u8,
    },
    Notification {
        dev_idx: u8,
        feat_idx: u8,
        event_id: u8,
        payload: [u8; 16],
    },
    ReceiverEvent {
        dev_idx: u8,
        sub_id: u8,
        payload: [u8; 4],
    },
    Ignore,
}

pub fn encode_long_request(
    dev_idx: u8,
    feat_idx: u8,
    func: u8,
    sw_id: u8,
    params: &[u8],
) -> [u8; 20] {
    let mut tx = [0u8; 20];
    tx[0] = REPORT_LONG;
    tx[1] = dev_idx;
    tx[2] = feat_idx;
    tx[3] = ((func & 0x0f) << 4) | (sw_id & 0x0f);
    let take = params.len().min(16);
    tx[4..4 + take].copy_from_slice(&params[..take]);
    tx
}

#[allow(dead_code)]
pub fn encode_short_request(
    dev_idx: u8,
    feat_idx: u8,
    func: u8,
    sw_id: u8,
    params: &[u8],
) -> [u8; 7] {
    let mut tx = [0u8; 7];
    tx[0] = REPORT_SHORT;
    tx[1] = dev_idx;
    tx[2] = feat_idx;
    tx[3] = ((func & 0x0f) << 4) | (sw_id & 0x0f);
    let take = params.len().min(3);
    tx[4..4 + take].copy_from_slice(&params[..take]);
    tx
}

pub fn classify_report(rx: &[u8]) -> HidppPacket {
    if rx.len() < 6 {
        return HidppPacket::Ignore;
    }
    let report_id = rx[0];
    if report_id != REPORT_SHORT && report_id != REPORT_LONG && report_id != REPORT_VERY_LONG {
        return HidppPacket::Ignore;
    }
    let dev_idx = rx[1];
    let feat_or_sub = rx[2];

    if report_id == REPORT_SHORT && matches!(feat_or_sub, 0x40 | 0x41 | 0x42) {
        let mut payload = [0u8; 4];
        let take = (rx.len() - 3).min(4);
        payload[..take].copy_from_slice(&rx[3..3 + take]);
        return HidppPacket::ReceiverEvent {
            dev_idx,
            sub_id: feat_or_sub,
            payload,
        };
    }

    if feat_or_sub == 0xff {
        let func_sw = rx[4];
        return HidppPacket::Error {
            dev_idx,
            feat_idx: rx[3],
            func: (func_sw >> 4) & 0x0f,
            sw_id: func_sw & 0x0f,
            code: rx.get(5).copied().unwrap_or(0),
        };
    }

    if feat_or_sub == 0x8f {
        return HidppPacket::Hidpp10Error {
            dev_idx,
            sub_id: rx[3],
            addr: rx[4],
            code: rx.get(5).copied().unwrap_or(0),
        };
    }

    let func_sw = rx[3];
    let func = (func_sw >> 4) & 0x0f;
    let sw_id = func_sw & 0x0f;
    let mut payload = [0u8; 16];
    let take = (rx.len() - 4).min(16);
    payload[..take].copy_from_slice(&rx[4..4 + take]);

    if sw_id == 0 {
        HidppPacket::Notification {
            dev_idx,
            feat_idx: feat_or_sub,
            event_id: func,
            payload,
        }
    } else {
        HidppPacket::Response {
            dev_idx,
            feat_idx: feat_or_sub,
            func,
            sw_id,
            payload,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FeatureTable {
    records: Vec<FeatureRecord>,
}

impl FeatureTable {
    pub fn from_records(records: Vec<FeatureRecord>) -> Self {
        Self { records }
    }

    pub fn records(&self) -> &[FeatureRecord] {
        &self.records
    }

    pub fn find(&self, id: u16) -> Option<&FeatureRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn index_of(&self, id: u16) -> Option<u8> {
        self.find(id).map(|r| r.index)
    }

    pub fn has(&self, id: u16) -> bool {
        self.find(id).is_some()
    }
}

pub trait HidppTransport {
    fn request(
        &self,
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        params: &[u8],
    ) -> Result<[u8; 16], HidppError>;
}

#[derive(Debug, Clone, Default)]
pub struct DeviceIdentityInfo {
    pub unit_id: Option<String>,
    pub model_id: Option<String>,
    pub firmware: Option<String>,
}

pub fn ping(t: &dyn HidppTransport, dev_idx: u8) -> Result<(u8, u8), HidppError> {
    let reply = t.request(dev_idx, 0x00, 0x01, &[0x00, 0x00, 0xaa])?;
    if reply[2] != 0xaa {
        return Err(HidppError::Unsupported);
    }
    Ok((reply[0], reply[1]))
}

pub fn enumerate_features(
    t: &dyn HidppTransport,
    dev_idx: u8,
) -> Result<FeatureTable, HidppError> {
    let root_reply = t.request(dev_idx, 0x00, 0x00, &FEAT_IFEATURE_SET.to_be_bytes())?;
    let fset_idx = root_reply[0];
    if fset_idx == 0 {
        return Err(HidppError::Unsupported);
    }
    let fset_version = root_reply[2];
    let count_reply = t.request(dev_idx, fset_idx, 0x00, &[])?;
    let count = count_reply[0].min(64);

    let mut records = Vec::with_capacity(usize::from(count) + 1);
    records.push(FeatureRecord {
        index: 0,
        id: FEAT_IROOT,
        version: 0,
        flags: 0,
        name: feature_name(FEAT_IROOT).to_string(),
    });

    for idx in 1..=count {
        let Ok(entry) = t.request(dev_idx, fset_idx, 0x01, &[idx]) else {
            break;
        };
        let id = u16::from_be_bytes([entry[0], entry[1]]);
        let flags = entry[2];
        let version = if id == FEAT_IFEATURE_SET && entry[3] == 0 {
            fset_version
        } else {
            entry[3]
        };
        records.push(FeatureRecord {
            index: idx,
            id,
            version,
            flags,
            name: feature_name(id).to_string(),
        });
    }

    Ok(FeatureTable::from_records(records))
}

pub fn read_device_name(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> (Option<String>, Option<PeripheralKind>) {
    let Some(feat_idx) = table.index_of(FEAT_DEVICE_NAME) else {
        return (None, None);
    };

    let mut name = None;
    if let Ok(length_reply) = t.request(dev_idx, feat_idx, 0x00, &[]) {
        let len = usize::from(length_reply[0]).min(64);
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            let Ok(chunk) = t.request(dev_idx, feat_idx, 0x01, &[bytes.len() as u8]) else {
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

    let kind = t
        .request(dev_idx, feat_idx, 0x02, &[])
        .ok()
        .map(|type_reply| match type_reply[0] {
            0 | 2 => PeripheralKind::Keyboard,
            3..=5 => PeripheralKind::Mouse,
            8 => PeripheralKind::Headset,
            10..=12 => PeripheralKind::Gamepad,
            _ => PeripheralKind::Other,
        });

    (name, kind)
}

pub fn read_device_fw_info(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> DeviceIdentityInfo {
    let mut info = DeviceIdentityInfo::default();
    let Some(feat_idx) = table.index_of(FEAT_DEVICE_FW_VERSION) else {
        return info;
    };

    let Ok(dev_info) = t.request(dev_idx, feat_idx, 0x00, &[]) else {
        return info;
    };
    let entity_count = dev_info[0].min(8);
    let unit_bytes = &dev_info[1..5];
    if !is_blank_bytes(unit_bytes) {
        info.unit_id = Some(bytes_to_hex(unit_bytes));
    }
    let model_bytes = &dev_info[7..13];
    if !is_blank_bytes(model_bytes) {
        info.model_id = Some(bytes_to_hex(model_bytes));
    }

    let mut fallback_fw = None;
    for entity_idx in 0..entity_count {
        let Ok(fw) = t.request(dev_idx, feat_idx, 0x01, &[entity_idx]) else {
            continue;
        };
        let fw_type = fw[0] & 0x0f;
        let prefix = String::from_utf8_lossy(&fw[1..4])
            .trim_matches(char::from(0))
            .trim()
            .to_string();
        let build = u16::from_be_bytes([fw[6], fw[7]]);
        let active = (fw[8] & 0x01) != 0;
        if prefix.is_empty() {
            continue;
        }
        let formatted = format!("{prefix}{:02X}.{:02X}_B{build:04X}", fw[4], fw[5]);
        if fw_type == 0 && active {
            info.firmware = Some(formatted);
            break;
        }
        if fw_type == 0 && fallback_fw.is_none() {
            fallback_fw = Some(formatted);
        } else if fallback_fw.is_none() {
            fallback_fw = Some(formatted);
        }
    }
    if info.firmware.is_none() {
        info.firmware = fallback_fw;
    }
    info
}

pub fn read_battery(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Option<(u8, bool, Option<String>, Option<u16>)> {
    if let Some(feat) = table.index_of(FEAT_UNIFIED_BATTERY) {
        let reply = t.request(dev_idx, feat, 0x01, &[]).ok()?;
        let status = match reply[2] {
            0 => "discharging",
            1 => "recharging",
            2 => "almost_full",
            3 => "full",
            4 => "slow_recharge",
            5 => return None,
            6 => "thermal_error",
            _ => "unknown",
        };
        let charging = matches!(reply[2], 1 | 2 | 4);
        return Some((reply[0].min(100), charging, Some(status.to_string()), None));
    }
    if let Some(feat) = table.index_of(FEAT_BATTERY_STATUS) {
        let reply = t.request(dev_idx, feat, 0x00, &[]).ok()?;
        let charging = matches!(reply[2], 1 | 2 | 4);
        let status = match reply[2] {
            0 => "discharging",
            1 => "recharging",
            2 => "almost_full",
            3 => "full",
            4 => "slow_recharge",
            _ => "unknown",
        };
        return Some((reply[0].min(100), charging, Some(status.to_string()), None));
    }
    if let Some(feat) = table.index_of(FEAT_BATTERY_VOLTAGE) {
        let reply = t.request(dev_idx, feat, 0x00, &[]).ok()?;
        let mv = u16::from_be_bytes([reply[0], reply[1]]);
        let charging = reply[2] & 0x80 != 0;
        return Some((mv_to_percent(mv), charging, None, Some(mv)));
    }
    if let Some(feat) = table.index_of(FEAT_ADC_MEASUREMENT) {
        let reply = t.request(dev_idx, feat, 0x00, &[]).ok()?;
        if reply[2] & 0x01 == 0 {
            return None;
        }
        let mv = u16::from_be_bytes([reply[0], reply[1]]);
        let charging = reply[2] & 0x02 != 0;
        return Some((mv_to_percent(mv), charging, None, Some(mv)));
    }
    None
}

pub fn mv_to_percent(mv: u16) -> u8 {
    let pct = ((i32::from(mv) - 3500) * 100) / (4200 - 3500);
    pct.clamp(0, 100) as u8
}

pub fn derive_capabilities(kind: PeripheralKind, table: &FeatureTable) -> DeviceCapabilities {
    let battery = table.has(FEAT_UNIFIED_BATTERY)
        || table.has(FEAT_BATTERY_STATUS)
        || table.has(FEAT_BATTERY_VOLTAGE)
        || table.has(FEAT_ADC_MEASUREMENT);

    let dpi = if let Some(rec) = table.find(FEAT_EXTENDED_ADJUSTABLE_DPI) {
        let _ = rec;
        Some(DpiCapability {
            extended: true,
            sensor_count: 1,
            min_dpi: None,
            max_dpi: None,
            step_dpi: None,
            discrete_levels: Vec::new(),
            current_dpi: None,
            default_dpi: None,
        })
    } else if table.has(FEAT_ADJUSTABLE_DPI) {
        Some(DpiCapability {
            extended: false,
            sensor_count: 1,
            min_dpi: None,
            max_dpi: None,
            step_dpi: None,
            discrete_levels: Vec::new(),
            current_dpi: None,
            default_dpi: None,
        })
    } else {
        None
    };

    let report_rate = if table.has(FEAT_EXTENDED_REPORT_RATE) || table.has(FEAT_REPORT_RATE) {
        Some(Vec::new())
    } else {
        None
    };

    let buttons = if let Some(rec) = table.find(FEAT_REPROG_CONTROLS_V4) {
        Some(ButtonsCapability {
            count: 0,
            supports_divert: true,
            supports_raw_xy: true,
            supports_gestures: matches!(kind, PeripheralKind::Mouse),
            supports_gshift: rec.version >= 4,
            controls: Vec::new(),
        })
    } else if table.has(FEAT_MOUSE_BUTTON_SPY) {
        let controls = (0u8..6)
            .map(|idx| ButtonControlInfo {
                cid: 0x0101 + u16::from(idx),
                tid: u16::from(idx + 1),
                flags: 0x31,
                pos: idx + 1,
                group: 0,
                gmask: 0,
                divertable: true,
                raw_xy: false,
            })
            .collect();
        Some(ButtonsCapability {
            count: 6,
            supports_divert: true,
            supports_raw_xy: false,
            supports_gestures: false,
            supports_gshift: true,
            controls,
        })
    } else {
        None
    };

    let haptics = table.find(FEAT_HAPTICS).map(|rec| HapticsCapability {
        feature_id: rec.id,
        version: rec.version,
    });

    let thumb_wheel = table.has(FEAT_THUMB_WHEEL).then_some(ThumbWheelCapability {
        divert: true,
        invert: true,
        touch: false,
        proxy: false,
        single_tap: false,
    });

    let smart_shift = table
        .find(FEAT_SMART_SHIFT_ENHANCED)
        .or_else(|| table.find(FEAT_SMART_SHIFT))
        .map(|rec| SmartShiftCapability {
            feature_id: rec.id,
            version: rec.version,
            tunable_torque: rec.id == FEAT_SMART_SHIFT_ENHANCED,
            auto_disengage_default: None,
            default_torque: None,
        });

    let hi_res_wheel = table.has(FEAT_HIRES_WHEEL);
    let easy_switch = (table.has(FEAT_CHANGE_HOST) || table.has(FEAT_HOSTS_INFO)).then_some(3);
    let onboard_profiles = table.has(FEAT_ONBOARD_PROFILES).then_some(OnboardProfilesCapability {
        profile_count: 0,
        mode: None,
        current_profile: None,
    });

    DeviceCapabilities {
        battery,
        dpi,
        report_rate,
        buttons,
        haptics,
        force_sensing: None,
        thumb_wheel,
        smart_shift,
        hi_res_wheel,
        easy_switch,
        onboard_profiles,
        headset_eq: None,
        sidetone: false,
        auto_sleep: false,
        mic_mute_status: false,
        read_only: matches!(kind, PeripheralKind::Keyboard),
    }
}

/// Уточняет capabilities (число кнопок, диапазоны DPI, частоты опроса, хосты, onboard-профили)
/// строго read-only запросами во время discovery.
pub fn enrich_capabilities(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    caps: &mut DeviceCapabilities,
) {
    if let Some(feat) = table.index_of(FEAT_REPROG_CONTROLS_V4) {
        if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
            let count = r[0].min(32);
            let mut supports_divert = false;
            let mut supports_raw_xy = false;
            let mut controls = Vec::with_capacity(usize::from(count));
            for idx in 0..count {
                if let Ok(info) = t.request(dev_idx, feat, 0x01, &[idx]) {
                    let cid = u16::from_be_bytes([info[0], info[1]]);
                    let tid = u16::from_be_bytes([info[2], info[3]]);
                    let flags = info[4];
                    let pos = info.get(5).copied().unwrap_or(0);
                    let group = info.get(6).copied().unwrap_or(0);
                    let gmask = info.get(7).copied().unwrap_or(0);
                    let raw_flags = info.get(8).copied().unwrap_or(0);
                    let divertable = (flags & 0x20) != 0;
                    let raw_xy = (raw_flags & 0x01) != 0;
                    if divertable {
                        supports_divert = true;
                    }
                    if raw_xy {
                        supports_raw_xy = true;
                    }
                    controls.push(ButtonControlInfo {
                        cid,
                        tid,
                        flags,
                        pos,
                        group,
                        gmask,
                        divertable,
                        raw_xy,
                    });
                }
            }
            if let Some(btn) = caps.buttons.as_mut() {
                btn.count = count;
                if count > 0 {
                    btn.supports_divert = supports_divert;
                    btn.supports_raw_xy = supports_raw_xy;
                    btn.supports_gestures = btn.supports_gestures && supports_raw_xy;
                    btn.controls = controls;
                }
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_SMART_SHIFT_ENHANCED) {
        if let Some(ss) = caps.smart_shift.as_mut() {
            if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
                ss.tunable_torque = (r[0] & 0x01) != 0 || ss.tunable_torque;
                if r[1] > 0 {
                    ss.auto_disengage_default = Some(r[1]);
                }
                if r[2] > 0 {
                    ss.default_torque = Some(r[2]);
                }
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_THUMB_WHEEL) {
        if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
            if let Some(tw) = caps.thumb_wheel.as_mut() {
                tw.divert = (r[2] & 0x01) != 0;
                tw.invert = (r[2] & 0x02) != 0;
                tw.touch = (r[2] & 0x04) != 0;
                tw.proxy = (r[2] & 0x08) != 0;
                tw.single_tap = (r[2] & 0x10) != 0;
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_EXTENDED_ADJUSTABLE_DPI) {
        if let Some(dpi) = caps.dpi.as_mut() {
            if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
                dpi.sensor_count = r[0].max(1);
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x01, &[0]) {
                parse_dpi_list_reply(&r, dpi);
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x02, &[0]) {
                let current = u16::from_be_bytes([r[1], r[2]]);
                let default = u16::from_be_bytes([r[3], r[4]]);
                if current > 0 {
                    dpi.current_dpi = Some(current);
                }
                if default > 0 {
                    dpi.default_dpi = Some(default);
                }
            }
        }
    } else if let Some(feat) = table.index_of(FEAT_ADJUSTABLE_DPI) {
        if let Some(dpi) = caps.dpi.as_mut() {
            if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
                dpi.sensor_count = r[0].max(1);
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x01, &[0]) {
                parse_dpi_list_reply(&r, dpi);
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x02, &[0]) {
                let current = u16::from_be_bytes([r[1], r[2]]);
                let default = u16::from_be_bytes([r[3], r[4]]);
                if current > 0 {
                    dpi.current_dpi = Some(current);
                }
                if default > 0 {
                    dpi.default_dpi = Some(default);
                }
            }
        }
    }

    if let Some(feat) = table
        .index_of(FEAT_EXTENDED_REPORT_RATE)
        .or_else(|| table.index_of(FEAT_REPORT_RATE))
    {
        if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
            let mut rates = Vec::new();
            let bitmask = r[0];
            for (bit, hz) in [
                (0, 1000u16),
                (1, 500),
                (2, 333),
                (3, 250),
                (4, 200),
                (5, 166),
                (6, 142),
                (7, 125),
            ] {
                if (bitmask & (1 << bit)) != 0 {
                    rates.push(hz);
                }
            }
            let ext_mask = r[1];
            for (bit, hz) in [(0, 2000u16), (1, 4000), (2, 8000)] {
                if (ext_mask & (1 << bit)) != 0 {
                    rates.push(hz);
                }
            }
            if !rates.is_empty() {
                rates.sort_unstable();
                caps.report_rate = Some(rates);
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_HOSTS_INFO) {
        if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
            if r[1] > 0 {
                caps.easy_switch = Some(r[1]);
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_FORCE_SENSING_BUTTON) {
        if let Ok(caps_r) = t.request(dev_idx, feat, 0x00, &[]) {
            if caps_r[0] > 0 {
                if let Ok(btn_r) = t.request(dev_idx, feat, 0x01, &[0]) {
                    let flags = u16::from_be_bytes([btn_r[0], btn_r[1]]);
                    let default_force = u16::from_be_bytes([btn_r[2], btn_r[3]]);
                    let max_force = u16::from_be_bytes([btn_r[4], btn_r[5]]);
                    let min_force = u16::from_be_bytes([btn_r[6], btn_r[7]]);
                    let current_force = t
                        .request(dev_idx, feat, 0x02, &[0])
                        .ok()
                        .map(|r| u16::from_be_bytes([r[0], r[1]]))
                        .unwrap_or(default_force);
                    caps.force_sensing = Some(ForceSensingCapability {
                        changeable: (flags & 0x01) != 0,
                        default_force,
                        min_force,
                        max_force,
                        current_force,
                    });
                }
            }
        }
    }

    if let Some(feat) = table.index_of(FEAT_ONBOARD_PROFILES) {
        if let Some(ob) = caps.onboard_profiles.as_mut() {
            if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
                ob.profile_count = r[3];
                if !table.has(FEAT_REPROG_CONTROLS_V4) {
                    if let Some(btn) = caps.buttons.as_mut() {
                        if r[5] > 0 {
                            btn.count = r[5];
                        }
                    }
                }
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x02, &[]) {
                ob.mode = Some(r[0]);
            }
            if let Ok(r) = t.request(dev_idx, feat, 0x04, &[]) {
                ob.current_profile = Some(u16::from_be_bytes([r[0], r[1]]));
            }
        }
    }
}

fn parse_dpi_list_reply(r: &[u8; 16], dpi: &mut DpiCapability) {
    let mut discrete = Vec::new();
    let mut min_dpi = None;
    let mut max_dpi = None;
    let mut step_dpi = None;
    let mut i = 1usize;
    while i + 1 < r.len() {
        let val = u16::from_be_bytes([r[i], r[i + 1]]);
        if val == 0 {
            break;
        }
        if val >= 0xe000 {
            step_dpi = Some(val & 0x1fff);
        } else {
            discrete.push(val);
            min_dpi = Some(min_dpi.map_or(val, |m: u16| m.min(val)));
            max_dpi = Some(max_dpi.map_or(val, |m: u16| m.max(val)));
        }
        i += 2;
    }
    if step_dpi.is_some() {
        dpi.min_dpi = min_dpi;
        dpi.max_dpi = max_dpi;
        dpi.step_dpi = step_dpi;
    } else if !discrete.is_empty() {
        dpi.min_dpi = min_dpi;
        dpi.max_dpi = max_dpi;
        dpi.discrete_levels = discrete;
    }
}

/// Строго read-only диагностический опрос всех поддерживаемых фич для инспектора.
pub fn inspect_device_extras(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> (Vec<CidDump>, Vec<(String, Vec<u8>)>) {
    let mut cids = Vec::new();
    let mut probes = Vec::new();

    if let Some(feat) = table.index_of(FEAT_REPROG_CONTROLS_V4) {
        if let Ok(r) = t.request(dev_idx, feat, 0x00, &[]) {
            probes.push(("0x1B04.getCount".into(), r.to_vec()));
            let count = r[0].min(32);
            for idx in 0..count {
                let Ok(info) = t.request(dev_idx, feat, 0x01, &[idx]) else {
                    break;
                };
                let cid = u16::from_be_bytes([info[0], info[1]]);
                let tid = u16::from_be_bytes([info[2], info[3]]);
                let reporting = t
                    .request(dev_idx, feat, 0x02, &[info[0], info[1]])
                    .ok()
                    .map(|rep| rep[..6].to_vec());
                cids.push(CidDump {
                    index: idx,
                    cid,
                    tid,
                    flags: info[4],
                    pos: info[5],
                    group: info[6],
                    gmask: info[7],
                    raw_flags: info[8],
                    reporting,
                });
            }
        }
    }

    let extra_queries: &[(u16, u8, &[u8], &str)] = &[
        (FEAT_HAPTICS, 0x00, &[], "0x19B0.getCapabilities"),
        (FEAT_HAPTICS, 0x01, &[], "0x19B0.getStatus"),
        (FEAT_THUMB_WHEEL, 0x00, &[], "0x2150.getInfo"),
        (FEAT_THUMB_WHEEL, 0x01, &[], "0x2150.getStatus"),
        (FEAT_SMART_SHIFT, 0x00, &[], "0x2110.getStatus"),
        (FEAT_SMART_SHIFT_ENHANCED, 0x00, &[], "0x2111.getCapabilities"),
        (FEAT_SMART_SHIFT_ENHANCED, 0x01, &[], "0x2111.getStatus"),
        (FEAT_HIRES_WHEEL, 0x00, &[], "0x2121.getCapability"),
        (FEAT_HIRES_WHEEL, 0x01, &[], "0x2121.getMode"),
        (FEAT_ADJUSTABLE_DPI, 0x00, &[], "0x2201.getSensorCount"),
        (FEAT_ADJUSTABLE_DPI, 0x01, &[0], "0x2201.getSensorDpiList"),
        (FEAT_ADJUSTABLE_DPI, 0x02, &[0], "0x2201.getSensorDpi"),
        (FEAT_EXTENDED_ADJUSTABLE_DPI, 0x00, &[], "0x2202.getSensorCount"),
        (FEAT_EXTENDED_ADJUSTABLE_DPI, 0x01, &[0], "0x2202.getSensorDpiParams"),
        (FEAT_EXTENDED_ADJUSTABLE_DPI, 0x02, &[0], "0x2202.getSensorDpi"),
        (FEAT_REPORT_RATE, 0x00, &[], "0x8060.getReportRateList"),
        (FEAT_REPORT_RATE, 0x01, &[], "0x8060.getReportRate"),
        (FEAT_EXTENDED_REPORT_RATE, 0x00, &[], "0x8061.getReportRateList"),
        (FEAT_EXTENDED_REPORT_RATE, 0x01, &[], "0x8061.getReportRate"),
        (FEAT_ONBOARD_PROFILES, 0x00, &[], "0x8100.getDescription"),
        (FEAT_ONBOARD_PROFILES, 0x02, &[], "0x8100.getMode"),
        (FEAT_ONBOARD_PROFILES, 0x04, &[], "0x8100.getCurrentProfile"),
        (FEAT_CHANGE_HOST, 0x00, &[], "0x1814.getHostInfo"),
        (FEAT_HOSTS_INFO, 0x00, &[], "0x1815.getFeatureInfo"),
        (FEAT_HOSTS_INFO, 0x01, &[0], "0x1815.getHost0Info"),
        (FEAT_HOSTS_INFO, 0x03, &[0, 0], "0x1815.getHost0Name"),
        (FEAT_PROPERTY_ACCESS, 0x00, &[], "0x0011.fn00"),
        (0x0021, 0x00, &[], "0x0021.getUniqueId"),
        (FEAT_UNIFIED_BATTERY, 0x00, &[], "0x1004.getCapabilities"),
        (FEAT_UNIFIED_BATTERY, 0x01, &[], "0x1004.getStatus"),
        (0x1701, 0x00, &[], "0x1701.fn00"),
        (FEAT_FORCE_SENSING_BUTTON, 0x00, &[], "0x19C0.getCapabilities"),
        (FEAT_FORCE_SENSING_BUTTON, 0x01, &[0], "0x19C0.getButtonCapabilities0"),
        (FEAT_FORCE_SENSING_BUTTON, 0x02, &[0], "0x19C0.getForce0"),
        (0x2250, 0x00, &[], "0x2250.fn00"),
        (FEAT_WHEEL_STATS, 0x00, &[], "0x2251.fn00"),
        (FEAT_DFU_RESUMABLE, 0x00, &[], "0x00D1.fn00"),
    ];

    for (feat_id, func, params, label) in extra_queries {
        if let Some(feat_idx) = table.index_of(*feat_id) {
            if let Ok(r) = t.request(dev_idx, feat_idx, *func, params) {
                probes.push(((*label).to_string(), r.to_vec()));
            }
        }
    }

    (cids, probes)
}

fn is_blank_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| *b == 0x00) || bytes.iter().all(|b| *b == 0xff)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockTransport {
        replies: HashMap<(u8, u8, u8, Vec<u8>), [u8; 16]>,
    }

    impl HidppTransport for MockTransport {
        fn request(
            &self,
            dev_idx: u8,
            feat_idx: u8,
            func: u8,
            params: &[u8],
        ) -> Result<[u8; 16], HidppError> {
            self.replies
                .get(&(dev_idx, feat_idx, func, params.to_vec()))
                .copied()
                .ok_or(HidppError::Protocol(0x09))
        }
    }

    fn pad16(head: &[u8]) -> [u8; 16] {
        let mut buf = [0u8; 16];
        let n = head.len().min(16);
        buf[..n].copy_from_slice(&head[..n]);
        buf
    }

    #[test]
    fn encodes_long_and_short_requests() {
        let long = encode_long_request(0x01, 0x00, 0x01, SW_ID, &[0x00, 0x00, 0xaa]);
        assert_eq!(long[0], REPORT_LONG);
        assert_eq!(long[1], 0x01);
        assert_eq!(long[2], 0x00);
        assert_eq!(long[3], 0x1b);
        assert_eq!(&long[4..7], &[0x00, 0x00, 0xaa]);

        let short = encode_short_request(0xff, 0x81, 0x00, 0x01, &[0x02]);
        assert_eq!(short, [0x10, 0xff, 0x81, 0x01, 0x02, 0x00, 0x00]);
    }

    #[test]
    fn classifies_responses_errors_notifications_and_receiver_events() {
        let mut resp = [0u8; 20];
        resp[0] = REPORT_LONG;
        resp[1] = 0x01;
        resp[2] = 0x05;
        resp[3] = (0x02 << 4) | SW_ID;
        resp[4] = 0x42;
        assert_eq!(
            classify_report(&resp),
            HidppPacket::Response {
                dev_idx: 0x01,
                feat_idx: 0x05,
                func: 0x02,
                sw_id: SW_ID,
                payload: pad16(&[0x42]),
            }
        );

        let err = [REPORT_SHORT, 0x01, 0xff, 0x05, 0x2b, 0x08, 0x00];
        assert_eq!(
            classify_report(&err),
            HidppPacket::Error {
                dev_idx: 0x01,
                feat_idx: 0x05,
                func: 0x02,
                sw_id: 0x0b,
                code: 0x08,
            }
        );

        let err10 = [REPORT_SHORT, 0xff, 0x8f, 0x81, 0x00, 0x02, 0x00];
        assert_eq!(
            classify_report(&err10),
            HidppPacket::Hidpp10Error {
                dev_idx: 0xff,
                sub_id: 0x81,
                addr: 0x00,
                code: 0x02,
            }
        );

        let mut notif = [0u8; 20];
        notif[0] = REPORT_LONG;
        notif[1] = 0x01;
        notif[2] = 0x0a;
        notif[3] = 0x10; // event 1, sw_id = 0
        notif[4] = 0x00;
        notif[5] = 0xc3;
        assert_eq!(
            classify_report(&notif),
            HidppPacket::Notification {
                dev_idx: 0x01,
                feat_idx: 0x0a,
                event_id: 0x01,
                payload: pad16(&[0x00, 0xc3]),
            }
        );

        let rcv = [REPORT_SHORT, 0x01, 0x41, 0x04, 0x12, 0x42, 0xb0];
        assert_eq!(
            classify_report(&rcv),
            HidppPacket::ReceiverEvent {
                dev_idx: 0x01,
                sub_id: 0x41,
                payload: [0x04, 0x12, 0x42, 0xb0],
            }
        );
    }

    #[test]
    fn discovers_features_and_derives_mouse_vs_keyboard_capabilities() {
        let mut replies = HashMap::new();
        replies.insert((1, 0, 1, vec![0x00, 0x00, 0xaa]), pad16(&[4, 5, 0xaa]));
        replies.insert((1, 0, 0, vec![0x00, 0x01]), pad16(&[1, 0, 0]));
        replies.insert((1, 1, 0, vec![]), pad16(&[5]));
        replies.insert((1, 1, 1, vec![1]), pad16(&[0x00, 0x01, 0x00, 0]));
        replies.insert((1, 1, 1, vec![2]), pad16(&[0x00, 0x05, 0x00, 0]));
        replies.insert((1, 1, 1, vec![3]), pad16(&[0x10, 0x04, 0x00, 1]));
        replies.insert((1, 1, 1, vec![4]), pad16(&[0x1b, 0x04, 0x00, 5]));
        replies.insert((1, 1, 1, vec![5]), pad16(&[0x19, 0xb0, 0x00, 1]));
        replies.insert((1, 2, 0, vec![]), pad16(&[11]));
        replies.insert((1, 2, 1, vec![0]), pad16(b"MX Master 4"));
        replies.insert((1, 2, 2, vec![]), pad16(&[3]));
        replies.insert((1, 3, 1, vec![]), pad16(&[84, 0, 0]));

        let t = MockTransport { replies };
        assert_eq!(ping(&t, 1), Ok((4, 5)));
        let table = enumerate_features(&t, 1).expect("table");
        assert_eq!(table.records().len(), 6);
        assert_eq!(table.index_of(FEAT_UNIFIED_BATTERY), Some(3));
        assert_eq!(table.index_of(FEAT_HAPTICS), Some(5));

        let (name, kind) = read_device_name(&t, 1, &table);
        assert_eq!(name.as_deref(), Some("MX Master 4"));
        assert_eq!(kind, Some(PeripheralKind::Mouse));

        let bat = read_battery(&t, 1, &table).expect("bat");
        assert_eq!(bat.0, 84);
        assert!(!bat.1);

        let mouse_caps = derive_capabilities(PeripheralKind::Mouse, &table);
        assert!(mouse_caps.battery);
        assert!(mouse_caps.buttons.is_some());
        assert!(mouse_caps.haptics.is_some());
        assert!(!mouse_caps.read_only);

        let kb_caps = derive_capabilities(PeripheralKind::Keyboard, &table);
        assert!(kb_caps.read_only);
    }
}
