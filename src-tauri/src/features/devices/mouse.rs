//! Аппаратные команды HID++ 2.0 для мышей (DPI, Report Rate, SmartShift, HiRes, Haptics,
//! боковое колесо, Easy-Switch, divert кнопок 0x1B04, G-мыши 0x8110 и Onboard Profiles 0x8100).

use serde::{Deserialize, Serialize};

use super::config::{
    ActionSpec, ButtonBinding, HapticsConfig, HiResWheelConfig, MediaCommand, MouseBtn,
    MouseProfile, SmartShiftConfig, SmartShiftMode, SystemCommand,
};
use super::hidpp::{
    FeatureTable, HidppError, HidppTransport, FEAT_ADJUSTABLE_DPI, FEAT_CHANGE_HOST,
    FEAT_EXTENDED_ADJUSTABLE_DPI, FEAT_EXTENDED_REPORT_RATE, FEAT_FORCE_SENSING_BUTTON,
    FEAT_HAPTICS, FEAT_HIRES_WHEEL, FEAT_MOUSE_BUTTON_SPY, FEAT_ONBOARD_PROFILES,
    FEAT_REPORT_RATE, FEAT_REPROG_CONTROLS_V4, FEAT_SMART_SHIFT, FEAT_SMART_SHIFT_ENHANCED,
    FEAT_THUMB_WHEEL,
};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticWaveform {
    pub id: u8,
    pub name: &'static str,
}

#[allow(dead_code)]
pub const HAPTIC_WAVEFORMS: &[HapticWaveform] = &[
    HapticWaveform { id: 0, name: "Sharp State Change" },
    HapticWaveform { id: 1, name: "Damp State Change" },
    HapticWaveform { id: 2, name: "Sharp Collision" },
    HapticWaveform { id: 3, name: "Damp Collision" },
    HapticWaveform { id: 4, name: "Subtle Collision" },
    HapticWaveform { id: 5, name: "Happy Alert" },
    HapticWaveform { id: 6, name: "Angry Alert" },
    HapticWaveform { id: 7, name: "Completed" },
    HapticWaveform { id: 8, name: "Square" },
    HapticWaveform { id: 9, name: "Wave" },
    HapticWaveform { id: 10, name: "Firework" },
    HapticWaveform { id: 11, name: "Mad" },
    HapticWaveform { id: 12, name: "Knock" },
    HapticWaveform { id: 13, name: "Jingle" },
    HapticWaveform { id: 14, name: "Ringing" },
];

pub fn get_dpi(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<(u16, u16), HidppError> {
    let feat = table
        .index_of(FEAT_EXTENDED_ADJUSTABLE_DPI)
        .or_else(|| table.index_of(FEAT_ADJUSTABLE_DPI))
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x02, &[0])?;
    let current = u16::from_be_bytes([r[1], r[2]]);
    let default = u16::from_be_bytes([r[3], r[4]]);
    Ok((current, default))
}

pub fn set_dpi(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    dpi: u16,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_EXTENDED_ADJUSTABLE_DPI)
        .or_else(|| table.index_of(FEAT_ADJUSTABLE_DPI))
        .ok_or(HidppError::Unsupported)?;
    let [hi, lo] = dpi.to_be_bytes();
    t.request(dev_idx, feat, 0x03, &[0x00, hi, lo])?;
    Ok(())
}

pub fn hz_to_interval_ms(hz: u16) -> u8 {
    match hz {
        1000 => 1,
        500 => 2,
        333 => 3,
        250 => 4,
        200 => 5,
        166 => 6,
        142 => 7,
        125 => 8,
        _ => 1,
    }
}

pub fn interval_ms_to_hz(ms: u8) -> u16 {
    match ms {
        1 => 1000,
        2 => 500,
        3 => 333,
        4 => 250,
        5 => 200,
        6 => 166,
        7 => 142,
        8 => 125,
        _ => 1000,
    }
}

#[allow(dead_code)]
pub fn get_report_rate(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<u16, HidppError> {
    if let Some(feat) = table.index_of(FEAT_EXTENDED_REPORT_RATE) {
        let r = t.request(dev_idx, feat, 0x01, &[])?;
        return Ok(match r[0] {
            0 => 125,
            1 => 250,
            2 => 500,
            3 => 1000,
            4 => 2000,
            5 => 4000,
            6 => 8000,
            _ => 1000,
        });
    }
    let feat = table
        .index_of(FEAT_REPORT_RATE)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x01, &[])?;
    Ok(interval_ms_to_hz(r[0]))
}

pub fn set_report_rate(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    hz: u16,
) -> Result<(), HidppError> {
    if let Some(feat) = table.index_of(FEAT_EXTENDED_REPORT_RATE) {
        let code = match hz {
            125 => 0,
            250 => 1,
            500 => 2,
            1000 => 3,
            2000 => 4,
            4000 => 5,
            8000 => 6,
            _ => 3,
        };
        t.request(dev_idx, feat, 0x02, &[code])?;
        return Ok(());
    }
    let feat = table
        .index_of(FEAT_REPORT_RATE)
        .ok_or(HidppError::Unsupported)?;
    t.request(dev_idx, feat, 0x02, &[hz_to_interval_ms(hz)])?;
    Ok(())
}

/// Конвертирует процент чувствительности SmartShift (0..=100%, как в Logi Options+)
/// в порог `auto_disengage` HID++ (8..=50 четверть-оборотов/с: меньше число = легче срывается в свободный ход).
pub fn sensitivity_to_auto_disengage(sensitivity_pct: u8) -> u8 {
    let pct = u16::from(sensitivity_pct.min(100));
    let inverted = 100u16.saturating_sub(pct);
    (8 + (inverted * 42 + 50) / 100) as u8
}

