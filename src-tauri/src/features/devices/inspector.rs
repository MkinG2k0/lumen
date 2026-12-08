//! Read-only HID инспектор для снятия реальных таблиц фич, CID и Centurion-интерфейсов.

use std::time::{SystemTime, UNIX_EPOCH};

use hidapi::HidApi;

use super::centurion::{
    self, classify_centurion, discover_child_features, discover_dongle_features, encode_direct,
    CenturionTransport, CENTURION_SW_ID, CENTURION_USAGE_PAGE,
};
use super::conflicts;
use super::hidpp::{
    enumerate_features, inspect_device_extras, ping, read_battery, read_device_fw_info,
    read_device_name, LOGITECH_VID,
};
use super::session::{self, CenturionSession, HidppSession};
use super::types::{
    CenturionDeviceDump, FeatureRecord, HidInterfaceDump, HidppDeviceDump, InspectorReport,
};

const NUPHY_VID: u16 = 0x19f5;

pub fn run_inspection() -> InspectorReport {
    let generated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let conflicts = conflicts::detect();

    let mut hid_interfaces = Vec::new();
    let mut hidpp_devices = Vec::new();
    let mut centurion_devices = Vec::new();

    if let Ok(api) = HidApi::new() {
        for info in api.device_list() {
            let vid = info.vendor_id();
            if vid == LOGITECH_VID || vid == NUPHY_VID || info.usage_page() >= 0xff00 {
                hid_interfaces.push(HidInterfaceDump {
                    vendor_id: vid,
                    product_id: info.product_id(),
                    interface_number: info.interface_number(),
                    usage_page: info.usage_page(),
                    usage: info.usage(),
                    manufacturer: info.manufacturer_string().unwrap_or_default().trim().to_string(),
                    product: info.product_string().unwrap_or_default().trim().to_string(),
                    serial: info.serial_number().unwrap_or_default().trim().to_string(),
                    path: info.path().to_string_lossy().into_owned(),
                });
            }
        }

        let mgr = session::manager();
        mgr.refresh_sessions(&api);

        for ep_session in mgr.active_hidpp_sessions() {
            hidpp_devices.extend(inspect_hidpp_session(&ep_session));
        }

        for info in api
            .device_list()
            .filter(|d| d.vendor_id() == LOGITECH_VID && d.usage_page() == CENTURION_USAGE_PAGE)
        {
            centurion_devices.push(inspect_centurion_interface(&api, info));
        }

        for cent_session in mgr.active_centurion_sessions() {
            if !centurion_devices
                .iter()
                .any(|d| d.path == cent_session.active_path)
            {
                centurion_devices.push(inspect_centurion_session(&cent_session));
            }
        }
    }

    InspectorReport {
        generated_at,
        conflicts,
        hid_interfaces,
        hidpp_devices,
        centurion_devices,
    }
}

fn inspect_hidpp_session(session: &HidppSession) -> Vec<HidppDeviceDump> {
    let ep = &session.info;
    let indices: Vec<u8> = if ep.is_receiver {
        (1..=6).collect()
    } else {
        let mut list = vec![0xff, 0x00];
        list.extend(1..=6);
        list
    };

    let mut out = Vec::new();
    for dev_idx in indices {
        let Ok((major, minor)) = ping(session, dev_idx) else {
            continue;
        };
        let Ok(table) = enumerate_features(session, dev_idx) else {
            continue;
        };
        let (raw_name, raw_kind) = read_device_name(session, dev_idx, &table);
        let fw = read_device_fw_info(session, dev_idx, &table);
        let battery = read_battery(session, dev_idx, &table).map(|(p, c, _, _)| (p, c));
        let (cids, extra_probes) = inspect_device_extras(session, dev_idx, &table);

        let name = raw_name.unwrap_or_else(|| {
            if ep.is_receiver {
                format!("Logitech slot {dev_idx}")
            } else {
                ep.product.clone()
            }
        });
        let kind = raw_kind
            .map(|k| k.as_str().to_string())
            .unwrap_or_else(|| super::kind_from_name(&name).to_string());

        out.push(HidppDeviceDump {
            endpoint_key: ep.key.clone(),
            receiver_pid: ep.pid,
            device_index: dev_idx,
            protocol_version: format!("{major}.{minor}"),
            name,
            kind,
            unit_id: fw.unit_id,
            model_id: fw.model_id,
            firmware: fw.firmware,
            battery,
            features: table.records().to_vec(),
            cids,
            extra_probes,
        });
    }
    out
}

