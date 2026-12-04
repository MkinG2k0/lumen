use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbaImage};
use serialport::{SerialPort, SerialPortType};
use sysinfo::Disks;
use tauri::{AppHandle, Manager, State};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::models::{CursorStatus, GrokUsage, MachineStats, PanelLive, PanelPortInfo};
use crate::panel_layout::{self, apply_prayer, apply_weather};
use crate::state::{guard, AppState, GrokState, PanelState};

const PORTS_CACHE_FOR: Duration = Duration::from_secs(8);

fn ports_cache() -> &'static Mutex<Option<(Instant, Vec<PanelPortInfo>)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<PanelPortInfo>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub fn panel_resync(state: State<'_, PanelState>) -> Result<(), String> {
    if let Ok(mut guard) = ports_cache().lock() {
        *guard = None;
    }
    state.resync.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub fn panel_goto_page(state: State<'_, PanelState>, page: u8) -> Result<(), String> {
    *guard(&state.page_req) = Some(page);
    crate::panel_stream::set_page(page);
    guard(&state.live).page = Some(page);
    Ok(())
}

#[tauri::command]
pub fn panel_ports() -> Result<Vec<PanelPortInfo>, String> {
    Ok(list_ports())
}

#[tauri::command]
pub fn panel_set_port(
    state: State<'_, AppState>,
    panel: State<'_, PanelState>,
    port: Option<String>,
) -> Result<(), String> {
    let trimmed = port
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    store_port_pref(&state.root, trimmed.as_deref())?;
    *guard(&panel.port) = trimmed.clone();
    guard(&panel.live).port_pref = trimmed;
    if let Ok(mut guard) = ports_cache().lock() {
        *guard = None;
    }
    panel.resync.store(true, Ordering::SeqCst);
    Ok(())
}

pub fn load_port_pref(root: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(root.join("panel.port"))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn store_port_pref(root: &std::path::Path, port: Option<&str>) -> Result<(), String> {
    let path = root.join("panel.port");
    match port {
        Some(name) => std::fs::write(&path, name).map_err(|err| err.to_string()),
        None => {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|err| err.to_string())?;
            }
            Ok(())
        }
    }
}

fn list_ports() -> Vec<PanelPortInfo> {
    if let Ok(guard) = ports_cache().lock() {
        if let Some((at, ports)) = guard.as_ref() {
            if at.elapsed() < PORTS_CACHE_FOR {
                return ports.clone();
            }
        }
    }
    let ports = list_ports_uncached();
    if let Ok(mut guard) = ports_cache().lock() {
        *guard = Some((Instant::now(), ports.clone()));
    }
    ports
}

fn list_ports_uncached() -> Vec<PanelPortInfo> {
    let Ok(mut ports) = serialport::available_ports() else {
        return Vec::new();
    };
    ports.sort_by(|a, b| a.port_name.cmp(&b.port_name));
    ports
        .into_iter()
        .map(|info| {
            let (ch340, product) = match info.port_type {
                SerialPortType::UsbPort(usb) => {
                    let ch340 = usb.vid == 0x1A86;
                    let product = usb
                        .product
                        .filter(|text| !text.trim().is_empty())
                        .or_else(|| if ch340 { Some("CH340".into()) } else { None });
                    (ch340, product)
                }
                _ => (false, None),
            };
            PanelPortInfo {
                name: info.port_name,
                ch340,
                product,
            }
        })
        .collect()
}

fn take_page_request(app: &AppHandle) -> Option<u8> {
    app.try_state::<PanelState>()
        .and_then(|state| guard(&state.page_req).take())
}

fn pull_page_file(app: &AppHandle) {
    let Some(kernel) = app.try_state::<AppState>() else {
        return;
    };
    let path = kernel.root.join("panel.page");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let _ = std::fs::remove_file(&path);
    if let Ok(page) = text.trim().parse::<u8>() {
        if let Some(panel) = app.try_state::<PanelState>() {
            *guard(&panel.page_req) = Some(page);
        }
    }
}

pub fn spawn(app: AppHandle) {
    let feeds = app.clone();
    thread::spawn(move || feeds_loop(feeds));
    thread::spawn(move || serial_loop(app));
}

