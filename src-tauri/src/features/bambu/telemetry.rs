use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintNow {
    pub pct: Option<u8>,
    pub left: Option<u32>,
    pub left_updated_at: Option<u64>,
    pub name: String,
    pub state: String,
    pub nozzle: Option<f32>,
    pub nozzle_target: Option<f32>,
    pub bed: Option<f32>,
    pub bed_target: Option<f32>,
    pub chamber: Option<f32>,
    pub layer: Option<u32>,
    pub layers: Option<u32>,
    pub speed_level: Option<u32>,
    pub print_error: Option<String>,
    pub hms: Vec<String>,
    pub ams: Vec<AmsUnit>,
    pub external: Option<Tray>,
    pub active_tray: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AmsUnit {
    pub id: u32,
    pub humidity: Option<u32>,
    pub temperature: Option<f32>,
    pub trays: Vec<Tray>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Tray {
    pub id: u32,
    pub material: Option<String>,
    pub color: Option<String>,
    pub remaining: Option<u32>,
    pub empty: Option<bool>,
}

fn uint(v: &Value) -> Option<u32> {
    v.as_u64()
        .and_then(|n| n.try_into().ok())
        .or_else(|| v.as_str()?.parse().ok())
}
fn temp(v: &Value) -> Option<f32> {
    v.as_f64()
        .map(|n| n as f32)
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n: &f32| n.is_finite() && *n >= 0.0 && *n <= 400.0)
}
fn text(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.trim().chars().take(180).collect())
}
fn code(v: &Value) -> Option<String> {
    let n = uint(v).or_else(|| {
        let s = v.as_str()?;
        u32::from_str_radix(
            s.strip_prefix("0x")
                .or_else(|| s.strip_prefix("0X"))
                .unwrap_or(s),
            16,
        )
        .ok()
    })?;
    (n != 0).then(|| format!("{n:08X}"))
}
fn hex_bits(v: &Value) -> Option<u64> {
    if let Some(s) = v.as_str() {
        u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()
    } else {
        v.as_u64()
    }
}

impl PrintNow {
    pub fn error(&self) -> bool {
        self.print_error.is_some() || !self.hms.is_empty() || self.state == "fail"
    }
}

fn clear_job(now: &mut PrintNow) {
    now.pct = None;
    now.left = None;
    now.left_updated_at = None;
    now.name.clear();
    now.layer = None;
    now.layers = None;
}

fn state(raw: &str) -> &str {
    match raw {
        "IDLE" => "idle",
        "RUNNING" => "run",
        "PAUSE" => "pause",
        "FINISH" => "done",
        "FAILED" => "fail",
        "PREPARE" | "SLICING" => "prep",
        _ => "unknown",
    }
}

