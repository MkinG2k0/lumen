//! Протокол Logitech Centurion (usage page 0xFFA0, Report ID 0x51) для PRO X 2 LIGHTSPEED и др.

use super::hidpp::HidppError;
use super::types::FeatureRecord;

pub const CENTURION_USAGE_PAGE: u16 = 0xffa0;
pub const CENTURION_REPORT_ID: u8 = 0x51;
pub const CENTURION_SW_ID: u8 = 0x0a;
pub const CENTURION_PIDS: &[u16] = &[0x0af7];

pub const CENT_ROOT: u16 = 0x0000;
pub const CENT_FEATURE_SET: u16 = 0x0001;
pub const CENT_DEVICE_INFO: u16 = 0x0002;
pub const CENT_MESSAGE_BRIDGE: u16 = 0x0003;
pub const CENT_DEVICE_NAME: u16 = 0x0100;
pub const CENT_BATTERY_STATUS: u16 = 0x0104;
pub const CENT_AUTO_SLEEP: u16 = 0x0105;
pub const CENT_AUTO_SLEEP_V2: u16 = 0x0108;
pub const CENT_GENERIC_DFU: u16 = 0x010a;
pub const CENT_AUDIO_EQ: u16 = 0x0601;
pub const CENT_SIDETONE: u16 = 0x0602;
pub const CENT_MIC_MUTE: u16 = 0x0603;
pub const CENT_HEADSET_SIDETONE: u16 = 0x0604;
pub const CENT_HEADSET_ONBOARD_EQ: u16 = 0x0636;

pub fn centurion_feature_name(id: u16) -> &'static str {
    match id {
        CENT_ROOT => "CentRoot",
        CENT_FEATURE_SET => "CentFeatureSet",
        CENT_DEVICE_INFO => "CentDeviceInfo",
        CENT_MESSAGE_BRIDGE => "CentMessageBridge",
        0x0004 => "CentFwInfo",
        CENT_DEVICE_NAME => "CentDeviceName",
        0x0101 => "CentConnectionState",
        0x0102 => "CentWirelessState",
        CENT_BATTERY_STATUS => "CentBatteryStatus",
        CENT_AUTO_SLEEP | CENT_AUTO_SLEEP_V2 => "CentAutoSleep",
        CENT_GENERIC_DFU => "CentGenericDfu",
        0x0600 => "CentAudioControl",
        CENT_AUDIO_EQ => "CentEq",
        CENT_SIDETONE => "HeadsetMicSnr",
        CENT_MIC_MUTE => "CentMicMute",
        CENT_HEADSET_SIDETONE => "HeadsetAudioSidetone",
        0x0605 => "CentVoicePrompt",
        0x0606 => "CentSurround",
        0x0607 => "CentMicSettings",
        0x0608 => "CentHeadsetAudioV2",
        CENT_HEADSET_ONBOARD_EQ => "HeadsetOnboardEq",
        _ => "Unknown",
    }
}

pub fn looks_like_centurion_product(name: Option<&str>) -> bool {
    let lower = name.unwrap_or("").to_ascii_lowercase();
    lower.contains("pro x 2") || lower.contains("pro x2")
}

pub fn encode_direct(feat_idx: u8, func: u8, sw_id: u8, params: &[u8]) -> [u8; 64] {
    let mut tx = [0u8; 64];
    let take = params.len().min(59);
    tx[0] = CENTURION_REPORT_ID;
    tx[1] = (3 + take) as u8;
    tx[2] = 0x00;
    tx[3] = feat_idx;
    tx[4] = ((func & 0x0f) << 4) | (sw_id & 0x0f);
    tx[5..5 + take].copy_from_slice(&params[..take]);
    tx
}

