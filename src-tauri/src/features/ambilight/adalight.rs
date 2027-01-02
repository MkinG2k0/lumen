use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

use serialport::{SerialPort, SerialPortType};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::features::ambilight::model::{AmbilightPortInfo, ColorOrder};

const CH340_VID: u16 = 0x1A86;
const CH340_PID: u16 = 0x7523;
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);

struct BacklightConflict {
    label: &'static str,
    processes: &'static [&'static str],
}

const BACKLIGHT_CONFLICTS: &[BacklightConflict] = &[
    BacklightConflict {
        label: "RambiBox",
        processes: &["rambibox.exe"],
    },
    BacklightConflict {
        label: "AmbiBox",
        processes: &["ambibox.exe"],
    },
    BacklightConflict {
        label: "Prismatik",
        processes: &["prismatik.exe"],
    },
    BacklightConflict {
        label: "Hyperion",
        processes: &["hyperiond.exe", "hyperion-ng.exe"],
    },
    BacklightConflict {
        label: "HyperHDR",
        processes: &["hyperhdr.exe"],
    },
];

pub fn detect_conflict_from_names<S: AsRef<str>>(names: &[S]) -> Option<String> {
    let lower: Vec<String> = names
        .iter()
        .map(|s| s.as_ref().trim().to_ascii_lowercase())
        .collect();
    for group in BACKLIGHT_CONFLICTS {
        if lower
            .iter()
            .any(|name| group.processes.contains(&name.as_str()))
        {
            return Some(group.label.to_string());
        }
    }
    None
}

pub fn detect_conflict_process() -> Option<String> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    let names: Vec<String> = sys
        .processes()
        .values()
        .map(|proc| proc.name().to_string_lossy().into_owned())
        .collect();
    detect_conflict_from_names(&names)
}

/// Завершает только известные конкурирующие программы подсветки (RambiBox, AmbiBox, Prismatik, Hyperion, HyperHDR),
/// чтобы Windows освободила COM-порт для Lumen.
pub fn stop_conflict_processes() -> Result<Vec<String>, String> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );

    let mut stopped_labels: Vec<String> = Vec::new();
    let mut killed_any = false;

    for proc in sys.processes().values() {
        let name = proc.name().to_string_lossy().to_ascii_lowercase();
        if let Some(group) = BACKLIGHT_CONFLICTS
            .iter()
            .find(|g| g.processes.contains(&name.as_str()))
        {
            if proc.kill() {
                killed_any = true;
                if !stopped_labels.iter().any(|l| l == group.label) {
                    stopped_labels.push(group.label.to_string());
                }
            }
        }
    }

    if !killed_any {
        return Ok(stopped_labels);
    }

    // Даём Windows немного времени закрыть дескриптор COM-порта.
    let deadline = Instant::now() + Duration::from_millis(800);
    while Instant::now() < deadline {
        if detect_conflict_process().is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(Duration::from_millis(120));

    Ok(stopped_labels)
}

fn is_access_denied_description(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    lower.contains("access is denied")
        || lower.contains("permission denied")
        || lower.contains("busy")
        || desc.to_lowercase().contains("отказано в доступе")
}

fn port_exists(port_name: &str) -> bool {
    serialport::available_ports().is_ok_and(|ports| {
        ports
            .iter()
            .any(|p| p.port_name.eq_ignore_ascii_case(port_name))
    })
}

/// В `serialport` на Windows `ERROR_ACCESS_DENIED` (порт занят другим процессом)
/// преобразуется в `ErrorKind::NoDevice`, поэтому проверяем и `PermissionDenied`,
/// и текст ошибки, и фактическое наличие порта в системе.
fn is_access_denied(err: &serialport::Error, port_name: &str) -> bool {
    if matches!(
        err.kind(),
        serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied)
    ) {
        return true;
    }
    if is_access_denied_description(&err.description) {
        return true;
    }
    matches!(err.kind(), serialport::ErrorKind::NoDevice) && port_exists(port_name)
}

