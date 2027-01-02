use std::collections::{HashSet, VecDeque};
use std::mem::size_of;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{DiskKind, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::models::{DiskStat, MachineStats};
use crate::core::state::{guard, AppState, StatsState};
use crate::features::system::sensors::{drive_instance, Sensors};
use crate::features::system::tops;

const PROCESSOR_PERFORMANCE: u32 = 8;
pub const HISTORY_WINDOW_SECS: u64 = 15 * 60;
const HISTORY_MAX_POINTS: usize = 700;

#[derive(Clone, Debug, Default)]
pub struct StatsHistorySnapshot {
    pub cpu: Vec<f32>,
    pub ram: Vec<f32>,
    pub gpu: Vec<f32>,
    pub disk: Vec<f32>,
    pub net_bps: Vec<f32>,
    pub span_secs: u64,
}

#[derive(Clone, Copy, Debug)]
struct HistoryPoint {
    at: Instant,
    cpu: f32,
    ram: f32,
    gpu: f32,
    disk: f32,
    net_bps: f32,
}

fn history_ring() -> &'static Mutex<VecDeque<HistoryPoint>> {
    static RING: OnceLock<Mutex<VecDeque<HistoryPoint>>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(HISTORY_MAX_POINTS)))
}

fn push_history_point(ring: &mut VecDeque<HistoryPoint>, now: Instant, stats: &MachineStats) {
    let ram = if stats.mem_total > 0 {
        (stats.mem_used as f32 / stats.mem_total as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let disk = stats
        .disks
        .iter()
        .map(|d| d.load)
        .fold(0.0f32, f32::max)
        .clamp(0.0, 100.0);
    let net_bps = stats.net_rx_bps.saturating_add(stats.net_tx_bps) as f32;
    ring.push_back(HistoryPoint {
        at: now,
        cpu: stats.cpu.clamp(0.0, 100.0),
        ram,
        gpu: stats.gpu_load.unwrap_or(0.0).clamp(0.0, 100.0),
        disk,
        net_bps,
    });
    let window = Duration::from_secs(HISTORY_WINDOW_SECS);
    while ring.len() > HISTORY_MAX_POINTS
        || ring
            .front()
            .is_some_and(|first| now.saturating_duration_since(first.at) > window)
    {
        ring.pop_front();
    }
}

fn snapshot_history_ring(ring: &VecDeque<HistoryPoint>) -> StatsHistorySnapshot {
    let n = ring.len();
    let mut cpu = Vec::with_capacity(n);
    let mut ram = Vec::with_capacity(n);
    let mut gpu = Vec::with_capacity(n);
    let mut disk = Vec::with_capacity(n);
    let mut net_bps = Vec::with_capacity(n);
    for p in ring {
        cpu.push(p.cpu);
        ram.push(p.ram);
        gpu.push(p.gpu);
        disk.push(p.disk);
        net_bps.push(p.net_bps);
    }
    let span_secs = match (ring.front(), ring.back()) {
        (Some(first), Some(last)) => last
            .at
            .saturating_duration_since(first.at)
            .as_secs()
            .min(HISTORY_WINDOW_SECS),
        _ => 0,
    };
    StatsHistorySnapshot {
        cpu,
        ram,
        gpu,
        disk,
        net_bps,
        span_secs,
    }
}

fn record_history(stats: &MachineStats) {
    let mut ring = history_ring().lock().unwrap_or_else(|e| e.into_inner());
    push_history_point(&mut ring, Instant::now(), stats);
}

pub fn history_snapshot() -> StatsHistorySnapshot {
    let ring = history_ring().lock().unwrap_or_else(|e| e.into_inner());
    snapshot_history_ring(&ring)
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(
        class: u32,
        info: *mut core::ffi::c_void,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut system = System::new();
        let mut sensors: Option<Sensors> = None;
        let mut networks = Networks::new_with_refreshed_list();
        let mut disks = Disks::new_with_refreshed_list();
        let mut cached_disks = collect_disks(&disks);
        let mut disk_tick = 0u8;
        let mut net_tick_at = Instant::now();
        let mut cpu_name = String::new();
        let mut previous = if stats_active(&app) {
            system.refresh_memory();
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, proc_kind());
            read_processors()
        } else {
            None
        };
        loop {
            thread::sleep(Duration::from_millis(1500));
            if !stats_active(&app) {
                net_tick_at = Instant::now();
                continue;
            }
            let sensors = sensors.get_or_insert_with(Sensors::open);
            system.refresh_memory();
            system.refresh_cpu_frequency();
            networks.refresh(true);
            let elapsed_secs = net_tick_at.elapsed().as_secs_f64().max(0.2);
            net_tick_at = Instant::now();
            let (net_rx_bps, net_tx_bps, net_name, net_ip) = collect_network(&networks, elapsed_secs);

            disk_tick = disk_tick.wrapping_add(1);
            if disk_tick >= 5 {
                disk_tick = 0;
                disks.refresh(true);
                cached_disks = collect_disks(&disks);
            }
            if cpu_name.is_empty() {
                cpu_name = system
                    .cpus()
                    .first()
                    .map(|cpu| cpu_model(cpu.brand()))
                    .unwrap_or_default();
            }
            sensors.collect();
            let current = read_processors();
            let (cpu, cores) = match (&previous, &current) {
                (Some(before), Some(after)) => {
                    cpu_usage(before, after).unwrap_or((0.0, Vec::new()))
                }
                _ => (0.0, Vec::new()),
            };
            if current.is_some() {
                previous = current;
            }
            let cpu_mhz = system
                .cpus()
                .iter()
                .map(|cpu| cpu.frequency())
                .max()
                .unwrap_or(0);
            let gpu = sensors.gpu();
            let mounts: Vec<String> = cached_disks.iter().map(|d| d.mount.clone()).collect();
            let disk_io = sensors.disk_io(&mounts);
            let disks_with_io: Vec<DiskStat> = cached_disks
                .iter()
                .map(|d| {
                    let io = drive_instance(&d.mount)
                        .and_then(|key| disk_io.get(&key).copied())
                        .unwrap_or_default();
                    DiskStat {
                        load: io.load,
                        read_bps: io.read_bps,
                        write_bps: io.write_bps,
                        ..d.clone()
                    }
                })
                .collect();
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, proc_kind());
            let gpu_procs = sensors.gpu_processes();
            let tops = tops::collect(&mut system, &gpu_procs, elapsed_secs);
            let stats = MachineStats {
                cpu,
                cpu_name: cpu_name.clone(),
                cpu_temp: sensors.cpu_temp(),
                cpu_watts: sensors.cpu_watts(),
                cpu_mhz,
                core_kinds: core_kinds(cores.len()),
                cores,
                mem_used: system.used_memory(),
                mem_total: system.total_memory(),
                gpu_name: gpu.name,
                gpu_load: gpu.load,
                gpu_temp: gpu.temp,
                gpu_watts: gpu.watts,
                gpu_mem_used: gpu.mem_used,
                gpu_mem_total: gpu.mem_total,
                gpu_mhz: gpu.mhz,
                net_rx_bps,
                net_tx_bps,
                net_name,
                net_ip,
                disks: disks_with_io,
                uptime_secs: System::uptime(),
                node_mem: tops.node_mem,
                node_top: tops.node_top,
                cpu_top: tops.cpu_top,
                ram_top: tops.ram_top,
                gpu_top: tops.gpu_top,
                disk_top: tops.disk_top,
            };
            if let Some(state) = app.try_state::<StatsState>() {
                *guard(&state.stats) = stats.clone();
            }
            record_history(&stats);
            crate::core::debug::event(format!(
                "нагрузка cpu={:.0}% {}МГц {} gpu={} ram={}/{}ГБ",
                stats.cpu,
                stats.cpu_mhz,
                stats
                    .cpu_temp
                    .map(|temp| format!("{temp:.0}°"))
                    .unwrap_or_else(|| "—".into()),
                stats
                    .gpu_load
                    .map(|load| format!("{load:.0}%"))
                    .unwrap_or_else(|| "—".into()),
                gib(stats.mem_used),
                gib(stats.mem_total),
            ));
            let _ = app.emit("stats-tick", stats);
        }
    });
}

