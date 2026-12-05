use std::collections::VecDeque;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Manager, State};

use crate::core::models::{
    DebugFeatureFlag, DebugLogLine, DebugProcess, DebugSnapshot, Features, MachineStats,
};
use crate::core::state::{
    guard, AppState, ChatState, ClipboardState, NotesState, PanelState, StatsState,
};

const LOG_CAP: usize = 200;
const LUMEN_NAMES: &[&str] = &["lumen.exe", "lumen"];

static LOGS: Mutex<VecDeque<DebugLogLine>> = Mutex::new(VecDeque::new());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// `lumen.log` рядом с `lumen.exe`. Не удалось — в каталог данных (`fallback_dir`).
pub fn install(fallback_dir: &std::path::Path) {
    use std::sync::Once;

    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("lumen.log")));
    let path = beside
        .filter(|path| open_log(path))
        .unwrap_or_else(|| {
            let alt = fallback_dir.join("lumen.log");
            let _ = open_log(&alt);
            alt
        });
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            note("error", format!("panic {info}"));
            previous(info);
        }));
    });
    note("info", format!("log {}", path.display()));
}

fn open_log(path: &std::path::Path) -> bool {
    if std::fs::metadata(path)
        .map(|meta| meta.len() > 8_000_000)
        .unwrap_or(false)
    {
        let mut prev = path.to_path_buf();
        prev.set_extension("log.1");
        let _ = std::fs::rename(path, prev);
    }
    let Some(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
    else {
        return false;
    };
    if let Ok(mut slot) = LOG_FILE.lock() {
        *slot = Some(file);
    }
    true
}

pub fn note(level: &str, message: impl Into<String>) {
    let line = DebugLogLine {
        at: now_ms(),
        level: level.to_string(),
        message: message.into(),
    };
    persist(&line);
    if let Ok(mut logs) = LOGS.lock() {
        if logs.len() >= LOG_CAP {
            logs.pop_front();
        }
        logs.push_back(line);
    }
}

/// Частые строки интерфейса (beat, кадр): только файл, кольцо экрана Debug не забивают.
pub fn trace(message: impl Into<String>) {
    persist_file(&DebugLogLine {
        at: now_ms(),
        level: "debug".into(),
        message: message.into(),
    });
}

/// Фоновый опрос: файл и терминал `tauri dev`. Кольцо экрана Debug не забивает.
pub fn event(message: impl Into<String>) {
    let message: String = message.into().chars().take(400).collect();
    write_line(
        &DebugLogLine {
            at: now_ms(),
            level: "debug".into(),
            message,
        },
        true,
    );
}

fn persist(line: &DebugLogLine) {
    persist_file(line);
}

fn persist_file(line: &DebugLogLine) {
    write_line(line, false);
}

fn write_line(line: &DebugLogLine, mirror: bool) {
    use std::io::Write;

    let text = format!(
        "{} {} {:?} {}\n",
        clock(line.at),
        line.level,
        std::thread::current().id(),
        line.message
    );
    if let Ok(mut slot) = LOG_FILE.lock() {
        if let Some(file) = slot.as_mut() {
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
        }
    }
    if cfg!(debug_assertions) && (mirror || line.level != "debug") {
        eprint!("lumen {text}");
    }
}

fn clock(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let tod = secs.rem_euclid(86_400);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    format!("{hour:02}:{minute:02}:{second:02}.{millis:03}")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or(0)
}

fn is_lumen_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    LUMEN_NAMES.iter().any(|item| lower == *item)
}

fn collect_processes() -> (Vec<DebugProcess>, u64, f32, u32) {
    let kind = ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_exe(UpdateKind::OnlyIfNotSet);
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    thread::sleep(Duration::from_millis(220));
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

    let self_pid = sysinfo::get_current_pid().ok();
    let mut roots = std::collections::HashSet::new();
    if let Some(pid) = self_pid {
        roots.insert(pid);
    }
    for (pid, process) in system.processes() {
        if is_lumen_name(&process.name().to_string_lossy()) {
            roots.insert(*pid);
        }
    }

    let mut keep = roots.clone();
    for (pid, process) in system.processes() {
        if process
            .parent()
            .is_some_and(|parent| roots.contains(&parent))
        {
            keep.insert(*pid);
        }
    }

    let mut processes = Vec::new();
    let mut total_mem = 0u64;
    let mut total_cpu = 0f32;
    let mut lumen_count = 0u32;

    for pid in &keep {
        let Some(process) = system.process(*pid) else {
            continue;
        };
        let name = process.name().to_string_lossy().into_owned();
        let is_self = self_pid == Some(*pid);
        let memory = process.memory();
        let cpu = process.cpu_usage();
        total_mem = total_mem.saturating_add(memory);
        total_cpu += cpu;
        if is_self || is_lumen_name(&name) {
            lumen_count = lumen_count.saturating_add(1);
        }
        let path = process
            .exe()
            .map(|value| value.display().to_string())
            .unwrap_or_default();
        processes.push(DebugProcess {
            pid: pid_as_u32(*pid),
            name,
            cpu,
            memory,
            path,
            self_process: is_self,
        });
    }

    processes.sort_by(|a, b| {
        b.self_process
            .cmp(&a.self_process)
            .then(b.memory.cmp(&a.memory))
            .then(a.name.cmp(&b.name))
    });

    (processes, total_mem, total_cpu, lumen_count)
}

fn pid_as_u32(pid: Pid) -> u32 {
    pid.as_u32()
}

fn feature_rows(features: &Features) -> Vec<DebugFeatureFlag> {
    features
        .rows()
        .into_iter()
        .map(|(id, on)| DebugFeatureFlag { id, on })
        .collect()
}

