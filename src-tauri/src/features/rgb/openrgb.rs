use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::System::Com::{
    CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_HIDE};

use crate::features::rgb::layout::generate_topology_nodes;
use crate::features::rgb::model::{
    RgbDevice, RgbTopology, RgbTransportKind, RgbZoneInfo,
};

const MAGIC: &[u8; 4] = b"ORGB";
const PKT_REQUEST_CONTROLLER_COUNT: u32 = 0;
const PKT_REQUEST_CONTROLLER_DATA: u32 = 1;
const PKT_REQUEST_PROTOCOL_VERSION: u32 = 40;
const PKT_SET_CLIENT_NAME: u32 = 50;
const PKT_RESIZE_ZONE: u32 = 1000;
const PKT_UPDATE_LEDS: u32 = 1050;
const PKT_UPDATE_MODE: u32 = 1101;
const DEFAULT_ARGB_ZONE_LEDS: u16 = 24;
const MAX_PACKET_BYTES: usize = 8 * 1024 * 1024;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Debug, Clone)]
pub struct ParsedDirectMode {
    pub index: i32,
    pub raw_mode_bytes: Vec<u8>,
}

pub struct OpenRgbClient {
    stream: TcpStream,
    protocol_version: u32,
}

impl OpenRgbClient {
    pub fn connect(host: &str, port: u16) -> Result<Self, String> {
        let addr_str = format!("{host}:{port}");
        let addrs: Vec<SocketAddr> = addr_str
            .to_socket_addrs()
            .map_err(|e| format!("Некорректный адрес OpenRGB ({addr_str}): {e}"))?
            .collect();
        let addr = addrs
            .into_iter()
            .next()
            .ok_or_else(|| format!("Не удалось разрешить адрес OpenRGB ({addr_str})"))?;

        let timeout_ms = if addr.ip().is_loopback() { 400 } else { 800 };
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
            .map_err(|e| format!("OpenRGB SDK недоступен на {addr_str}: {e}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

        let mut client = Self {
            stream,
            protocol_version: 1,
        };
        client.send_packet(0, PKT_SET_CLIENT_NAME, b"Lumen\0")?;
        client.send_packet(0, PKT_REQUEST_PROTOCOL_VERSION, &4u32.to_le_bytes())?;
        if let Ok((_, pkt_id, payload)) = client.read_packet() {
            if pkt_id == PKT_REQUEST_PROTOCOL_VERSION && payload.len() >= 4 {
                let server_ver = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
                client.protocol_version = server_ver.clamp(1, 4);
            }
        }
        Ok(client)
    }

    pub fn protocol_version(&self) -> u32 {
        self.protocol_version
    }

    pub fn controller_count(&mut self) -> Result<u32, String> {
        self.send_packet(0, PKT_REQUEST_CONTROLLER_COUNT, &[])?;
        let (_, _, count_payload) = self.read_packet()?;
        if count_payload.len() < 4 {
            return Err("OpenRGB вернул усечённый ответ числа контроллеров".into());
        }
        Ok(u32::from_le_bytes([
            count_payload[0],
            count_payload[1],
            count_payload[2],
            count_payload[3],
        ])
        .min(64))
    }

    pub fn enumerate_devices(
        &mut self,
        zone_sizes: &BTreeMap<String, u16>,
    ) -> Result<Vec<(u32, RgbDevice)>, String> {
        self.send_packet(0, PKT_REQUEST_CONTROLLER_COUNT, &[])?;
        let (_, _, count_payload) = self.read_packet()?;
        if count_payload.len() < 4 {
            return Err("OpenRGB вернул усечённый ответ числа контроллеров".into());
        }
        let count = u32::from_le_bytes([
            count_payload[0],
            count_payload[1],
            count_payload[2],
            count_payload[3],
        ])
        .min(64);

        let mut out = Vec::new();
        for idx in 0..count {
            self.send_packet(idx, PKT_REQUEST_CONTROLLER_DATA, &self.protocol_version.to_le_bytes())?;
            let (_, _, payload) = self.read_packet()?;
            let Ok((mut device, mut direct_mode)) =
                parse_controller_data(idx, self.protocol_version, &payload)
            else {
                continue;
            };

            let mut resized = false;
            for zone in &device.zones {
                if zone.leds_max <= zone.leds_min || zone.leds_max <= 1 {
                    continue;
                }
                let key = format!("{}::{}", device.name, zone.name);
                let target = if let Some(&custom) = zone_sizes.get(&key) {
                    custom.clamp(zone.leds_min, zone.leds_max)
                } else if zone.leds_count == 0 {
                    DEFAULT_ARGB_ZONE_LEDS.clamp(zone.leds_min, zone.leds_max)
                } else {
                    zone.leds_count
                };
                if target != zone.leds_count {
                    let pkt = build_resize_zone_packet(idx, zone.index as i32, target as i32);
                    if self.stream.write_all(&pkt).is_ok() {
                        resized = true;
                    }
                }
            }

            if resized {
                std::thread::sleep(Duration::from_millis(120));
                if self
                    .send_packet(
                        idx,
                        PKT_REQUEST_CONTROLLER_DATA,
                        &self.protocol_version.to_le_bytes(),
                    )
                    .is_ok()
                {
                    if let Ok((_, _, refreshed_payload)) = self.read_packet() {
                        if let Ok((refreshed_dev, refreshed_dm)) =
                            parse_controller_data(idx, self.protocol_version, &refreshed_payload)
                        {
                            device = refreshed_dev;
                            direct_mode = refreshed_dm;
                        }
                    }
                }
            }

            if let Some(dm) = direct_mode {
                let pkt = build_update_mode_packet(idx, dm.index, &dm.raw_mode_bytes);
                let _ = self.stream.write_all(&pkt);
                let _ = self.stream.flush();
            }
            out.push((idx, device));
        }
        Ok(out)
    }

    pub fn update_device_leds(&mut self, controller_idx: u32, leds: &[[u8; 3]]) -> Result<(), String> {
        let pkt = build_update_leds_packet(controller_idx, leds);
        self.stream
            .write_all(&pkt)
            .map_err(|e| format!("Ошибка записи LED в OpenRGB: {e}"))
    }

    fn send_packet(&mut self, device_idx: u32, pkt_id: u32, payload: &[u8]) -> Result<(), String> {
        let mut buf = Vec::with_capacity(16 + payload.len());
        buf.extend_from_slice(MAGIC);
        buf.extend_from_slice(&device_idx.to_le_bytes());
        buf.extend_from_slice(&pkt_id.to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
        self.stream
            .write_all(&buf)
            .map_err(|e| format!("Ошибка отправки пакета OpenRGB: {e}"))
    }

    fn read_packet(&mut self) -> Result<(u32, u32, Vec<u8>), String> {
        let mut header = [0u8; 16];
        self.stream
            .read_exact(&mut header)
            .map_err(|e| format!("Ошибка чтения заголовка OpenRGB: {e}"))?;
        if &header[0..4] != MAGIC {
            return Err("Некорректная сигнатура пакета OpenRGB".into());
        }
        let dev_idx = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let pkt_id = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let size = u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
        if size > MAX_PACKET_BYTES {
            return Err(format!("Слишком большой пакет OpenRGB ({size} байт)"));
        }
        let mut payload = vec![0u8; size];
        if size > 0 {
            self.stream
                .read_exact(&mut payload)
                .map_err(|e| format!("Ошибка чтения тела пакета OpenRGB: {e}"))?;
        }
        Ok((dev_idx, pkt_id, payload))
    }
}

pub fn build_resize_zone_packet(controller_idx: u32, zone_idx: i32, new_size: i32) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(24);
    pkt.extend_from_slice(MAGIC);
    pkt.extend_from_slice(&controller_idx.to_le_bytes());
    pkt.extend_from_slice(&PKT_RESIZE_ZONE.to_le_bytes());
    pkt.extend_from_slice(&8u32.to_le_bytes());
    pkt.extend_from_slice(&zone_idx.to_le_bytes());
    pkt.extend_from_slice(&new_size.to_le_bytes());
    pkt
}

pub fn build_update_leds_packet(controller_idx: u32, leds: &[[u8; 3]]) -> Vec<u8> {
    let count = leds.len().min(u16::MAX as usize);
    let data_size = (4 + 2 + count * 4) as u32;
    let mut pkt = Vec::with_capacity(16 + data_size as usize);
    pkt.extend_from_slice(MAGIC);
    pkt.extend_from_slice(&controller_idx.to_le_bytes());
    pkt.extend_from_slice(&PKT_UPDATE_LEDS.to_le_bytes());
    pkt.extend_from_slice(&data_size.to_le_bytes());
    pkt.extend_from_slice(&data_size.to_le_bytes());
    pkt.extend_from_slice(&(count as u16).to_le_bytes());
    for rgb in leds.iter().take(count) {
        pkt.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 0]);
    }
    pkt
}

