use std::collections::HashMap;

use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::enums::device::UsedGpuMemory;
use nvml_wrapper::Nvml;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Performance::{
    PdhAddCounterW, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhExpandWildCardPathW, PdhGetFormattedCounterValue, PdhLookupPerfNameByIndexW, PdhOpenQueryW,
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};

pub struct GpuProc {
    pub pid: u32,
    pub util: f32,
    pub memory: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DiskIo {
    pub load: f32,
    pub read_bps: u64,
    pub write_bps: u64,
}

struct DiskCounters {
    idle: Option<PDH_HCOUNTER>,
    read: Option<PDH_HCOUNTER>,
    write: Option<PDH_HCOUNTER>,
}

pub struct Sensors {
    query: PDH_HQUERY,
    temps: Vec<PDH_HCOUNTER>,
    watts: Vec<PDH_HCOUNTER>,
    nvml: Option<Nvml>,
    gpu_query: PDH_HQUERY,
    gpu_mem: Vec<(u32, PDH_HCOUNTER)>,
    gpu_ttl: u8,
    disk_query: PDH_HQUERY,
    disk_counters: HashMap<String, DiskCounters>,
    disk_keys: Vec<String>,
}

pub struct GpuReading {
    pub name: String,
    pub load: Option<f32>,
    pub temp: Option<f32>,
    pub watts: Option<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mhz: u64,
}

impl Sensors {
    pub fn open() -> Self {
        let mut query = PDH_HQUERY::default();
        let opened = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } == 0;
        let mut temps = Vec::new();
        let mut watts = Vec::new();
        if opened {
            for path in expand(&localized(THERMAL_ZONE, TEMPERATURE)) {
                if let Some(counter) = add(query, &path) {
                    temps.push(counter);
                }
            }
            for path in expand(&localized(ENERGY_METER, POWER)) {
                let lower = path.to_ascii_lowercase();
                if lower.contains("_pkg)") {
                    if let Some(counter) = add(query, &path) {
                        watts.push(counter);
                    }
                }
            }
            unsafe {
                let _ = PdhCollectQueryData(query);
            }
        }
        Self {
            query,
            temps,
            watts,
            nvml: Nvml::init().ok(),
            gpu_query: PDH_HQUERY::default(),
            gpu_mem: Vec::new(),
            gpu_ttl: 0,
            disk_query: PDH_HQUERY::default(),
            disk_counters: HashMap::new(),
            disk_keys: Vec::new(),
        }
    }

    pub fn disk_io(&mut self, mounts: &[String]) -> HashMap<String, DiskIo> {
        let mut keys: Vec<String> = mounts
            .iter()
            .filter_map(|m| drive_instance(m))
            .collect();
        keys.sort();
        keys.dedup();
        if keys.is_empty() {
            return HashMap::new();
        }
        if self.disk_query.0.is_null() || self.disk_keys != keys {
            self.rebuild_disk_counters(&keys);
        }
        let mut out = HashMap::new();
        if self.disk_query.0.is_null() {
            return out;
        }
        unsafe {
            let _ = PdhCollectQueryData(self.disk_query);
        }
        for (drive, counters) in &self.disk_counters {
            let idle = counters
                .idle
                .and_then(read)
                .map(|v| v.clamp(0.0, 100.0))
                .unwrap_or(100.0);
            let load = (100.0 - idle).clamp(0.0, 100.0).round() as f32;
            let read_bps = counters
                .read
                .and_then(read)
                .map(|v| v.max(0.0).round() as u64)
                .unwrap_or(0);
            let write_bps = counters
                .write
                .and_then(read)
                .map(|v| v.max(0.0).round() as u64)
                .unwrap_or(0);
            out.insert(
                drive.clone(),
                DiskIo {
                    load,
                    read_bps,
                    write_bps,
                },
            );
        }
        out
    }

    pub fn gpu_processes(&mut self) -> Vec<GpuProc> {
        if self.gpu_query.0.is_null() || self.gpu_ttl == 0 {
            self.rebuild_gpu_memory();
            self.gpu_ttl = GPU_REFRESH_TICKS;
        } else {
            self.gpu_ttl -= 1;
        }
        let mut by_pid: HashMap<u32, GpuProc> = HashMap::new();
        if !self.gpu_query.0.is_null() {
            unsafe {
                let _ = PdhCollectQueryData(self.gpu_query);
            }
            for (pid, counter) in &self.gpu_mem {
                let bytes = read(*counter).unwrap_or(0.0).max(0.0) as u64;
                if bytes == 0 {
                    continue;
                }
                let row = by_pid.entry(*pid).or_insert(GpuProc {
                    pid: *pid,
                    util: 0.0,
                    memory: 0,
                });
                row.memory = row.memory.saturating_add(bytes);
            }
        }
        if let Some(nvml) = &self.nvml {
            merge_nvml_procs(nvml, &mut by_pid);
        }
        by_pid.into_values().collect()
    }