pub fn encode_bridged(
    bridge_idx: u8,
    inner_feat_idx: u8,
    inner_func: u8,
    sw_id: u8,
    params: &[u8],
) -> [u8; 64] {
    let take = params.len().min(54);
    let inner_len = (3 + take) as u8;
    let mut bridged = Vec::with_capacity(2 + usize::from(inner_len));
    bridged.push(0x00);
    bridged.push(inner_len);
    bridged.push(0x00);
    bridged.push(inner_feat_idx);
    bridged.push(((inner_func & 0x0f) << 4) | (sw_id & 0x0f));
    bridged.extend_from_slice(&params[..take]);
    encode_direct(bridge_idx, 0x01, sw_id, &bridged)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CenturionPacket {
    DirectResponse {
        cpl: u8,
        feat_idx: u8,
        func: u8,
        sw_id: u8,
        payload: Vec<u8>,
    },
    BridgedResponse {
        bridge_idx: u8,
        outer_func: u8,
        outer_sw_id: u8,
        inner_feat_idx: u8,
        inner_func: u8,
        inner_sw_id: u8,
        payload: Vec<u8>,
    },
    PowerEvent {
        online: bool,
        raw: Vec<u8>,
    },
    Error {
        feat_idx: u8,
        func_sw: u8,
        code: u8,
    },
    Ignore,
}

pub fn classify_centurion(rx: &[u8]) -> CenturionPacket {
    if rx.len() < 5 || rx[0] != CENTURION_REPORT_ID {
        return CenturionPacket::Ignore;
    }
    let msg_len = usize::from(rx[1]);
    if msg_len < 3 || 2 + msg_len > rx.len() {
        // Fallback: некоторые пакеты имеют неполную длину буфера, проверяем известное событие питания.
        if rx.len() >= 7 && rx[1] == 0x05 && rx[6] == 0x00 {
            return CenturionPacket::PowerEvent {
                online: false,
                raw: rx[..7].to_vec(),
            };
        }
        return CenturionPacket::Ignore;
    }

    let frame = &rx[2..2 + msg_len];
    let cpl = frame[0];
    let feat_idx = frame[1];
    let func_sw = frame[2];
    let func = (func_sw >> 4) & 0x0f;
    let sw_id = func_sw & 0x0f;
    let body = &frame[3..];

    // Unsolicited power event: headset off (0x51 0x05 ... [6]==0x00)
    if rx[1] == 0x05 && rx.get(6) == Some(&0x00) && feat_idx == 0x00 && sw_id == 0 {
        return CenturionPacket::PowerEvent {
            online: false,
            raw: rx[..7].to_vec(),
        };
    }

    if feat_idx == 0xff {
        return CenturionPacket::Error {
            feat_idx: body.first().copied().unwrap_or(0),
            func_sw: body.get(1).copied().unwrap_or(0),
            code: body.get(2).copied().unwrap_or(0),
        };
    }

    // Bridged payload: [0x00, inner_len, inner_cpl(0x00), inner_feat, inner_func_sw, ...inner_params]
    if body.len() >= 5 && body[0] == 0x00 {
        let inner_len = usize::from(body[1]);
        if inner_len >= 3 && 2 + inner_len <= body.len() {
            let inner = &body[2..2 + inner_len];
            let inner_feat_idx = inner[1];
            let inner_func_sw = inner[2];
            return CenturionPacket::BridgedResponse {
                bridge_idx: feat_idx,
                outer_func: func,
                outer_sw_id: sw_id,
                inner_feat_idx,
                inner_func: (inner_func_sw >> 4) & 0x0f,
                inner_sw_id: inner_func_sw & 0x0f,
                payload: inner[3..].to_vec(),
            };
        }
    }

    CenturionPacket::DirectResponse {
        cpl,
        feat_idx,
        func,
        sw_id,
        payload: body.to_vec(),
    }
}

pub trait CenturionTransport {
    fn request_direct(
        &self,
        feat_idx: u8,
        func: u8,
        params: &[u8],
    ) -> Result<Vec<u8>, HidppError>;

    fn request_bridged(
        &self,
        bridge_idx: u8,
        inner_feat_idx: u8,
        inner_func: u8,
        params: &[u8],
    ) -> Result<Vec<u8>, HidppError>;
}

pub fn discover_dongle_features(
    t: &dyn CenturionTransport,
) -> Result<(Vec<FeatureRecord>, Option<u8>), HidppError> {
    let root = t.request_direct(0x00, 0x00, &CENT_FEATURE_SET.to_be_bytes())?;
    let fset_idx = *root.first().ok_or(HidppError::Unsupported)?;
    if fset_idx == 0 {
        return Err(HidppError::Unsupported);
    }
    let count_reply = t.request_direct(fset_idx, 0x00, &[])?;
    let count = count_reply.first().copied().unwrap_or(0).min(64);
    let mut features = vec![FeatureRecord {
        index: 0,
        id: CENT_ROOT,
        version: 0,
        flags: 0,
        name: centurion_feature_name(CENT_ROOT).to_string(),
    }];
    let mut bridge_idx = None;

    for idx in 1..=count {
        let Ok(entry) = t.request_direct(fset_idx, 0x01, &[idx]) else {
            break;
        };
        if entry.len() < 3 {
            break;
        }
        // Формат Centurion getFeatureID: [countdown, id_hi, id_lo, version]
        let id = u16::from_be_bytes([entry[1], entry[2]]);
        let flags = entry[0];
        let version = entry.get(3).copied().unwrap_or(0);
        if id == CENT_MESSAGE_BRIDGE {
            bridge_idx = Some(idx);
        }
        features.push(FeatureRecord {
            index: idx,
            id,
            version,
            flags,
            name: centurion_feature_name(id).to_string(),
        });
    }

    Ok((features, bridge_idx))
}

pub fn discover_child_features(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
) -> Result<Vec<FeatureRecord>, HidppError> {
    let root = t.request_bridged(bridge_idx, 0x00, 0x00, &CENT_FEATURE_SET.to_be_bytes())?;
    let fset_idx = *root.first().ok_or(HidppError::Unsupported)?;
    if fset_idx == 0 {
        return Err(HidppError::Unsupported);
    }
    let count_reply = t.request_bridged(bridge_idx, fset_idx, 0x00, &[])?;
    let count = count_reply.first().copied().unwrap_or(0).min(64);
    let mut features = vec![FeatureRecord {
        index: 0,
        id: CENT_ROOT,
        version: 0,
        flags: 0,
        name: centurion_feature_name(CENT_ROOT).to_string(),
    }];

    for idx in 1..=count {
        let Ok(entry) = t.request_bridged(bridge_idx, fset_idx, 0x01, &[idx]) else {
            break;
        };
        if entry.len() < 3 {
            break;
        }
        // Формат Centurion getFeatureID: [countdown, id_hi, id_lo, version]
        let id = u16::from_be_bytes([entry[1], entry[2]]);
        let flags = entry[0];
        let version = entry.get(3).copied().unwrap_or(0);
        features.push(FeatureRecord {
            index: idx,
            id,
            version,
            flags,
            name: centurion_feature_name(id).to_string(),
        });
    }

    Ok(features)
}

/// Возвращает `Some((percent, charging, online))`, либо `None` если ответа нет.
pub fn read_battery(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    battery_idx: u8,
) -> Option<(u8, bool, bool)> {
    match t.request_bridged(bridge_idx, battery_idx, 0x00, &[]) {
        Ok(payload) => {
            let percent = *payload.first()?;
            if percent == 0 || percent > 100 {
                return None;
            }
            let charging = payload.get(2).copied().unwrap_or(0) == 0x02;
            Some((percent, charging, true))
        }
        Err(HidppError::Disconnected) => Some((0, false, false)),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn bridged_battery_packet_matches_legacy_hid_bytes() {
        let pkt = encode_bridged(0x03, 0x04, 0x00, CENTURION_SW_ID, &[]);
        assert_eq!(
            &pkt[..10],
            &[0x51, 0x08, 0x00, 0x03, 0x1a, 0x00, 0x03, 0x00, 0x04, 0x0a]
        );
        assert!(pkt[10..].iter().all(|b| *b == 0));
    }

    #[test]
    fn classifies_bridged_battery_and_power_off() {
        let mut rx = [0u8; 64];
        rx[0] = 0x51;
        rx[1] = 0x0b;
        rx[2] = 0x00;
        rx[3] = 0x03;
        rx[4] = 0x00;
        rx[5] = 0x00;
        rx[6] = 0x06;
        rx[7] = 0x00;
        rx[8] = 0x04;
        rx[9] = 0x0a;
        rx[10] = 76;
        rx[11] = 0x00;
        rx[12] = 0x02;

        assert_eq!(
            classify_centurion(&rx),
            CenturionPacket::BridgedResponse {
                bridge_idx: 0x03,
                outer_func: 0x00,
                outer_sw_id: 0x00,
                inner_feat_idx: 0x04,
                inner_func: 0x00,
                inner_sw_id: 0x0a,
                payload: vec![76, 0x00, 0x02],
            }
        );

        let off = [0x51, 0x05, 0x00, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(
            classify_centurion(&off),
            CenturionPacket::PowerEvent {
                online: false,
                raw: off.to_vec(),
            }
        );
    }

    struct MockCenturion {
        direct: HashMap<(u8, u8, Vec<u8>), Vec<u8>>,
        bridged: HashMap<(u8, u8, u8, Vec<u8>), Vec<u8>>,
    }

    impl CenturionTransport for MockCenturion {
        fn request_direct(
            &self,
            feat_idx: u8,
            func: u8,
            params: &[u8],
        ) -> Result<Vec<u8>, HidppError> {
            self.direct
                .get(&(feat_idx, func, params.to_vec()))
                .cloned()
                .ok_or(HidppError::Unsupported)
        }

        fn request_bridged(
            &self,
            bridge_idx: u8,
            inner_feat_idx: u8,
            inner_func: u8,
            params: &[u8],
        ) -> Result<Vec<u8>, HidppError> {
            self.bridged
                .get(&(bridge_idx, inner_feat_idx, inner_func, params.to_vec()))
                .cloned()
                .ok_or(HidppError::Unsupported)
        }
    }

    #[test]
    fn discovers_dongle_and_child_features_and_reads_battery() {
        let mut direct = HashMap::new();
        direct.insert((0, 0, CENT_FEATURE_SET.to_be_bytes().to_vec()), vec![1]);
        direct.insert((1, 0, vec![]), vec![3]);
        direct.insert((1, 1, vec![1]), vec![3, 0x00, 0x01, 0]);
        direct.insert((1, 1, vec![2]), vec![2, 0x01, 0x00, 0]);
        direct.insert((1, 1, vec![3]), vec![1, 0x00, 0x03, 0]);

        let mut bridged = HashMap::new();
        bridged.insert((3, 0, 0, CENT_FEATURE_SET.to_be_bytes().to_vec()), vec![1]);
        bridged.insert((3, 1, 0, vec![]), vec![4]);
        bridged.insert((3, 1, 1, vec![1]), vec![4, 0x00, 0x01, 0]);
        bridged.insert((3, 1, 1, vec![2]), vec![3, 0x01, 0x04, 0]);
        bridged.insert((3, 1, 1, vec![3]), vec![2, 0x06, 0x02, 0]);
        bridged.insert((3, 1, 1, vec![4]), vec![1, 0x06, 0x36, 0]);
        bridged.insert((3, 2, 0, vec![]), vec![82, 0, 0]);

        let mock = MockCenturion { direct, bridged };
        let (dongle, bridge_idx) = discover_dongle_features(&mock).expect("dongle");
        assert_eq!(bridge_idx, Some(3));
        assert_eq!(dongle.len(), 4);
        assert_eq!(dongle[3].id, CENT_MESSAGE_BRIDGE);

        let child = discover_child_features(&mock, 3).expect("child");
        assert_eq!(child.len(), 5);
        assert_eq!(child[2].id, CENT_BATTERY_STATUS);
        assert_eq!(child[3].id, CENT_SIDETONE);
        assert_eq!(child[4].id, 0x0636);
        assert_eq!(read_battery(&mock, 3, 2), Some((82, false, true)));
    }
}