pub fn smart_shift_params(cfg: &SmartShiftConfig) -> (u8, u8, u8) {
    let mode_byte = match cfg.mode {
        SmartShiftMode::Freespin => 1u8,
        SmartShiftMode::Ratchet => 2u8,
    };
    let auto_disengage = if cfg.enabled {
        sensitivity_to_auto_disengage(cfg.threshold)
    } else {
        0xff
    };
    let torque = cfg.torque.clamp(1, 100);
    (mode_byte, auto_disengage, torque)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartShiftHardwareState {
    pub mode_byte: u8,
    pub auto_disengage: u8,
    pub torque: Option<u8>,
}

pub fn get_smart_shift(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<SmartShiftHardwareState, HidppError> {
    if let Some(feat) = table.index_of(FEAT_SMART_SHIFT_ENHANCED) {
        let r = t.request(dev_idx, feat, 0x01, &[])?;
        return Ok(SmartShiftHardwareState {
            mode_byte: r[0],
            auto_disengage: r[1],
            torque: Some(r[2]),
        });
    }
    let feat = table
        .index_of(FEAT_SMART_SHIFT)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x00, &[])?;
    Ok(SmartShiftHardwareState {
        mode_byte: r[0],
        auto_disengage: r[1],
        torque: None,
    })
}

pub fn smart_shift_matches(hw: &SmartShiftHardwareState, cfg: &SmartShiftConfig) -> bool {
    let (mode_byte, auto_disengage, torque) = smart_shift_params(cfg);
    if hw.mode_byte != mode_byte || hw.auto_disengage != auto_disengage {
        return false;
    }
    if let Some(hw_torque) = hw.torque {
        if hw_torque != 0 && hw_torque != torque {
            return false;
        }
    }
    true
}

/// Записывает SmartShift (0x2111 / 0x2110) только если аппаратное состояние реально отличается,
/// чтобы не дёргать электромагнит скролла на каждом рестарте или пробуждении мыши.
pub fn sync_smart_shift(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &SmartShiftConfig,
) -> Result<(), HidppError> {
    match get_smart_shift(t, dev_idx, table) {
        Ok(hw) if smart_shift_matches(&hw, cfg) => Ok(()),
        Ok(_) => set_smart_shift(t, dev_idx, table, cfg),
        Err(HidppError::Protocol(0x02 | 0x03 | 0x04)) => set_smart_shift(t, dev_idx, table, cfg),
        Err(err) => Err(err),
    }
}

pub fn set_smart_shift(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &SmartShiftConfig,
) -> Result<(), HidppError> {
    let (mode_byte, auto_disengage, torque) = smart_shift_params(cfg);
    if let Some(feat) = table.index_of(FEAT_SMART_SHIFT_ENHANCED) {
        // В фиче 0x2111: 0x00 = getCapabilities, 0x01 = getRatchetControlMode, 0x02 = setRatchetControlMode.
        t.request(dev_idx, feat, 0x02, &[mode_byte, auto_disengage, torque])?;
        return Ok(());
    }
    let feat = table
        .index_of(FEAT_SMART_SHIFT)
        .ok_or(HidppError::Unsupported)?;
    t.request(
        dev_idx,
        feat,
        0x01,
        &[mode_byte, auto_disengage, auto_disengage],
    )?;
    Ok(())
}

pub fn get_hires_wheel_multiplier(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> u8 {
    let Some(feat) = table.index_of(FEAT_HIRES_WHEEL) else {
        return 8;
    };
    t.request(dev_idx, feat, 0x00, &[])
        .ok()
        .map(|r| r[0])
        .filter(|&m| m > 0)
        .unwrap_or(8)
}

pub fn get_hires_wheel_mode(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<u8, HidppError> {
    let feat = table
        .index_of(FEAT_HIRES_WHEEL)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x01, &[])?;
    Ok(r[0])
}

pub fn set_hires_wheel(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &HiResWheelConfig,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_HIRES_WHEEL)
        .ok_or(HidppError::Unsupported)?;
    // При включённой плавной прокрутке перехватываем колесо в HID++ (bit 0 = target),
    // иначе Windows принимает каждый микротик high-res как целый щелчок (8x-15x ускорение).
    let flags = u8::from(cfg.hires) | (u8::from(cfg.hires) << 1) | (u8::from(cfg.invert) << 2);
    t.request(dev_idx, feat, 0x02, &[flags])?;
    Ok(())
}

pub fn parse_hires_wheel_event(payload: &[u8; 16]) -> (bool, i16) {
    let hires = (payload[0] & 0x10) != 0;
    let delta_v = i16::from_be_bytes([payload[1], payload[2]]);
    (hires, delta_v)
}

pub fn set_haptics(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &HapticsConfig,
) -> Result<(), HidppError> {
    let feat = table.index_of(FEAT_HAPTICS).ok_or(HidppError::Unsupported)?;
    let flags = u8::from(cfg.enabled) | (u8::from(cfg.power_save) << 1);
    t.request(dev_idx, feat, 0x02, &[flags, cfg.level.min(100)])?;
    Ok(())
}

pub fn play_haptic_waveform(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    waveform_id: u8,
) -> Result<(), HidppError> {
    let feat = table.index_of(FEAT_HAPTICS).ok_or(HidppError::Unsupported)?;
    t.request(dev_idx, feat, 0x04, &[waveform_id.min(14)])?;
    Ok(())
}

pub fn get_button_force(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    button_idx: u8,
) -> Result<u16, HidppError> {
    let feat = table
        .index_of(FEAT_FORCE_SENSING_BUTTON)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x02, &[button_idx])?;
    Ok(u16::from_be_bytes([r[0], r[1]]))
}

pub fn set_button_force(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    button_idx: u8,
    force: u16,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_FORCE_SENSING_BUTTON)
        .ok_or(HidppError::Unsupported)?;
    let [hi, lo] = force.to_be_bytes();
    t.request(dev_idx, feat, 0x03, &[button_idx, hi, lo])?;
    Ok(())
}

pub fn get_thumb_wheel_diverted(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<bool, HidppError> {
    let feat = table
        .index_of(FEAT_THUMB_WHEEL)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x01, &[])?;
    Ok((r[0] & 0x01) != 0)
}