pub fn build_update_mode_packet(
    controller_idx: u32,
    mode_idx: i32,
    raw_mode_bytes: &[u8],
) -> Vec<u8> {
    let data_size = (4 + 4 + raw_mode_bytes.len()) as u32;
    let mut pkt = Vec::with_capacity(16 + data_size as usize);
    pkt.extend_from_slice(MAGIC);
    pkt.extend_from_slice(&controller_idx.to_le_bytes());
    pkt.extend_from_slice(&PKT_UPDATE_MODE.to_le_bytes());
    pkt.extend_from_slice(&data_size.to_le_bytes());
    pkt.extend_from_slice(&data_size.to_le_bytes());
    pkt.extend_from_slice(&mode_idx.to_le_bytes());
    pkt.extend_from_slice(raw_mode_bytes);
    pkt
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "Переполнение курсора OpenRGB".to_string())?;
        if end > self.buf.len() {
            return Err("Усечённый пакет ControllerData OpenRGB".into());
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_u16()? as usize;
        let bytes = self.take(len)?;
        let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
        Ok(String::from_utf8_lossy(trimmed).trim().to_string())
    }
}

fn map_device_type(raw: i32) -> &'static str {
    match raw {
        0 => "motherboard",
        1 => "dram",
        2 => "gpu",
        3 => "cooler",
        4 => "ledstrip",
        5 => "keyboard",
        6 => "mouse",
        7 => "mousemat",
        8 => "headset",
        _ => "accessory",
    }
}

