use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbaImage};
use serialport::{SerialPort, SerialPortType};
use sysinfo::Disks;
use tauri::{AppHandle, Manager};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::models::{CursorStatus, GrokUsage, MachineStats, PanelLive};
use crate::panel_layout::{self, apply_weather};
use crate::state::{guard, AppState};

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
    let mut next_snap = Instant::now();
    loop {
        if port.is_none() && wait.elapsed() >= Duration::from_secs(4) {
            wait = Instant::now();
            port = claim();
            if port.is_some() {
                force_lay = true;
                next_snap = Instant::now() + Duration::from_secs(2);
            }
        }
        disk_tick = disk_tick.wrapping_add(1);
        if disk_tick % 5 == 0 {
            disks.refresh(true);
        } else {
            disks.refresh(false);
        }
        let (disk_used, disk_total) = disk_space(&disks);
        let live = remember_live(&app, disk_used, disk_total, port.is_some());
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
                    next_snap = Instant::now() + Duration::from_secs(2);
                }
            }
            if !failed {
                let line = encode(&current(&app), current_cursor(&app).as_ref(), grok.as_ref(), &live);
                failed = link.write_all(line.as_bytes()).is_err() || link.flush().is_err();
            }
            if !failed && Instant::now() >= next_snap {
                match pull_snap(&mut **link, 2) {
                    Ok((w, h, jpeg)) => {
                        remember_frame(&app, Some(jpeg), Some(w), Some(h), None);
                        next_snap = Instant::now() + Duration::from_secs(3);
                    }
                    Err(err) => {
                        remember_frame(&app, None, None, None, Some(err));
                        next_snap = Instant::now() + Duration::from_secs(8);
                    }
                }
            }
            if failed {
                port = None;
                force_lay = true;
                remember_live(&app, disk_used, disk_total, false);
                remember_frame(&app, None, None, None, Some("порт потерян".into()));
                thread::sleep(Duration::from_secs(2));
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn remember_frame(
    app: &AppHandle,
    jpeg: Option<String>,
    w: Option<u32>,
    h: Option<u32>,
    err: Option<String>,
) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let mut live = guard(&state.panel_live);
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
fn read_frame_header(port: &mut dyn SerialPort, budget: Duration) -> Result<(String, Vec<u8>), String> {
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
        let line = std::str::from_utf8(&slice[..nl]).ok()?.trim().trim_end_matches('\r');
        if line.starts_with("FRAME ") || line.starts_with("FRAME ERR") {
            let rest = slice[nl + 1..].to_vec();
            return Some((line.to_string(), rest));
        }
        // баннер LUMEN-PANEL и прочий текст — пропускаем строку
        start += nl + 1;
    }
    None
}

fn read_exact_from(port: &mut dyn SerialPort, seed: Vec<u8>, n: usize, budget: Duration) -> Result<Vec<u8>, String> {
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
    if parts.len() < 5 || parts[0] != "FRAME" {
        return Err(format!("плохой заголовок: {header}"));
    }
    let w: u32 = parts[1].parse().map_err(|_| "нет ширины".to_string())?;
    let h: u32 = parts[2].parse().map_err(|_| "нет высоты".to_string())?;
    let n: usize = parts[4].parse().map_err(|_| "нет размера".to_string())?;
    if w == 0 || h == 0 || n != (w as usize) * (h as usize) * 2 || n > 800 * 480 * 2 {
        return Err(format!("странный кадр {w}x{h} n={n}"));
    }
    let _ = port.set_timeout(Duration::from_millis(800));
    let raw = read_exact_from(port, seed, n, Duration::from_secs(45))?;
    wait_endframe(port, Duration::from_secs(3));
    let _ = port.set_timeout(Duration::from_millis(80));
    let jpeg = rgb565_jpeg(w, h, &raw)?;
    Ok((w, h, jpeg))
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
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 78);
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
    let mut grok_at = Instant::now() - Duration::from_secs(10);
    let mut weather_city = String::new();
    loop {
        let city = current_city(&app);
        let city_changed = city != weather_city;
        if !city.is_empty() && (city_changed || Instant::now() >= weather_at) {
            match panel_layout::fetch_weather(&city) {
                Ok(hit) => {
                    if let Some(state) = app.try_state::<AppState>() {
                        apply_weather(&mut guard(&state.panel_live), hit);
                    }
                    weather_city = city;
                    weather_at = Instant::now() + Duration::from_secs(15 * 60);
                }
                Err(_) => {
                    weather_at = Instant::now() + Duration::from_secs(120);
                }
            }
        }
        if Instant::now() >= grok_at {
            if let Some(state) = app.try_state::<AppState>() {
                let root = state.root.clone();
                drop(state);
                match crate::grok::fetch_usage(&root) {
                    Ok(usage) => {
                        if let Some(state) = app.try_state::<AppState>() {
                            *guard(&state.grok_cache) = Some((Instant::now(), usage));
                        }
                        grok_at = Instant::now() + Duration::from_secs(15 * 60);
                    }
                    Err(_) => grok_at = Instant::now() + Duration::from_secs(5 * 60),
                }
            }
        }
        thread::sleep(Duration::from_secs(15));
    }
}