fn patch_tray(tray: &mut Tray, patch: &Value) {
    if let Some(material) = patch.get("tray_type").and_then(text) {
        tray.empty = Some(material.is_empty());
        tray.material = (!material.is_empty()).then_some(material);
        if tray.empty == Some(true) {
            tray.color = None;
            tray.remaining = None;
        }
    }
    if tray.empty == Some(true) {
        return;
    }
    if let Some(color) = patch.get("tray_color").and_then(Value::as_str) {
        tray.color = ((color.len() == 6 || color.len() == 8)
            && color.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", &color[..6]));
    }
    if let Some(remain) = patch.get("remain") {
        tray.remaining = uint(remain).filter(|n| *n <= 100);
    }
}

fn patch_ams(now: &mut PrintNow, patch: &Value) {
    if let Some(tray) = patch.get("tray_now").and_then(uint) {
        now.active_tray = Some(tray);
    }
    if let Some(list) = patch.get("ams").and_then(Value::as_array) {
        if list.is_empty() {
            now.ams.clear();
        }
        for item in list.iter().take(32) {
            let Some(id) = item.get("id").and_then(uint).filter(|id| *id < 32) else {
                continue;
            };
            if !now.ams.iter().any(|u| u.id == id) {
                now.ams.push(AmsUnit {
                    id,
                    ..Default::default()
                });
            }
            let unit = now.ams.iter_mut().find(|u| u.id == id).unwrap();
            if let Some(v) = item.get("humidity") {
                unit.humidity = uint(v);
            }
            if let Some(v) = item.get("temp") {
                unit.temperature = temp(v);
            }
            if let Some(trays) = item.get("tray").and_then(Value::as_array) {
                if trays.is_empty() {
                    unit.trays.clear();
                }
                for v in trays.iter().take(8) {
                    let Some(slot) = v.get("id").and_then(uint).filter(|n| *n < 4) else {
                        continue;
                    };
                    if !unit.trays.iter().any(|t| t.id == slot) {
                        unit.trays.push(Tray {
                            id: slot,
                            ..Default::default()
                        });
                    }
                    let tray = unit.trays.iter_mut().find(|t| t.id == slot).unwrap();
                    let idx = id * 4 + slot;
                    if idx < 64
                        && patch
                            .get("tray_exist_bits")
                            .and_then(hex_bits)
                            .is_some_and(|bits| bits & (1u64 << idx) != 0)
                    {
                        tray.empty = Some(false);
                    }
                    patch_tray(tray, v);
                }
                unit.trays.sort_by_key(|t| t.id);
            }
        }
        now.ams.sort_by_key(|u| u.id);
    }
    if let Some(bits) = patch.get("ams_exist_bits").and_then(hex_bits) {
        now.ams.retain(|unit| bits & (1u64 << unit.id) != 0);
    }
    // Standard AMS presence bits; never treat an omitted bit field as an empty tray.
    if let Some(bits) = patch.get("tray_exist_bits").and_then(hex_bits) {
        for unit in &mut now.ams {
            for tray in &mut unit.trays {
                let idx = unit.id * 4 + tray.id;
                if idx < 64 {
                    if bits & (1u64 << idx) == 0 {
                        *tray = Tray {
                            id: tray.id,
                            empty: Some(true),
                            ..Default::default()
                        };
                    } else {
                        tray.empty = Some(false);
                    }
                }
            }
        }
    }
}

pub fn merge_at(now: &mut PrintNow, root: &Value, received_at: u64) -> bool {
    let Some(print) = root.get("print").and_then(Value::as_object) else {
        return false;
    };
    let before = now.clone();
    if let Some(raw) = print.get("gcode_state").and_then(Value::as_str) {
        let next = state(raw);
        if next == "idle"
            || (next == "prep" && now.state != "prep")
            || (next == "run" && matches!(now.state.as_str(), "done" | "fail"))
        {
            clear_job(now);
        }
        if next == "pause" || (next == "run" && now.state == "pause") {
            // Pausing changes the completion estimate; wait for another explicit
            // remaining-time report after resuming.
            now.left_updated_at = None;
        }
        now.state = next.into();
    }
    macro_rules! field {
        ($name:ident, $key:literal, $decode:expr) => {
            if let Some(value) = print.get($key) {
                now.$name = ($decode)(value);
            }
        };
    }
    if now.state != "idle" {
        if let Some(name) = print
            .get("subtask_name")
            .and_then(text)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                if now.name.is_empty() {
                    print
                        .get("gcode_file")
                        .and_then(text)
                        .filter(|s| !s.is_empty())
                } else {
                    None
                }
            })
        {
            let name = name.trim_end_matches(".gcode").to_string();
            if !now.name.is_empty() && now.name != name {
                clear_job(now);
            }
            now.name = name;
        }
        field!(pct, "mc_percent", |v| uint(v).map(|n| n.min(100) as u8));
        if let Some(value) = print.get("mc_remaining_time") {
            now.left = uint(value);
            now.left_updated_at = now.left.map(|_| received_at);
        }
        field!(layer, "layer_num", uint);
        field!(layers, "total_layer_num", uint);
    } else {
        clear_job(now);
        now.pct = Some(0);
    }
    field!(nozzle, "nozzle_temper", temp);
    field!(nozzle_target, "nozzle_target_temper", temp);
    field!(bed, "bed_temper", temp);
    field!(bed_target, "bed_target_temper", temp);
    field!(chamber, "chamber_temper", temp);
    field!(speed_level, "spd_lvl", uint);
    field!(print_error, "print_error", code);
    if let Some(list) = print.get("hms").and_then(Value::as_array) {
        now.hms = list
            .iter()
            .take(32)
            .filter_map(|v| {
                let attr = v
                    .get("attr")
                    .and_then(code)
                    .unwrap_or_else(|| "00000000".into());
                let err = v.get("code").and_then(code)?;
                Some(format!("{attr}-{err}"))
            })
            .collect();
    }
    if let Some(ams) = print.get("ams").filter(|v| v.is_object()) {
        patch_ams(now, ams);
    }
    if let Some(tray) = print.get("vt_tray") {
        if tray.is_null() {
            now.external = None;
        } else if tray.is_object() {
            patch_tray(
                now.external.get_or_insert(Tray {
                    id: 254,
                    ..Default::default()
                }),
                tray,
            );
        }
    }
    // Repeated reports still keep the connection fresh. Ignore acknowledgements with no telemetry.
    *now != before
        || [
            "gcode_state",
            "mc_percent",
            "mc_remaining_time",
            "layer_num",
            "nozzle_temper",
            "nozzle_target_temper",
            "bed_temper",
            "bed_target_temper",
            "chamber_temper",
            "ams",
            "vt_tray",
            "hms",
            "print_error",
        ]
        .iter()
        .any(|key| print.contains_key(*key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn merge(now: &mut PrintNow, root: &Value) -> bool {
        merge_at(now, root, 1_000)
    }

    #[test]
    fn estimate_timestamp_moves_only_on_explicit_remaining_report() {
        let mut p = PrintNow::default();
        merge_at(
            &mut p,
            &json!({"print":{"gcode_state":"RUNNING","subtask_name":"job", "mc_remaining_time":10}}),
            50_000,
        );
        assert_eq!((p.left, p.left_updated_at), (Some(10), Some(50_000)));
        merge_at(
            &mut p,
            &json!({"print":{"nozzle_temper":214,"mc_percent":42}}),
            70_000,
        );
        assert_eq!((p.left, p.left_updated_at), (Some(10), Some(50_000)));
        // Even an identical explicit estimate is a fresh estimate.
        merge_at(&mut p, &json!({"print":{"mc_remaining_time":10}}), 80_000);
        assert_eq!((p.left, p.left_updated_at), (Some(10), Some(80_000)));
        merge_at(&mut p, &json!({"print":{"gcode_state":"PAUSE"}}), 81_000);
        merge_at(&mut p, &json!({"print":{"gcode_state":"RUNNING"}}), 82_000);
        assert_eq!(p.left_updated_at, None);
        merge_at(&mut p, &json!({"print":{"mc_remaining_time":9}}), 90_000);
        assert_eq!((p.left, p.left_updated_at), (Some(9), Some(90_000)));
        merge_at(&mut p, &json!({"print":{"subtask_name":"next"}}), 100_000);
        assert_eq!((p.left, p.left_updated_at), (None, None));
        merge_at(&mut p, &json!({"print":{"mc_remaining_time":5}}), 110_000);
        merge_at(
            &mut p,
            &json!({"print":{"mc_remaining_time":null}}),
            120_000,
        );
        assert_eq!((p.left, p.left_updated_at), (None, None));
        merge_at(&mut p, &json!({"print":{"mc_remaining_time":5}}), 130_000);
        merge_at(&mut p, &json!({"print":{"gcode_state":"IDLE"}}), 140_000);
        assert_eq!((p.left, p.left_updated_at), (None, None));
        assert_eq!(PrintNow::default().left_updated_at, None);
    }
    #[test]
    fn partial_reports_and_idle() {
        let mut p = PrintNow::default();
        assert!(merge(
            &mut p,
            &json!({"print":{"gcode_state":"RUNNING","subtask_name":"lid.gcode","mc_percent":12,"mc_remaining_time":"90","nozzle_temper":215.2,"bed_target_temper":60,"layer_num":23,"total_layer_num":100}})
        ));
        merge(
            &mut p,
            &json!({"print":{"mc_percent":40,"gcode_file":"Metadata/plate_1.gcode"}}),
        );
        assert_eq!(
            (p.pct, p.left, p.layer, p.layers, p.name.as_str()),
            (Some(40), Some(90), Some(23), Some(100), "lid")
        );
        assert_eq!(p.bed_target, Some(60.0));
        merge(
            &mut p,
            &json!({"print":{"gcode_state":"IDLE","subtask_name":"old","mc_remaining_time":3}}),
        );
        assert!(p.name.is_empty() && p.left.is_none() && p.layer.is_none());
        assert_eq!(p.nozzle, Some(215.2));
    }
    #[test]
    fn ams_partial_empty_and_unknown_remaining() {
        let mut p = PrintNow::default();
        merge(
            &mut p,
            &json!({"print":{"ams":{"tray_now":"1","ams":[{"id":"0","humidity":"3","tray":[{"id":"0","tray_type":"PLA","tray_color":"AA0000FF","remain":-1},{"id":"1","tray_type":"PETG","tray_color":"0011FFFF","remain":75}]}]}}}),
        );
        assert_eq!(p.ams[0].trays[1].remaining, Some(75));
        assert_eq!(p.ams[0].trays[0].remaining, None);
        assert_eq!(p.ams[0].trays[1].color.as_deref(), Some("#0011FF"));
        merge(
            &mut p,
            &json!({"print":{"ams":{"ams":[{"id":"0","tray":[{"id":"1","remain":72}]}],"tray_exist_bits":"2"}}}),
        );
        assert_eq!(p.ams[0].trays[1].material.as_deref(), Some("PETG"));
        assert_eq!(p.ams[0].trays[0].empty, Some(true));
        assert_eq!(p.ams[0].trays[1].remaining, Some(72));
        merge(
            &mut p,
            &json!({"print":{"ams":{"tray_now":"255"},"vt_tray":{"tray_type":"ABS","remain":-1}}}),
        );
        assert_eq!(p.active_tray, Some(255));
        assert_eq!(p.external.unwrap().material.as_deref(), Some("ABS"));
    }
    #[test]
    fn independent_errors_and_unknown_state() {
        let mut p = PrintNow::default();
        merge(
            &mut p,
            &json!({"print":{"print_error":"0x0500C010","hms":[{"attr":1,"code":2}]}}),
        );
        merge(
            &mut p,
            &json!({"print":{"hms":[],"gcode_state":"UNRECOGNIZED"}}),
        );
        assert!(p.error());
        assert_eq!(p.state, "unknown");
        merge(&mut p, &json!({"print":{"print_error":0}}));
        assert!(!p.error());
        assert!(!merge(&mut p, &json!({"print":{"command":"pushall"}})));
    }
}