fn serial_loop(app: AppHandle) {
    let mut port: Option<Box<dyn SerialPort>> = None;
    let mut wait = Instant::now() - Duration::from_secs(30);
    let mut disks = Disks::new_with_refreshed_list();
    let mut disk_tick = 0u32;
    let mut sent_rev = 0u64;
    let mut force_lay = false;
    let mut stream_fp = String::new();
    let mut force_stream = false;
    let mut snap_tick = 0u8;
    loop {
        if app
            .try_state::<PanelState>()
            .is_some_and(|state| state.resync.swap(false, Ordering::SeqCst))
        {
            port = None;
            wait = Instant::now() - Duration::from_secs(30);
            force_lay = true;
            force_stream = true;
            stream_fp.clear();
            remember_frame(&app, None, None, None, Some("ресинк…".into()));
            crate::debug::event("панель ресинк");
        }
        if port.is_none() && wait.elapsed() >= Duration::from_secs(4) {
            wait = Instant::now();
            port = claim(&app);
            if let Some(link) = port.as_ref() {
                let name = link.name().unwrap_or_else(|| "порт".into());
                crate::debug::event(format!("панель {name} открыт"));
                force_lay = true;
                force_stream = true;
                stream_fp.clear();
                remember_frame(&app, None, None, None, None);
            } else {
                crate::debug::event("панель порт не открылся");
            }
        }
        disk_tick = disk_tick.wrapping_add(1);
        if disk_tick % 5 == 0 {
            disks.refresh(true);
        } else {
            disks.refresh(false);
        }
        let (disk_used, disk_total) = disk_space(&disks);
        let linked_name = port.as_ref().and_then(|link| link.name());
        let live = remember_live(&app, disk_used, disk_total, linked_name);
        let grok = current_grok(&app);
        if let Some(link) = port.as_mut() {
            let rev = current_rev(&app);
            let mut failed = false;
            if force_lay || rev != sent_rev {
                let text = current_lay(&app);
                failed = link.write_all(text.as_bytes()).is_err() || link.flush().is_err();
                if !failed {
                    sent_rev = rev;
                    force_lay = false;
                }
            }
            if !failed {
                pull_page_file(&app);
                if let Some(page) = take_page_request(&app) {
                    crate::panel_stream::set_page(page);
                    crate::debug::event(format!("панель страница {page}"));
                    let cmd = format!("PAGE {page}\n");
                    failed = link.write_all(cmd.as_bytes()).is_err() || link.flush().is_err();
                }
            }
            if !failed {
                match push_stream_config(&app, link, &mut stream_fp, force_stream) {
                    Ok(()) => force_stream = false,
                    Err(()) => failed = true,
                }
            }
            if !failed {
                let line = encode(
                    &current(&app),
                    current_cursor(&app).as_ref(),
                    grok.as_ref(),
                    &live,
                );
                failed = link.write_all(line.as_bytes()).is_err() || link.flush().is_err();
            }
            if !failed {
                drain_touch(&app, &mut **link);
            }
            let mut frame_note: Option<String> = None;
            if !failed {
                snap_tick = snap_tick.wrapping_add(1);
                if snap_tick % 3 == 0 {
                    match pull_snap(&mut **link, 2) {
                        Ok((w, h, jpeg)) => {
                            frame_note = Some(format!("{w}×{h}"));
                            remember_frame(&app, Some(jpeg), Some(w), Some(h), None);
                        }
                        Err(err) => {
                            let _ = link.set_timeout(Duration::from_millis(80));
                            frame_note = Some(err.clone());
                            remember_frame(&app, None, None, None, Some(err));
                        }
                    }
                    let _ = link.set_timeout(Duration::from_millis(80));
                }
            }
            if !failed {
                let name = link.name().unwrap_or_else(|| "порт".into());
                let frame = frame_note.as_deref().unwrap_or("—");
                crate::debug::event(format!("панель {name} кадр={frame}"));
            }
            if failed {
                crate::debug::event("панель порт потерян");
                port = None;
                force_lay = true;
                remember_live(&app, disk_used, disk_total, None);
                remember_frame(&app, None, None, None, Some("порт потерян".into()));
                thread::sleep(Duration::from_secs(2));
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn push_stream_config(
    app: &AppHandle,
    link: &mut Box<dyn SerialPort>,
    sent_fp: &mut String,
    force: bool,
) -> Result<(), ()> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err(());
    };
    let wifi = crate::panel_stream::load_wifi(&state.root);
    let ip = crate::panel_stream::lan_ip();
    let fp = format!(
        "{ip}:{}|{}|{}",
        crate::panel_stream::STREAM_PORT,
        wifi.ssid,
        wifi.pass
    );
    if !force && *sent_fp == fp {
        return Ok(());
    }
    let host_line = format!("HOST {ip}:{}\n", crate::panel_stream::STREAM_PORT);
    if link.write_all(host_line.as_bytes()).is_err() || link.flush().is_err() {
        return Err(());
    }
    if !wifi.ssid.is_empty() {
        let ssid = urlencoding::encode(&wifi.ssid);
        let pass = urlencoding::encode(&wifi.pass);
        let wifi_line = format!("WIFI ssid={ssid} pass={pass}\n");
        if link.write_all(wifi_line.as_bytes()).is_err() || link.flush().is_err() {
            return Err(());
        }
    }
    if link.write_all(b"MODE stream\n").is_err() || link.flush().is_err() {
        return Err(());
    }
    *sent_fp = fp;
    crate::debug::event(format!("панель поток {ip}"));
    Ok(())
}

fn drain_touch(app: &AppHandle, port: &mut dyn SerialPort) {
    let mut buf = [0u8; 256];
    let _ = port.set_timeout(Duration::from_millis(15));
    let mut acc = String::new();
    loop {
        match port.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                while let Some(idx) = acc.find('\n') {
                    let line = acc[..idx].trim().trim_end_matches('\r').to_string();
                    acc = acc[idx + 1..].to_string();
                    if let Some(rest) = line.strip_prefix("TOUCH ") {
                        crate::debug::event(format!("панель касание {}", rest.trim()));
                        let side = rest.trim().parse::<i8>().unwrap_or(1);
                        let dir = if side == 0 { -1 } else { 1 };
                        let count = app
                            .try_state::<PanelState>()
                            .map(|s| guard(&s.layout).pages.len().min(255) as u8)
                            .unwrap_or(1);
                        let page = crate::panel_stream::bump_page(dir, count);
                        if let Some(state) = app.try_state::<PanelState>() {
                            *guard(&state.page_req) = Some(page);
                            guard(&state.live).page = Some(page);
                        }
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => break,
            Err(_) => break,
        }
    }
}

fn remember_frame(
    app: &AppHandle,
    jpeg: Option<String>,
    w: Option<u32>,
    h: Option<u32>,
    err: Option<String>,
) {
    let Some(kernel) = app.try_state::<AppState>() else {
        return;
    };
    if let Some(ref data_url) = jpeg {
        if let Some(b64) = data_url.strip_prefix("data:image/jpeg;base64,") {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                let path = kernel.root.join("images").join("board-live.jpg");
                let _ = std::fs::create_dir_all(kernel.root.join("images"));
                let _ = std::fs::write(&path, bytes);
            }
        }
    }
    let Some(state) = app.try_state::<PanelState>() else {
        return;
    };
    let mut live = guard(&state.live);
    if jpeg.is_some() {
        live.frame_jpeg = jpeg;
        live.frame_w = w;
        live.frame_h = h;
        live.frame_age_ms = Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        );
        live.frame_err = None;
    } else if err.is_some() {
        live.frame_err = err;
    }
}

fn drain_rx(port: &mut dyn SerialPort) {
    let mut buf = [0u8; 512];
    let _ = port.set_timeout(Duration::from_millis(20));
    loop {
        match port.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => break,
            Err(_) => break,
        }
    }
}