    pub fn cpu_temp(&self) -> Option<f32> {
        self.temps
            .iter()
            .filter_map(|counter| read(*counter).and_then(celsius))
            .reduce(f32::max)
    }

    pub fn cpu_watts(&self) -> Option<f32> {
        self.watts
            .iter()
            .filter_map(|counter| read(*counter))
            .map(|milliwatts| (milliwatts / 1000.0) as f32)
            .filter(|watts| (0.0..600.0).contains(watts))
            .reduce(f32::max)
    }

    pub fn collect(&self) {
        if !self.query.0.is_null() {
            unsafe {
                let _ = PdhCollectQueryData(self.query);
            }
        }
    }

    pub fn gpu(&self) -> GpuReading {
        let Some(nvml) = &self.nvml else {
            return GpuReading::empty();
        };
        let Ok(device) = nvml.device_by_index(0) else {
            return GpuReading::empty();
        };
        let rates = device.utilization_rates().ok();
        let memory = device.memory_info().ok();
        GpuReading {
            name: device.name().unwrap_or_default(),
            load: rates.map(|rate| rate.gpu as f32),
            temp: device
                .temperature(TemperatureSensor::Gpu)
                .ok()
                .map(|value| value as f32),
            watts: device
                .power_usage()
                .ok()
                .map(|milliwatts| milliwatts as f32 / 1000.0),
            mem_used: memory.as_ref().map(|info| info.used).unwrap_or(0),
            mem_total: memory.as_ref().map(|info| info.total).unwrap_or(0),
            mhz: device.clock_info(Clock::Graphics).unwrap_or(0) as u64,
        }
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        close_query(self.query);
        close_query(self.gpu_query);
        close_query(self.disk_query);
    }
}

impl GpuReading {
    fn empty() -> Self {
        Self {
            name: String::new(),
            load: None,
            temp: None,
            watts: None,
            mem_used: 0,
            mem_total: 0,
            mhz: 0,
        }
    }
}

const GPU_PROCESS_MEMORY: u32 = 5808;
const GPU_DEDICATED: u32 = 5816;
const GPU_REFRESH_TICKS: u8 = 5;
const GPU_MEMORY_ENGLISH: &str = r"\GPU Process Memory(*)\Dedicated Usage";

impl Sensors {
    fn rebuild_gpu_memory(&mut self) {
        close_query(std::mem::take(&mut self.gpu_query));
        self.gpu_mem.clear();

        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return;
        }
        let english = expand(GPU_MEMORY_ENGLISH);
        let use_english = !english.is_empty();
        let paths = if use_english {
            english
        } else {
            let local = counter_path(GPU_PROCESS_MEMORY, GPU_DEDICATED, "*");
            if local.is_empty() {
                Vec::new()
            } else {
                expand(&local)
            }
        };
        if paths.is_empty() {
            close_query(query);
            return;
        }
        let mut mem = Vec::new();
        for path in paths {
            let Some(pid) = instance_pid(&path) else {
                continue;
            };
            if pid < 8 {
                continue;
            }
            let counter = if use_english {
                add_english(query, &path)
            } else {
                add(query, &path)
            };
            if let Some(counter) = counter {
                mem.push((pid, counter));
            }
        }
        if mem.is_empty() {
            close_query(query);
            return;
        }
        self.gpu_query = query;
        self.gpu_mem = mem;
    }

    fn rebuild_disk_counters(&mut self, keys: &[String]) {
        close_query(std::mem::take(&mut self.disk_query));
        self.disk_counters.clear();
        self.disk_keys = keys.to_vec();

        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return;
        }
        let mut map = HashMap::new();
        for drive in keys {
            let idle = add_english(query, &format!(r"\LogicalDisk({drive})\% Idle Time"));
            let read = add_english(query, &format!(r"\LogicalDisk({drive})\Disk Read Bytes/sec"));
            let write = add_english(query, &format!(r"\LogicalDisk({drive})\Disk Write Bytes/sec"));
            if idle.is_some() || read.is_some() || write.is_some() {
                map.insert(drive.clone(), DiskCounters { idle, read, write });
            }
        }
        if map.is_empty() {
            close_query(query);
            return;
        }
        unsafe {
            let _ = PdhCollectQueryData(query);
        }
        self.disk_query = query;
        self.disk_counters = map;
    }
}

