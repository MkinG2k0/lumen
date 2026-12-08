//! Драйвер гарнитур Logitech Centurion (PRO X 2 LIGHTSPEED): 5-полосный EQ, Sidetone, автосон, микрофон.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::centurion::{
    CenturionTransport, CENT_AUDIO_EQ, CENT_AUTO_SLEEP, CENT_AUTO_SLEEP_V2,
    CENT_HEADSET_ONBOARD_EQ, CENT_HEADSET_SIDETONE, CENT_MIC_MUTE, CENT_SIDETONE,
};
use super::config::{self, DeviceConfig, EqPreset, HeadsetConfig};
use super::hidpp::HidppError;
use super::session;
use super::types::FeatureRecord;

#[allow(dead_code)]
pub const EQ_BAND_LABELS: [&str; 5] = ["80 Гц", "240 Гц", "750 Гц", "2.2 кГц", "6.6 кГц"];

pub fn builtin_presets() -> Vec<EqPreset> {
    vec![
        EqPreset {
            id: "flat".into(),
            name: "Плоский".into(),
            bands: [0, 0, 0, 0, 0],
        },
        EqPreset {
            id: "gaming_music".into(),
            name: "Игры и музыка".into(),
            bands: [7, 4, -10, -12, -2],
        },
        EqPreset {
            id: "fps".into(),
            name: "FPS / Шаги".into(),
            bands: [-2, 0, 3, 5, 2],
        },
        EqPreset {
            id: "bass".into(),
            name: "Усиление баса".into(),
            bands: [5, 3, 0, 0, 1],
        },
        EqPreset {
            id: "voice".into(),
            name: "Голос / Общение".into(),
            bands: [-3, 1, 4, 2, -1],
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadsetState {
    pub device_id: String,
    pub name: String,
    pub online: bool,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    pub eq_enabled: bool,
    pub eq_preset_id: String,
    pub eq_bands: [i8; 5],
    pub presets: Vec<EqPreset>,
    pub sidetone: u8,
    pub auto_sleep_minutes: u16,
    pub mic_volume: Option<u8>,
    pub mic_muted: Option<bool>,
    pub mic_endpoint_name: Option<String>,
    pub hw_mic_muted: Option<bool>,
}

pub fn find_feature_index(features: &[FeatureRecord], id: u16) -> Option<u8> {
    features.iter().find(|f| f.id == id).map(|f| f.index)
}

fn clamp_bands(bands: [i8; 5]) -> [i8; 5] {
    [
        bands[0].clamp(-12, 12),
        bands[1].clamp(-12, 12),
        bands[2].clamp(-12, 12),
        bands[3].clamp(-12, 12),
        bands[4].clamp(-12, 12),
    ]
}

pub fn read_eq_bands(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
) -> Result<[i8; 5], HidppError> {
    let feat = find_feature_index(features, CENT_HEADSET_ONBOARD_EQ)
        .or_else(|| find_feature_index(features, CENT_AUDIO_EQ))
        .ok_or(HidppError::Unsupported)?;

    let raw = match t.request_bridged(bridge_idx, feat, 0x00, &[]) {
        Ok(p) if p.len() >= 5 => p,
        _ => t.request_bridged(bridge_idx, feat, 0x01, &[0x00])?,
    };

    let slice = if raw.len() >= 6 {
        &raw[1..6]
    } else if raw.len() >= 5 {
        &raw[0..5]
    } else {
        return Err(HidppError::Unsupported);
    };

    Ok(clamp_bands([
        slice[0] as i8,
        slice[1] as i8,
        slice[2] as i8,
        slice[3] as i8,
        slice[4] as i8,
    ]))
}

pub fn write_eq_bands(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
    bands: [i8; 5],
) -> Result<(), HidppError> {
    let feat = find_feature_index(features, CENT_HEADSET_ONBOARD_EQ)
        .or_else(|| find_feature_index(features, CENT_AUDIO_EQ))
        .ok_or(HidppError::Unsupported)?;
    let clamped = clamp_bands(bands);
    let params = [
        0x00,
        clamped[0] as u8,
        clamped[1] as u8,
        clamped[2] as u8,
        clamped[3] as u8,
        clamped[4] as u8,
    ];
    match t.request_bridged(bridge_idx, feat, 0x01, &params) {
        Ok(_) => Ok(()),
        Err(HidppError::Protocol(_)) => {
            t.request_bridged(bridge_idx, feat, 0x02, &params)?;
            Ok(())
        }
        Err(err) => Err(err),
    }
}

pub fn read_sidetone(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
) -> Result<u8, HidppError> {
    let feat = find_feature_index(features, CENT_HEADSET_SIDETONE)
        .or_else(|| find_feature_index(features, CENT_SIDETONE))
        .ok_or(HidppError::Unsupported)?;
    let raw = t.request_bridged(bridge_idx, feat, 0x00, &[])?;
    let val = raw.first().copied().ok_or(HidppError::Unsupported)?;
    Ok(val.min(100))
}

pub fn write_sidetone(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
    level: u8,
) -> Result<(), HidppError> {
    let feat = find_feature_index(features, CENT_HEADSET_SIDETONE)
        .or_else(|| find_feature_index(features, CENT_SIDETONE))
        .ok_or(HidppError::Unsupported)?;
    t.request_bridged(bridge_idx, feat, 0x01, &[level.min(100)])?;
    Ok(())
}

pub fn read_auto_sleep_minutes(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
) -> Result<u16, HidppError> {
    let feat = find_feature_index(features, CENT_AUTO_SLEEP_V2)
        .or_else(|| find_feature_index(features, CENT_AUTO_SLEEP))
        .ok_or(HidppError::Unsupported)?;
    let raw = t.request_bridged(bridge_idx, feat, 0x00, &[])?;
    let val = raw.first().copied().ok_or(HidppError::Unsupported)?;
    Ok(u16::from(val))
}

pub fn write_auto_sleep_minutes(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
    minutes: u16,
) -> Result<(), HidppError> {
    let feat = find_feature_index(features, CENT_AUTO_SLEEP_V2)
        .or_else(|| find_feature_index(features, CENT_AUTO_SLEEP))
        .ok_or(HidppError::Unsupported)?;
    t.request_bridged(bridge_idx, feat, 0x01, &[minutes.min(255) as u8])?;
    Ok(())
}

pub fn read_hw_mic_muted(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
) -> Option<bool> {
    let feat = find_feature_index(features, CENT_MIC_MUTE)
        .or_else(|| find_feature_index(features, CENT_SIDETONE))?;
    let raw = t.request_bridged(bridge_idx, feat, 0x00, &[]).ok()?;
    raw.first().map(|&b| b != 0)
}

pub fn apply_headset_config(
    t: &dyn CenturionTransport,
    bridge_idx: u8,
    features: &[FeatureRecord],
    cfg: &HeadsetConfig,
) {
    let bands = if cfg.eq_enabled { cfg.eq_bands } else { [0; 5] };
    let _ = write_eq_bands(t, bridge_idx, features, bands);
    let _ = write_sidetone(t, bridge_idx, features, cfg.sidetone);
    let _ = write_auto_sleep_minutes(t, bridge_idx, features, cfg.auto_sleep_minutes);
}

fn load_or_default_headset_cfg(root: &Path, device_id: &str) -> HeadsetConfig {
    let cfg = config::load(root);
    cfg.devices
        .get(device_id)
        .and_then(|d| d.headset.clone())
        .unwrap_or_default()
}

fn save_headset_cfg(root: &Path, device_id: &str, name: &str, headset_cfg: HeadsetConfig) -> Result<(), String> {
    let mut cfg = config::load(root);
    let entry = cfg
        .devices
        .entry(device_id.to_string())
        .or_insert_with(|| DeviceConfig {
            device_id: device_id.to_string(),
            name: name.to_string(),
            enabled: true,
            active_profile_id: "default".into(),
            profiles: Vec::new(),
            headset: None,
        });
    entry.name = name.to_string();
    entry.headset = Some(headset_cfg);
    config::save(root, &cfg)
}

pub fn read_headset_state(root: &Path, device_id: &str) -> Result<HeadsetState, String> {
    let mut saved = load_or_default_headset_cfg(root, device_id);
    let mut presets = builtin_presets();
    presets.extend(saved.custom_presets.clone());

    let (name, online, battery_percent, charging, hw_mic_muted) =
        if let Some((session, bridge_idx, features, info)) =
            session::manager().lookup_centurion(device_id)
        {
            let online = info.telemetry.wireless_active;
            if online {
                if let Ok(live_eq) = read_eq_bands(&*session, bridge_idx, &features) {
                    saved.eq_bands = live_eq;
                }
                if let Ok(live_side) = read_sidetone(&*session, bridge_idx, &features) {
                    saved.sidetone = live_side;
                }
                if let Ok(live_sleep) = read_auto_sleep_minutes(&*session, bridge_idx, &features) {
                    saved.auto_sleep_minutes = live_sleep;
                }
            }
            let hw_muted = if online {
                read_hw_mic_muted(&*session, bridge_idx, &features)
            } else {
                None
            };
            (
                info.name,
                online,
                info.telemetry.percent,
                info.telemetry.charging,
                hw_muted,
            )
        } else {
            let name = config::load(root)
                .devices
                .get(device_id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "PRO X 2 LIGHTSPEED".to_string());
            (name, false, None, false, None)
        };

    let (mic_endpoint_name, mic_volume, mic_muted) =
        match crate::features::audio::mic_state(Some(&name)) {
            Ok((ep_name, vol, muted)) => (Some(ep_name), Some(vol), Some(muted)),
            Err(_) => (None, saved.mic_volume, saved.mic_muted),
        };

    Ok(HeadsetState {
        device_id: device_id.to_string(),
        name,
        online,
        battery_percent,
        charging,
        eq_enabled: saved.eq_enabled,
        eq_preset_id: saved.eq_preset_id,
        eq_bands: saved.eq_bands,
        presets,
        sidetone: saved.sidetone,
        auto_sleep_minutes: saved.auto_sleep_minutes,
        mic_volume,
        mic_muted,
        mic_endpoint_name,
        hw_mic_muted,
    })
}

pub fn update_eq(
    root: &Path,
    device_id: &str,
    bands: [i8; 5],
    preset_id: Option<String>,
) -> Result<HeadsetState, String> {
    let clamped = clamp_bands(bands);
    let mut saved = load_or_default_headset_cfg(root, device_id);
    saved.eq_bands = clamped;
    saved.eq_enabled = true;
    if let Some(id) = preset_id {
        saved.eq_preset_id = id;
    }

    let mut name = "PRO X 2 LIGHTSPEED".to_string();
    if let Some((session, bridge_idx, features, info)) =
        session::manager().lookup_centurion(device_id)
    {
        name = info.name;
        if info.telemetry.wireless_active {
            write_eq_bands(&*session, bridge_idx, &features, clamped).map_err(|e| e.to_string())?;
        }
    }
    save_headset_cfg(root, device_id, &name, saved)?;
    read_headset_state(root, device_id)
}

pub fn update_sidetone(root: &Path, device_id: &str, level: u8) -> Result<HeadsetState, String> {
    let level = level.min(100);
    let mut saved = load_or_default_headset_cfg(root, device_id);
    saved.sidetone = level;

    let mut name = "PRO X 2 LIGHTSPEED".to_string();
    if let Some((session, bridge_idx, features, info)) =
        session::manager().lookup_centurion(device_id)
    {
        name = info.name;
        if info.telemetry.wireless_active {
            write_sidetone(&*session, bridge_idx, &features, level).map_err(|e| e.to_string())?;
        }
    }
    save_headset_cfg(root, device_id, &name, saved)?;
    read_headset_state(root, device_id)
}

pub fn update_auto_sleep(
    root: &Path,
    device_id: &str,
    minutes: u16,
) -> Result<HeadsetState, String> {
    let minutes = minutes.min(255);
    let mut saved = load_or_default_headset_cfg(root, device_id);
    saved.auto_sleep_minutes = minutes;

    let mut name = "PRO X 2 LIGHTSPEED".to_string();
    if let Some((session, bridge_idx, features, info)) =
        session::manager().lookup_centurion(device_id)
    {
        name = info.name;
        if info.telemetry.wireless_active {
            write_auto_sleep_minutes(&*session, bridge_idx, &features, minutes)
                .map_err(|e| e.to_string())?;
        }
    }
    save_headset_cfg(root, device_id, &name, saved)?;
    read_headset_state(root, device_id)
}

pub fn update_mic(
    root: &Path,
    device_id: &str,
    volume: Option<u8>,
    muted: Option<bool>,
) -> Result<HeadsetState, String> {
    let mut saved = load_or_default_headset_cfg(root, device_id);
    let name = session::manager()
        .lookup_centurion(device_id)
        .map(|(_, _, _, info)| info.name)
        .unwrap_or_else(|| "PRO X 2 LIGHTSPEED".to_string());

    if let Some(vol) = volume {
        let clamped = vol.min(100);
        crate::features::audio::set_mic_level(Some(&name), clamped)?;
        saved.mic_volume = Some(clamped);
    }
    if let Some(m) = muted {
        crate::features::audio::set_mic_muted(Some(&name), m)?;
        saved.mic_muted = Some(m);
    }
    save_headset_cfg(root, device_id, &name, saved)?;
    read_headset_state(root, device_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::devices::centurion::CENT_GENERIC_DFU;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct MockHeadsetTransport {
        replies: HashMap<(u8, u8, u8, Vec<u8>), Vec<u8>>,
        calls: RefCell<Vec<(u8, u8, u8, Vec<u8>)>>,
    }

    impl CenturionTransport for MockHeadsetTransport {
        fn request_direct(
            &self,
            _feat_idx: u8,
            _func: u8,
            _params: &[u8],
        ) -> Result<Vec<u8>, HidppError> {
            Err(HidppError::Unsupported)
        }

        fn request_bridged(
            &self,
            bridge_idx: u8,
            inner_feat_idx: u8,
            inner_func: u8,
            params: &[u8],
        ) -> Result<Vec<u8>, HidppError> {
            self.calls.borrow_mut().push((
                bridge_idx,
                inner_feat_idx,
                inner_func,
                params.to_vec(),
            ));
            Ok(self
                .replies
                .get(&(bridge_idx, inner_feat_idx, inner_func, params.to_vec()))
                .cloned()
                .unwrap_or_default())
        }
    }

    fn pro_x2_features() -> Vec<FeatureRecord> {
        vec![
            FeatureRecord {
                index: 5,
                id: CENT_GENERIC_DFU,
                version: 0,
                flags: 0,
                name: "CentGenericDfu".into(),
            },
            FeatureRecord {
                index: 6,
                id: CENT_AUTO_SLEEP_V2,
                version: 0,
                flags: 0,
                name: "CentAutoSleep".into(),
            },
            FeatureRecord {
                index: 7,
                id: CENT_HEADSET_SIDETONE,
                version: 0,
                flags: 0,
                name: "HeadsetAudioSidetone".into(),
            },
            FeatureRecord {
                index: 8,
                id: CENT_SIDETONE,
                version: 0,
                flags: 0,
                name: "HeadsetMicSnr".into(),
            },
            FeatureRecord {
                index: 9,
                id: CENT_HEADSET_ONBOARD_EQ,
                version: 0,
                flags: 0,
                name: "HeadsetOnboardEq".into(),
            },
        ]
    }

    #[test]
    fn encodes_and_clamps_eq_sidetone_autosleep_without_touching_dfu() {
        let mut replies = HashMap::new();
        replies.insert((3, 9, 0x00, vec![]), vec![0x00, 7, 4, 246, 244, 254]);
        replies.insert((3, 7, 0x00, vec![]), vec![45]);
        replies.insert((3, 6, 0x00, vec![]), vec![30]);

        let mock = MockHeadsetTransport {
            replies,
            calls: RefCell::new(Vec::new()),
        };
        let feats = pro_x2_features();

        assert_eq!(
            read_eq_bands(&mock, 3, &feats).unwrap(),
            [7, 4, -10, -12, -2]
        );
        assert_eq!(read_sidetone(&mock, 3, &feats).unwrap(), 45);
        assert_eq!(read_auto_sleep_minutes(&mock, 3, &feats).unwrap(), 30);

        write_eq_bands(&mock, 3, &feats, [20, 4, -10, -18, -2]).unwrap();
        write_sidetone(&mock, 3, &feats, 150).unwrap();
        write_auto_sleep_minutes(&mock, 3, &feats, 15).unwrap();

        let calls = mock.calls.borrow();
        assert!(!calls.iter().any(|(_, feat, _, _)| *feat == 5));
        assert!(calls.contains(&(3, 9, 0x01, vec![0x00, 12, 4, 246, 244, 254])));
        assert!(calls.contains(&(3, 7, 0x01, vec![100])));
        assert!(calls.contains(&(3, 6, 0x01, vec![15])));
    }
}
