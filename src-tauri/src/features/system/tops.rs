use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::thread;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::core::models::LoadHit;
use crate::features::system::sensors::GpuProc;

const TOP: usize = 20;
const CPU_MIN: f32 = 1.0;
const RAM_MIN: u64 = 64 * 1024 * 1024;
const NODE_MIN: u64 = 8 * 1024 * 1024;
const GPU_UTIL_MIN: f32 = 1.0;
const GPU_MEM_MIN: u64 = 16 * 1024 * 1024;
const DISK_MIN_BPS: u64 = 16 * 1024;

pub struct LoadTops {
    pub node_mem: u64,
    pub node_top: Vec<LoadHit>,
    pub cpu_top: Vec<LoadHit>,
    pub ram_top: Vec<LoadHit>,
    pub gpu_top: Vec<LoadHit>,
    pub disk_top: Vec<LoadHit>,
}

struct GpuBucket {
    util: f32,
    memory: u64,
}

pub fn process_label(raw: &str, cmd: &[OsString]) -> Option<String> {
    if skip(raw) {
        return None;
    }
    if is_node(raw) {
        return Some(node_label(cmd));
    }
    Some(program_name(raw))
}

pub fn protected_label(label: &str) -> bool {
    matches!(label, "Lumen" | "Рабочий стол")
}

pub fn collect(system: &mut System, gpu: &[GpuProc], elapsed_secs: f64) -> LoadTops {
    refresh_node_commands(system);
    let share = 1.0 / cpu_count();
    let mut cpu: HashMap<String, f32> = HashMap::new();
    let mut ram: HashMap<String, u64> = HashMap::new();
    let mut disk: HashMap<String, u64> = HashMap::new();
    let mut node: HashMap<String, u64> = HashMap::new();
    let mut node_mem = 0u64;

    for process in system.processes().values() {
        let raw = process.name().to_string_lossy();
        if is_node(&raw) {
            let memory = process.memory();
            node_mem = node_mem.saturating_add(memory);
            *node.entry(node_label(process.cmd())).or_default() += memory;
        }
        if skip(&raw) {
            continue;
        }
        let name = if is_node(&raw) {
            node_label(process.cmd())
        } else {
            program_name(&raw)
        };
        *cpu.entry(name.clone()).or_default() += process.cpu_usage() * share;
        *ram.entry(name.clone()).or_default() += process.memory();
        let io = process.disk_usage();
        let bytes = io.read_bytes.saturating_add(io.written_bytes);
        if bytes > 0 {
            *disk.entry(name).or_default() += bytes;
        }
    }

    let secs = elapsed_secs.max(0.2);

    LoadTops {
        node_mem,
        node_top: node_rows(node),
        cpu_top: ranked(
            cpu.into_iter()
                .filter(|(_, value)| *value >= CPU_MIN)
                .map(|(name, value)| hit(&name, value, 0, 0.0, 0)),
            |row| row.cpu as u64,
        ),
        ram_top: ranked(
            ram.into_iter()
                .filter(|(_, value)| *value >= RAM_MIN)
                .map(|(name, value)| hit(&name, 0.0, value, 0.0, 0)),
            |row| row.memory,
        ),
        gpu_top: gpu_rows(system, gpu),
        disk_top: ranked(
            disk.into_iter()
                .map(|(name, bytes)| (name, ((bytes as f64) / secs).round() as u64))
                .filter(|(_, bps)| *bps >= DISK_MIN_BPS)
                .map(|(name, bps)| LoadHit {
                    name,
                    cpu: 0.0,
                    memory: 0,
                    gpu: 0.0,
                    gpu_mem: 0,
                    disk_bps: bps,
                }),
            |row| row.disk_bps,
        ),
    }
}

pub fn refresh_node_commands(system: &mut System) {
    let pids: Vec<Pid> = system
        .processes()
        .iter()
        .filter(|(_, process)| is_node(&process.name().to_string_lossy()))
        .map(|(pid, _)| *pid)
        .collect();
    if pids.is_empty() {
        return;
    }
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet),
    );
}

fn gpu_rows(system: &System, gpu: &[GpuProc]) -> Vec<LoadHit> {
    let mut buckets: HashMap<String, GpuBucket> = HashMap::new();
    for proc in gpu {
        let Some(process) = system.process(Pid::from_u32(proc.pid)) else {
            continue;
        };
        let raw = process.name().to_string_lossy();
        if skip(&raw) {
            continue;
        }
        let name = if is_node(&raw) {
            node_label(process.cmd())
        } else {
            program_name(&raw)
        };
        let bucket = buckets.entry(name).or_insert(GpuBucket {
            util: 0.0,
            memory: 0,
        });
        bucket.util = (bucket.util + proc.util).min(100.0);
        bucket.memory = bucket.memory.saturating_add(proc.memory);
    }
    let rows = buckets
        .into_iter()
        .filter(|(_, bucket)| bucket.util >= GPU_UTIL_MIN || bucket.memory >= GPU_MEM_MIN)
        .map(|(name, bucket)| hit(&name, 0.0, 0, bucket.util, bucket.memory));
    let mut rows: Vec<LoadHit> = rows.collect();
    rows.sort_by(|a, b| {
        b.gpu_mem
            .cmp(&a.gpu_mem)
            .then(b.gpu.total_cmp(&a.gpu))
            .then(a.name.cmp(&b.name))
    });
    rows.truncate(TOP);
    rows
}