/// Ждёт строку FRAME…\n; байты после \\n — уже начало RGB565.
fn read_frame_header(
    port: &mut dyn SerialPort,
    budget: Duration,
) -> Result<(String, Vec<u8>), String> {
    let deadline = Instant::now() + budget;
    let mut acc = Vec::new();
    let mut buf = [0u8; 512];
    while Instant::now() < deadline {
        match port.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                acc.extend_from_slice(&buf[..n]);
                if let Some((header, rest)) = split_frame_header(&acc) {
                    return Ok((header, rest));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => return Err(err.to_string()),
        }
    }
    Err("нет ответа FRAME".into())
}

fn split_frame_header(acc: &[u8]) -> Option<(String, Vec<u8>)> {
    let mut start = 0usize;
    while start < acc.len() {
        let slice = &acc[start..];
        let nl = slice.iter().position(|&b| b == b'\n')?;
        let line = std::str::from_utf8(&slice[..nl])
            .ok()?
            .trim()
            .trim_end_matches('\r');
        if line.starts_with("FRAME ") || line.starts_with("FRAME ERR") {
            let rest = slice[nl + 1..].to_vec();
            return Some((line.to_string(), rest));
        }
        // баннер LUMEN-PANEL и прочий текст — пропускаем строку
        start += nl + 1;
    }
    None
}