fn gib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_073_741_824.0)
}

fn proc_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
}

fn stats_active(app: &AppHandle) -> bool {
    crate::core::catalog::enabled(app, "load")
        || crate::core::catalog::enabled(app, "sensors")
        || crate::features::phone_panel::has_active_clients(app)
}

fn read_processors() -> Option<Vec<ProcessorTimes>> {
    let mut count = 32usize;
    for _ in 0..3 {
        let mut buf = vec![ProcessorTimes::default(); count];
        let mut len = 0u32;
        let bytes = (buf.len() * size_of::<ProcessorTimes>()) as u32;
        let status = unsafe {
            NtQuerySystemInformation(
                PROCESSOR_PERFORMANCE,
                buf.as_mut_ptr().cast(),
                bytes,
                &mut len,
            )
        };
        if status == 0 {
            let found = (len as usize) / size_of::<ProcessorTimes>();
            if found == 0 || found > buf.len() {
                return None;
            }
            buf.truncate(found);
            return Some(buf);
        }
        let needed = (len as usize) / size_of::<ProcessorTimes>();
        count = needed.max(count.saturating_mul(2)).max(1);
    }
    None
}

fn cpu_usage(before: &[ProcessorTimes], after: &[ProcessorTimes]) -> Option<(f32, Vec<f32>)> {
    if before.len() != after.len() || after.is_empty() {
        return None;
    }
    let mut cores = Vec::with_capacity(after.len());
    let mut idle_sum = 0u64;
    let mut total_sum = 0u64;
    for (prev, next) in before.iter().zip(after) {
        let idle = ticks(next.idle).saturating_sub(ticks(prev.idle));
        let total = ticks(next.kernel)
            .saturating_add(ticks(next.user))
            .saturating_sub(ticks(prev.kernel).saturating_add(ticks(prev.user)));
        cores.push(share(total.saturating_sub(idle), total));
        idle_sum = idle_sum.saturating_add(idle);
        total_sum = total_sum.saturating_add(total);
    }
    Some((share(total_sum.saturating_sub(idle_sum), total_sum), cores))
}

