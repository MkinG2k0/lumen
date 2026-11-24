use std::mem::size_of;
use std::thread;
use std::time::Duration;

use sysinfo::System;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::models::MachineStats;
use crate::sensors::Sensors;
use crate::state::{guard, AppState};

const PROCESSOR_PERFORMANCE: u32 = 8;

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
        let sensors = Sensors::open();
        let mut previous = read_processors();
        system.refresh_memory();
        loop {
            thread::sleep(Duration::from_millis(1500));
            system.refresh_memory();
            system.refresh_cpu_frequency();
            sensors.collect();
            let current = read_processors();
            let (cpu, cores) = match (&previous, &current) {
                (Some(before), Some(after)) => cpu_usage(before, after).unwrap_or((0.0, Vec::new())),
                _ => (0.0, Vec::new()),
            };
            if current.is_some() {
                previous = current;
            }
            let cpu_mhz = system.cpus().iter().map(|cpu| cpu.frequency()).max().unwrap_or(0);
            let gpu = sensors.gpu();
            let stats = MachineStats {
                cpu,
                cpu_temp: sensors.cpu_temp(),
                cpu_watts: sensors.cpu_watts(),
                cpu_mhz,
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
                uptime_secs: System::uptime(),
            };
            if let Some(state) = app.try_state::<AppState>() {
                *guard(&state.stats) = stats.clone();
            }
            let _ = app.emit("stats-tick", stats);
        }
    });
}

fn read_processors() -> Option<Vec<ProcessorTimes>> {
    let mut count = 32usize;
    for _ in 0..3 {
        let mut buf = vec![ProcessorTimes::default(); count];
        let mut len = 0u32;
        let bytes = (buf.len() * size_of::<ProcessorTimes>()) as u32;
        let status = unsafe {
            NtQuerySystemInformation(PROCESSOR_PERFORMANCE, buf.as_mut_ptr().cast(), bytes, &mut len)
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

fn share(busy: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
}

#[tauri::command]
pub fn stats_now(state: State<'_, AppState>) -> MachineStats {
    guard(&state.stats).clone()
}