fn read_exact_from(
    port: &mut dyn SerialPort,
    seed: Vec<u8>,
    n: usize,
    budget: Duration,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + budget;
    let mut out = seed;
    if out.len() > n {
        out.truncate(n);
        return Ok(out);
    }
    let mut got = out.len();
    out.resize(n, 0);
    while got < n {
        if Instant::now() >= deadline {
            return Err(format!("обрыв кадра {got}/{n}"));
        }
        match port.read(&mut out[got..]) {
            Ok(0) => {}
            Ok(k) => got += k,
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => return Err(err.to_string()),
        }
    }
    Ok(out)
}

fn wait_endframe(port: &mut dyn SerialPort, budget: Duration) {
    let deadline = Instant::now() + budget;
    let mut acc = Vec::new();
    let mut buf = [0u8; 64];
    while Instant::now() < deadline {
        match port.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                acc.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&acc).contains("ENDFRAME") {
                    return;
                }
                if acc.len() > 64 {
                    acc.drain(..acc.len() - 32);
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return,
        }
    }
}

fn pull_snap(port: &mut dyn SerialPort, scale: u8) -> Result<(u32, u32, String), String> {
    drain_rx(port);
    let _ = port.set_timeout(Duration::from_millis(200));
    port.write_all(format!("SNAP {scale}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    port.flush().map_err(|e| e.to_string())?;
    let _ = port.set_timeout(Duration::from_millis(500));
    let (header, seed) = read_frame_header(port, Duration::from_secs(8))?;
    if header.starts_with("FRAME ERR") {
        return Err(header);
    }
    let parts: Vec<&str> = header.split_whitespace().collect();
    if parts.len() < 4 || parts[0] != "FRAME" {
        return Err(format!("плохой заголовок: {header}"));
    }
    let w: u32 = parts[1].parse().map_err(|_| "нет ширины".to_string())?;
    let h: u32 = parts[2].parse().map_err(|_| "нет высоты".to_string())?;
    let fmt = parts[3];
    if w == 0 || h == 0 || w > 800 || h > 480 {
        return Err(format!("странный кадр {w}x{h}"));
    }
    let _ = port.set_timeout(Duration::from_millis(800));
    let raw = if fmt == "rle" {
        decode_rle_frame(port, seed, w, h, Duration::from_secs(30))?
    } else if fmt == "565" && parts.len() >= 5 {
        let n: usize = parts[4].parse().map_err(|_| "нет размера".to_string())?;
        if n != (w as usize) * (h as usize) * 2 {
            return Err(format!("странный размер n={n}"));
        }
        read_exact_from(port, seed, n, Duration::from_secs(45))?
    } else {
        return Err(format!("неизвестный формат: {fmt}"));
    };
    wait_endframe(port, Duration::from_secs(3));
    let _ = port.set_timeout(Duration::from_millis(80));
    let jpeg = rgb565_jpeg(w, h, &raw)?;
    Ok((w, h, jpeg))
}

fn decode_rle_frame(
    port: &mut dyn SerialPort,
    seed: Vec<u8>,
    w: u32,
    h: u32,
    budget: Duration,
) -> Result<Vec<u8>, String> {
    let need = (w as usize) * (h as usize);
    let mut out = Vec::with_capacity(need * 2);
    let mut buf = seed;
    let mut pos = 0usize;
    let deadline = Instant::now() + budget;
    let mut tmp = [0u8; 1024];

    while out.len() / 2 < need {
        while pos + 3 > buf.len() {
            if Instant::now() >= deadline {
                return Err(format!("обрыв RLE {}/{}", out.len() / 2, need));
            }
            match port.read(&mut tmp) {
                Ok(0) => {}
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {}
                Err(err) => return Err(err.to_string()),
            }
        }
        let count = buf[pos] as usize;
        if count == 0 {
            return Err("пустой RLE run".into());
        }
        let lo = buf[pos + 1];
        let hi = buf[pos + 2];
        pos += 3;
        for _ in 0..count {
            if out.len() / 2 >= need {
                break;
            }
            out.push(lo);
            out.push(hi);
        }
    }
    Ok(out)
}

fn rgb565_jpeg(w: u32, h: u32, data: &[u8]) -> Result<String, String> {
    let mut img = RgbaImage::new(w, h);
    for (i, chunk) in data.chunks_exact(2).enumerate() {
        let x = (i as u32) % w;
        let y = (i as u32) / w;
        if y >= h {
            break;
        }
        let px = u16::from_le_bytes([chunk[0], chunk[1]]);
        let r = ((((px >> 11) & 0x1F) as u8) << 3) | ((((px >> 11) & 0x1F) as u8) >> 2);
        let g = ((((px >> 5) & 0x3F) as u8) << 2) | ((((px >> 5) & 0x3F) as u8) >> 4);
        let b = (((px & 0x1F) as u8) << 3) | (((px & 0x1F) as u8) >> 2);
        img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
    }
    let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 85);
    encoder
        .encode(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    ))
}

