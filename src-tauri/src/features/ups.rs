use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::Serialize;
use tauri::State;

use crate::core::models::UpsLink;
use crate::core::state::{guard, AppState};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsStatus {
    pub charge: u8,
    pub online: bool,
    pub on_battery: bool,
    pub low_battery: bool,
    pub overload: bool,
    pub voltage: Option<f64>,
    pub input_voltage: Option<f64>,
    pub output_voltage: Option<f64>,
    pub frequency: Option<f64>,
    pub load: Option<u8>,
    pub watts: Option<u16>,
    pub mfr: String,
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub runtime_seconds: Option<u32>,
    pub capacity_ah: Option<f64>,
}

#[tauri::command]
pub fn ups_status(state: State<'_, AppState>) -> Option<UpsStatus> {
    let link = guard(&state.prefs).ups.clone();
    query(&link).ok().flatten()
}

pub fn normalize_ups_link(link: UpsLink) -> Result<UpsLink, String> {
    let host = link.host.trim();
    if host.is_empty()
        || host.len() > 253
        || host.contains([' ', '/', '\\', ':', '\n', '\r'])
    {
        return Err("Сервер: имя или IPv4, без порта".into());
    }
    if link.port == 0 {
        return Err("Порт от 1 до 65535".into());
    }
    let name = link.name.trim();
    let name_ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.');
    if !name_ok {
        return Err("Имя ИБП: латиница, цифры, точка, _ и -".into());
    }
    let user = link.user.trim();
    if user.len() > 64 || user.chars().any(|ch| ch.is_whitespace()) {
        return Err("Логин без пробелов".into());
    }
    if link.password.len() > 128 || link.password.chars().any(|ch| ch == '\n' || ch == '\r') {
        return Err("Пароль без переноса строки, до 128 знаков".into());
    }
    Ok(UpsLink {
        host: host.to_string(),
        port: link.port,
        name: name.to_string(),
        poll_ms: link.poll_ms.clamp(1_000, 60_000),
        user: user.to_string(),
        password: link.password,
    })
}

fn query(link: &UpsLink) -> Result<Option<UpsStatus>, ()> {
    let addr = format!("{}:{}", link.host, link.port)
        .to_socket_addrs()
        .map_err(|_| ())?
        .next()
        .ok_or(())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).map_err(|_| ())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(900)))
        .map_err(|_| ())?;
    stream
        .set_write_timeout(Some(Duration::from_millis(400)))
        .map_err(|_| ())?;
    let mut request = String::new();
    if !link.user.is_empty() {
        request.push_str(&format!("USERNAME {}\nPASSWORD {}\n", link.user, link.password));
    }
    request.push_str(&format!("LIST VAR {}\n", link.name));
    stream.write_all(request.as_bytes()).map_err(|_| ())?;
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                if text.contains("END LIST VAR") || text.contains("ERR ") {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut || err.kind() == std::io::ErrorKind::WouldBlock => {
                break;
            }
            Err(_) => return Err(()),
        }
    }
    let text = String::from_utf8_lossy(&buf);
    Ok(parse_list(&text))
}