fn ticks(value: i64) -> u64 {
    value.max(0) as u64
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalProcessorInformationEx(
        relationship: u32,
        buffer: *mut u8,
        returned: *mut u32,
    ) -> i32;
}

/// 0 — нет деления, 1 — P (выше класс), 2 — E. Кэш на весь процесс: топология не меняется.
fn core_kinds(count: usize) -> Vec<u8> {
    use std::sync::OnceLock;
    static KINDS: OnceLock<Vec<u8>> = OnceLock::new();
    let all = KINDS.get_or_init(read_core_kinds);
    let mut out = vec![0u8; count];
    for (slot, kind) in out.iter_mut().zip(all.iter()) {
        *slot = *kind;
    }
    if out.iter().any(|kind| *kind == 1) && out.iter().any(|kind| *kind == 2) {
        out
    } else {
        vec![0u8; count]
    }
}

fn read_core_kinds() -> Vec<u8> {
    let mut len = 0u32;
    unsafe { GetLogicalProcessorInformationEx(0, std::ptr::null_mut(), &mut len) };
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe { GetLogicalProcessorInformationEx(0, buf.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return Vec::new();
    }
    let mut classes: Vec<Option<u8>> = Vec::new();
    let bytes = (len as usize).min(buf.len());
    let mut offset = 0usize;
    while offset + 32 <= bytes {
        let size =
            u32::from_le_bytes(buf[offset + 4..offset + 8].try_into().unwrap_or([0; 4])) as usize;
        if size < 32 || offset + size > bytes {
            break;
        }
        let relation = u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap_or([0; 4]));
        if relation == 0 {
            let efficiency = buf[offset + 9];
            let group_count =
                u16::from_le_bytes(buf[offset + 30..offset + 32].try_into().unwrap_or([0; 2]))
                    as usize;
            let mut mask_at = offset + 32;
            for _ in 0..group_count {
                if mask_at + 10 > offset + size {
                    break;
                }
                let mask =
                    u64::from_le_bytes(buf[mask_at..mask_at + 8].try_into().unwrap_or([0; 8]));
                let group =
                    u16::from_le_bytes(buf[mask_at + 8..mask_at + 10].try_into().unwrap_or([0; 2]));
                for bit in 0..64 {
                    if mask & (1u64 << bit) == 0 {
                        continue;
                    }
                    let index = group as usize * 64 + bit;
                    if classes.len() <= index {
                        classes.resize(index + 1, None);
                    }
                    classes[index] = Some(efficiency);
                }
                mask_at += 16;
            }
        }
        offset += size.max(1);
    }
    let max = classes.iter().filter_map(|item| *item).max();
    let min = classes.iter().filter_map(|item| *item).min();
    if max.is_none() || max == min {
        return vec![0u8; classes.len()];
    }
    let top = max.unwrap_or(0);
    classes
        .into_iter()
        .map(|item| match item {
            Some(value) if value == top => 1,
            Some(_) => 2,
            None => 0,
        })
        .collect()
}

/// CPUID brand без (R)/(TM) и хвоста «CPU @ 3.20GHz» — частота уже отдельной ячейкой.
fn cpu_model(brand: &str) -> String {
    let cleaned = brand
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "")
        .replace('®', "")
        .replace('™', "");
    let mut name = String::new();
    for word in cleaned.split_whitespace() {
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(word);
    }
    if let Some(at) = name.find(" @ ") {
        name.truncate(at);
    }
    if let Some(stripped) = name.strip_suffix(" CPU") {
        name.truncate(stripped.len());
    }
    name
}

fn share(busy: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
}

#[tauri::command]
pub fn stats_now(
    state: State<'_, AppState>,
    stats: State<'_, StatsState>,
) -> Result<MachineStats, String> {
    crate::core::catalog::require(&state, "load")
        .or_else(|_| crate::core::catalog::require(&state, "sensors"))?;
    Ok(guard(&stats.stats).clone())
}

#[tauri::command]
pub fn stats_snapshot(app: AppHandle) -> Option<MachineStats> {
    snapshot(&app)
}