fn feeds_loop(app: AppHandle) {
    let mut weather_at = Instant::now() - Duration::from_secs(10);
    let mut prayer_at = Instant::now() - Duration::from_secs(10);
    let mut grok_at = Instant::now() - Duration::from_secs(10);
    let mut weather_city = String::new();
    let mut prayer_city = String::new();
    loop {
        let city = current_city(&app);
        let city_changed = city != weather_city;
        if !city.is_empty() && (city_changed || Instant::now() >= weather_at) {
            match panel_layout::fetch_weather(&city) {
                Ok(hit) => {
                    if let Some(state) = app.try_state::<PanelState>() {
                        apply_weather(&mut guard(&state.live), hit);
                    }
                    crate::debug::event(format!("погода {city}"));
                    weather_city = city.clone();
                    weather_at = Instant::now() + Duration::from_secs(15 * 60);
                }
                Err(err) => {
                    crate::debug::event(format!("погода {city}: {err}"));
                    weather_at = Instant::now() + Duration::from_secs(120);
                }
            }
        }
        if !city.is_empty() && (city != prayer_city || Instant::now() >= prayer_at) {
            match panel_layout::fetch_prayer(&city) {
                Ok(times) => {
                    if let Some(state) = app.try_state::<PanelState>() {
                        apply_prayer(&mut guard(&state.live), times);
                    }
                    crate::debug::event(format!("намаз {city}"));
                    prayer_city = city;
                    prayer_at = Instant::now() + Duration::from_secs(6 * 60 * 60);
                }
                Err(err) => {
                    crate::debug::event(format!("намаз {city}: {err}"));
                    prayer_at = Instant::now() + Duration::from_secs(120);
                }
            }
        }
        if Instant::now() >= grok_at && crate::catalog::enabled(&app, "chat") {
            if let Some(state) = app.try_state::<AppState>() {
                let root = state.root.clone();
                drop(state);
                match crate::grok::fetch_usage(&root) {
                    Ok(usage) => {
                        crate::debug::event(format!("grok {:.0}%", usage.used_percent));
                        if let Some(state) = app.try_state::<GrokState>() {
                            *guard(&state.cache) = Some((Instant::now(), usage));
                        }
                        grok_at = Instant::now() + Duration::from_secs(15 * 60);
                    }
                    Err(err) => {
                        crate::debug::event(format!("grok: {err}"));
                        grok_at = Instant::now() + Duration::from_secs(5 * 60);
                    }
                }
            }
        }
        thread::sleep(Duration::from_secs(15));
    }
}

fn current(app: &AppHandle) -> MachineStats {
    crate::stats::snapshot(app).unwrap_or_else(MachineStats::empty)
}

fn current_rev(app: &AppHandle) -> u64 {
    app.try_state::<PanelState>()
        .map(|state| *guard(&state.rev))
        .unwrap_or(0)
}

