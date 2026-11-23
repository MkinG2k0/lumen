use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Performance::{
    PdhAddCounterW, PdhCloseQuery, PdhCollectQueryData, PdhExpandWildCardPathW,
    PdhGetFormattedCounterValue, PdhLookupPerfNameByIndexW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};

pub struct Sensors {
    query: PDH_HQUERY,
    temps: Vec<PDH_HCOUNTER>,
    watts: Vec<PDH_HCOUNTER>,
    nvml: Option<Nvml>,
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
        }
    }

    pub fn cpu_temp(&self) -> Option<f32> {
        self.temps.iter().filter_map(|counter| read(*counter).and_then(celsius)).reduce(f32::max)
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
            temp: device.temperature(TemperatureSensor::Gpu).ok().map(|value| value as f32),
            watts: device.power_usage().ok().map(|milliwatts| milliwatts as f32 / 1000.0),
            mem_used: memory.as_ref().map(|info| info.used).unwrap_or(0),
            mem_total: memory.as_ref().map(|info| info.total).unwrap_or(0),
            mhz: device.clock_info(Clock::Graphics).unwrap_or(0) as u64,
        }
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        if !self.query.0.is_null() {
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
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
        let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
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