pub fn parse_controller_data(
    controller_idx: u32,
    protocol_ver: u32,
    payload: &[u8],
) -> Result<(RgbDevice, Option<ParsedDirectMode>), String> {
    let mut cur = Cursor::new(payload);
    let _data_size = cur.read_u32()?;
    let device_type_raw = cur.read_i32()?;
    let device_type = map_device_type(device_type_raw).to_string();
    let name = cur.read_string()?;
    let vendor = if protocol_ver >= 1 {
        cur.read_string()?
    } else {
        String::new()
    };
    let _description = cur.read_string()?;
    let _version = cur.read_string()?;
    let _serial = cur.read_string()?;
    let _location = cur.read_string()?;

    let num_modes = cur.read_u16()?;
    let _active_mode = cur.read_i32()?;
    let mut direct_mode: Option<ParsedDirectMode> = None;

    for mode_i in 0..num_modes {
        let mode_start = cur.pos;
        let mode_name = cur.read_string()?;
        let _mode_value = cur.read_i32()?;
        let _mode_flags = cur.read_u32()?;
        let _speed_min = cur.read_u32()?;
        let _speed_max = cur.read_u32()?;
        if protocol_ver >= 3 {
            let _brightness_min = cur.read_u32()?;
            let _brightness_max = cur.read_u32()?;
        }
        let _colors_min = cur.read_u32()?;
        let _colors_max = cur.read_u32()?;
        let _speed = cur.read_u32()?;
        if protocol_ver >= 3 {
            let _brightness = cur.read_u32()?;
        }
        let _direction = cur.read_u32()?;
        let _color_mode = cur.read_u32()?;
        let mode_num_colors = cur.read_u16()? as usize;
        cur.take(mode_num_colors * 4)?;
        let mode_end = cur.pos;

        if direct_mode.is_none() && mode_name.eq_ignore_ascii_case("direct") {
            direct_mode = Some(ParsedDirectMode {
                index: mode_i as i32,
                raw_mode_bytes: payload[mode_start..mode_end].to_vec(),
            });
        }
    }

    let num_zones = cur.read_u16()?;
    let mut matrix_map: Option<(u16, u16, Vec<(u32, f32, f32)>)> = None;
    let mut zone_led_offset = 0u32;
    let mut zones = Vec::with_capacity(num_zones as usize);

    for zone_i in 0..num_zones {
        let zone_name = cur.read_string()?;
        let _zone_type = cur.read_i32()?;
        let leds_min = cur.read_u32()?;
        let leds_max = cur.read_u32()?;
        let zone_leds_count = cur.read_u32()?;
        zones.push(RgbZoneInfo {
            index: zone_i,
            name: if zone_name.is_empty() {
                format!("Zone {}", zone_i + 1)
            } else {
                zone_name
            },
            leds_count: zone_leds_count.min(u16::MAX as u32) as u16,
            leds_min: leds_min.min(u16::MAX as u32) as u16,
            leds_max: leds_max.min(u16::MAX as u32) as u16,
        });
        let matrix_len = cur.read_u16()? as usize;
        if matrix_len > 0 {
            let matrix_bytes = cur.take(matrix_len)?;
            if matrix_bytes.len() >= 8 {
                let mut m_cur = Cursor::new(matrix_bytes);
                let m_height = m_cur.read_u32()? as usize;
                let m_width = m_cur.read_u32()? as usize;
                let max_cells = (matrix_bytes.len() - 8) / 4;
                if m_height > 0 && m_width > 0 {
                    let mut mapped = Vec::new();
                    'rows: for r in 0..m_height {
                        for c in 0..m_width {
                            if m_cur.pos.saturating_add(4) > matrix_bytes.len()
                                || mapped.len() >= max_cells
                            {
                                break 'rows;
                            }
                            let led_id = m_cur.read_u32()?;
                            if led_id != 0xFFFF_FFFF {
                                if let Some(abs_idx) = zone_led_offset.checked_add(led_id) {
                                    let lx = if m_width <= 1 {
                                        0.5
                                    } else {
                                        c as f32 / (m_width - 1) as f32
                                    };
                                    let ly = if m_height <= 1 {
                                        0.5
                                    } else {
                                        r as f32 / (m_height - 1) as f32
                                    };
                                    mapped.push((abs_idx, lx, ly));
                                }
                            }
                        }
                    }
                    if matrix_map.is_none() && !mapped.is_empty() {
                        matrix_map = Some((
                            m_width.min(u16::MAX as usize) as u16,
                            m_height.min(u16::MAX as usize) as u16,
                            mapped,
                        ));
                    }
                }
            }
        }
        if protocol_ver >= 4 {
            let num_segments = cur.read_u16()?;
            for _ in 0..num_segments {
                let _seg_name = cur.read_string()?;
                let _seg_type = cur.read_i32()?;
                let _seg_start = cur.read_u32()?;
                let _seg_count = cur.read_u32()?;
            }
        }
        zone_led_offset = zone_led_offset.saturating_add(zone_leds_count);
    }

    let num_leds = cur.read_u16()?;
    let mut led_names = Vec::with_capacity(num_leds as usize);
    for i in 0..num_leds {
        let led_name = cur.read_string()?;
        let _led_val = cur.read_u32()?;
        led_names.push(if led_name.is_empty() {
            format!("LED {}", i + 1)
        } else {
            led_name
        });
    }
    let num_colors = cur.read_u16()? as usize;
    let color_bytes = num_colors
        .checked_mul(4)
        .ok_or_else(|| "Переполнение списка цветов OpenRGB".to_string())?;
    cur.take(color_bytes)?;

    let (topology, matrix_cols, matrix_rows, mut leds) = if let Some((cols, rows, mapped)) = matrix_map {
        let mut nodes = generate_topology_nodes(num_leds, RgbTopology::Matrix, Some(cols), Some(rows));
        for (idx, lx, ly) in mapped {
            if let Some(node) = nodes.get_mut(idx as usize) {
                node.lx = lx;
                node.ly = ly;
            }
        }
        (RgbTopology::Matrix, Some(cols), Some(rows), nodes)
    } else if device_type == "cooler" {
        (
            RgbTopology::Ring,
            None,
            None,
            generate_topology_nodes(num_leds, RgbTopology::Ring, None, None),
        )
    } else {
        (
            RgbTopology::Linear,
            None,
            None,
            generate_topology_nodes(num_leds, RgbTopology::Linear, None, None),
        )
    };

    for (node, led_name) in leds.iter_mut().zip(led_names.into_iter()) {
        node.name = led_name;
    }

    let clean_name = if name.is_empty() {
        format!("OpenRGB Controller #{controller_idx}")
    } else {
        name
    };
    let device = RgbDevice {
        id: format!("openrgb:{controller_idx}:{clean_name}"),
        name: clean_name,
        vendor: if vendor.is_empty() {
            "OpenRGB".into()
        } else {
            vendor
        },
        device_type,
        transport: RgbTransportKind::Openrgb,
        topology,
        matrix_cols,
        matrix_rows,
        has_direct_mode: direct_mode.is_some(),
        leds,
        zones,
    };

    Ok((device, direct_mode))
}