fn build_report(snap: &DebugSnapshot) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Lumen debug {}\nos={} arch={} pid={}\nroot={}\nexe={}\nmode={}\n",
        snap.version, snap.os, snap.arch, snap.pid, snap.root, snap.exe_path, snap.open_mode
    ));
    out.push_str(&format!(
        "prefs: pinned={} closeOutside={} autostart={} theme={} size={}x{}\n",
        snap.pinned,
        snap.close_outside,
        snap.autostart,
        snap.theme,
        snap.window_w
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into()),
        snap.window_h
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into()),
    ));
    out.push_str(&format!(
        "state: clips={} notes={} chats={} panelLinked={} panelPort={}\n",
        snap.clips,
        snap.notes,
        snap.chats,
        snap.panel_linked,
        snap.panel_port.clone().unwrap_or_else(|| "—".into()),
    ));
    if let Some(err) = &snap.shortcut_error {
        out.push_str(&format!("shortcutError: {err}\n"));
    }
    out.push_str(&format!(
        "lumen: processes={} mem={} cpu={:.1}%\n",
        snap.lumen_process_count, snap.lumen_memory, snap.lumen_cpu
    ));
    out.push_str("features:\n");
    for row in &snap.features {
        out.push_str(&format!("  {}={}\n", row.id, row.on));
    }
    out.push_str("processes:\n");
    for proc in &snap.processes {
        out.push_str(&format!(
            "  pid={} name={} cpu={:.1}% mem={} self={} path={}\n",
            proc.pid, proc.name, proc.cpu, proc.memory, proc.self_process, proc.path
        ));
    }
    out.push_str(&format!(
        "system: cpu={:.1}% mem={}/{} gpu={} load={:?}\n",
        snap.system.cpu,
        snap.system.mem_used,
        snap.system.mem_total,
        snap.system.gpu_name,
        snap.system.gpu_load
    ));
    out.push_str("logs:\n");
    for line in &snap.logs {
        out.push_str(&format!(
            "  [{}] {} {}\n",
            line.at, line.level, line.message
        ));
    }
    out
}

#[tauri::command]
pub fn debug_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    notes: State<'_, NotesState>,
    chats: State<'_, ChatState>,
    stats: State<'_, StatsState>,
    panel: State<'_, PanelState>,
) -> Result<DebugSnapshot, String> {
    crate::core::catalog::require(&state, "debug")?;
    let prefs = guard(&state.prefs).clone();
    let clips = guard(&clips.clips).items.len();
    let notes = guard(&notes.notes).len();
    let chats = guard(&chats.chats).len();
    let open_mode = guard(&state.open_mode).clone();
    let shortcut_error = guard(&state.shortcut_error).clone();
    let system = guard(&stats.stats).clone();
    let panel = guard(&panel.live).clone();
    let (processes, lumen_memory, lumen_cpu, lumen_process_count) = collect_processes();
    let logs = LOGS
        .lock()
        .map(|slot| slot.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();

    let exe_path = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let pid = sysinfo::get_current_pid().map(pid_as_u32).unwrap_or(0);

    let mut windows = Vec::new();
    for label in ["main", "clipboard", "audio", "studio"] {
        if let Some(win) = app.get_webview_window(label) {
            let visible = win.is_visible().unwrap_or(false);
            windows.push(format!(
                "{label}:{}",
                if visible { "visible" } else { "hidden" }
            ));
        }
    }

    let snap = DebugSnapshot {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        pid,
        root: state.root.display().to_string(),
        exe_path,
        open_mode,
        pinned: prefs.pinned,
        close_outside: prefs.close_outside,
        autostart: prefs.autostart,
        hotkey_hints: prefs.hotkey_hints,
        theme: prefs.theme.clone(),
        window_w: prefs.w,
        window_h: prefs.h,
        obsidian_path: prefs.obsidian_path.clone(),
        features: feature_rows(&prefs.features),
        clips,
        notes,
        chats,
        panel_linked: panel.linked,
        panel_port: panel.port.clone(),
        panel_port_pref: panel.port_pref.clone(),
        panel_host: panel.host.clone(),
        panel_frame_err: panel.frame_err.clone(),
        shortcut_error,
        windows,
        lumen_process_count,
        lumen_memory,
        lumen_cpu,
        processes,
        system: if system.mem_total == 0 {
            MachineStats::empty()
        } else {
            system
        },
        logs,
        collected_at: now_ms(),
    };

    note(
        "info",
        format!(
            "snapshot: lumen={} mem={} cpu={:.1}%",
            snap.lumen_process_count, snap.lumen_memory, snap.lumen_cpu
        ),
    );
    Ok(snap)
}

#[tauri::command]
pub fn debug_report(
    app: AppHandle,
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    notes: State<'_, NotesState>,
    chats: State<'_, ChatState>,
    stats: State<'_, StatsState>,
    panel: State<'_, PanelState>,
) -> Result<String, String> {
    Ok(build_report(&debug_snapshot(
        app, state, clips, notes, chats, stats, panel,
    )?))
}

#[tauri::command]
pub fn debug_clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    crate::core::catalog::require(&state, "debug")?;
    if let Ok(mut logs) = LOGS.lock() {
        logs.clear();
    }
    note("info", "логи очищены");
    Ok(())
}

#[tauri::command]
pub fn debug_log(level: String, message: String) -> Result<(), String> {
    let safe_level = match level.as_str() {
        "warn" | "error" | "debug" => level,
        _ => "info".into(),
    };
    let message: String = message.chars().take(400).collect();
    if safe_level == "debug" {
        trace(message);
        return Ok(());
    }
    note(&safe_level, message);
    Ok(())
}