pub fn set_thumb_wheel(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    divert: bool,
    invert: bool,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_THUMB_WHEEL)
        .ok_or(HidppError::Unsupported)?;
    t.request(
        dev_idx,
        feat,
        0x02,
        &[u8::from(divert), u8::from(invert)],
    )?;
    Ok(())
}

pub fn switch_host(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    host_idx: u8,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_CHANGE_HOST)
        .ok_or(HidppError::Unsupported)?;
    t.request(dev_idx, feat, 0x01, &[host_idx])?;
    Ok(())
}

pub fn get_cid_reporting(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cid: u16,
) -> Result<(bool, bool), HidppError> {
    let feat = table
        .index_of(FEAT_REPROG_CONTROLS_V4)
        .ok_or(HidppError::Unsupported)?;
    let [cid_hi, cid_lo] = cid.to_be_bytes();
    let r = t.request(dev_idx, feat, 0x02, &[cid_hi, cid_lo])?;
    Ok(((r[2] & 0x01) != 0, (r[2] & 0x10) != 0))
}

pub fn set_cid_reporting(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cid: u16,
    divert: bool,
    raw_xy: bool,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_REPROG_CONTROLS_V4)
        .ok_or(HidppError::Unsupported)?;
    let [cid_hi, cid_lo] = cid.to_be_bytes();
    let flags = 0x02 | u8::from(divert) | 0x20 | (u8::from(raw_xy) << 4);
    t.request(dev_idx, feat, 0x03, &[cid_hi, cid_lo, flags, 0x00, 0x00])?;
    Ok(())
}

pub fn parse_diverted_buttons_event(payload: &[u8; 16]) -> Vec<u16> {
    let mut out = Vec::new();
    for i in 0..4 {
        let cid = u16::from_be_bytes([payload[i * 2], payload[i * 2 + 1]]);
        if cid == 0 {
            break;
        }
        out.push(cid);
    }
    out
}

pub fn parse_raw_xy_event(payload: &[u8; 16]) -> (i16, i16) {
    let dx = i16::from_be_bytes([payload[0], payload[1]]);
    let dy = i16::from_be_bytes([payload[2], payload[3]]);
    (dx, dy)
}

pub fn parse_thumb_wheel_event(payload: &[u8; 16]) -> (i16, u8) {
    let rotation = i16::from_be_bytes([payload[0], payload[1]]);
    let status = payload[3];
    (rotation, status)
}

pub fn start_button_spy(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_MOUSE_BUTTON_SPY)
        .ok_or(HidppError::Unsupported)?;
    t.request(dev_idx, feat, 0x01, &[])?;
    Ok(())
}

pub fn stop_button_spy(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_MOUSE_BUTTON_SPY)
        .ok_or(HidppError::Unsupported)?;
    t.request(dev_idx, feat, 0x02, &[])?;
    Ok(())
}

pub fn set_button_mapping(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    mapping: &[u8],
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_MOUSE_BUTTON_SPY)
        .ok_or(HidppError::Unsupported)?;
    let mut params = Vec::with_capacity(1 + mapping.len().min(15));
    params.push(0x00);
    params.extend_from_slice(&mapping[..mapping.len().min(15)]);
    t.request(dev_idx, feat, 0x04, &params)?;
    Ok(())
}

