//! Аппаратные команды HID++ 2.0 для мышей (DPI, Report Rate, SmartShift, HiRes, Haptics,
//! боковое колесо, Easy-Switch, divert кнопок 0x1B04, G-мыши 0x8110 и Onboard Profiles 0x8100).

use serde::{Deserialize, Serialize};

use super::config::{HapticsConfig, HiResWheelConfig, SmartShiftConfig, SmartShiftMode};
use super::hidpp::{
    FeatureTable, HidppError, HidppTransport, FEAT_ADJUSTABLE_DPI, FEAT_CHANGE_HOST,
    FEAT_EXTENDED_ADJUSTABLE_DPI, FEAT_EXTENDED_REPORT_RATE, FEAT_HAPTICS, FEAT_HIRES_WHEEL,
    FEAT_MOUSE_BUTTON_SPY, FEAT_ONBOARD_PROFILES, FEAT_REPORT_RATE, FEAT_REPROG_CONTROLS_V4,
    FEAT_SMART_SHIFT, FEAT_SMART_SHIFT_ENHANCED, FEAT_THUMB_WHEEL,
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

pub fn set_smart_shift(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &SmartShiftConfig,
) -> Result<(), HidppError> {
    let mode_byte = match cfg.mode {
        SmartShiftMode::Freespin => 1u8,
        SmartShiftMode::Ratchet => 2u8,
    };
    let auto_disengage = if cfg.enabled {
        sensitivity_to_auto_disengage(cfg.threshold)
    } else {
        0xff
    };
    if let Some(feat) = table.index_of(FEAT_SMART_SHIFT_ENHANCED) {
        let torque = cfg.torque.clamp(1, 100);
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

pub fn set_hires_wheel(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    cfg: &HiResWheelConfig,
) -> Result<(), HidppError> {
    let feat = table
        .index_of(FEAT_HIRES_WHEEL)
        .ok_or(HidppError::Unsupported)?;
    let flags = (u8::from(cfg.hires) << 1) | (u8::from(cfg.invert) << 2);
    t.request(dev_idx, feat, 0x02, &[flags])?;
    Ok(())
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

pub fn patch_g304_sector(
    sector: &mut [u8],
    report_rate_hz: u16,
    dpi_stages: &[u16],
    default_idx: u8,
    shift_idx: u8,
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

    let new_crc = crc_ccitt(&sector[..254]);
    let [crc_hi, crc_lo] = new_crc.to_be_bytes();
    sector[254] = crc_hi;
    sector[255] = crc_lo;
    Ok(())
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

    Ok(OnboardProfileSummary {
        onboard_mode,
        current_profile,
        profile_count,
        button_count,
        report_rate_hz: parsed.report_rate_hz,
        default_dpi_index: parsed.default_dpi_index,
        shift_dpi_index: parsed.shift_dpi_index,
        dpi_stages: parsed.dpi_stages,
    })
}

pub fn write_onboard_summary(
    t: &dyn HidppTransport,
    dev_idx: u8,
    table: &FeatureTable,
    report_rate_hz: u16,
    dpi_stages: &[u16],
    default_dpi_index: u8,
    shift_dpi_index: u8,
) -> Result<OnboardProfileSummary, HidppError> {
    let feat = table
        .index_of(FEAT_ONBOARD_PROFILES)
        .ok_or(HidppError::Unsupported)?;
    let desc = t.request(dev_idx, feat, 0x00, &[])?;
    let raw_sector_size = usize::from(u16::from_be_bytes([desc[7], desc[8]]));
    let sector_size = if raw_sector_size == 0x00ff {
        256
    } else {
        raw_sector_size.max(256)
    };
    let cur = t.request(dev_idx, feat, 0x04, &[])?;
    let current_profile = u16::from_be_bytes([cur[0], cur[1]]).max(1);

    let mut sector = read_sector(t, dev_idx, table, current_profile, sector_size)?;
    patch_g304_sector(
        &mut sector,
        report_rate_hz,
        dpi_stages,
        default_dpi_index,
        shift_dpi_index,
    )
    .map_err(|_| HidppError::Unsupported)?;
    write_sector(t, dev_idx, table, current_profile, &sector)?;
    let _ = set_current_profile(t, dev_idx, table, current_profile);
    read_onboard_summary(t, dev_idx, table)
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
        assert_eq!(calls[3], (2, 4, 0x02, vec![0x02]));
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
}