fn current(app: &AppHandle) -> MachineStats {
    app.try_state::<AppState>()
        .map(|state| guard(&state.stats).clone())
        .unwrap_or_else(MachineStats::empty)
}

fn current_rev(app: &AppHandle) -> u64 {
    app.try_state::<AppState>()
        .map(|state| *guard(&state.panel_rev))
        .unwrap_or(0)
}

fn current_city(app: &AppHandle) -> String {
    app.try_state::<AppState>()
        .map(|state| guard(&state.panel).city.clone())
        .unwrap_or_default()
}

fn current_lay(app: &AppHandle) -> String {
    app.try_state::<AppState>()
        .map(|state| panel_layout::lay(&guard(&state.panel)))
        .unwrap_or_else(|| "LAY 0\nEND\n".into())
}

fn remember_live(app: &AppHandle, disk_used: u64, disk_total: u64, linked: bool) -> PanelLive {
    app.try_state::<AppState>()
        .map(|state| {
            let mut live = guard(&state.panel_live);
            live.disk_used = disk_used;
            live.disk_total = disk_total;
            live.linked = linked;
            if live.host.is_empty() {
                live.host = host_name();
            }
            live.clone()
        })
        .unwrap_or_default()
}

fn claim() -> Option<Box<dyn SerialPort>> {
    let ports = serialport::available_ports().ok()?;
    for info in ports {
        let SerialPortType::UsbPort(usb) = &info.port_type else {
            continue;
        };
        if usb.vid != 0x1A86 {
            continue;
        }
        let Ok(mut port) = serialport::new(&info.port_name, 115_200)
            .timeout(Duration::from_millis(80))
            .open()
        else {
            continue;
        };
        let _ = port.write_data_terminal_ready(false);
        let _ = port.write_request_to_send(false);
        thread::sleep(Duration::from_millis(400));
        let _ = port.write_all(b"?\n");
        let _ = port.flush();
        if read_banner(&mut *port, Duration::from_millis(2500)) {
            return Some(port);
        }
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
    app.try_state::<AppState>().and_then(|state| {
        guard(&state.cursor_cache)
            .as_ref()
            .map(|(_, status)| status.clone())
    })
}

fn current_grok(app: &AppHandle) -> Option<GrokUsage> {
    app.try_state::<AppState>()
        .and_then(|state| guard(&state.grok_cache).as_ref().map(|(_, usage)| usage.clone()))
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

fn encode(stats: &MachineStats, cursor: Option<&CursorStatus>, grok: Option<&GrokUsage>, live: &PanelLive) -> String {
    let cores = stats
        .cores
        .iter()
        .map(|load| format!("{load:.0}"))
        .collect::<Vec<_>>()
        .join(",");
    let (hour, minute, second, day, wday) = local_time();
    format!(
        "STAT cpu={cpu} ct={ct} cw={cw} mhz={mhz} mu={mu} mt={mt} gl={gl} gt={gt} gw={gw} gmu={gmu} gmt={gmt} gmhz={gmhz} up={up} cores={cores} gpu={gpu} host={host} clk={clk} sec={sec} day={day} wday={wday} cr={cr} cm={cm} cn={cn} cpl={cpl} ca={ca} ci={ci} cto={cto} cu={cu} ce={ce} du={du} dt={dt} wt={wt} wc={wc} wp={wp} wh={wh} gp={gp} ge={ge}\n",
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
        gp = grok.map(|item| format!("{:.0}", item.used_percent)).unwrap_or_else(|| "na".into()),
        ge = date10(grok.and_then(|item| item.period_end.as_deref()).unwrap_or("")),
    )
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
    let wday = names.get(time.wDayOfWeek as usize).copied().unwrap_or("").to_string();
    (
        time.wHour,
        time.wMinute,
        time.wSecond,
        format!("{:02}.{:02}", time.wDay, time.wMonth),
        wday,
    )
}
