//! Общий сборщик телеметрии `Нагрузка ПК` для нативного тулбара и виджета «Нагрузка» в меню «Пуск».
//! Повторяет логику `src/features/taskbar/sensors-summary.ts` (цвета, единицы, подстроки, детали, история спарклайнов).

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::core::models::MachineStats;
use crate::features::system::hwmon::{self, HwMonSnapshot, HwNode, HwSensor};
use crate::features::system::stats;
use crate::shell::native_ui::theme::Color;

pub const HISTORY_WINDOW_SECS: u64 = 15 * 60;
pub(super) const CPU_ACCENT: Color = Color::hex(0x22d3ee);
pub(super) const RAM_ACCENT: Color = Color::hex(0xa78bfa);
pub(super) const DISK_ACCENT: Color = Color::hex(0xf59e0b);
pub(super) const NET_ACCENT: Color = Color::hex(0x34d399);
pub(super) const GPU_ACCENT: Color = Color::hex(0xf472b6);

const MAX_HISTORY: usize = 1000;
const FALLBACK_SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub struct SensorMetric {
    pub id: &'static str,
    pub label: &'static str,
    pub accent: Color,
    pub primary: String,
    pub unit: String,
    pub subline: String,
    pub details: Vec<(&'static str, String)>,
    pub graph_value: f32,
    pub graph_max: Option<f32>,
    #[allow(dead_code)]
    pub available: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SensorsBundle {
    pub metrics: Vec<SensorMetric>,
    pub history: HashMap<&'static str, Vec<f32>>,
}

pub(super) fn metric_flyout_kind(id: &str) -> &'static str {
    match id {
        "cpu" => "sensors:cpu",
        "ram" => "sensors:ram",
        "disk" => "sensors:disk",
        "net" => "sensors:net",
        "gpu" => "sensors:gpu",
        _ => "sensors",
    }
}

#[derive(Default)]
struct HistoryStore {
    last_hw_ts: i64,
    last_push: Option<Instant>,
    series: HashMap<&'static str, VecDeque<(Instant, f32)>>,
}

fn history_store() -> &'static Mutex<HistoryStore> {
    static STORE: OnceLock<Mutex<HistoryStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HistoryStore::default()))
}

fn record_into_store(
    store: &mut HistoryStore,
    now: Instant,
    hw_connected: bool,
    hw_ts: i64,
    metrics: &[SensorMetric],
) -> HashMap<&'static str, Vec<f32>> {
    let should_push = if store.series.is_empty() {
        true
    } else if hw_connected && hw_ts > 0 {
        hw_ts != store.last_hw_ts
    } else {
        store
            .last_push
            .map_or(true, |prev| now.saturating_duration_since(prev) >= FALLBACK_SAMPLE_INTERVAL)
    };

    let window = Duration::from_secs(HISTORY_WINDOW_SECS);
    if should_push {
        if hw_connected && hw_ts > 0 {
            store.last_hw_ts = hw_ts;
        }
        store.last_push = Some(now);
        for m in metrics {
            let q = store
                .series
                .entry(m.id)
                .or_insert_with(|| VecDeque::with_capacity(MAX_HISTORY));
            q.push_back((now, m.graph_value));
            while q.len() > MAX_HISTORY
                || q.front()
                    .is_some_and(|(at, _)| now.saturating_duration_since(*at) > window)
            {
                q.pop_front();
            }
        }
    }

    let mut out_hist = HashMap::with_capacity(metrics.len());
    for m in metrics {
        let pts = store
            .series
            .get(m.id)
            .map(|q| q.iter().map(|(_, v)| *v).collect())
            .unwrap_or_default();
        out_hist.insert(m.id, pts);
    }
    out_hist
}

pub fn sample_bundle(app: &AppHandle) -> SensorsBundle {
    let hw = hwmon::read_snapshot(app);
    let fallback = stats::snapshot(app);
    let metrics = extract_metrics(&hw, fallback.as_ref());

    let out_hist = match history_store().lock() {
        Ok(mut store) => record_into_store(&mut store, Instant::now(), hw.connected, hw.ts, &metrics),
        Err(poisoned) => {
            let mut store = poisoned.into_inner();
            record_into_store(&mut store, Instant::now(), hw.connected, hw.ts, &metrics)
        }
    };
    SensorsBundle {
        metrics,
        history: out_hist,
    }
}

pub fn select_metrics<'a>(all: &'a [SensorMetric], allowed: &[String]) -> Vec<&'a SensorMetric> {
    if allowed.is_empty() {
        return all.iter().collect();
    }
    let mut out = Vec::with_capacity(allowed.len());
    for id in allowed {
        if let Some(m) = all.iter().find(|m| m.id == id.as_str()) {
            out.push(m);
        }
    }
    if out.is_empty() {
        all.iter().collect()
    } else {
        out
    }
}