fn current_city(app: &AppHandle) -> String {
    app.try_state::<PanelState>()
        .map(|state| guard(&state.layout).city.clone())
        .unwrap_or_default()
}

fn current_lay(app: &AppHandle) -> String {
    app.try_state::<PanelState>()
        .map(|state| panel_layout::lay(&guard(&state.layout)))
        .unwrap_or_else(|| "LAY 0\nEND\n".into())
}

fn remember_live(
    app: &AppHandle,
    disk_used: u64,
    disk_total: u64,
    port: Option<String>,
) -> PanelLive {
    let Some(panel) = app.try_state::<PanelState>() else {
        return PanelLive::default();
    };
    let pref = guard(&panel.port).clone();
    let devices = crate::devices::snapshot(app).unwrap_or_default();
    let mut live = guard(&panel.live);
    live.disk_used = disk_used;
    live.disk_total = disk_total;
    live.linked = port.is_some();
    live.port = port;
    live.port_pref = pref;
    live.devices = devices;
    if live.host.is_empty() {
        live.host = host_name();
    }
    live.clone()
}

fn port_pref(app: &AppHandle) -> Option<String> {
    app.try_state::<PanelState>()
        .and_then(|state| guard(&state.port).clone())
}

fn is_adalight_port(name: &str) -> bool {
    name.eq_ignore_ascii_case("COM13")
}

fn claim(app: &AppHandle) -> Option<Box<dyn SerialPort>> {
    let preferred = port_pref(app);
    let mut ports = serialport::available_ports().ok()?;
    if preferred.as_deref().is_some_and(is_adalight_port) {
        return None;
    }
    if let Some(want) = preferred {
        let Some(info) = ports
            .into_iter()
            .find(|info| info.port_name.eq_ignore_ascii_case(&want))
        else {
            return None;
        };
        return try_open(&info);
    }
    // COM13 — лента Adalight, её открытие вешает CH340. Панель — COM9.
    ports.retain(|info| !is_adalight_port(&info.port_name));
    ports.sort_by_key(|info| u8::from(!info.port_name.eq_ignore_ascii_case("COM9")));
    for info in ports {
        let SerialPortType::UsbPort(usb) = &info.port_type else {
            continue;
        };
        if usb.vid != 0x1A86 {
            continue;
        }
        if let Some(port) = try_open(&info) {
            return Some(port);
        }
    }
    None
}

fn try_open(info: &serialport::SerialPortInfo) -> Option<Box<dyn SerialPort>> {
    // сначала новый baud, потом запасной — после прошивки / старых сборок
    for baud in [921_600u32, 115_200] {
        let Ok(mut port) = serialport::new(&info.port_name, baud)
            .timeout(Duration::from_millis(80))
            .open()
        else {
            continue;
        };
        // CH340 при open часто дергает DTR → ресет ESP32; ждём boot + banner
        let _ = port.write_data_terminal_ready(false);
        let _ = port.write_request_to_send(false);
        thread::sleep(Duration::from_millis(2200));
        let _ = port.clear(serialport::ClearBuffer::All);
        let _ = port.write_all(b"?\n");
        let _ = port.flush();
        if read_banner(&mut *port, Duration::from_millis(3500)) {
            return Some(port);
        }
        drop(port);
        thread::sleep(Duration::from_millis(400));
    }
    None
}

fn read_banner(port: &mut dyn SerialPort, budget: Duration) -> bool {
    let deadline = Instant::now() + budget;
    let mut acc = String::new();
    let mut buf = [0u8; 128];
    while Instant::now() < deadline {
        match port.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                if acc.contains("LUMEN-PANEL") {
                    return true;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return false,
        }
    }
    false
}

fn current_cursor(app: &AppHandle) -> Option<CursorStatus> {
    crate::cursorinfo::snapshot(app)
}

fn current_grok(app: &AppHandle) -> Option<GrokUsage> {
    crate::grok::snapshot(app)
}

fn disk_space(disks: &Disks) -> (u64, u64) {
    let mut total = 0u64;
    let mut used = 0u64;
    for disk in disks.list() {
        let whole = disk.total_space();
        if whole == 0 {
            continue;
        }
        total = total.saturating_add(whole);
        used = used.saturating_add(whole.saturating_sub(disk.available_space()));
    }
    (used, total)
}

