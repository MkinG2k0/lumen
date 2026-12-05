use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;
use sysinfo::{Pid, ProcessesToUpdate, Signal, System};
use tauri::State;

use crate::core::state::AppState;
use crate::features::system::tops::{process_label, protected_label, refresh_node_commands};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillResult {
    pub killed: u32,
    pub message: String,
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
    crate::core::catalog::require(&state, "dispatcher")?;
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
    use super::{local_matches_port, validate_port, validate_program};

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
}