pub fn parse_button_spy_event(payload: &[u8; 16]) -> u16 {
    u16::from_le_bytes([payload[0], payload[1]])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardProfileSummary {
    pub onboard_mode: bool,
    pub current_profile: u16,
    pub profile_count: u8,
    pub button_count: u8,
    pub report_rate_hz: u16,
    pub default_dpi_index: u8,
    pub shift_dpi_index: u8,
    pub dpi_stages: Vec<u16>,
    #[serde(default)]
    pub profile_format: u8,
    #[serde(default)]
    pub writable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G304SectorInfo {
    pub report_rate_hz: u16,
    pub default_dpi_index: u8,
    pub shift_dpi_index: u8,
    pub dpi_stages: Vec<u16>,
}

pub fn crc_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn get_onboard_mode(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<bool, HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let r = t.request(dev_idx, feat, 0x02, &[])?;
    Ok(r[0] == 1)
}

pub fn set_onboard_mode(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    onboard: bool,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let mode = if onboard { 1u8 } else { 2u8 };
    t.request(dev_idx, feat, 0x01, &[mode])?;
    Ok(())
}

pub fn set_current_profile(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    profile_id: u16,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let [hi, lo] = profile_id.to_be_bytes();
    t.request(dev_idx, feat, 0x03, &[hi, lo])?;
    Ok(())
}

pub fn read_sector(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    sector: u16,
    size: usize,
) -> Result<Vec<u8>, HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let [sec_hi, sec_lo] = sector.to_be_bytes();
    let mut out = Vec::with_capacity(size);
    let mut offset = 0usize;
    while offset < size {
        let [off_hi, off_lo] = (offset as u16).to_be_bytes();
        let chunk = t.request(dev_idx, feat, 0x05, &[sec_hi, sec_lo, off_hi, off_lo])?;
        let take = (size - offset).min(16);
        out.extend_from_slice(&chunk[..take]);
        offset += take;
    }
    Ok(out)
}

pub fn write_sector(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    sector: u16,
    data: &[u8],
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let [sec_hi, sec_lo] = sector.to_be_bytes();
    let [len_hi, len_lo] = (data.len() as u16).to_be_bytes();
    t.request(dev_idx, feat, 0x06, &[sec_hi, sec_lo, 0x00, 0x00, len_hi, len_lo])?;

    for chunk in data.chunks(16) {
        let mut padded = [0u8; 16];
        padded[..chunk.len()].copy_from_slice(chunk);
        t.request(dev_idx, feat, 0x07, &padded)?;
    }

    t.request(dev_idx, feat, 0x08, &[])?;
    Ok(())
}

pub fn parse_g304_sector(sector: &[u8]) -> Option<G304SectorInfo> {
    if sector.len() < 256 {
        return None;
    }
    let expected_crc = u16::from_be_bytes([sector[254], sector[255]]);
    let actual_crc = crc_ccitt(&sector[..254]);
    if expected_crc != actual_crc {
        return None;
    }
    let report_rate_hz = interval_ms_to_hz(sector[0]);
    let default_dpi_index = sector[1].min(4);
    let shift_dpi_index = sector[2].min(4);
    let mut dpi_stages = Vec::new();
    for i in 0..5 {
        let off = 3 + i * 2;
        let val = u16::from_le_bytes([sector[off], sector[off + 1]]);
        if val > 0 {
            dpi_stages.push(val);
        }
    }
    Some(G304SectorInfo {
        report_rate_hz,
        default_dpi_index,
        shift_dpi_index,
        dpi_stages,
    })
}

fn hid_keyboard_usage(raw: &str) -> Option<u8> {
    let token = raw.strip_prefix("key").unwrap_or(raw);
    match token {
        "a" => Some(0x04),
        "b" => Some(0x05),
        "c" => Some(0x06),
        "d" => Some(0x07),
        "e" => Some(0x08),
        "f" => Some(0x09),
        "g" => Some(0x0a),
        "h" => Some(0x0b),
        "i" => Some(0x0c),
        "j" => Some(0x0d),
        "k" => Some(0x0e),
        "l" => Some(0x0f),
        "m" => Some(0x10),
        "n" => Some(0x11),
        "o" => Some(0x12),
        "p" => Some(0x13),
        "q" => Some(0x14),
        "r" => Some(0x15),
        "s" => Some(0x16),
        "t" => Some(0x17),
        "u" => Some(0x18),
        "v" => Some(0x19),
        "w" => Some(0x1a),
        "x" => Some(0x1b),
        "y" => Some(0x1c),
        "z" => Some(0x1d),
        "1" | "digit1" => Some(0x1e),
        "2" | "digit2" => Some(0x1f),
        "3" | "digit3" => Some(0x20),
        "4" | "digit4" => Some(0x21),
        "5" | "digit5" => Some(0x22),
        "6" | "digit6" => Some(0x23),
        "7" | "digit7" => Some(0x24),
        "8" | "digit8" => Some(0x25),
        "9" | "digit9" => Some(0x26),
        "0" | "digit0" => Some(0x27),
        "enter" | "return" => Some(0x28),
        "escape" | "esc" => Some(0x29),
        "backspace" => Some(0x2a),
        "tab" => Some(0x2b),
        "space" => Some(0x2c),
        "-" | "minus" => Some(0x2d),
        "=" | "equal" => Some(0x2e),
        "[" | "bracketleft" => Some(0x2f),
        "]" | "bracketright" => Some(0x30),
        "\\" | "backslash" => Some(0x31),
        ";" | "semicolon" => Some(0x33),
        "'" | "quote" => Some(0x34),
        "`" | "backquote" => Some(0x35),
        "," | "comma" => Some(0x36),
        "." | "period" => Some(0x37),
        "/" | "slash" => Some(0x38),
        "capslock" => Some(0x39),
        "printscreen" | "prtsc" => Some(0x46),
        "insert" | "ins" => Some(0x49),
        "home" => Some(0x4a),
        "pageup" | "pgup" => Some(0x4b),
        "delete" | "del" => Some(0x4c),
        "end" => Some(0x4d),
        "pagedown" | "pgdn" => Some(0x4e),
        "arrowright" | "right" => Some(0x4f),
        "arrowleft" | "left" => Some(0x50),
        "arrowdown" | "down" => Some(0x51),
        "arrowup" | "up" => Some(0x52),
        other if other.starts_with('f') => {
            let n: u8 = other[1..].parse().ok()?;
            match n {
                1..=12 => Some(0x3a + (n - 1)),
                13..=24 => Some(0x68 + (n - 13)),
                _ => None,
            }
        }
        other if other.starts_with("numpad") => {
            let n: u8 = other.strip_prefix("numpad")?.parse().ok()?;
            match n {
                1..=9 => Some(0x59 + (n - 1)),
                0 => Some(0x62),
                _ => None,
            }
        }
        _ => None,
    }
}

fn encode_hotkey_onboard(raw: &str) -> Result<[u8; 4], String> {
    let mut mods = 0u8;
    let mut usage = None;
    for part in raw.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => mods |= 0x01,
            "shift" => mods |= 0x02,
            "alt" | "option" => mods |= 0x04,
            "super" | "win" | "meta" | "cmd" | "command" => mods |= 0x08,
            other => {
                if usage.is_none() {
                    usage = Some(
                        hid_keyboard_usage(other)
                            .ok_or_else(|| format!("Клавиша «{part}» не поддерживается памятью мыши"))?,
                    );
                }
            }
        }
    }
    let key = usage.ok_or_else(|| "Укажите клавишу для хоткея перед записью в память".to_string())?;
    Ok([0x80, 0x02, mods, key])
}