/// Panel port: empty when load is off or the cache has not been filled.
pub fn snapshot(app: &AppHandle) -> Option<MachineStats> {
    if !stats_active(app) {
        return None;
    }
    app.try_state::<StatsState>()
        .map(|state| guard(&state.stats).clone())
}

fn is_virtual_or_loopback(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("loopback")
        || lower.contains("pseudo")
        || lower.contains("vethernet")
        || lower.contains("teredo")
        || lower.contains("isatap")
}

fn pick_ipv4(ips: &[sysinfo::IpNetwork]) -> Option<String> {
    for net in ips {
        if let IpAddr::V4(v4) = net.addr {
            if !v4.is_loopback() && !v4.is_link_local() {
                return Some(v4.to_string());
            }
        }
    }
    None
}

fn collect_network(networks: &Networks, elapsed_secs: f64) -> (u64, u64, String, String) {
    let mut rx_sum = 0u64;
    let mut tx_sum = 0u64;
    let mut best_score = 0u64;
    let mut best_name = String::new();
    let mut best_ip = String::new();

    for (name, data) in networks {
        if is_virtual_or_loopback(name) {
            continue;
        }
        let rx = data.received();
        let tx = data.transmitted();
        let ip = pick_ipv4(data.ip_networks());
        if ip.is_none() && rx == 0 && tx == 0 && data.total_received() == 0 {
            continue;
        }
        rx_sum = rx_sum.saturating_add(rx);
        tx_sum = tx_sum.saturating_add(tx);
        let score = rx
            .saturating_add(tx)
            .saturating_mul(1000)
            .saturating_add(if ip.is_some() { 1 } else { 0 })
            .saturating_add(data.total_received().min(999));
        if score >= best_score {
            best_score = score;
            best_name = name.clone();
            if let Some(v4) = ip {
                best_ip = v4;
            }
        }
    }

    let rx_bps = ((rx_sum as f64) / elapsed_secs).round().max(0.0) as u64;
    let tx_bps = ((tx_sum as f64) / elapsed_secs).round().max(0.0) as u64;
    (rx_bps, tx_bps, best_name, best_ip)
}

fn collect_disks(disks: &Disks) -> Vec<DiskStat> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for disk in disks {
        let total = disk.total_space();
        if total == 0 {
            continue;
        }
        let mount = disk.mount_point().to_string_lossy().to_string();
        if mount.is_empty() || !seen.insert(mount.clone()) {
            continue;
        }
        let avail = disk.available_space();
        let used = total.saturating_sub(avail);
        let name = disk.name().to_string_lossy().trim().to_string();
        let fs = disk.file_system().to_string_lossy().trim().to_string();
        let kind = match disk.kind() {
            DiskKind::SSD => "SSD".to_string(),
            DiskKind::HDD => "HDD".to_string(),
            _ => String::new(),
        };
        out.push(DiskStat {
            mount,
            name,
            fs,
            kind,
            used,
            total,
            load: 0.0,
            read_bps: 0,
            write_bps: 0,
        });
    }
    out.sort_by(|a, b| a.mount.cmp(&b.mount));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_stats(cpu: f32, mem_used: u64, gpu: f32, disk_load: f32, net: u64) -> MachineStats {
        MachineStats {
            cpu,
            mem_used,
            mem_total: 1000,
            gpu_load: Some(gpu),
            net_rx_bps: net,
            net_tx_bps: 0,
            disks: vec![DiskStat {
                mount: "C:".into(),
                name: String::new(),
                fs: String::new(),
                kind: "SSD".into(),
                used: 0,
                total: 1,
                load: disk_load,
                read_bps: 0,
                write_bps: 0,
            }],
            ..MachineStats::empty()
        }
    }

    #[test]
    fn history_keeps_15_minutes_and_prunes_older() {
        let mut ring = VecDeque::new();
        let t0 = Instant::now();
        push_history_point(&mut ring, t0, &sample_stats(10.0, 200, 30.0, 5.0, 1000));
        push_history_point(
            &mut ring,
            t0 + Duration::from_secs(600),
            &sample_stats(40.0, 500, 60.0, 25.0, 4000),
        );
        push_history_point(
            &mut ring,
            t0 + Duration::from_secs(HISTORY_WINDOW_SECS + 5),
            &sample_stats(80.0, 750, 90.0, 50.0, 9000),
        );

        let snap = snapshot_history_ring(&ring);
        assert_eq!(snap.cpu, vec![40.0, 80.0]);
        assert_eq!(snap.ram, vec![50.0, 75.0]);
        assert_eq!(snap.gpu, vec![60.0, 90.0]);
        assert_eq!(snap.disk, vec![25.0, 50.0]);
        assert_eq!(snap.net_bps, vec![4000.0, 9000.0]);
        assert_eq!(snap.span_secs, 305);
    }
}