fn encode(
    stats: &MachineStats,
    cursor: Option<&CursorStatus>,
    grok: Option<&GrokUsage>,
    live: &PanelLive,
) -> String {
    let cores = stats
        .cores
        .iter()
        .map(|load| format!("{load:.0}"))
        .collect::<Vec<_>>()
        .join(",");
    let kinds = if stats.core_kinds.iter().any(|kind| *kind == 1)
        && stats.core_kinds.iter().any(|kind| *kind == 2)
    {
        stats
            .core_kinds
            .iter()
            .take(stats.cores.len())
            .map(|kind| match *kind {
                1 => "1",
                2 => "2",
                _ => "0",
            })
            .collect::<String>()
    } else {
        "na".into()
    };
    let (hour, minute, second, day, wday) = local_time();
    let (top_name, top_cpu) = stats
        .cpu_top
        .first()
        .map(|hit| (word(&hit.name, 18), one(hit.cpu)))
        .unwrap_or_else(|| ("na".into(), "na".into()));
    let (gpu_top_name, gpu_top) = stats
        .gpu_top
        .first()
        .map(|hit| (word(&hit.name, 18), one(hit.gpu)))
        .unwrap_or_else(|| ("na".into(), "na".into()));
    format!(
        "STAT cpu={cpu} ct={ct} cw={cw} mhz={mhz} mu={mu} mt={mt} gl={gl} gt={gt} gw={gw} gmu={gmu} gmt={gmt} gmhz={gmhz} up={up} cores={cores} ck={ck} gpu={gpu} host={host} clk={clk} sec={sec} day={day} wday={wday} cr={cr} cm={cm} cn={cn} cpl={cpl} ca={ca} ci={ci} cto={cto} cu={cu} ce={ce} du={du} dt={dt} wt={wt} wc={wc} wp={wp} wh={wh} wf={wf} ww={ww} wu={wu} gp={gp} ge={ge} pz={pz} pp={pp} pl={pl} pn={pn} ps={ps} pnt={pnt} pbt={pbt} pe={pe} tn={tn} tp={tp} gn={gn} gtp={gtp} dv={dv}\n",
        cpu = one(stats.cpu),
        ct = opt(stats.cpu_temp),
        cw = opt(stats.cpu_watts),
        mhz = stats.cpu_mhz,
        mu = stats.mem_used,
        mt = stats.mem_total,
        gl = opt(stats.gpu_load),
        gt = opt(stats.gpu_temp),
        gw = opt(stats.gpu_watts),
        gmu = stats.gpu_mem_used,
        gmt = stats.gpu_mem_total,
        gmhz = stats.gpu_mhz,
        up = stats.uptime_secs,
        ck = kinds,
        gpu = word(&stats.gpu_name, 32),
        host = word(&live.host, 18),
        clk = format!("{hour:02}:{minute:02}"),
        sec = format!("{second:02}"),
        day = day,
        wday = word(&wday, 16),
        cr = cursor.map(|item| if item.running { "1" } else { "0" }).unwrap_or("na"),
        cm = cursor.map(|item| item.memory_mb).unwrap_or(0),
        cn = cursor.map(|item| item.process_count).unwrap_or(0),
        cpl = word(cursor.and_then(|item| item.plan.as_deref()).unwrap_or("na"), 18),
        ca = cursor.map(|item| opt64(item.auto_percent)).unwrap_or_else(|| "na".into()),
        ci = cursor.map(|item| opt64(item.api_percent)).unwrap_or_else(|| "na".into()),
        cto = cursor.map(|item| opt64(item.total_percent)).unwrap_or_else(|| "na".into()),
        cu = cursor.map(|item| if item.unlimited == Some(true) { "1" } else { "0" }).unwrap_or("na"),
        ce = date10(cursor.and_then(|item| item.cycle_end.as_deref()).unwrap_or("")),
        du = live.disk_used,
        dt = live.disk_total,
        wt = live.temp.map(one).unwrap_or_else(|| "na".into()),
        wc = word(&live.condition, 18),
        wp = word(&live.place, 18),
        wh = live.humidity.map(|item| item.to_string()).unwrap_or_else(|| "na".into()),
        wf = live.feels.map(one).unwrap_or_else(|| "na".into()),
        ww = live.wind.map(one).unwrap_or_else(|| "na".into()),
        wu = live.uv.map(one).unwrap_or_else(|| "na".into()),
        gp = grok.map(|item| format!("{:.0}", item.used_percent)).unwrap_or_else(|| "na".into()),
        ge = date10(grok.and_then(|item| item.period_end.as_deref()).unwrap_or("")),
        pz = if live.prayer.len() >= 29 { live.prayer.as_str() } else { "na" },
        pp = live.print_pct.map(|item| item.to_string()).unwrap_or_else(|| "na".into()),
        pl = live.print_left.map(|item| item.to_string()).unwrap_or_else(|| "na".into()),
        pn = word(&live.print_name, 28),
        ps = if live.print_state.is_empty() { "na".into() } else { word(&live.print_state, 8) },
        pnt = live.print_nozzle.map(one).unwrap_or_else(|| "na".into()),
        pbt = live.print_bed.map(one).unwrap_or_else(|| "na".into()),
        pe = if live.print_error { "1" } else { "0" },
        tn = top_name,
        tp = top_cpu,
        gn = gpu_top_name,
        gtp = gpu_top,
        dv = pack_devices(&live.devices),
    )
}