pub fn encode_onboard_button(spec: &ActionSpec, button_idx: usize) -> Result<[u8; 4], String> {
    match spec {
        ActionSpec::Default => Ok(match button_idx {
            0 => [0x80, 0x01, 0x00, 0x01],
            1 => [0x80, 0x01, 0x00, 0x02],
            2 => [0x80, 0x01, 0x00, 0x04],
            3 => [0x80, 0x01, 0x00, 0x10],
            4 => [0x80, 0x01, 0x00, 0x08],
            _ => [0x90, 0x05, 0x00, 0x00],
        }),
        ActionSpec::None => Ok([0x80, 0x00, 0x00, 0x00]),
        ActionSpec::MouseButton { button } => {
            let mask = match button {
                MouseBtn::Left => 0x01,
                MouseBtn::Right => 0x02,
                MouseBtn::Middle => 0x04,
                MouseBtn::Back => 0x08,
                MouseBtn::Forward => 0x10,
            };
            Ok([0x80, 0x01, 0x00, mask])
        }
        ActionSpec::Media { command } => {
            let usage: u16 = match command {
                MediaCommand::PlayPause => 0x00cd,
                MediaCommand::NextTrack => 0x00b5,
                MediaCommand::PrevTrack => 0x00b6,
                MediaCommand::Stop => 0x00b7,
                MediaCommand::Mute => 0x00e2,
                MediaCommand::VolumeUp => 0x00e9,
                MediaCommand::VolumeDown => 0x00ea,
            };
            let [hi, lo] = usage.to_be_bytes();
            Ok([0x80, 0x03, hi, lo])
        }
        ActionSpec::Hotkey { keys } => encode_hotkey_onboard(keys),
        ActionSpec::System { command } => {
            let keys = match command {
                SystemCommand::ShowDesktop => "super+d",
                SystemCommand::TaskView => "super+tab",
                SystemCommand::LockScreen => "super+l",
                SystemCommand::SwitchDesktopLeft => "ctrl+super+arrowleft",
                SystemCommand::SwitchDesktopRight => "ctrl+super+arrowright",
            };
            encode_hotkey_onboard(keys)
        }
        ActionSpec::DpiUp => Ok([0x90, 0x03, 0x00, 0x00]),
        ActionSpec::DpiDown => Ok([0x90, 0x04, 0x00, 0x00]),
        ActionSpec::DpiCycle => Ok([0x90, 0x05, 0x00, 0x00]),
        ActionSpec::DpiShift { .. } => Ok([0x90, 0x07, 0x00, 0x00]),
        ActionSpec::GShift => Ok([0x90, 0x0b, 0x00, 0x00]),
        ActionSpec::Lumen { .. } => {
            Err("Действия Lumen работают только в режиме ПК (при запущенном приложении)".into())
        }
        ActionSpec::SwitchHost { .. } => {
            Err("Переключение ПК через Lumen работает только в режиме ПК (при запущенном приложении)".into())
        }
        ActionSpec::Gesture { .. } => {
            Err("Жесты работают только в режиме ПК (при запущенном приложении)".into())
        }
        ActionSpec::RadialMenu { .. } => {
            Err("Actions Ring работает только в режиме ПК (при запущенном приложении)".into())
        }
    }
}

fn onboard_slot_index_for_cid(cid: u16) -> Option<usize> {
    match cid {
        0x0101..=0x0110 => Some(usize::from(cid - 0x0101)),
        1..=16 => Some(usize::from(cid - 1)),
        0x0050 => Some(0),
        0x0051 => Some(1),
        0x0052 => Some(2),
        0x0056 => Some(3),
        0x0053 => Some(4),
        0x00fd | 0x00c4 => Some(5),
        _ => None,
    }
}

pub fn patch_onboard_sector(
    sector: &mut [u8],
    report_rate_hz: u16,
    dpi_stages: &[u16],
    default_idx: u8,
    shift_idx: u8,
    buttons: &[ButtonBinding],
    button_count: u8,
) -> Result<(), String> {
    if sector.len() < 256 {
        return Err("Размер сектора меньше 256 байт".into());
    }
    let expected_crc = u16::from_be_bytes([sector[254], sector[255]]);
    let actual_crc = crc_ccitt(&sector[..254]);
    if expected_crc != actual_crc {
        return Err("Контрольная сумма onboard-профиля не совпадает".into());
    }
    if dpi_stages.is_empty() {
        return Err("Нужна хотя бы одна ступень DPI".into());
    }

    sector[0] = hz_to_interval_ms(report_rate_hz);
    let max_idx = (dpi_stages.len().min(5) - 1) as u8;
    sector[1] = default_idx.min(max_idx);
    sector[2] = shift_idx.min(max_idx);

    for i in 0..5 {
        let val = dpi_stages.get(i).copied().unwrap_or(0);
        let [lo, hi] = val.to_le_bytes();
        let off = 3 + i * 2;
        sector[off] = lo;
        sector[off + 1] = hi;
    }

    let max_buttons = usize::from(button_count.min(16));
    for binding in buttons {
        let Some(slot) = onboard_slot_index_for_cid(binding.cid) else {
            continue;
        };
        if slot >= max_buttons {
            continue;
        }
        let encoded = encode_onboard_button(&binding.normal, slot)?;
        let off = 32 + slot * 4;
        sector[off..off + 4].copy_from_slice(&encoded);
        if let Some(gshift) = &binding.gshift {
            let encoded_gs = encode_onboard_button(gshift, slot)?;
            let goff = 96 + slot * 4;
            sector[goff..goff + 4].copy_from_slice(&encoded_gs);
        }
    }

    let new_crc = crc_ccitt(&sector[..254]);
    let [crc_hi, crc_lo] = new_crc.to_be_bytes();
    sector[254] = crc_hi;
    sector[255] = crc_lo;
    Ok(())
}

#[allow(dead_code)]
pub fn patch_g304_sector(
    sector: &mut [u8],
    report_rate_hz: u16,
    dpi_stages: &[u16],
    default_idx: u8,
    shift_idx: u8,
) -> Result<(), String> {
    patch_onboard_sector(sector, report_rate_hz, dpi_stages, default_idx, shift_idx, &[], 6)
}

pub fn read_onboard_summary(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
) -> Result<OnboardProfileSummary, HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let desc = t.request(dev_idx, feat, 0x00, &[])?;
    let profile_format = desc[1];
    let profile_count = desc[3];
    let button_count = desc[5];
    let raw_sector_size = usize::from(u16::from_be_bytes([desc[7], desc[8]]));
    let sector_size = if raw_sector_size == 0x00ff {
        256
    } else {
        raw_sector_size.max(256)
    };

    let onboard_mode = get_onboard_mode(t, dev_idx, table)?;
    let cur = t.request(dev_idx, feat, 0x04, &[])?;
    let current_profile = u16::from_be_bytes([cur[0], cur[1]]).max(1);
    let sector = read_sector(t, dev_idx, table, current_profile, sector_size)?;
    let parsed = parse_g304_sector(&sector).ok_or(HidppError::Unsupported)?;
    let writable = (1..=4).contains(&profile_format);

    Ok(OnboardProfileSummary {
        onboard_mode,
        current_profile,
        profile_count,
        button_count,
        report_rate_hz: parsed.report_rate_hz,
        default_dpi_index: parsed.default_dpi_index,
        shift_dpi_index: parsed.shift_dpi_index,
        dpi_stages: parsed.dpi_stages,
        profile_format,
        writable,
    })
}

