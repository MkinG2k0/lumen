//! Универсальные типы периферии, её возможностей, телеметрии и диагностики.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeripheralKind {
    Mouse,
    Keyboard,
    Headset,
    Earbuds,
    Gamepad,
    Ups,
    Other,
}

impl PeripheralKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Headset => "headset",
            Self::Earbuds => "earbuds",
            Self::Gamepad => "gamepad",
            Self::Ups => "ups",
            Self::Other => "device",
        }
    }

    pub fn from_str_kind(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "mouse" => Self::Mouse,
            "keyboard" => Self::Keyboard,
            "headset" => Self::Headset,
            "earbuds" => Self::Earbuds,
            "gamepad" => Self::Gamepad,
            "ups" => Self::Ups,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransportKind {
    HidppBolt,
    HidppLightspeed,
    HidppUnifying,
    HidppUsb,
    HidppBle,
    Centurion,
    VendorHid,
    BluetoothClassic,
    BluetoothBle,
    AirpodsBle,
}

impl TransportKind {
    pub fn source_label(&self) -> &'static str {
        match self {
            Self::HidppBolt
            | Self::HidppLightspeed
            | Self::HidppUnifying
            | Self::HidppUsb
            | Self::HidppBle
            | Self::Centurion => "logitech",
            Self::VendorHid => "vendor_hid",
            Self::AirpodsBle => "airpods",
            Self::BluetoothClassic | Self::BluetoothBle => "bluetooth",
        }
    }

    /// Приоритет для дедупликации одного устройства по нескольким транспортам (меньше = выше приоритет).
    pub fn priority(&self) -> u8 {
        match self {
            Self::HidppUsb => 0,
            Self::HidppLightspeed => 1,
            Self::HidppBolt => 2,
            Self::HidppUnifying => 3,
            Self::Centurion => 4,
            Self::VendorHid => 5,
            Self::HidppBle => 6,
            Self::AirpodsBle => 7,
            Self::BluetoothClassic => 8,
            Self::BluetoothBle => 9,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureRecord {
    pub index: u8,
    pub id: u16,
    pub version: u8,
    pub flags: u8,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DpiCapability {
    pub extended: bool,
    pub sensor_count: u8,
    pub min_dpi: Option<u16>,
    pub max_dpi: Option<u16>,
    pub step_dpi: Option<u16>,
    pub discrete_levels: Vec<u16>,
    pub current_dpi: Option<u16>,
    pub default_dpi: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonControlInfo {
    pub cid: u16,
    pub tid: u16,
    pub flags: u8,
    pub pos: u8,
    pub group: u8,
    pub gmask: u8,
    pub divertable: bool,
    pub raw_xy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonsCapability {
    pub count: u8,
    pub supports_divert: bool,
    pub supports_raw_xy: bool,
    pub supports_gestures: bool,
    pub supports_gshift: bool,
    #[serde(default)]
    pub controls: Vec<ButtonControlInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticsCapability {
    pub feature_id: u16,
    pub version: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForceSensingCapability {
    pub changeable: bool,
    pub default_force: u16,
    pub min_force: u16,
    pub max_force: u16,
    pub current_force: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbWheelCapability {
    pub divert: bool,
    pub invert: bool,
    pub touch: bool,
    pub proxy: bool,
    pub single_tap: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartShiftCapability {
    pub feature_id: u16,
    pub version: u8,
    pub tunable_torque: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_disengage_default: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_torque: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardProfilesCapability {
    pub profile_count: u8,
    pub mode: Option<u8>,
    pub current_profile: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqCapability {
    pub bands: u8,
    pub min_db: i8,
    pub max_db: i8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCapabilities {
    pub battery: bool,
    pub dpi: Option<DpiCapability>,
    pub report_rate: Option<Vec<u16>>,
    pub buttons: Option<ButtonsCapability>,
    pub haptics: Option<HapticsCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_sensing: Option<ForceSensingCapability>,
    pub thumb_wheel: Option<ThumbWheelCapability>,
    pub smart_shift: Option<SmartShiftCapability>,
    pub hi_res_wheel: bool,
    pub easy_switch: Option<u8>,
    pub onboard_profiles: Option<OnboardProfilesCapability>,
    pub headset_eq: Option<EqCapability>,
    pub sidetone: bool,
    pub auto_sleep: bool,
    pub mic_mute_status: bool,
    pub read_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralTelemetry {
    pub percent: Option<u8>,
    pub charging: bool,
    pub charging_status: Option<String>,
    pub voltage_mv: Option<u16>,
    pub connected: bool,
    pub wireless_active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralInfo {
    pub id: String,
    pub legacy_ids: Vec<String>,
    pub name: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub model_id: Option<String>,
    pub unit_id: Option<String>,
    pub firmware: Option<String>,
    pub kind: PeripheralKind,
    pub transport: TransportKind,
    pub device_index: Option<u8>,
    pub endpoint_key: Option<String>,
    pub protocol_version: Option<String>,
    pub features: Vec<FeatureRecord>,
    pub capabilities: DeviceCapabilities,
    pub telemetry: PeripheralTelemetry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictingApp {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidInterfaceDump {
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub manufacturer: String,
    pub product: String,
    pub serial: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CidDump {
    pub index: u8,
    pub cid: u16,
    pub tid: u16,
    pub flags: u8,
    pub pos: u8,
    pub group: u8,
    pub gmask: u8,
    pub raw_flags: u8,
    pub reporting: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidppDeviceDump {
    pub endpoint_key: String,
    pub receiver_pid: u16,
    pub device_index: u8,
    pub protocol_version: String,
    pub name: String,
    pub kind: String,
    pub unit_id: Option<String>,
    pub model_id: Option<String>,
    pub firmware: Option<String>,
    pub battery: Option<(u8, bool)>,
    pub features: Vec<FeatureRecord>,
    pub cids: Vec<CidDump>,
    pub extra_probes: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CenturionDeviceDump {
    pub path: String,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
    pub dongle_features: Vec<FeatureRecord>,
    pub bridge_index: Option<u8>,
    pub child_features: Vec<FeatureRecord>,
    pub battery: Option<(u8, bool, bool)>,
    pub raw_probes: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectorReport {
    pub generated_at: u64,
    pub conflicts: Vec<ConflictingApp>,
    pub hid_interfaces: Vec<HidInterfaceDump>,
    pub hidpp_devices: Vec<HidppDeviceDump>,
    pub centurion_devices: Vec<CenturionDeviceDump>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peripheral_kind_roundtrip() {
        for kind in [
            PeripheralKind::Mouse,
            PeripheralKind::Keyboard,
            PeripheralKind::Headset,
            PeripheralKind::Earbuds,
            PeripheralKind::Gamepad,
            PeripheralKind::Ups,
            PeripheralKind::Other,
        ] {
            assert_eq!(PeripheralKind::from_str_kind(kind.as_str()), kind);
        }
    }

    #[test]
    fn transport_labels_stay_compatible() {
        assert_eq!(TransportKind::HidppBolt.source_label(), "logitech");
        assert_eq!(TransportKind::HidppLightspeed.source_label(), "logitech");
        assert_eq!(TransportKind::Centurion.source_label(), "logitech");
        assert_eq!(TransportKind::AirpodsBle.source_label(), "airpods");
        assert_eq!(TransportKind::BluetoothClassic.source_label(), "bluetooth");
    }
}
