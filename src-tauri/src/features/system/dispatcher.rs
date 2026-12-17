use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System};
use tauri::{AppHandle, Manager, State};

use crate::core::state::AppState;
use crate::features::system::tops::{process_label, protected_label, refresh_node_commands};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillResult {
    pub killed: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub name: String,
    pub address: String,
    pub memory: u64,
    pub self_process: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevStackGroup {
    pub id: String,
    pub label: String,
    pub count: u32,
    pub memory: u64,
    pub killable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatcherSnapshot {
    pub ports: Vec<ListeningPort>,
    pub stacks: Vec<DevStackGroup>,
}

fn is_node_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "node.exe" || lower == "node"
}

fn netstat_bin() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = PathBuf::from(root).join("System32").join("netstat.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("netstat")
}

#[tauri::command]
pub fn kill_program(state: State<'_, AppState>, name: String) -> Result<KillResult, String> {
    crate::core::catalog::require(&state, "dispatcher")
        .or_else(|_| crate::core::catalog::require(&state, "load"))
        .or_else(|_| crate::core::catalog::require(&state, "sensors"))?;
    let name = validate_program(&name)?;

    let killed = kill_labeled(name);
    Ok(KillResult {
        killed,
        message: if killed == 0 {
            format!("{name} уже не запущен")
        } else if killed == 1 {
            format!("Закрыт {name}")
        } else {
            format!("Закрыто {name}: {killed}")
        },
    })
}

fn validate_program(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err("Не понял, какую программу закрыть".into());
    }
    if protected_label(name) {
        return Err(format!("{name} не закрываю"));
    }
    Ok(name)
}

fn kill_labeled(name: &str) -> u32 {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    refresh_node_commands(&mut system);

    let self_pid = sysinfo::get_current_pid().ok();
    let mut killed = 0u32;
    for (pid, process) in system.processes() {
        if self_pid == Some(*pid) {
            continue;
        }
        let raw = process.name().to_string_lossy();
        let Some(label) = process_label(&raw, process.cmd()) else {
            continue;
        };
        if label != name {
            continue;
        }
        if process.kill_with(Signal::Kill).unwrap_or(false) || process.kill() {
            killed = killed.saturating_add(1);
        }
    }
    killed
}

#[tauri::command]
pub fn kill_node_processes(state: State<'_, AppState>) -> Result<KillResult, String> {
    crate::core::catalog::require(&state, "dispatcher")?;
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);

    let mut killed = 0u32;
    for process in system.processes().values() {
        let name = process.name().to_string_lossy();
        if !is_node_name(&name) {
            continue;
        }
        if process.kill_with(Signal::Kill).unwrap_or(false) || process.kill() {
            killed = killed.saturating_add(1);
        }
    }

    Ok(KillResult {
        message: if killed == 0 {
            "Процессов Node.js не было".into()
        } else {
            format!("Закрыто процессов Node.js: {killed}")
        },
        killed,
    })
}

#[tauri::command]
pub fn kill_port(state: State<'_, AppState>, port: u16) -> Result<KillResult, String> {
    crate::core::catalog::require(&state, "dispatcher")?;
    validate_port(port)?;

    let pids = listening_pids(port)?;
    if pids.is_empty() {
        return Ok(KillResult {
            killed: 0,
            message: format!("На порту {port} никто не слушает"),
        });
    }

    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);

    let self_pid = Pid::from_u32(std::process::id());
    let mut killed = 0u32;
    let mut skipped_self = false;

    for pid in pids {
        if pid == self_pid {
            skipped_self = true;
            continue;
        }
        let Some(process) = system.process(pid) else {
            continue;
        };
        if process.kill_with(Signal::Kill).unwrap_or(false) || process.kill() {
            killed = killed.saturating_add(1);
        }
    }

    let message = match (killed, skipped_self) {
        (0, true) => format!("Порт {port} занят самим Lumen — не трогаю"),
        (0, false) => format!("Не удалось закрыть процессы на порту {port}"),
        (n, true) => format!("Закрыто на порту {port}: {n} (Lumen пропущен)"),
        (n, false) => format!("Закрыто на порту {port}: {n}"),
    };

    Ok(KillResult { killed, message })
}