pub fn write_onboard_profile(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
) -> Result<OnboardProfileSummary, String> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or_else(|| "Мышь не поддерживает встроенную память".to_string())?;
    let desc = t
        .request(dev_idx, feat, 0x00, &[])
        .map_err(|e| e.to_string())?;
    let profile_format = desc[1];
    if !(1..=4).contains(&profile_format) {
        return Err(format!(
            "Формат встроенного профиля v{profile_format} пока не поддерживается для записи"
        ));
    }
    let button_count = desc[5];
    let raw_sector_size = usize::from(u16::from_be_bytes([desc[7], desc[8]]));
    let sector_size = if raw_sector_size == 0x00ff {
        256
    } else {
        raw_sector_size.max(256)
    };
    let cur = t
        .request(dev_idx, feat, 0x04, &[])
        .map_err(|e| e.to_string())?;
    let current_profile = u16::from_be_bytes([cur[0], cur[1]]).max(1);

    let mut sector =
        read_sector(t, dev_idx, table, current_profile, sector_size).map_err(|e| e.to_string())?;
    let parsed = parse_g304_sector(&sector)
        .ok_or_else(|| "Не удалось прочитать текущий профиль памяти мыши".to_string())?;

    let report_rate_hz = profile.report_rate.unwrap_or(parsed.report_rate_hz);
    let mut dpi_stages = profile
        .dpi
        .as_ref()
        .map(|d| d.stages.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| parsed.dpi_stages.clone());
    if dpi_stages.is_empty() {
        dpi_stages.push(800);
    }

    let active_dpi = profile
        .dpi
        .as_ref()
        .map(|d| d.active_dpi)
        .filter(|&d| d > 0);
    let default_idx = if let Some(active) = active_dpi {
        if let Some(pos) = dpi_stages.iter().position(|&s| s == active) {
            pos as u8
        } else {
            let pos = dpi_stages
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.abs_diff(active))
                .map(|(i, _)| i)
                .unwrap_or(0);
            dpi_stages[pos] = active;
            pos as u8
        }
    } else {
        parsed
            .default_dpi_index
            .min(dpi_stages.len().saturating_sub(1) as u8)
    };
    let shift_idx = profile
        .dpi
        .as_ref()
        .and_then(|d| d.shift_dpi)
        .and_then(|sd| dpi_stages.iter().position(|&s| s == sd).map(|i| i as u8))
        .unwrap_or(parsed.shift_dpi_index)
        .min(dpi_stages.len().saturating_sub(1) as u8);

    patch_onboard_sector(
        &mut sector,
        report_rate_hz,
        &dpi_stages,
        default_idx,
        shift_idx,
        &profile.buttons,
        button_count,
    )?;

    write_sector(t, dev_idx, table, current_profile, &sector).map_err(|e| e.to_string())?;
    set_current_profile(t, dev_idx, table, current_profile).map_err(|e| e.to_string())?;
    set_onboard_mode(t, dev_idx, table, true).map_err(|e| e.to_string())?;
    read_onboard_summary(t, dev_idx, table).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::devices::hidpp::feature_name;
    use crate::features::devices::types::FeatureRecord;
    use std::cell::RefCell;

    struct RecordingTransport {
        calls: RefCell<Vec<(u8, u8, u8, Vec<u8>)>>,
    }

    impl RecordingTransport {
        fn new() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl HidppTransport for RecordingTransport {
        fn request(
            &self,
            dev_idx: u8,
            feat_idx: u8,
            func: u8,
            params: &[u8],
        ) -> Result<[u8; 16], HidppError> {
            self.calls
                .borrow_mut()
                .push((dev_idx, feat_idx, func, params.to_vec()));
            Ok([0u8; 16])
        }
    }

    fn sample_table() -> FeatureTable {
        let recs = vec![
            (1, FEAT_ADJUSTABLE_DPI),
            (2, FEAT_REPORT_RATE),
            (3, FEAT_SMART_SHIFT_ENHANCED),
            (4, FEAT_HIRES_WHEEL),
            (5, FEAT_HAPTICS),
            (6, FEAT_THUMB_WHEEL),
            (7, FEAT_REPROG_CONTROLS_V4),
            (8, FEAT_MOUSE_BUTTON_SPY),
        ]
        .into_iter()
        .map(|(index, id)| FeatureRecord {
            index,
            id,
            version: 1,
            flags: 0,
            name: feature_name(id).into(),
        })
        .collect();
        FeatureTable::from_records(recs)
    }

    #[test]
    fn encodes_mouse_hidpp_commands() {
        let t = RecordingTransport::new();
        let table = sample_table();

        set_dpi(&t, 2, &table, 1600).unwrap();
        set_report_rate(&t, 2, &table, 500).unwrap();
        set_smart_shift(
            &t,
            2,
            &table,
            &SmartShiftConfig {
                enabled: true,
                mode: SmartShiftMode::Ratchet,
                threshold: 83,
                torque: 75,
            },
        )
        .unwrap();
        set_hires_wheel(
            &t,
            2,
            &table,
            &HiResWheelConfig {
                hires: true,
                invert: false,
            },
        )
        .unwrap();
        set_haptics(
            &t,
            2,
            &table,
            &HapticsConfig {
                enabled: true,
                level: 45,
                power_save: true,
                on_gesture: true,
                gesture_waveform: 4,
                alerts: None,
                edges: None,
            },
        )
        .unwrap();
        play_haptic_waveform(&t, 2, &table, 4).unwrap();
        set_thumb_wheel(&t, 2, &table, true, false).unwrap();
        set_cid_reporting(&t, 2, &table, 0x00c3, true, true).unwrap();
        set_button_mapping(&t, 1, &table, &[1, 2, 3, 0, 0, 6]).unwrap();

        let calls = t.calls.borrow();
        assert_eq!(calls[0], (2, 1, 0x03, vec![0x00, 0x06, 0x40]));
        assert_eq!(calls[1], (2, 2, 0x02, vec![2]));
        assert_eq!(calls[2], (2, 3, 0x02, vec![2, 15, 75]));
        assert_eq!(calls[3], (2, 4, 0x02, vec![0x03]));
        assert_eq!(calls[4], (2, 5, 0x02, vec![0x03, 45]));
        assert_eq!(calls[5], (2, 5, 0x04, vec![4]));
        assert_eq!(calls[6], (2, 6, 0x02, vec![1, 0]));
        assert_eq!(calls[7], (2, 7, 0x03, vec![0x00, 0xc3, 0x33, 0x00, 0x00]));
        assert_eq!(calls[8], (1, 8, 0x04, vec![0x00, 1, 2, 3, 0, 0, 6]));
    }

    #[test]
    fn parses_events_correctly() {
        let mut btn_payload = [0u8; 16];
        btn_payload[0..4].copy_from_slice(&[0x00, 0xc3, 0x01, 0xa0]);
        assert_eq!(parse_diverted_buttons_event(&btn_payload), vec![0x00c3, 0x01a0]);

        let mut xy_payload = [0u8; 16];
        xy_payload[0..4].copy_from_slice(&[0xff, 0xf6, 0x00, 0x14]); // -10, +20
        assert_eq!(parse_raw_xy_event(&xy_payload), (-10, 20));

        let mut tw_payload = [0u8; 16];
        tw_payload[0..4].copy_from_slice(&[0xff, 0xf1, 0x00, 0x02]); // -15, active
        assert_eq!(parse_thumb_wheel_event(&tw_payload), (-15, 2));

        let mut hr_payload = [0u8; 16];
        hr_payload[0..3].copy_from_slice(&[0x11, 0xff, 0xf8]); // hires=true, delta=-8
        assert_eq!(parse_hires_wheel_event(&hr_payload), (true, -8));
    }

    #[test]
    fn g304_sector_crc_parse_and_patch_roundtrip() {
        let mut sector = vec![0u8; 256];
        sector[0] = 1; // 1000 Hz
        sector[1] = 1; // default index 1 (900)
        sector[2] = 0; // shift index 0 (400)
        for (i, &dpi) in [400u16, 900, 1600, 3200].iter().enumerate() {
            let [lo, hi] = dpi.to_le_bytes();
            sector[3 + i * 2] = lo;
            sector[3 + i * 2 + 1] = hi;
        }
        let crc = crc_ccitt(&sector[..254]);
        let [hi, lo] = crc.to_be_bytes();
        sector[254] = hi;
        sector[255] = lo;

        let parsed = parse_g304_sector(&sector).expect("valid crc");
        assert_eq!(parsed.report_rate_hz, 1000);
        assert_eq!(parsed.default_dpi_index, 1);
        assert_eq!(parsed.shift_dpi_index, 0);
        assert_eq!(parsed.dpi_stages, vec![400, 900, 1600, 3200]);

        patch_g304_sector(&mut sector, 500, &[800, 1200, 2400], 2, 0).expect("patch");
        let reparsed = parse_g304_sector(&sector).expect("valid patched crc");
        assert_eq!(reparsed.report_rate_hz, 500);
        assert_eq!(reparsed.default_dpi_index, 2);
        assert_eq!(reparsed.shift_dpi_index, 0);
        assert_eq!(reparsed.dpi_stages, vec![800, 1200, 2400]);

        sector[10] ^= 0xff;
        assert!(parse_g304_sector(&sector).is_none());
    }

    #[test]
    fn encodes_and_patches_onboard_buttons_matching_g304_layout() {
        assert_eq!(
            encode_onboard_button(
                &ActionSpec::Media {
                    command: MediaCommand::PlayPause,
                },
                5
            )
            .unwrap(),
            [0x80, 0x03, 0x00, 0xcd]
        );
        assert_eq!(
            encode_onboard_button(
                &ActionSpec::Hotkey {
                    keys: "ctrl+shift+tab".into(),
                },
                3
            )
            .unwrap(),
            [0x80, 0x02, 0x03, 0x2b]
        );
        assert_eq!(
            encode_onboard_button(&ActionSpec::DpiCycle, 5).unwrap(),
            [0x90, 0x05, 0x00, 0x00]
        );
        assert_eq!(
            encode_onboard_button(&ActionSpec::Default, 3).unwrap(),
            [0x80, 0x01, 0x00, 0x10]
        );
        assert_eq!(
            encode_onboard_button(&ActionSpec::Default, 4).unwrap(),
            [0x80, 0x01, 0x00, 0x08]
        );
        assert!(encode_onboard_button(
            &ActionSpec::Lumen {
                action: "panel.toggle".into(),
            },
            3
        )
        .is_err());

        let mut sector = vec![0xffu8; 256];
        sector[0] = 1;
        sector[1] = 0;
        sector[2] = 0;
        sector[3..5].copy_from_slice(&800u16.to_le_bytes());
        let crc = crc_ccitt(&sector[..254]);
        sector[254..256].copy_from_slice(&crc.to_be_bytes());

        let bindings = vec![
            ButtonBinding {
                cid: 0x0104,
                normal: ActionSpec::Hotkey {
                    keys: "ctrl+tab".into(),
                },
                gshift: None,
                haptic: None,
            },
            ButtonBinding {
                cid: 0x0105,
                normal: ActionSpec::Default,
                gshift: None,
                haptic: None,
            },
            ButtonBinding {
                cid: 0x0106,
                normal: ActionSpec::Media {
                    command: MediaCommand::PlayPause,
                },
                gshift: None,
                haptic: None,
            },
        ];

        patch_onboard_sector(&mut sector, 1000, &[400, 800, 1600], 1, 0, &bindings, 6).unwrap();
        assert!(parse_g304_sector(&sector).is_some());
        // Slot 3 (0x0104) at offset 32 + 3*4 = 44
        assert_eq!(&sector[44..48], &[0x80, 0x02, 0x01, 0x2b]);
        // Slot 4 (0x0105) at offset 32 + 4*4 = 48 -> Back (0x08)
        assert_eq!(&sector[48..52], &[0x80, 0x01, 0x00, 0x08]);
        // Slot 5 (0x0106) at offset 32 + 5*4 = 52 -> Play/Pause (0x00CD)
        assert_eq!(&sector[52..56], &[0x80, 0x03, 0x00, 0xcd]);
    }

    #[test]
    fn reads_and_sets_force_sensing_button_threshold() {
        struct ForceMockTransport {
            calls: RefCell<Vec<(u8, u8, u8, Vec<u8>)>>,
        }

        impl HidppTransport for ForceMockTransport {
            fn request(
                &self,
                dev_idx: u8,
                feat_idx: u8,
                func: u8,
                params: &[u8],
            ) -> Result<[u8; 16], HidppError> {
                self.calls
                    .borrow_mut()
                    .push((dev_idx, feat_idx, func, params.to_vec()));
                let mut reply = [0u8; 16];
                if func == 0x02 {
                    reply[0] = 0x0f;
                    reply[1] = 0x96; // 3990
                }
                Ok(reply)
            }
        }

        let t = ForceMockTransport {
            calls: RefCell::new(Vec::new()),
        };
        let table = FeatureTable::from_records(vec![FeatureRecord {
            index: 12,
            id: FEAT_FORCE_SENSING_BUTTON,
            version: 0,
            flags: 0,
            name: "ForceSensingButton".into(),
        }]);

        let cur = get_button_force(&t, 2, &table, 0).unwrap();
        assert_eq!(cur, 3990);

        set_button_force(&t, 2, &table, 0, 4988).unwrap();
        let calls = t.calls.borrow();
        assert_eq!(calls[0], (2, 12, 0x02, vec![0]));
        assert_eq!(calls[1], (2, 12, 0x03, vec![0, 0x13, 0x7c]));
    }

    #[test]
    fn reads_divert_and_wheel_status_registers() {
        struct ReadbackTransport;
        impl HidppTransport for ReadbackTransport {
            fn request(
                &self,
                _dev_idx: u8,
                feat_idx: u8,
                func: u8,
                _params: &[u8],
            ) -> Result<[u8; 16], HidppError> {
                let mut reply = [0u8; 16];
                match (feat_idx, func) {
                    (4, 0x01) => reply[0] = 0x03, // HiResWheel: target + hires
                    (6, 0x01) => reply[0] = 0x01, // ThumbWheel: diverted
                    (7, 0x02) => {
                        reply[0] = 0x00;
                        reply[1] = 0xc3;
                        reply[2] = 0x11; // divert + rawXY
                    }
                    _ => {}
                }
                Ok(reply)
            }
        }

        let t = ReadbackTransport;
        let table = sample_table();
        assert_eq!(get_hires_wheel_mode(&t, 1, &table), Ok(0x03));
        assert_eq!(get_thumb_wheel_diverted(&t, 1, &table), Ok(true));
        assert_eq!(get_cid_reporting(&t, 1, &table, 0x00c3), Ok((true, true)));
    }

    #[test]
    fn sync_smart_shift_skips_write_when_hardware_already_matches() {
        struct SmartShiftMock {
            mode: RefCell<[u8; 3]>,
            writes: RefCell<usize>,
            fail_get: RefCell<Option<HidppError>>,
        }

        impl HidppTransport for SmartShiftMock {
            fn request(
                &self,
                _dev_idx: u8,
                _feat_idx: u8,
                func: u8,
                params: &[u8],
            ) -> Result<[u8; 16], HidppError> {
                match func {
                    0x01 => {
                        if let Some(err) = self.fail_get.borrow().clone() {
                            return Err(err);
                        }
                        let m = *self.mode.borrow();
                        let mut reply = [0u8; 16];
                        reply[0..3].copy_from_slice(&m);
                        Ok(reply)
                    }
                    0x02 => {
                        *self.writes.borrow_mut() += 1;
                        *self.mode.borrow_mut() = [params[0], params[1], params[2]];
                        Ok([0u8; 16])
                    }
                    _ => Ok([0u8; 16]),
                }
            }
        }

        let table = sample_table();
        let cfg = SmartShiftConfig {
            enabled: true,
            mode: SmartShiftMode::Ratchet,
            threshold: 83,
            torque: 75,
        };
        let t = SmartShiftMock {
            mode: RefCell::new([2, 15, 75]),
            writes: RefCell::new(0),
            fail_get: RefCell::new(None),
        };

        // Already matches -> zero writes (no magnetic wheel twitch on restart/wake).
        sync_smart_shift(&t, 1, &table, &cfg).unwrap();
        assert_eq!(*t.writes.borrow(), 0);

        // Changing torque triggers one write, then subsequent sync skips write again.
        let mut updated = cfg.clone();
        updated.torque = 60;
        sync_smart_shift(&t, 1, &table, &updated).unwrap();
        assert_eq!(*t.writes.borrow(), 1);
        sync_smart_shift(&t, 1, &table, &updated).unwrap();
        assert_eq!(*t.writes.borrow(), 1);

        // Transient read timeout does NOT blindly send a write.
        *t.fail_get.borrow_mut() = Some(HidppError::Timeout);
        let mut changed = updated.clone();
        changed.torque = 40;
        assert_eq!(sync_smart_shift(&t, 1, &table, &changed), Err(HidppError::Timeout));
        assert_eq!(*t.writes.borrow(), 1);
    }
}