fn finite(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite())
}

fn find_sensor<'a>(
    nodes: &[&'a HwNode],
    sensor_type: &str,
    preds: &[fn(&str) -> bool],
) -> Option<&'a HwSensor> {
    let mut cands: Vec<&HwSensor> = Vec::new();
    for node in nodes {
        for s in &node.sensors {
            if s.sensor_type == sensor_type && finite(s.value).is_some() {
                cands.push(s);
            }
        }
    }
    for pred in preds {
        if let Some(hit) = cands.iter().find(|s| pred(&s.name.to_lowercase())) {
            return Some(hit);
        }
    }
    None
}

fn format_rate(bytes_per_sec: f64) -> (String, String, String) {
    let v = bytes_per_sec.max(0.0);
    if v >= 1_048_576.0 * 100.0 {
        let num = format!("{:.0}", v / 1_048_576.0);
        return (num.clone(), "МБ/с".into(), format!("{num}М"));
    }
    if v >= 1_048_576.0 {
        let num = format!("{:.1}", v / 1_048_576.0);
        return (num.clone(), "МБ/с".into(), format!("{num}М"));
    }
    if v >= 1024.0 {
        let num = format!("{:.0}", v / 1024.0);
        return (num.clone(), "КБ/с".into(), format!("{num}К"));
    }
    let num = format!("{}", v.round() as i64);
    (num.clone(), "Б/с".into(), format!("{num}Б"))
}

fn extract_metrics(hw: &HwMonSnapshot, fallback: Option<&MachineStats>) -> Vec<SensorMetric> {
    vec![
        extract_cpu(&hw.hardware, fallback),
        extract_ram(&hw.hardware, fallback),
        extract_disk(&hw.hardware),
        extract_net(&hw.hardware),
        extract_gpu(&hw.hardware, fallback),
    ]
}

