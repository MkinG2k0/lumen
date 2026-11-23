use std::thread;
use std::time::Duration;

use sysinfo::System;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::models::MachineStats;
use crate::sensors::Sensors;
use crate::state::{guard, AppState};

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut system = System::new();
        let sensors = Sensors::open();
        system.refresh_cpu_usage();
        system.refresh_memory();
        loop {
            thread::sleep(Duration::from_secs(1));
            system.refresh_cpu_usage();
            system.refresh_memory();
            system.refresh_cpu_frequency();
            sensors.collect();
            let cores: Vec<f32> = system.cpus().iter().map(|cpu| cpu.cpu_usage()).collect();
            let cpu_mhz = system.cpus().iter().map(|cpu| cpu.frequency()).max().unwrap_or(0);
            let gpu = sensors.gpu();
            let stats = MachineStats {
                cpu: system.global_cpu_usage(),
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

#[tauri::command]
pub fn stats_now(state: State<'_, AppState>) -> MachineStats {
    guard(&state.stats).clone()
}
