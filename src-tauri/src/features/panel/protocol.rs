use sysinfo::Disks;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::core::models::{CursorStatus, GrokUsage, MachineStats, PanelLive};
use crate::features::devices::DeviceBattery;

pub(super) fn disk_space(disks: &Disks) -> (u64, u64) {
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

pub(super) fn encode(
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

fn pack_devices(devices: &[DeviceBattery]) -> String {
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