fn extract_cpu(hardware: &[HwNode], fallback: Option<&MachineStats>) -> SensorMetric {
    let nodes: Vec<&HwNode> = hardware.iter().filter(|n| n.hardware_type == "Cpu").collect();
    let load = find_sensor(
        &nodes,
        "Load",
        &[|n| n == "cpu total", |n| n.contains("total"), |_| true],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.map(|s| s.cpu as f64));
    let temp = find_sensor(
        &nodes,
        "Temperature",
        &[
            |n| n.contains("package"),
            |n| n.contains("tctl") || n.contains("tdie"),
            |n| n.contains("core max") || n.contains("core average"),
            |_| true,
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.and_then(|s| s.cpu_temp.map(|v| v as f64)));
    let power = find_sensor(
        &nodes,
        "Power",
        &[
            |n| n.contains("package"),
            |n| n.contains("total") || n.contains("cores"),
            |_| true,
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.and_then(|s| s.cpu_watts.map(|v| v as f64)));

    let mut sub = Vec::new();
    if let Some(t) = temp {
        sub.push(format!("{}°", t.round() as i64));
    }
    if let Some(p) = power {
        sub.push(format!("{}W", p.round() as i64));
    }
    let mut details = Vec::new();
    if let Some(l) = load {
        details.push(("Загрузка", format!("{} %", l.round() as i64)));
    }
    if let Some(t) = temp {
        details.push(("Температура", format!("{:.1} °C", t)));
    } else if let Some(p) = power {
        details.push(("Мощность", format!("{:.1} W", p)));
    }

    let available = load.is_some() || temp.is_some() || power.is_some();
    SensorMetric {
        id: "cpu",
        label: "CPU",
        accent: CPU_ACCENT,
        primary: load
            .map(|v| format!("{}", v.round() as i64))
            .or_else(|| temp.map(|v| format!("{}", v.round() as i64)))
            .unwrap_or_else(|| "—".into()),
        unit: if load.is_some() {
            "%".into()
        } else if temp.is_some() {
            "°C".into()
        } else {
            String::new()
        },
        subline: sub.join(" · "),
        details,
        graph_value: load.or(temp).unwrap_or(0.0) as f32,
        graph_max: Some(100.0),
        available,
    }
}

fn extract_ram(hardware: &[HwNode], fallback: Option<&MachineStats>) -> SensorMetric {
    let nodes: Vec<&HwNode> = hardware.iter().filter(|n| n.hardware_type == "Memory").collect();
    let load = find_sensor(
        &nodes,
        "Load",
        &[|n| n == "memory", |n| !n.contains("virtual"), |_| true],
    )
    .and_then(|s| finite(s.value));
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let used = find_sensor(
        &nodes,
        "Data",
        &[
            |n| n == "memory used",
            |n| n.contains("used") && !n.contains("virtual"),
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.filter(|s| s.mem_total > 0).map(|s| s.mem_used as f64 / GIB));
    let avail = find_sensor(
        &nodes,
        "Data",
        &[
            |n| n == "memory available",
            |n| n.contains("available") && !n.contains("virtual"),
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| {
        fallback
            .filter(|s| s.mem_total > 0)
            .map(|s| s.mem_total.saturating_sub(s.mem_used) as f64 / GIB)
    });
    let total = match (used, avail) {
        (Some(u), Some(a)) => Some(u + a),
        _ => fallback.filter(|s| s.mem_total > 0).map(|s| s.mem_total as f64 / GIB),
    };
    let pct = load.or_else(|| match (used, total) {
        (Some(u), Some(t)) if t > 0.0 => Some((u / t) * 100.0),
        _ => None,
    });

    let mut details = Vec::new();
    if let (Some(u), Some(t)) = (used, total) {
        details.push(("Использовано", format!("{:.1} / {:.1} GB", u, t)));
    } else if let Some(u) = used {
        details.push(("Использовано", format!("{:.1} GB", u)));
    }
    if let Some(a) = avail {
        details.push(("Свободно", format!("{:.1} GB", a)));
    }

    let available = pct.is_some() || used.is_some();
    SensorMetric {
        id: "ram",
        label: "ОЗУ",
        accent: RAM_ACCENT,
        primary: used
            .map(|v| format!("{:.1}", v))
            .or_else(|| pct.map(|v| format!("{}", v.round() as i64)))
            .unwrap_or_else(|| "—".into()),
        unit: if used.is_some() {
            "ГБ".into()
        } else if pct.is_some() {
            "%".into()
        } else {
            String::new()
        },
        subline: match (used, pct, total) {
            (Some(_), Some(p), _) => format!("{}%", p.round() as i64),
            (_, _, Some(t)) => format!("/ {:.0}G", t),
            _ => String::new(),
        },
        details,
        graph_value: pct.unwrap_or(0.0) as f32,
        graph_max: Some(100.0),
        available,
    }
}

fn extract_disk(hardware: &[HwNode]) -> SensorMetric {
    let mut total_tp = 0.0f64;
    let mut has_tp = false;
    let mut max_act: Option<f64> = None;
    let mut max_temp: Option<f64> = None;

    for node in hardware.iter().filter(|n| n.hardware_type == "Storage") {
        for s in &node.sensors {
            let Some(val) = finite(s.value) else {
                continue;
            };
            let name = s.name.to_lowercase();
            if s.sensor_type == "Throughput" {
                total_tp += val.max(0.0);
                has_tp = true;
            } else if s.sensor_type == "Load"
                && (name.contains("total activity")
                    || name.contains("read activity")
                    || name.contains("write activity"))
            {
                max_act = Some(max_act.map_or(val, |a| a.max(val)));
            } else if s.sensor_type == "Temperature" {
                max_temp = Some(max_temp.map_or(val, |t| t.max(val)));
            }
        }
    }

    let (rv, ru, _) = format_rate(total_tp);
    let mut details = Vec::new();
    if has_tp {
        details.push(("Скорость", format!("{rv} {ru}")));
    }
    if let Some(a) = max_act {
        details.push(("Активность", format!("{} %", a.round() as i64)));
    } else if let Some(t) = max_temp {
        details.push(("Температура", format!("{} °C", t.round() as i64)));
    }

    let available = has_tp || max_act.is_some() || max_temp.is_some();
    SensorMetric {
        id: "disk",
        label: "Диск",
        accent: DISK_ACCENT,
        primary: if has_tp {
            rv
        } else if let Some(a) = max_act {
            format!("{}", a.round() as i64)
        } else {
            "—".into()
        },
        unit: if has_tp {
            ru
        } else if max_act.is_some() {
            "%".into()
        } else {
            String::new()
        },
        subline: match (has_tp, max_act, max_temp) {
            (true, Some(a), _) => format!("Акт. {}%", a.round() as i64),
            (true, None, Some(t)) => format!("{}°", t.round() as i64),
            _ => String::new(),
        },
        details,
        graph_value: if has_tp {
            total_tp as f32
        } else {
            max_act.unwrap_or(0.0) as f32
        },
        graph_max: if has_tp { None } else { Some(100.0) },
        available,
    }
}

fn extract_net(hardware: &[HwNode]) -> SensorMetric {
    let mut down = 0.0f64;
    let mut up = 0.0f64;
    let mut has_net = false;

    for node in hardware.iter().filter(|n| n.hardware_type == "Network") {
        for s in &node.sensors {
            let Some(val) = finite(s.value) else {
                continue;
            };
            if s.sensor_type == "Throughput" {
                let name = s.name.to_lowercase();
                if name.contains("download") {
                    down += val.max(0.0);
                    has_net = true;
                } else if name.contains("upload") {
                    up += val.max(0.0);
                    has_net = true;
                }
            }
        }
    }

    let total = down + up;
    let (tv, tu, _) = format_rate(total);
    let (dv, du, dc) = format_rate(down);
    let (uv, uu, uc) = format_rate(up);
    let details = if has_net {
        vec![
            ("Загрузка (↓)", format!("{dv} {du}")),
            ("Отдача (↑)", format!("{uv} {uu}")),
        ]
    } else {
        Vec::new()
    };

    SensorMetric {
        id: "net",
        label: "Сеть",
        accent: NET_ACCENT,
        primary: if has_net { tv } else { "—".into() },
        unit: if has_net { tu } else { String::new() },
        subline: if has_net { format!("↓{dc} ↑{uc}") } else { String::new() },
        details,
        graph_value: total as f32,
        graph_max: None,
        available: has_net,
    }
}

fn extract_gpu(hardware: &[HwNode], fallback: Option<&MachineStats>) -> SensorMetric {
    let nodes: Vec<&HwNode> = hardware
        .iter()
        .filter(|n| n.hardware_type.starts_with("Gpu"))
        .collect();
    let load = find_sensor(
        &nodes,
        "Load",
        &[
            |n| n == "gpu core",
            |n| n == "d3d 3d",
            |n| n.contains("core"),
            |_| true,
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.and_then(|s| s.gpu_load.map(|v| v as f64)));
    let temp = find_sensor(
        &nodes,
        "Temperature",
        &[
            |n| n.contains("gpu core"),
            |n| !n.contains("hot spot"),
            |_| true,
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.and_then(|s| s.gpu_temp.map(|v| v as f64)));
    let power = find_sensor(
        &nodes,
        "Power",
        &[
            |n| n.contains("package") || n.contains("total") || n.contains("board"),
            |_| true,
        ],
    )
    .and_then(|s| finite(s.value))
    .or_else(|| fallback.and_then(|s| s.gpu_watts.map(|v| v as f64)));

    let mut sub = Vec::new();
    if let Some(t) = temp {
        sub.push(format!("{}°", t.round() as i64));
    }
    if let Some(p) = power {
        sub.push(format!("{}W", p.round() as i64));
    }
    let mut details = Vec::new();
    if let Some(l) = load {
        details.push(("Загрузка", format!("{} %", l.round() as i64)));
    }
    if let Some(t) = temp {
        details.push(("Температура", format!("{:.1} °C", t)));
    } else if let Some(p) = power {
        details.push(("Мощность", format!("{:.1} W", p)));
    }

    let available = load.is_some() || temp.is_some() || power.is_some();
    SensorMetric {
        id: "gpu",
        label: "GPU",
        accent: GPU_ACCENT,
        primary: load
            .map(|v| format!("{}", v.round() as i64))
            .or_else(|| temp.map(|v| format!("{}", v.round() as i64)))
            .unwrap_or_else(|| "—".into()),
        unit: if load.is_some() {
            "%".into()
        } else if temp.is_some() {
            "°C".into()
        } else {
            String::new()
        },
        subline: sub.join(" · "),
        details,
        graph_value: load.or(temp).unwrap_or(0.0) as f32,
        graph_max: Some(100.0),
        available,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(id: &'static str, v: f32) -> SensorMetric {
        SensorMetric {
            id,
            label: id,
            accent: CPU_ACCENT,
            primary: String::new(),
            unit: String::new(),
            subline: String::new(),
            details: Vec::new(),
            graph_value: v,
            graph_max: Some(100.0),
            available: true,
        }
    }

    #[test]
    fn deduplicates_same_hw_ts_and_keeps_15_minutes() {
        let mut store = HistoryStore::default();
        let t0 = Instant::now();

        let h1 = record_into_store(&mut store, t0, true, 1000, &[metric("cpu", 10.0)]);
        assert_eq!(h1["cpu"], vec![10.0]);

        // Duplicate call with same hwmon timestamp should not append a second point.
        let h2 = record_into_store(
            &mut store,
            t0 + Duration::from_millis(450),
            true,
            1000,
            &[metric("cpu", 10.0)],
        );
        assert_eq!(h2["cpu"], vec![10.0]);

        // New hwmon tick 10 minutes later is kept alongside t0.
        let h3 = record_into_store(
            &mut store,
            t0 + Duration::from_secs(600),
            true,
            2000,
            &[metric("cpu", 45.0)],
        );
        assert_eq!(h3["cpu"], vec![10.0, 45.0]);

        // Tick past 15 minutes prunes t0 while keeping the 10-minute point.
        let h4 = record_into_store(
            &mut store,
            t0 + Duration::from_secs(HISTORY_WINDOW_SECS + 5),
            true,
            3000,
            &[metric("cpu", 80.0)],
        );
        assert_eq!(h4["cpu"], vec![45.0, 80.0]);
    }
}