fn listening_pids(port: u16) -> Result<HashSet<Pid>, String> {
    let output = Command::new(netstat_bin())
        .args(["-ano", "-p", "tcp"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("netstat не запустился: {err}"))?;

    if !output.status.success() {
        return Err("netstat вернул ошибку".into());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let needle = format!(":{port}");
    let mut pids = HashSet::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("TCP") {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if !upper.contains("LISTENING") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        let local = parts[1];
        if !local_matches_port(local, &needle) {
            continue;
        }
        if let Ok(pid) = parts[parts.len() - 1].parse::<u32>() {
            if pid > 0 {
                pids.insert(Pid::from_u32(pid));
            }
        }
    }

    Ok(pids)
}

#[tauri::command]
pub async fn dispatcher_snapshot(app: AppHandle) -> Result<DispatcherSnapshot, String> {
    let state = app.state::<AppState>();
    crate::core::catalog::require(&state, "dispatcher")?;
    tauri::async_runtime::spawn_blocking(collect_snapshot)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn kill_pid(state: State<'_, AppState>, pid: u32) -> Result<KillResult, String> {
    crate::core::catalog::require(&state, "dispatcher")?;
    if pid == 0 {
        return Err("Системный процесс нельзя завершить".into());
    }
    let self_pid = std::process::id();
    if pid == self_pid {
        return Err("Lumen не закрывает сам себя".into());
    }
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let Some(process) = system.process(Pid::from_u32(pid)) else {
        return Ok(KillResult {
            killed: 0,
            message: format!("PID {pid} уже не запущен"),
        });
    };
    let raw_name = process.name().to_string_lossy().to_string();
    if is_protected_process_name(&raw_name) {
        return Err(format!("Системный процесс {raw_name} не закрываю"));
    }
    let killed = if process.kill_with(Signal::Kill).unwrap_or(false) || process.kill() {
        1
    } else {
        0
    };
    Ok(KillResult {
        killed,
        message: if killed > 0 {
            format!("Закрыт {raw_name} (PID {pid})")
        } else {
            format!("Не удалось закрыть {raw_name} (PID {pid})")
        },
    })
}

#[tauri::command]
pub fn kill_dev_group(state: State<'_, AppState>, group: String) -> Result<KillResult, String> {
    crate::core::catalog::require(&state, "dispatcher")?;
    let target = group.trim().to_ascii_lowercase();
    if !matches!(target.as_str(), "node" | "python" | "rust" | "java") {
        return Err("Эту группу нельзя закрыть массово".into());
    }
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let self_pid = sysinfo::get_current_pid().ok();
    let mut killed = 0u32;
    let mut label = target.clone();
    for (pid, process) in system.processes() {
        if self_pid == Some(*pid) {
            continue;
        }
        let raw = process.name().to_string_lossy();
        let Some((id, group_label, killable)) = dev_stack_match(&raw) else {
            continue;
        };
        if id != target || !killable {
            continue;
        }
        label = group_label.to_string();
        if process.kill_with(Signal::Kill).unwrap_or(false) || process.kill() {
            killed = killed.saturating_add(1);
        }
    }
    Ok(KillResult {
        killed,
        message: if killed == 0 {
            format!("Процессов {label} не было")
        } else {
            format!("Закрыто процессов {label}: {killed}")
        },
    })
}

fn collect_snapshot() -> Result<DispatcherSnapshot, String> {
    let raw_ports = list_raw_listening()?;
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    refresh_node_commands(&mut system);

    let self_pid = std::process::id();
    let ports: Vec<ListeningPort> = raw_ports
        .into_iter()
        .map(|(port, pid, address)| {
            let proc_opt = system.process(Pid::from_u32(pid));
            let name = proc_opt
                .and_then(|p| {
                    let raw = p.name().to_string_lossy();
                    process_label(&raw, p.cmd()).or_else(|| Some(raw.to_string()))
                })
                .unwrap_or_else(|| format!("PID {pid}"));
            let memory = proc_opt.map(|p| p.memory()).unwrap_or(0);
            ListeningPort {
                port,
                pid,
                name,
                address,
                memory,
                self_process: pid == self_pid,
            }
        })
        .collect();

    let mut groups: HashMap<&'static str, (&'static str, u32, u64, bool)> = HashMap::new();
    for process in system.processes().values() {
        let raw = process.name().to_string_lossy();
        let Some((id, label, killable)) = dev_stack_match(&raw) else {
            continue;
        };
        let entry = groups.entry(id).or_insert((label, 0, 0, killable));
        entry.1 = entry.1.saturating_add(1);
        entry.2 = entry.2.saturating_add(process.memory());
    }

    let order = ["node", "python", "rust", "java", "wsl"];
    let mut stacks = Vec::new();
    for id in order {
        if let Some((label, count, memory, killable)) = groups.get(id) {
            stacks.push(DevStackGroup {
                id: id.to_string(),
                label: (*label).to_string(),
                count: *count,
                memory: *memory,
                killable: *killable,
            });
        }
    }

    Ok(DispatcherSnapshot { ports, stacks })
}

fn list_raw_listening() -> Result<Vec<(u16, u32, String)>, String> {
    let output = Command::new(netstat_bin())
        .args(["-ano", "-p", "tcp"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("netstat не запустился: {err}"))?;
    if !output.status.success() {
        return Err("netstat вернул ошибку".into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(parse_netstat_listening(&text))
}

pub(crate) fn parse_netstat_listening(text: &str) -> Vec<(u16, u32, String)> {
    let mut seen: HashSet<(u16, u32)> = HashSet::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("TCP") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        if !parts[3].eq_ignore_ascii_case("LISTENING") {
            continue;
        }
        let local = parts[1];
        let Some((addr, port_str)) = local.rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port_str.parse::<u16>() else {
            continue;
        };
        let Ok(pid) = parts[parts.len() - 1].parse::<u32>() else {
            continue;
        };
        if port == 0 || pid == 0 {
            continue;
        }
        if seen.insert((port, pid)) {
            out.push((port, pid, addr.to_string()));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

pub(crate) fn dev_stack_match(raw: &str) -> Option<(&'static str, &'static str, bool)> {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "node.exe" | "node" => Some(("node", "Node.js", true)),
        "python.exe" | "python" | "python3.exe" | "pythonw.exe" | "uv.exe" => {
            Some(("python", "Python", true))
        }
        "cargo.exe" | "rustc.exe" | "rust-analyzer.exe" | "rust-analyzer-proc-macro-srv.exe" => {
            Some(("rust", "Rust / Cargo", true))
        }
        "java.exe" | "javaw.exe" => Some(("java", "Java / Gradle", true)),
        "vmmemwsl.exe" | "vmmem.exe" | "vmmem" | "docker.exe" | "com.docker.backend.exe"
        | "dockerd.exe" => Some(("wsl", "WSL / Docker", false)),
        _ => None,
    }
}

fn is_protected_process_name(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "system"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "explorer.exe"
            | "lumen.exe"
    )
}

fn validate_port(port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("Укажи порт от 1 до 65535".into());
    }
    Ok(())
}

fn local_matches_port(local: &str, needle: &str) -> bool {
    local.ends_with(needle)
        || local
            .rsplit_once(':')
            .is_some_and(|(host, port)| port == needle.trim_start_matches(':') && !host.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{
        dev_stack_match, local_matches_port, parse_netstat_listening, validate_port,
        validate_program,
    };

    #[test]
    fn empty_or_protected_name_is_not_killed() {
        assert!(validate_program("  ").is_err());
        assert!(validate_program("Lumen")
            .unwrap_err()
            .contains("не закрываю"));
        assert!(validate_program("Рабочий стол")
            .unwrap_err()
            .contains("не закрываю"));
    }

    #[test]
    fn port_zero_is_rejected() {
        assert!(validate_port(0).is_err());
    }

    #[test]
    fn local_address_matches_only_that_port() {
        assert!(local_matches_port("127.0.0.1:3030", ":3030"));
        assert!(local_matches_port("[::]:3030", ":3030"));
        assert!(!local_matches_port("127.0.0.1:30301", ":3030"));
        assert!(!local_matches_port("127.0.0.1:13030", ":3030"));
    }

    #[test]
    fn parses_netstat_listening_and_deduplicates_port_pid() {
        let raw = "\r\nActive Connections\r\n\r\n  Proto  Local Address          Foreign Address        State           PID\r\n  TCP    0.0.0.0:5173           0.0.0.0:0              LISTENING       1200\r\n  TCP    127.0.0.1:3000         0.0.0.0:0              LISTENING       880\r\n  TCP    [::]:5173              [::]:0                 LISTENING       1200\r\n  TCP    127.0.0.1:5000         127.0.0.1:5001         ESTABLISHED     999\r\n  TCP    [::1]:3000             [::]:0                 LISTENING       880\r\n  TCP    0.0.0.0:80             0.0.0.0:0              LISTENING       0\r\n";
        let parsed = parse_netstat_listening(raw);
        assert_eq!(
            parsed,
            vec![
                (3000, 880, "127.0.0.1".to_string()),
                (5173, 1200, "0.0.0.0".to_string()),
            ]
        );
    }

    #[test]
    fn classifies_dev_stack_processes() {
        assert_eq!(dev_stack_match("node.exe"), Some(("node", "Node.js", true)));
        assert_eq!(dev_stack_match("python.exe"), Some(("python", "Python", true)));
        assert_eq!(
            dev_stack_match("rust-analyzer.exe"),
            Some(("rust", "Rust / Cargo", true))
        );
        assert_eq!(dev_stack_match("vmmemWSL.exe"), Some(("wsl", "WSL / Docker", false)));
        assert_eq!(dev_stack_match("notepad.exe"), None);
    }
}