fn inspect_centurion_session(session: &CenturionSession) -> CenturionDeviceDump {
    let mut raw_probes = Vec::new();
    let (dongle_features, bridge_opt) = match discover_dongle_features(session) {
        Ok(res) => res,
        Err(err) => {
            raw_probes.push(("discover_dongle_err".into(), err.to_string().into_bytes()));
            (Vec::new(), None)
        }
    };
    let bridge_idx = bridge_opt.unwrap_or(0x03);
    let child_features = match discover_child_features(session, bridge_idx) {
        Ok(res) => res,
        Err(err) => {
            raw_probes.push(("discover_child_err".into(), err.to_string().into_bytes()));
            Vec::new()
        }
    };
    let battery_idx = child_features
        .iter()
        .find(|f| f.id == centurion::CENT_BATTERY_STATUS)
        .map(|f| f.index)
        .unwrap_or(0x04);
    let battery = centurion::read_battery(session, bridge_idx, battery_idx);

    for feat_id in [
        centurion::CENT_AUTO_SLEEP_V2,
        centurion::CENT_HEADSET_SIDETONE,
        centurion::CENT_SIDETONE,
        centurion::CENT_HEADSET_ONBOARD_EQ,
    ] {
        if let Some(rec) = child_features.iter().find(|f| f.id == feat_id) {
            for func in [0x00u8, 0x01u8] {
                let params: &[u8] = if func == 0x01 && feat_id == centurion::CENT_HEADSET_ONBOARD_EQ {
                    &[0x00]
                } else {
                    &[]
                };
                // Безопасный read-only вызов только для 0x00, для 0x01 — только на EQ (getBand/getInfo)
                if func == 0x01 && feat_id != centurion::CENT_HEADSET_ONBOARD_EQ {
                    continue;
                }
                match session.request_bridged(bridge_idx, rec.index, func, params) {
                    Ok(bytes) => raw_probes.push((format!("0x{feat_id:04x}.fn{func:02x}"), bytes)),
                    Err(err) => raw_probes.push((
                        format!("0x{feat_id:04x}.fn{func:02x}_err"),
                        err.to_string().into_bytes(),
                    )),
                }
            }
        }
    }

    CenturionDeviceDump {
        path: session.active_path.clone(),
        product_id: session.info.pid,
        usage_page: CENTURION_USAGE_PAGE,
        usage: session.active_usage,
        product: session.info.product.clone(),
        dongle_features,
        bridge_index: bridge_opt,
        child_features,
        battery,
        raw_probes,
    }
}