fn parse_list(text: &str) -> Option<UpsStatus> {
    let vars = var_map(text);
    let charge = vars.get("battery.charge")?.parse::<f64>().ok()?;
    if !(0.0..=100.0).contains(&charge) {
        return None;
    }
    let flags: Vec<&str> = vars
        .get("ups.status")
        .map(|status| status.split_whitespace().collect())
        .unwrap_or_default();
    let load = vars.get("ups.load").and_then(|value| value.parse::<f64>().ok());
    let nominal = vars
        .get("ups.realpower.nominal")
        .and_then(|value| value.parse::<f64>().ok());
    let watts = match (load, nominal) {
        (Some(load), Some(nominal)) if nominal > 0.0 => {
            Some((load * nominal / 100.0).round().clamp(0.0, 5000.0) as u16)
        }
        _ => None,
    };
    let on_battery = flags.contains(&"OB");
    Some(UpsStatus {
        charge: charge.round() as u8,
        online: flags.contains(&"OL") && !on_battery,
        on_battery,
        low_battery: flags.contains(&"LB"),
        overload: flags.contains(&"OVER"),
        voltage: number(&vars, "battery.voltage"),
        input_voltage: number(&vars, "input.voltage"),
        output_voltage: number(&vars, "output.voltage"),
        frequency: number(&vars, "input.frequency"),
        load: load.map(|value| value.round().clamp(0.0, 100.0) as u8),
        watts,
        mfr: vars.get("ups.mfr").cloned().unwrap_or_default(),
        model: vars.get("ups.model").cloned().unwrap_or_default(),
        serial: vars.get("ups.serial").cloned().unwrap_or_default(),
        firmware: vars.get("ups.firmware").cloned().unwrap_or_default(),
        runtime_seconds: number(&vars, "battery.runtime").and_then(|value| {
            if value > 0.0 && value < 86_400.0 {
                Some(value.floor() as u32)
            } else {
                None
            }
        }),
        capacity_ah: number(&vars, "battery.capacity").filter(|value| *value > 0.0),
    })
}

fn number(vars: &HashMap<String, String>, key: &str) -> Option<f64> {
    vars.get(key)?.parse().ok()
}

fn var_map(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("VAR ") else {
            continue;
        };
        let mut parts = rest.splitn(3, ' ');
        let _ups = parts.next();
        let Some(key) = parts.next() else { continue };
        let Some(raw) = parts.next() else { continue };
        let value = raw.trim().trim_matches('"').replace("\\\"", "\"");
        map.insert(key.to_string(), value);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::{normalize_ups_link, parse_list};
    use crate::core::models::UpsLink;

    #[test]
    fn reads_online_exegate_snapshot() {
        let text = r#"BEGIN LIST VAR exegate
VAR exegate battery.charge "100"
VAR exegate battery.voltage "26.8"
VAR exegate input.voltage "220.0"
VAR exegate output.voltage "218.0"
VAR exegate input.frequency "50.0"
VAR exegate ups.load "20"
VAR exegate ups.realpower.nominal "1200"
VAR exegate ups.status "OL"
VAR exegate ups.mfr "ExeGate"
VAR exegate ups.model "SpecialPro Smart LLB-2000"
VAR exegate ups.firmware "V3.65"
END LIST VAR exegate
"#;
        let status = parse_list(text).expect("status");
        assert_eq!(status.charge, 100);
        assert!(status.online);
        assert!(!status.on_battery);
        assert!(!status.low_battery);
        assert!(!status.overload);
        assert_eq!(status.mfr, "ExeGate");
        assert_eq!(status.voltage, Some(26.8));
        assert_eq!(status.load, Some(20));
        assert_eq!(status.watts, Some(240));
        assert_eq!(status.model, "SpecialPro Smart LLB-2000");
    }

    #[test]
    fn rejects_a_name_with_a_space_and_keeps_defaults() {
        let err = normalize_ups_link(UpsLink {
            name: "exe gate".into(),
            ..UpsLink::default()
        })
        .expect_err("name");
        assert!(err.contains("Имя"));
        let link = normalize_ups_link(UpsLink {
            poll_ms: 500,
            ..UpsLink::default()
        })
        .expect("poll");
        assert_eq!(link.poll_ms, 1_000);
        assert_eq!(link.port, 3493);
        assert_eq!(link.name, "exegate");
    }

    #[test]
    fn marks_battery_and_low() {
        let text = "VAR exegate battery.charge \"40\"\nVAR exegate ups.status \"OB LB\"\n";
        let status = parse_list(text).expect("status");
        assert!(status.on_battery);
        assert!(status.low_battery);
        assert_eq!(status.watts, None);
    }

    #[test]
    fn hides_when_charge_is_missing() {
        assert!(parse_list("VAR exegate ups.status \"OL\"\n").is_none());
    }
}
