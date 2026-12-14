use std::io::Write;
use std::time::{Duration, Instant};

use serialport::{SerialPort, SerialPortType};

use crate::features::ambilight::model::{AmbilightPortInfo, ColorOrder};

const CH340_VID: u16 = 0x1A86;
const CH340_PID: u16 = 0x7523;
const RECONNECT_BACKOFF: Duration = Duration::from_secs(2);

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
    last_error: Option<String>,
}

impl AdalightConnection {
    pub fn new() -> Self {
        Self {
            port: None,
            active_port_name: String::new(),
            active_baud_rate: 0,
            last_attempt: None,
            last_error: None,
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

    pub fn close(&mut self) {
        self.port = None;
        self.active_port_name.clear();
        self.active_baud_rate = 0;
    }

    pub fn ensure_connected(&mut self, port_name: &str, baud_rate: u32) -> bool {
        let trimmed = port_name.trim();
        if trimmed.is_empty() {
            self.close();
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
        let now = Instant::now();
        if let Some(prev) = self.last_attempt {
            if now.duration_since(prev) < RECONNECT_BACKOFF {
                return false;
            }
        }
        self.last_attempt = Some(now);

        match serialport::new(trimmed, baud_rate)
            .timeout(Duration::from_millis(200))
            .open()
        {
            Ok(port) => {
                self.port = Some(port);
                self.active_port_name = trimmed.to_string();
                self.active_baud_rate = baud_rate;
                self.last_error = None;
                true
            }
            Err(err) => {
                self.last_error = Some(format!("Порт {trimmed}: {err}"));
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
}