fn inspect_centurion_interface(api: &HidApi, info: &hidapi::DeviceInfo) -> CenturionDeviceDump {
    let path_str = info.path().to_string_lossy().into_owned();
    let product = info.product_string().unwrap_or_default().trim().to_string();
    let mut raw_probes = Vec::new();
    let mut dongle_features: Vec<FeatureRecord> = Vec::new();
    let mut bridge_index = None;
    let mut child_features: Vec<FeatureRecord> = Vec::new();
    let mut battery = None;

    // Если интерфейс уже держится активным CenturionSession, используем её, не открывая второй handle.
    for s in session::manager().active_centurion_sessions() {
        if s.active_path == path_str {
            return inspect_centurion_session(&s);
        }
    }

    match api.open_path(info.path()) {
        Ok(dev) => {
            let mut rx = [0u8; 64];
            for _ in 0..32 {
                if dev.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                    break;
                }
            }
            let probe_root = encode_direct(0x00, 0x00, CENTURION_SW_ID, &[0x00, 0x01]);
            if let Err(err) = dev.write(&probe_root) {
                raw_probes.push(("write_root_err".into(), err.to_string().into_bytes()));
            } else {
                for _ in 0..10 {
                    let n = dev.read_timeout(&mut rx, 60).unwrap_or(0);
                    if n > 0 {
                        raw_probes.push((
                            format!("root_rx({:?})", classify_centurion(&rx[..n])),
                            rx[..n].to_vec(),
                        ));
                    }
                }
            }
            // Also try direct Transport discovery if it responded
            struct OneShot<'a>(&'a hidapi::HidDevice);
            impl<'a> centurion::CenturionTransport for OneShot<'a> {
                fn request_direct(
                    &self,
                    feat_idx: u8,
                    func: u8,
                    params: &[u8],
                ) -> Result<Vec<u8>, super::hidpp::HidppError> {
                    let tx = encode_direct(feat_idx, func, CENTURION_SW_ID, params);
                    self.0
                        .write(&tx)
                        .map_err(|e| super::hidpp::HidppError::Io(e.to_string()))?;
                    let mut rx = [0u8; 64];
                    for _ in 0..20 {
                        let n = self.0.read_timeout(&mut rx, 35).unwrap_or(0);
                        if n == 0 {
                            continue;
                        }
                        if let centurion::CenturionPacket::DirectResponse {
                            feat_idx: f,
                            func: fn_id,
                            sw_id,
                            payload,
                            ..
                        } = classify_centurion(&rx[..n])
                        {
                            if f == feat_idx && fn_id == func && sw_id == CENTURION_SW_ID {
                                return Ok(payload);
                            }
                        }
                    }
                    Err(super::hidpp::HidppError::Timeout)
                }

                fn request_bridged(
                    &self,
                    bridge_idx: u8,
                    inner_feat_idx: u8,
                    inner_func: u8,
                    params: &[u8],
                ) -> Result<Vec<u8>, super::hidpp::HidppError> {
                    let tx = centurion::encode_bridged(
                        bridge_idx,
                        inner_feat_idx,
                        inner_func,
                        CENTURION_SW_ID,
                        params,
                    );
                    self.0
                        .write(&tx)
                        .map_err(|e| super::hidpp::HidppError::Io(e.to_string()))?;
                    let mut rx = [0u8; 64];
                    for _ in 0..25 {
                        let n = self.0.read_timeout(&mut rx, 35).unwrap_or(0);
                        if n == 0 {
                            continue;
                        }
                        match classify_centurion(&rx[..n]) {
                            centurion::CenturionPacket::PowerEvent { online: false, .. } => {
                                return Err(super::hidpp::HidppError::Disconnected);
                            }
                            centurion::CenturionPacket::BridgedResponse {
                                bridge_idx: b,
                                inner_feat_idx: f,
                                inner_func: fn_id,
                                inner_sw_id,
                                payload,
                                ..
                            } if b == bridge_idx
                                && f == inner_feat_idx
                                && fn_id == inner_func
                                && (inner_sw_id == CENTURION_SW_ID || inner_sw_id == 0) =>
                            {
                                return Ok(payload);
                            }
                            _ => {}
                        }
                    }
                    Err(super::hidpp::HidppError::Timeout)
                }
            }

            let one = OneShot(&dev);
            if let Ok((df, b)) = discover_dongle_features(&one) {
                dongle_features = df;
                bridge_index = b;
                if let Some(bi) = b {
                    if let Ok(cf) = discover_child_features(&one, bi) {
                        child_features = cf;
                    }
                }
            }
            let b_idx = bridge_index.unwrap_or(0x03);
            let bat_idx = child_features
                .iter()
                .find(|f| f.id == centurion::CENT_BATTERY_STATUS)
                .map(|f| f.index)
                .unwrap_or(0x04);
            battery = centurion::read_battery(&one, b_idx, bat_idx);
        }
        Err(err) => {
            raw_probes.push(("open_err".into(), err.to_string().into_bytes()));
        }
    }

    CenturionDeviceDump {
        path: path_str,
        product_id: info.product_id(),
        usage_page: info.usage_page(),
        usage: info.usage(),
        product,
        dongle_features,
        bridge_index,
        child_features,
        battery,
        raw_probes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Live hardware diagnostic dump for connected Logitech and NuPhy devices"]
    fn live_hid_inspector_dump() {
        let report = run_inspection();
        println!("=== CONFLICTS ({}) ===", report.conflicts.len());
        for c in &report.conflicts {
            println!("  {} ({}): {:?}", c.name, c.id, c.processes);
        }
        println!("=== HID INTERFACES ({}) ===", report.hid_interfaces.len());
        for i in &report.hid_interfaces {
            println!(
                "  {:04x}:{:04x} MI_{:02} up=0x{:04x} u=0x{:04x} prod={:?} path={}",
                i.vendor_id,
                i.product_id,
                i.interface_number,
                i.usage_page,
                i.usage,
                i.product,
                i.path
            );
        }
        println!("=== HID++ DEVICES ({}) ===", report.hidpp_devices.len());
        for d in &report.hidpp_devices {
            println!(
                "  [pid={:04x} idx={}] {} ({}) v{} uid={:?} mid={:?} fw={:?} bat={:?}",
                d.receiver_pid,
                d.device_index,
                d.name,
                d.kind,
                d.protocol_version,
                d.unit_id,
                d.model_id,
                d.firmware,
                d.battery
            );
            for f in &d.features {
                println!(
                    "    [{:02}] 0x{:04x} v{} flags=0x{:02x} {}",
                    f.index, f.id, f.version, f.flags, f.name
                );
            }
            for c in &d.cids {
                println!(
                    "    CID[{:02}] cid=0x{:04x} tid=0x{:04x} flags=0x{:02x} pos={} grp={} gmask=0x{:02x} raw=0x{:02x} rep={:?}",
                    c.index, c.cid, c.tid, c.flags, c.pos, c.group, c.gmask, c.raw_flags, c.reporting
                );
            }
            for (k, v) in &d.extra_probes {
                println!("    PROBE {}: {:02x?}", k, v);
            }
        }
        println!("=== CENTURION DEVICES ({}) ===", report.centurion_devices.len());
        for c in &report.centurion_devices {
            println!(
                "  pid={:04x} u=0x{:04x} prod={:?} bridge={:?} bat={:?} path={}",
                c.product_id, c.usage, c.product, c.bridge_index, c.battery, c.path
            );
            println!("    dongle_features ({}):", c.dongle_features.len());
            for f in &c.dongle_features {
                println!("      [{:02}] 0x{:04x} v{} {}", f.index, f.id, f.version, f.name);
            }
            println!("    child_features ({}):", c.child_features.len());
            for f in &c.child_features {
                println!("      [{:02}] 0x{:04x} v{} {}", f.index, f.id, f.version, f.name);
            }
            for (k, v) in &c.raw_probes {
                println!("    RAW {}: {:02x?}", k, v);
            }
        }
        if let Ok(api) = HidApi::new() {
            println!("=== NUPHY PROBES ===");
            for (label, bytes) in super::super::keyboard::inspect_nuphy(&api) {
                println!("  {label}: {:02x?}", bytes);
            }
        }
        if let Ok(json) = serde_json::to_string_pretty(&report) {
            println!("=== JSON REPORT ===\n{json}");
        }
        session::manager().shutdown();
    }
}