fn pack_devices(devices: &[crate::devices::DeviceBattery]) -> String {
    let mut ranked: Vec<_> = devices.iter().collect();
    ranked.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| {
                let ap = a.percent.unwrap_or(255);
                let bp = b.percent.unwrap_or(255);
                ap.cmp(&bp)
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    let mut parts = Vec::new();
    for device in ranked.into_iter().take(3) {
        let name = word(&short_device_name(&device.name, &device.kind), 10);
        let body = if device.left_percent.is_some()
            || device.right_percent.is_some()
            || device.case_percent.is_some()
        {
            format!(
                "{}.{}.{}",
                device
                    .left_percent
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                device
                    .right_percent
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                device
                    .case_percent
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
            )
        } else if let Some(pct) = device.percent {
            format!("{pct}")
        } else {
            "na".into()
        };
        let mark = if !device.connected {
            "!"
        } else if device.charging {
            "+"
        } else {
            ""
        };
        parts.push(format!("{name}:{body}{mark}"));
    }
    if parts.is_empty() {
        "na".into()
    } else {
        parts.join(",")
    }
}

fn short_device_name(name: &str, kind: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("airpods") {
        return "AirPods".into();
    }
    if lower.contains("mx master") || lower.contains("mx ") {
        return "MX".into();
    }
    if lower.contains("pro x") {
        return "PRO_X".into();
    }
    if kind.eq_ignore_ascii_case("mouse") {
        return "Mouse".into();
    }
    if kind.eq_ignore_ascii_case("headset") || kind.eq_ignore_ascii_case("headphones") {
        return "Headset".into();
    }
    name.split_whitespace()
        .next()
        .unwrap_or(name)
        .chars()
        .take(10)
        .collect()
}

fn one(value: f32) -> String {
    if value.is_finite() {
        format!("{value:.1}")
    } else {
        "na".into()
    }
}

fn opt(value: Option<f32>) -> String {
    value.map(one).unwrap_or_else(|| "na".into())
}

fn word(value: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if out.chars().count() >= max_chars {
            break;
        }
        if ch.is_whitespace() {
            out.push('_');
        } else if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "na".into()
    } else {
        out
    }
}

fn opt64(value: Option<f64>) -> String {
    value
        .filter(|item| item.is_finite())
        .map(|item| format!("{item:.0}"))
        .unwrap_or_else(|| "na".into())
}

fn date10(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_digit() || ch == '-' {
            out.push(ch);
        }
        if out.len() >= 10 {
            break;
        }
    }
    if out.is_empty() {
        "na".into()
    } else {
        out
    }
}

fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

fn local_time() -> (u16, u16, u16, String, String) {
    let time = unsafe { GetLocalTime() };
    let names = ["вс", "пн", "вт", "ср", "чт", "пт", "сб"];
    let wday = names
        .get(time.wDayOfWeek as usize)
        .copied()
        .unwrap_or("")
        .to_string();
    (
        time.wHour,
        time.wMinute,
        time.wSecond,
        format!("{:02}.{:02}", time.wDay, time.wMonth),
        wday,
    )
}
