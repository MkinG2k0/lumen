use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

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
    loop {
        if port.is_none() && wait.elapsed() >= Duration::from_secs(4) {
            wait = Instant::now();
            port = claim();
            if port.is_some() {
                force_lay = true;
            }
        }
        disk_tick = disk_tick.wrapping_add(1);
        if disk_tick % 5 == 0 {
            disks.refresh(true);
        } else {
            disks.refresh(false);
        }
        let (disk_used, disk_total) = disk_space(&disks);
        let snap = remember_live(&app, disk_used, disk_total, port.is_some());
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
                let line = encode(&current(&app), current_cursor(&app).as_ref(), grok.as_ref(), &snap);
                failed = link.write_all(line.as_bytes()).is_err() || link.flush().is_err();
            }
            if failed {
                port = None;
                force_lay = true;
                remember_live(&app, disk_used, disk_total, false);
                thread::sleep(Duration::from_secs(2));
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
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