pub(crate) fn drive_instance(mount: &str) -> Option<String> {
    let trimmed = mount.trim().trim_end_matches(['\\', '/']);
    let bytes = trimmed.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

fn merge_nvml_procs(nvml: &Nvml, by_pid: &mut HashMap<u32, GpuProc>) {
    let Ok(device) = nvml.device_by_index(0) else {
        return;
    };
    if let Ok(samples) = device.process_utilization_stats(None) {
        for sample in samples {
            if sample.pid < 8 {
                continue;
            }
            let util = sample
                .sm_util
                .max(sample.enc_util)
                .max(sample.dec_util)
                .min(100) as f32;
            let row = by_pid.entry(sample.pid).or_insert(GpuProc {
                pid: sample.pid,
                util: 0.0,
                memory: 0,
            });
            row.util = row.util.max(util);
        }
    }
    let graphics = device.running_graphics_processes().unwrap_or_default();
    let compute = device.running_compute_processes().unwrap_or_default();
    for info in graphics.into_iter().chain(compute) {
        if info.pid < 8 {
            continue;
        }
        let bytes = match info.used_gpu_memory {
            UsedGpuMemory::Used(value) => value,
            UsedGpuMemory::Unavailable => 0,
        };
        if bytes == 0 {
            continue;
        }
        let row = by_pid.entry(info.pid).or_insert(GpuProc {
            pid: info.pid,
            util: 0.0,
            memory: 0,
        });
        if bytes > row.memory {
            row.memory = bytes;
        }
    }
}

fn instance_pid(path: &str) -> Option<u32> {
    let open = path.find('(')?;
    let close = path[open + 1..].find(')')? + open + 1;
    let instance = &path[open + 1..close];
    let rest = instance.strip_prefix("pid_")?;
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    let pid = digits.parse::<u32>().ok()?;
    (pid > 0).then_some(pid)
}

fn counter_path(object: u32, counter: u32, wild: &str) -> String {
    match (perf_name(object), perf_name(counter)) {
        (Some(object), Some(counter)) => format!(r"\{object}({wild})\{counter}"),
        _ => String::new(),
    }
}

fn close_query(query: PDH_HQUERY) {
    if !query.0.is_null() {
        unsafe {
            let _ = PdhCloseQuery(query);
        }
    }
}

fn add_english(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut counter = PDH_HCOUNTER::default();
    let status = unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter) };
    (status == 0).then_some(counter)
}

fn add(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut counter = PDH_HCOUNTER::default();
    let status = unsafe { PdhAddCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter) };
    (status == 0).then_some(counter)
}

const THERMAL_ZONE: u32 = 2886;
const TEMPERATURE: u32 = 2888;
const ENERGY_METER: u32 = 6502;
const POWER: u32 = 6508;

fn localized(object: u32, counter: u32) -> String {
    match (perf_name(object), perf_name(counter)) {
        (Some(object), Some(counter)) => format!(r"\{object}(*)\{counter}"),
        _ => String::new(),
    }
}

fn perf_name(index: u32) -> Option<String> {
    let mut size = 0u32;
    unsafe {
        let _ = PdhLookupPerfNameByIndexW(PCWSTR::null(), index, None, &mut size);
        if size < 2 {
            return None;
        }
        let mut buffer = vec![0u16; size as usize];
        let status = PdhLookupPerfNameByIndexW(
            PCWSTR::null(),
            index,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut size,
        );
        if status != 0 {
            return None;
        }
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }
}

fn expand(path: &str) -> Vec<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut size = 0u32;
    unsafe {
        let _ = PdhExpandWildCardPathW(PCWSTR::null(), PCWSTR(wide.as_ptr()), None, &mut size, 0);
        if size < 2 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; size as usize];
        let status = PdhExpandWildCardPathW(
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut size,
            0,
        );
        if status != 0 {
            return Vec::new();
        }
        buffer
            .split(|unit| *unit == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf16_lossy(part))
            .collect()
    }
}

fn read(counter: PDH_HCOUNTER) -> Option<f64> {
    let mut value = unsafe { std::mem::zeroed::<PDH_FMT_COUNTERVALUE>() };
    let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut value) };
    if status != 0 {
        return None;
    }
    let number = unsafe { value.Anonymous.doubleValue };
    number.is_finite().then_some(number)
}

fn celsius(raw: f64) -> Option<f32> {
    let kelvin = if raw > 1000.0 { raw / 10.0 } else { raw };
    let degrees = kelvin - 273.15;
    (5.0..125.0).contains(&degrees).then_some(degrees as f32)
}

#[cfg(test)]
mod tests {
    use super::{drive_instance, Sensors};

    #[test]
    fn extracts_drive_instance_from_mount() {
        assert_eq!(drive_instance("C:\\"), Some("C:".to_string()));
        assert_eq!(drive_instance("d:/"), Some("D:".to_string()));
        assert_eq!(drive_instance("E:"), Some("E:".to_string()));
        assert_eq!(drive_instance("/mnt/data"), None);
    }

    #[test]
    fn reads_logical_disk_counters_without_panicking() {
        let mut sensors = Sensors::open();
        let io = sensors.disk_io(&["C:\\".to_string()]);
        if let Some(c) = io.get("C:") {
            assert!((0.0..=100.0).contains(&c.load));
        }
    }
}