/// Кодирует кадр в стандартный 6-байтовый формат Adalight:
/// `'A', 'd', 'a', hi, lo, hi ^ lo ^ 0x55` + 3 байта на диод в нужном порядке каналов.
pub fn encode_adalight_frame(leds: &[[u8; 3]], order: ColorOrder) -> Vec<u8> {
    if leds.is_empty() {
        return Vec::new();
    }
    let count = (leds.len() - 1).min(u16::MAX as usize) as u16;
    let hi = ((count >> 8) & 0xFF) as u8;
    let lo = (count & 0xFF) as u8;
    let chk = hi ^ lo ^ 0x55;

    let mut buf = Vec::with_capacity(6 + leds.len() * 3);
    buf.extend_from_slice(&[b'A', b'd', b'a', hi, lo, chk]);
    for &rgb in leds {
        let reordered = order.reorder(rgb);
        buf.extend_from_slice(&reordered);
    }
    buf
}

pub fn list_serial_ports() -> Vec<AmbilightPortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut out: Vec<AmbilightPortInfo> = ports
        .into_iter()
        .map(|info| {
            let (label, vid, pid, is_ch340) = match info.port_type {
                SerialPortType::UsbPort(usb) => {
                    let is_ch340 = usb.vid == CH340_VID && usb.pid == CH340_PID;
                    let product = usb
                        .product
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| usb.manufacturer.filter(|s| !s.trim().is_empty()))
                        .unwrap_or_else(|| {
                            if is_ch340 {
                                "USB-SERIAL CH340".into()
                            } else {
                                format!("USB {:04X}:{:04X}", usb.vid, usb.pid)
                            }
                        });
                    (product, Some(usb.vid), Some(usb.pid), is_ch340)
                }
                SerialPortType::BluetoothPort => ("Bluetooth Serial".into(), None, None, false),
                SerialPortType::PciPort => ("PCI Serial".into(), None, None, false),
                SerialPortType::Unknown => ("COM-порт".into(), None, None, false),
            };
            AmbilightPortInfo {
                name: info.port_name,
                label,
                vid,
                pid,
                is_ch340,
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub struct AdalightConnection {
    port: Option<Box<dyn SerialPort>>,
    active_port_name: String,
    active_baud_rate: u32,
    last_attempt: Option<Instant>,
    last_attempt_target: Option<(String, u32)>,
    last_error: Option<String>,
    port_busy: bool,
    conflict_process: Option<String>,
}

impl AdalightConnection {
    pub fn new() -> Self {
        Self {
            port: None,
            active_port_name: String::new(),
            active_baud_rate: 0,
            last_attempt: None,
            last_attempt_target: None,
            last_error: None,
            port_busy: false,
            conflict_process: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.port.is_some()
    }

    pub fn active_port(&self) -> Option<String> {
        if self.port.is_some() && !self.active_port_name.is_empty() {
            Some(self.active_port_name.clone())
        } else {
            None
        }
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.clone()
    }

    pub fn port_busy(&self) -> bool {
        self.port_busy
    }

    pub fn conflict_process(&self) -> Option<String> {
        self.conflict_process.clone()
    }

    pub fn clear_error(&mut self) {
        self.last_error = None;
        self.port_busy = false;
        self.conflict_process = None;
    }

    pub fn reset_backoff(&mut self) {
        self.last_attempt = None;
        self.last_attempt_target = None;
    }

    pub fn close(&mut self) {
        self.port = None;
        self.active_port_name.clear();
        self.active_baud_rate = 0;
    }

    pub fn ensure_connected(&mut self, port_name: &str, baud_rate: u32) -> bool {
        let trimmed = port_name.trim();
        if trimmed.is_empty() {
            self.close();
            self.port_busy = false;
            self.conflict_process = None;
            self.last_error = Some("COM-порт не выбран".into());
            return false;
        }

        if self.port.is_some()
            && self.active_port_name.eq_ignore_ascii_case(trimmed)
            && self.active_baud_rate == baud_rate
        {
            return true;
        }

        self.close();
        let target_changed = self
            .last_attempt_target
            .as_ref()
            .is_none_or(|(p, b)| !p.eq_ignore_ascii_case(trimmed) || *b != baud_rate);
        let now = Instant::now();
        if !target_changed {
            if let Some(prev) = self.last_attempt {
                if now.duration_since(prev) < RECONNECT_BACKOFF {
                    return false;
                }
            }
        }
        self.last_attempt = Some(now);
        self.last_attempt_target = Some((trimmed.to_string(), baud_rate));

        match serialport::new(trimmed, baud_rate)
            .timeout(Duration::from_millis(200))
            .open()
        {
            Ok(port) => {
                self.port = Some(port);
                self.active_port_name = trimmed.to_string();
                self.active_baud_rate = baud_rate;
                self.clear_error();
                true
            }
            Err(err) => {
                if is_access_denied(&err, trimmed) {
                    self.port_busy = true;
                    let conflict = detect_conflict_process();
                    self.conflict_process = conflict.clone();
                    self.last_error = Some(match conflict {
                        Some(app) => format!("Порт {trimmed} занят программой {app}"),
                        None => format!("Порт {trimmed} занят другой программой"),
                    });
                } else {
                    self.port_busy = false;
                    self.conflict_process = None;
                    self.last_error = Some(format!("Порт {trimmed}: {err}"));
                }
                false
            }
        }
    }

    pub fn send_frame(
        &mut self,
        port_name: &str,
        baud_rate: u32,
        leds: &[[u8; 3]],
        order: ColorOrder,
    ) -> bool {
        if leds.is_empty() {
            return false;
        }
        if !self.ensure_connected(port_name, baud_rate) {
            return false;
        }
        let packet = encode_adalight_frame(leds, order);
        let Some(port) = self.port.as_mut() else {
            return false;
        };
        if let Err(err) = port.write_all(&packet) {
            self.port_busy = false;
            self.conflict_process = None;
            self.last_error = Some(format!("Ошибка записи в {port_name}: {err}"));
            self.close();
            return false;
        }
        true
    }

    pub fn blackout(&mut self, port_name: &str, baud_rate: u32, led_count: usize, order: ColorOrder) {
        if led_count == 0 || port_name.trim().is_empty() {
            return;
        }
        let zeros = vec![[0u8; 3]; led_count];
        let _ = self.send_frame(port_name, baud_rate, &zeros, order);
    }

    /// Гасит ленту только если соединение уже открыто (не пытается заново открывать занятый порт при выключении).
    pub fn blackout_if_connected(
        &mut self,
        port_name: &str,
        baud_rate: u32,
        led_count: usize,
        order: ColorOrder,
    ) {
        if self.is_connected() {
            self.blackout(port_name, baud_rate, led_count, order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_rambibox_and_other_backlight_conflicts_case_insensitively() {
        assert_eq!(
            detect_conflict_from_names(&["explorer.exe", "RambiBox.exe", "lumen.exe"]),
            Some("RambiBox".to_string())
        );
        assert_eq!(
            detect_conflict_from_names(&["Prismatik.EXE"]),
            Some("Prismatik".to_string())
        );
        assert_eq!(
            detect_conflict_from_names(&["explorer.exe", "lumen.exe"]),
            None
        );
    }

    #[test]
    fn recognizes_access_denied_descriptions_in_ru_and_en() {
        assert!(is_access_denied_description("Отказано в доступе."));
        assert!(is_access_denied_description("Access is denied."));
        assert!(is_access_denied_description("Permission denied"));
        assert!(!is_access_denied_description(
            "Не удается найти указанный файл."
        ));
    }
}