fn node_rows(groups: HashMap<String, u64>) -> Vec<LoadHit> {
    let mut rows = ranked(
        groups
            .into_iter()
            .filter(|(_, memory)| *memory >= NODE_MIN)
            .map(|(name, memory)| hit(&name, 0.0, memory, 0.0, 0)),
        |row| row.memory,
    );
    if rows.len() == 1 && rows[0].name == "Node.js" {
        rows.clear();
    }
    rows
}

fn ranked<I>(rows: I, key: impl Fn(&LoadHit) -> u64) -> Vec<LoadHit>
where
    I: Iterator<Item = LoadHit>,
{
    let mut rows: Vec<LoadHit> = rows.collect();
    rows.sort_by(|a, b| key(b).cmp(&key(a)).then(a.name.cmp(&b.name)));
    rows.truncate(TOP);
    rows
}

fn hit(name: &str, cpu: f32, memory: u64, gpu: f32, gpu_mem: u64) -> LoadHit {
    LoadHit {
        name: name.to_string(),
        cpu: cpu.round().clamp(0.0, 100.0),
        memory,
        gpu: gpu.round().clamp(0.0, 100.0),
        gpu_mem,
        disk_bps: 0,
    }
}

fn cpu_count() -> f32 {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .max(1) as f32
}

fn is_node(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "node.exe" || lower == "node"
}

fn skip(name: &str) -> bool {
    matches!(
        stem(name).as_str(),
        "system"
            | "registry"
            | "memcompression"
            | "idle"
            | "secure system"
            | "csrss"
            | "smss"
            | "wininit"
            | "services"
            | "lsass"
            | "lsaiso"
            | "svchost"
            | "fontdrvhost"
            | "winlogon"
    )
}

fn program_name(raw: &str) -> String {
    match stem(raw).as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "msedgewebview2" => "WebView".into(),
        "wallpaper32" | "wallpaper64" => "Wallpaper".into(),
        "firefox" => "Firefox".into(),
        "cursor" => "Cursor".into(),
        "code" => "VS Code".into(),
        "explorer" => "Проводник".into(),
        "dwm" => "Рабочий стол".into(),
        "node" => "Node.js".into(),
        "discord" => "Discord".into(),
        "telegram" => "Telegram".into(),
        "spotify" => "Spotify".into(),
        "steam" => "Steam".into(),
        "lumen" => "Lumen".into(),
        other => capitalize(other),
    }
}

fn node_label(cmd: &[OsString]) -> String {
    let blob = cmd
        .iter()
        .skip(1)
        .map(|part| part.to_string_lossy().to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(known) = known_tool(&blob) {
        return known.into();
    }
    for part in cmd.iter().skip(1) {
        let text = part.to_string_lossy();
        if text.starts_with('-') {
            continue;
        }
        let path = Path::new(text.as_ref());
        let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = file.to_ascii_lowercase();
        if lower.ends_with(".js")
            || lower.ends_with(".mjs")
            || lower.ends_with(".cjs")
            || lower.ends_with(".ts")
        {
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or(file);
            return capitalize(stem);
        }
    }
    "Node.js".into()
}

fn known_tool(blob: &str) -> Option<&'static str> {
    const TOOLS: &[(&str, &str)] = &[
        ("vite", "Vite"),
        ("tsserver", "TypeScript"),
        ("eslint", "ESLint"),
        ("webpack", "Webpack"),
        ("playwright", "Playwright"),
        ("nodemon", "Nodemon"),
        ("next", "Next"),
        ("turbo", "Turbo"),
        ("jest", "Jest"),
    ];
    TOOLS
        .iter()
        .find(|(needle, _)| blob.contains(needle))
        .map(|(_, label)| *label)
}

fn stem(raw: &str) -> String {
    let file = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    file.strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file)
        .to_ascii_lowercase()
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Процесс".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{hit, process_label, protected_label, ranked, TOP};

    #[test]
    fn labels_skip_system_and_name_programs() {
        assert_eq!(process_label("svchost.exe", &[]), None);
        assert_eq!(process_label("chrome.exe", &[]).as_deref(), Some("Chrome"));
        assert_eq!(
            process_label("dwm.exe", &[]).as_deref(),
            Some("Рабочий стол")
        );
        assert_eq!(process_label("lumen.exe", &[]).as_deref(), Some("Lumen"));
        let cmd = [
            OsString::from("node.exe"),
            OsString::from("C:/proj/node_modules/vite/bin/vite.js"),
        ];
        assert_eq!(process_label("node.exe", &cmd).as_deref(), Some("Vite"));
    }

    #[test]
    fn lumen_and_desktop_are_protected() {
        assert!(protected_label("Lumen"));
        assert!(protected_label("Рабочий стол"));
        assert!(!protected_label("Chrome"));
    }

    #[test]
    fn ranked_keeps_more_than_four_up_to_top_sorted() {
        let rows = (0..25).map(|index| {
            let name = format!("App{:02}", 24 - index);
            let cpu = if index < 2 { 50.0 } else { (index as f32) + 1.0 };
            hit(&name, cpu, 0, 0.0, 0)
        });
        let result = ranked(rows, |row| row.cpu as u64);
        assert_eq!(result.len(), TOP);
        assert_eq!(result[0].name, "App23");
        assert_eq!(result[1].name, "App24");
        assert_eq!(result[2].name, "App00");
        assert_eq!(result[3].name, "App01");
        assert_eq!(result[4].name, "App02");
        assert_eq!(result[19].name, "App17");
    }
}