const OPENRGB_FALLBACK_ZIP_URL: &str =
    "https://github.com/CalcProgrammer1/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip";
const OPENRGB_LATEST_API_URL: &str =
    "https://api.github.com/repos/CalcProgrammer1/OpenRGB/releases/latest";

pub fn openrgb_extension_dir(root: &Path) -> PathBuf {
    root.join("extensions").join("OpenRGB")
}

fn find_exe_in_dir(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("OpenRGB.exe");
    if direct.is_file() {
        return Some(direct);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let nested = path.join("OpenRGB.exe");
            if nested.is_file() {
                return Some(nested);
            }
        }
    }
    None
}

pub fn find_openrgb_exe(root: Option<&Path>, custom: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = custom.map(str::trim).filter(|p| !p.is_empty()) {
        let pb = PathBuf::from(path);
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Some(data_root) = root {
        if let Some(found) = find_exe_in_dir(&openrgb_extension_dir(data_root)) {
            return Some(found);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if let Some(found) = find_exe_in_dir(&openrgb_extension_dir(exe_dir)) {
                return Some(found);
            }
        }
    }
    let mut candidates = vec![
        PathBuf::from(r"C:\Program Files\OpenRGB\OpenRGB.exe"),
        PathBuf::from(r"C:\Program Files (x86)\OpenRGB\OpenRGB.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(Path::new(&local).join("Programs").join("OpenRGB").join("OpenRGB.exe"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(Path::new(&profile).join("OpenRGB").join("OpenRGB.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn is_openrgb_process_running() -> bool {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    sys.processes()
        .values()
        .any(|p| p.name().to_string_lossy().eq_ignore_ascii_case("openrgb.exe"))
}

pub fn spawn_openrgb_server(exe: &Path, port: u16) -> Result<(), String> {
    let already_admin = unsafe { IsUserAnAdmin().as_bool() };
    if !already_admin {
        let verb = to_wide("runas");
        let file = to_wide(&exe.to_string_lossy());
        let params = to_wide(&format!(
            "--server --server-port {port} --startminimized --loglevel 0"
        ));
        let dir = to_wide(
            &exe.parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        let res = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR(params.as_ptr()),
                PCWSTR(dir.as_ptr()),
                SW_HIDE,
            )
        };
        if (res.0 as isize) > 32 {
            return Ok(());
        }
    }

    // Если уже с правами администратора или пользователь отклонил UAC —
    // запускаем без повышения (USB HID контроллеры всё равно будут работать).
    Command::new(exe)
        .args([
            "--server",
            "--server-port",
            &port.to_string(),
            "--startminimized",
            "--loglevel",
            "0",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("Не удалось запустить OpenRGB: {e}"))?;
    Ok(())
}

fn resolve_portable_zip_url(client: &reqwest::blocking::Client) -> String {
    let Ok(resp) = client
        .get(OPENRGB_LATEST_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
    else {
        return OPENRGB_FALLBACK_ZIP_URL.to_string();
    };
    let Ok(json) = resp.json::<serde_json::Value>() else {
        return OPENRGB_FALLBACK_ZIP_URL.to_string();
    };
    let Some(assets) = json.get("assets").and_then(|v| v.as_array()) else {
        return OPENRGB_FALLBACK_ZIP_URL.to_string();
    };
    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name.contains("Windows_64") && name.ends_with(".zip") && !url.is_empty() {
            return url.to_string();
        }
    }
    OPENRGB_FALLBACK_ZIP_URL.to_string()
}

pub fn install_openrgb_portable(root: &Path) -> Result<PathBuf, String> {
    let ext_root = root.join("extensions");
    std::fs::create_dir_all(&ext_root)
        .map_err(|e| format!("Не удалось создать папку extensions: {e}"))?;

    let client = reqwest::blocking::Client::builder()
        .user_agent("Lumen-RGB")
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("Не удалось инициализировать HTTP-клиент: {e}"))?;

    let zip_url = resolve_portable_zip_url(&client);
    let mut resp = client
        .get(&zip_url)
        .send()
        .map_err(|e| format!("Не удалось скачать OpenRGB ({zip_url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Сервер вернул код {} при скачивании OpenRGB", resp.status()));
    }

    let zip_path = ext_root.join("openrgb-download.zip");
    let stage_dir = ext_root.join("OpenRGB-staging");
    let target_dir = openrgb_extension_dir(root);

    let _ = std::fs::remove_file(&zip_path);
    let _ = std::fs::remove_dir_all(&stage_dir);

    {
        let mut file = std::fs::File::create(&zip_path)
            .map_err(|e| format!("Не удалось создать временный архив: {e}"))?;
        std::io::copy(&mut resp, &mut file)
            .map_err(|e| format!("Ошибка записи архива OpenRGB: {e}"))?;
    }

    let ps_cmd = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
        zip_path.display().to_string().replace('\'', "''"),
        stage_dir.display().to_string().replace('\'', "''"),
    );
    let extract = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Не удалось распаковать архив OpenRGB: {e}"))?;
    let _ = std::fs::remove_file(&zip_path);

    if !extract.status.success() {
        let _ = std::fs::remove_dir_all(&stage_dir);
        let stderr = String::from_utf8_lossy(&extract.stderr);
        return Err(format!("Ошибка распаковки OpenRGB: {}", stderr.trim()));
    }

    let extracted_exe = find_exe_in_dir(&stage_dir)
        .ok_or_else(|| "В скачанном архиве не найден OpenRGB.exe".to_string())?;
    let payload_dir = extracted_exe
        .parent()
        .ok_or_else(|| "Некорректный путь OpenRGB.exe".to_string())?
        .to_path_buf();

    if target_dir.exists() {
        let _ = std::fs::remove_dir_all(&target_dir);
    }
    if std::fs::rename(&payload_dir, &target_dir).is_err() {
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Не удалось создать папку extensions/OpenRGB: {e}"))?;
        let copy_cmd = format!(
            "Copy-Item -Path '{}/*' -Destination '{}' -Recurse -Force",
            payload_dir.display().to_string().replace('\'', "''"),
            target_dir.display().to_string().replace('\'', "''"),
        );
        let copied = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &copy_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Не удалось скопировать OpenRGB в extensions/OpenRGB: {e}"))?;
        if !copied.status.success() {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err("Не удалось перенести файлы OpenRGB в extensions/OpenRGB".into());
        }
    }
    let _ = std::fs::remove_dir_all(&stage_dir);

    // Опционально доустанавливаем PawnIO для SMBus (ОЗУ), если его ещё нет — не блокируем USB HID при ошибке
    if !Path::new(r"C:\Program Files\PawnIO").exists() {
        let _ = Command::new("winget")
            .args([
                "install",
                "--exact",
                "--id",
                "namazso.PawnIO",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--silent",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    find_exe_in_dir(&target_dir)
        .ok_or_else(|| "OpenRGB.exe не найден после распаковки в extensions/OpenRGB".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_str(out: &mut Vec<u8>, s: &str) {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&bytes);
    }

    #[test]
    fn rejects_truncated_controller_packet_without_panic() {
        let bad = vec![0u8; 10];
        assert!(parse_controller_data(0, 3, &bad).is_err());
    }

    #[test]
    fn encodes_header_and_update_leds_payload_matching_orgb_spec() {
        let pkt = build_update_leds_packet(2, &[[255, 128, 64], [10, 20, 30]]);
        assert_eq!(&pkt[0..4], b"ORGB");
        assert_eq!(u32::from_le_bytes(pkt[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(pkt[8..12].try_into().unwrap()), 1050);
        assert_eq!(&pkt[22..26], &[255, 128, 64, 0]);
        assert_eq!(&pkt[26..30], &[10, 20, 30, 0]);
    }

    #[test]
    fn parses_v3_controller_with_direct_mode_and_leds() {
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_le_bytes()); // data_size placeholder
        body.extend_from_slice(&3i32.to_le_bytes()); // Cooler
        push_str(&mut body, "Lian Li UniFan");
        push_str(&mut body, "Lian Li");
        push_str(&mut body, "Desc");
        push_str(&mut body, "1.0");
        push_str(&mut body, "SN123");
        push_str(&mut body, "HID");
        body.extend_from_slice(&1u16.to_le_bytes()); // 1 mode
        body.extend_from_slice(&0i32.to_le_bytes()); // active mode
        // Mode 0: Direct
        push_str(&mut body, "Direct");
        body.extend_from_slice(&0i32.to_le_bytes()); // value
        body.extend_from_slice(&0u32.to_le_bytes()); // flags
        body.extend_from_slice(&0u32.to_le_bytes()); // speed_min
        body.extend_from_slice(&0u32.to_le_bytes()); // speed_max
        body.extend_from_slice(&0u32.to_le_bytes()); // brightness_min (v3)
        body.extend_from_slice(&100u32.to_le_bytes()); // brightness_max (v3)
        body.extend_from_slice(&0u32.to_le_bytes()); // colors_min
        body.extend_from_slice(&0u32.to_le_bytes()); // colors_max
        body.extend_from_slice(&0u32.to_le_bytes()); // speed
        body.extend_from_slice(&100u32.to_le_bytes()); // brightness (v3)
        body.extend_from_slice(&0u32.to_le_bytes()); // direction
        body.extend_from_slice(&1u32.to_le_bytes()); // color_mode
        body.extend_from_slice(&0u16.to_le_bytes()); // num_colors
        // Zones: 0
        body.extend_from_slice(&0u16.to_le_bytes());
        // LEDs: 4
        body.extend_from_slice(&4u16.to_le_bytes());
        for i in 0..4 {
            push_str(&mut body, &format!("Fan LED {}", i + 1));
            body.extend_from_slice(&(i as u32).to_le_bytes());
        }
        // Colors: 4
        body.extend_from_slice(&4u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 16]);

        let (dev, dm) = parse_controller_data(0, 3, &body).expect("valid v3 controller");
        assert_eq!(dev.name, "Lian Li UniFan");
        assert_eq!(dev.vendor, "Lian Li");
        assert_eq!(dev.device_type, "cooler");
        assert_eq!(dev.topology, RgbTopology::Ring);
        assert_eq!(dev.leds.len(), 4);
        assert!(dev.has_direct_mode);
        assert_eq!(dm.unwrap().index, 0);
    }

    #[test]
    fn rejects_malformed_matrix_and_truncated_colors_without_hang_or_panic() {
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&5i32.to_le_bytes());
        push_str(&mut body, "BadMatrix");
        push_str(&mut body, "Vendor");
        push_str(&mut body, "");
        push_str(&mut body, "");
        push_str(&mut body, "");
        push_str(&mut body, "");
        body.extend_from_slice(&0u16.to_le_bytes()); // modes
        body.extend_from_slice(&0i32.to_le_bytes()); // active mode
        body.extend_from_slice(&1u16.to_le_bytes()); // 1 zone
        push_str(&mut body, "Z0");
        body.extend_from_slice(&2i32.to_le_bytes()); // Matrix
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&8u16.to_le_bytes()); // matrix_len = 8 (no cells)
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // malicious m_height
        body.extend_from_slice(&1u32.to_le_bytes()); // m_width
        body.extend_from_slice(&0u16.to_le_bytes()); // 0 leds
        body.extend_from_slice(&4u16.to_le_bytes()); // 4 colors claimed, 0 bytes left

        assert!(parse_controller_data(0, 3, &body).is_err());
    }

    #[test]
    fn find_openrgb_exe_prefers_lumen_extensions_dir_and_handles_nested_zip_dir() {
        let dir = std::env::temp_dir().join(format!("lumen-openrgb-ext-{}", std::process::id()));
        let nested = dir.join("extensions").join("OpenRGB").join("OpenRGB Windows 64-bit");
        std::fs::create_dir_all(&nested).unwrap();
        let fake_exe = nested.join("OpenRGB.exe");
        std::fs::write(&fake_exe, b"MZ").unwrap();

        let found = find_openrgb_exe(Some(&dir), None).expect("should find nested portable exe");
        assert_eq!(found, fake_exe);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_resize_zone_packet_matching_orgb_spec() {
        let pkt = build_resize_zone_packet(2, 1, 24);
        assert_eq!(&pkt[0..4], b"ORGB");
        assert_eq!(u32::from_le_bytes(pkt[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(pkt[8..12].try_into().unwrap()), 1000);
        assert_eq!(u32::from_le_bytes(pkt[12..16].try_into().unwrap()), 8);
        assert_eq!(i32::from_le_bytes(pkt[16..20].try_into().unwrap()), 1);
        assert_eq!(i32::from_le_bytes(pkt[20..24].try_into().unwrap()), 24);
    }
}
