use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Manager, State};

use crate::core::models::{
    DebugFeatureFlag, DebugLogLine, DebugModuleUsage, DebugProcess, DebugSnapshot,
    DebugWindowInfo, Features, MachineStats,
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

/// Фоновый опрос: только файл. Кольцо экрана Debug не забивает.
pub fn event(message: impl Into<String>) {
    let message: String = message.into().chars().take(400).collect();
    write_line(&DebugLogLine {
        at: now_ms(),
        level: "debug".into(),
        message,
    });
}

fn persist(line: &DebugLogLine) {
    persist_file(line);
}

fn persist_file(line: &DebugLogLine) {
    write_line(line);
}

fn write_line(line: &DebugLogLine) {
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

pub(crate) fn trim_working_set() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub(crate) fn classify_process_role(name: &str, cmd: &str, is_self: bool) -> &'static str {
    let lower_name = name.to_ascii_lowercase();
    let lower_cmd = cmd.to_ascii_lowercase();
    if is_self {
        return "Lumen Core";
    }
    if lower_name.contains("hwmon") {
        return "HWMon";
    }
    if is_lumen_name(&lower_name) {
        if lower_cmd.contains("--system-guardian") {
            return "Guardian";
        }
        return "Lumen Helper";
    }
    if lower_name.contains("webview") {
        if lower_cmd.contains("--type=renderer") {
            return "WebView2 Renderer";
        }
        if lower_cmd.contains("--type=gpu-process") {
            return "WebView2 GPU";
        }
        if lower_cmd.contains("--type=crashpad") {
            return "WebView2 Crashpad";
        }
        if lower_cmd.contains("network.mojom") {
            return "WebView2 Network";
        }
        if lower_cmd.contains("audio.mojom") {
            return "WebView2 Audio";
        }
        if lower_cmd.contains("storage.mojom") {
            return "WebView2 Storage";
        }
        if lower_cmd.contains("--type=utility") {
            return "WebView2 Utility";
        }
        return "WebView2 Browser";
    }
    "Child Process"
}

fn collect_descendants(
    roots: &HashSet<u32>,
    children_by_parent: &HashMap<u32, Vec<u32>>,
) -> HashSet<u32> {
    let mut visited: HashSet<u32> = roots.clone();
    let mut queue: VecDeque<u32> = roots.iter().copied().collect();
    while let Some(pid) = queue.pop_front() {
        if let Some(children) = children_by_parent.get(&pid) {
            for &child in children {
                if visited.insert(child) {
                    queue.push_back(child);
                }
            }
        }
    }
    visited
}

fn collect_processes() -> (Vec<DebugProcess>, u64, f32, u32) {
    let kind = ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet);
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    thread::sleep(Duration::from_millis(220));
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

    let self_pid = sysinfo::get_current_pid().ok().map(pid_as_u32);
    let mut roots: HashSet<u32> = HashSet::new();
    if let Some(pid) = self_pid {
        roots.insert(pid);
    }
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, process) in system.processes() {
        let pid_u32 = pid_as_u32(*pid);
        if is_lumen_name(&process.name().to_string_lossy()) {
            roots.insert(pid_u32);
        }
        if let Some(parent) = process.parent() {
            children_by_parent
                .entry(pid_as_u32(parent))
                .or_default()
                .push(pid_u32);
        }
    }

    let keep = collect_descendants(&roots, &children_by_parent);

    let mut processes = Vec::new();
    let mut total_mem = 0u64;
    let mut total_cpu = 0f32;
    let mut lumen_count = 0u32;

    for pid_u32 in keep {
        let pid = Pid::from_u32(pid_u32);
        let Some(process) = system.process(pid) else {
            continue;
        };
        let name = process.name().to_string_lossy().into_owned();
        let is_self = self_pid == Some(pid_u32);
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
        let cmd = process
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        let role = classify_process_role(&name, &cmd, is_self).to_string();
        processes.push(DebugProcess {
            pid: pid_u32,
            name,
            cpu,
            memory,
            path,
            self_process: is_self,
            role,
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

fn build_modules(
    processes: &[DebugProcess],
    window_details: &[DebugWindowInfo],
    clip_stats: (usize, usize),
    shot_stats: (usize, usize),
    notes_stats: (usize, usize),
    chats_stats: (usize, usize),
) -> Vec<DebugModuleUsage> {
    let mut core_mem = 0u64;
    let mut core_cpu = 0f32;
    let mut core_pids = Vec::new();
    let mut renderer_mem = 0u64;
    let mut renderer_cpu = 0f32;
    let mut renderer_cnt = 0usize;
    let mut gpu_mem = 0u64;
    let mut gpu_cpu = 0f32;
    let mut gpu_cnt = 0usize;
    let mut browser_mem = 0u64;
    let mut browser_cpu = 0f32;
    let mut browser_cnt = 0usize;
    let mut hwmon_mem = 0u64;
    let mut hwmon_cpu = 0f32;
    let mut hwmon_cnt = 0usize;
    let mut guardian_mem = 0u64;
    let mut guardian_cpu = 0f32;
    let mut guardian_cnt = 0usize;

    for p in processes {
        match p.role.as_str() {
            "Lumen Core" | "Lumen Helper" => {
                core_mem = core_mem.saturating_add(p.memory);
                core_cpu += p.cpu;
                core_pids.push(p.pid.to_string());
            }
            "WebView2 Renderer" => {
                renderer_mem = renderer_mem.saturating_add(p.memory);
                renderer_cpu += p.cpu;
                renderer_cnt += 1;
            }
            "WebView2 GPU" => {
                gpu_mem = gpu_mem.saturating_add(p.memory);
                gpu_cpu += p.cpu;
                gpu_cnt += 1;
            }
            "HWMon" => {
                hwmon_mem = hwmon_mem.saturating_add(p.memory);
                hwmon_cpu += p.cpu;
                hwmon_cnt += 1;
            }
            "Guardian" => {
                guardian_mem = guardian_mem.saturating_add(p.memory);
                guardian_cpu += p.cpu;
                guardian_cnt += 1;
            }
            _ => {
                browser_mem = browser_mem.saturating_add(p.memory);
                browser_cpu += p.cpu;
                browser_cnt += 1;
            }
        }
    }

    let vis_win = window_details.iter().filter(|w| w.visible).count();
    let hid_win = window_details.len().saturating_sub(vis_win);
    let sm_stats = crate::shell::dock::start_menu_catalog::cache_stats();
    let icon_stats = crate::shell::dock::icons::cache_stats();
    let media_stats = crate::features::media::cache_stats();

    let mut modules = vec![
        DebugModuleUsage {
            id: "lumen-core".into(),
            label: "Lumen Core (Rust)".into(),
            category: "process".into(),
            active: true,
            memory_bytes: core_mem,
            cpu_pct: core_cpu,
            detail: format!("PID {}", core_pids.join(", ")),
        },
        DebugModuleUsage {
            id: "webview-renderer".into(),
            label: "WebView2 Renderer (UI/JS)".into(),
            category: "webview".into(),
            active: renderer_cnt > 0,
            memory_bytes: renderer_mem,
            cpu_pct: renderer_cpu,
            detail: format!(
                "{renderer_cnt} проц. · {} окон ({vis_win} вид., {hid_win} скр.)",
                window_details.len()
            ),
        },
        DebugModuleUsage {
            id: "webview-gpu".into(),
            label: "WebView2 GPU (Compositor)".into(),
            category: "webview".into(),
            active: gpu_cnt > 0,
            memory_bytes: gpu_mem,
            cpu_pct: gpu_cpu,
            detail: format!("{gpu_cnt} проц."),
        },
        DebugModuleUsage {
            id: "webview-services".into(),
            label: "WebView2 Browser и сервисы".into(),
            category: "webview".into(),
            active: browser_cnt > 0,
            memory_bytes: browser_mem,
            cpu_pct: browser_cpu,
            detail: format!("{browser_cnt} проц."),
        },
    ];
    if hwmon_cnt > 0 {
        modules.push(DebugModuleUsage {
            id: "hwmon".into(),
            label: "Датчики (lumen-hwmon.exe)".into(),
            category: "process".into(),
            active: true,
            memory_bytes: hwmon_mem,
            cpu_pct: hwmon_cpu,
            detail: format!("{hwmon_cnt} проц."),
        });
    }
    if guardian_cnt > 0 {
        modules.push(DebugModuleUsage {
            id: "guardian".into(),
            label: "System Guardian".into(),
            category: "process".into(),
            active: true,
            memory_bytes: guardian_mem,
            cpu_pct: guardian_cpu,
            detail: format!("{guardian_cnt} проц."),
        });
    }

    modules.push(DebugModuleUsage {
        id: "cache-start-menu".into(),
        label: "Меню «Пуск» (каталог/иконки)".into(),
        category: "cache".into(),
        active: sm_stats.0 > 0,
        memory_bytes: sm_stats.1 as u64,
        cpu_pct: 0.0,
        detail: format!("{} записей", sm_stats.0),
    });
    modules.push(DebugModuleUsage {
        id: "cache-dock-icons".into(),
        label: "Тулбар (кеш иконок)".into(),
        category: "cache".into(),
        active: icon_stats.0 > 0,
        memory_bytes: icon_stats.1 as u64,
        cpu_pct: 0.0,
        detail: format!("{} иконок", icon_stats.0),
    });
    modules.push(DebugModuleUsage {
        id: "cache-clipboard".into(),
        label: "Буфер обмена (клипы/превью)".into(),
        category: "cache".into(),
        active: clip_stats.0 > 0,
        memory_bytes: clip_stats.1 as u64,
        cpu_pct: 0.0,
        detail: format!("{} элем.", clip_stats.0),
    });
    modules.push(DebugModuleUsage {
        id: "cache-screenshot".into(),
        label: "Скриншоты (кадр/превью)".into(),
        category: "cache".into(),
        active: shot_stats.0 > 0 || shot_stats.1 > 0,
        memory_bytes: shot_stats.1 as u64,
        cpu_pct: 0.0,
        detail: format!("{} элем.", shot_stats.0),
    });
    modules.push(DebugModuleUsage {
        id: "cache-media".into(),
        label: "Медиа (кеш обложек)".into(),
        category: "cache".into(),
        active: media_stats.0 > 0,
        memory_bytes: media_stats.1 as u64,
        cpu_pct: 0.0,
        detail: format!("{} обложек", media_stats.0),
    });
    modules.push(DebugModuleUsage {
        id: "cache-notes-chats".into(),
        label: "Заметки и чаты".into(),
        category: "cache".into(),
        active: notes_stats.0 + chats_stats.0 > 0,
        memory_bytes: (notes_stats.1 + chats_stats.1) as u64,
        cpu_pct: 0.0,
        detail: format!("{} заметок · {} чатов", notes_stats.0, chats_stats.0),
    });

    modules.sort_by(|a, b| {
        b.category
            .ne("cache")
            .cmp(&a.category.ne("cache"))
            .then(b.memory_bytes.cmp(&a.memory_bytes))
    });
    modules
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
    out.push_str("windows:\n");
    for w in &snap.window_details {
        out.push_str(&format!(
            "  {}={} {}x{}\n",
            w.label,
            if w.visible { "visible" } else { "hidden" },
            w.width,
            w.height
        ));
    }
    out.push_str("modules:\n");
    for m in &snap.modules {
        out.push_str(&format!(
            "  [{}] {} mem={} cpu={:.1}% ({})\n",
            m.category, m.label, m.memory_bytes, m.cpu_pct, m.detail
        ));
    }
    out.push_str("features:\n");
    for row in &snap.features {
        out.push_str(&format!("  {}={}\n", row.id, row.on));
    }
    out.push_str("processes:\n");
    for proc in &snap.processes {
        out.push_str(&format!(
            "  pid={} [{}] name={} cpu={:.1}% mem={} self={} path={}\n",
            proc.pid, proc.role, proc.name, proc.cpu, proc.memory, proc.self_process, proc.path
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
pub async fn debug_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    notes: State<'_, NotesState>,
    chats: State<'_, ChatState>,
    stats: State<'_, StatsState>,
    panel: State<'_, PanelState>,
    screenshot: State<'_, crate::features::screenshot::ScreenshotState>,
) -> Result<DebugSnapshot, String> {
    crate::core::catalog::require(&state, "debug")?;
    let prefs = guard(&state.prefs).clone();
    let (clips_count, clip_stats) = {
        let store = guard(&clips.clips);
        (
            store.items.len(),
            crate::features::clipboard::cache_stats(&store),
        )
    };
    let (notes_count, notes_bytes) = {
        let list = guard(&notes.notes);
        let bytes: usize = list.iter().map(|n| n.text.len() + n.id.len()).sum();
        (list.len(), bytes)
    };
    let (chats_count, chats_bytes) = {
        let list = guard(&chats.chats);
        let bytes: usize = list
            .iter()
            .map(|c| {
                c.title.len()
                    + c.messages
                        .iter()
                        .map(|m| m.text.len() + m.images.iter().map(String::len).sum::<usize>())
                        .sum::<usize>()
            })
            .sum();
        (list.len(), bytes)
    };
    let shot_stats = crate::features::screenshot::cache_stats(&screenshot);
    let open_mode = guard(&state.open_mode).clone();
    let shortcut_error = guard(&state.shortcut_error).clone();
    let system = guard(&stats.stats).clone();
    let panel = guard(&panel.live).clone();
    let root_str = state.root.display().to_string();

    let (processes, lumen_memory, lumen_cpu, lumen_process_count) =
        crate::shell::off_ui(collect_processes).await?;

    let logs = LOGS
        .lock()
        .map(|slot| slot.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();

    let exe_path = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let pid = sysinfo::get_current_pid().map(pid_as_u32).unwrap_or(0);

    let mut window_details: Vec<DebugWindowInfo> = app
        .webview_windows()
        .into_iter()
        .map(|(label, win)| {
            let visible = win.is_visible().unwrap_or(false);
            let size = win.outer_size().ok();
            DebugWindowInfo {
                label,
                visible,
                width: size.map_or(0, |s| s.width),
                height: size.map_or(0, |s| s.height),
            }
        })
        .collect();
    window_details.sort_by(|a, b| {
        b.visible
            .cmp(&a.visible)
            .then_with(|| a.label.cmp(&b.label))
    });
    let windows: Vec<String> = window_details
        .iter()
        .map(|w| {
            format!(
                "{}:{}",
                w.label,
                if w.visible { "visible" } else { "hidden" }
            )
        })
        .collect();

    let modules = build_modules(
        &processes,
        &window_details,
        clip_stats,
        shot_stats,
        (notes_count, notes_bytes),
        (chats_count, chats_bytes),
    );

    let snap = DebugSnapshot {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        pid,
        root: root_str,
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
        clips: clips_count,
        notes: notes_count,
        chats: chats_count,
        panel_linked: panel.linked,
        panel_port: panel.port.clone(),
        panel_port_pref: panel.port_pref.clone(),
        panel_host: panel.host.clone(),
        panel_frame_err: panel.frame_err.clone(),
        shortcut_error,
        windows,
        window_details,
        modules,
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
            "snapshot: procs={} mem={} cpu={:.1}% wins={}",
            snap.processes.len(),
            snap.lumen_memory,
            snap.lumen_cpu,
            snap.window_details.len()
        ),
    );
    Ok(snap)
}

#[tauri::command]
pub async fn debug_report(
    app: AppHandle,
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    notes: State<'_, NotesState>,
    chats: State<'_, ChatState>,
    stats: State<'_, StatsState>,
    panel: State<'_, PanelState>,
    screenshot: State<'_, crate::features::screenshot::ScreenshotState>,
) -> Result<String, String> {
    Ok(build_report(
        &debug_snapshot(app, state, clips, notes, chats, stats, panel, screenshot).await?,
    ))
}

#[tauri::command]
pub async fn debug_trim_memory(app: AppHandle) -> Result<u64, String> {
    {
        let state = app.state::<AppState>();
        crate::core::catalog::require(&state, "debug")?;
    }
    crate::shell::dock::icons::clear_caches();
    crate::features::clipboard::clear_thumb_cache();
    crate::features::media::clear_thumb_cache();
    if let Some(ss) = app.try_state::<crate::features::screenshot::ScreenshotState>() {
        crate::features::screenshot::clear_thumb_cache(&ss);
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        crate::shell::window::destroy_idle_popups(&handle);
        crate::shell::notify::destroy_if_idle(&handle);
        crate::features::audio::volume_osd::destroy_if_idle(&handle);
        crate::features::screenshot::destroy_if_idle(&handle);
    })
    .await?;
    trim_working_set();
    let mem = crate::shell::off_ui(|| {
        let mut sys = System::new();
        let pid = sysinfo::get_current_pid().ok()?;
        let kind = ProcessRefreshKind::nothing().with_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), false, kind);
        sys.process(pid).map(|p| p.memory())
    })
    .await?
    .unwrap_or(0);
    note("info", format!("memory trimmed: self={mem} bytes"));
    Ok(mem)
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

#[cfg(test)]
mod tests {
    use super::{classify_process_role, collect_descendants};
    use std::collections::{HashMap, HashSet};

    #[test]
    fn classifies_lumen_and_webview2_process_roles() {
        assert_eq!(classify_process_role("lumen.exe", "", true), "Lumen Core");
        assert_eq!(
            classify_process_role("lumen.exe", "lumen.exe --system-guardian 123", false),
            "Guardian"
        );
        assert_eq!(
            classify_process_role("lumen-hwmon.exe", "--port 1234", false),
            "HWMon"
        );
        assert_eq!(
            classify_process_role("msedgewebview2.exe", "--type=renderer --foo", false),
            "WebView2 Renderer"
        );
        assert_eq!(
            classify_process_role("msedgewebview2.exe", "--type=gpu-process", false),
            "WebView2 GPU"
        );
        assert_eq!(
            classify_process_role("msedgewebview2.exe", "--type=utility --utility-sub-type=network.mojom.NetworkService", false),
            "WebView2 Network"
        );
        assert_eq!(
            classify_process_role("msedgewebview2.exe", "--embedded-browser-webview=1", false),
            "WebView2 Browser"
        );
    }

    #[test]
    fn collects_multi_level_descendants_of_lumen() {
        let mut roots = HashSet::new();
        roots.insert(100);
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        children.insert(100, vec![200, 201]); // webview browser + hwmon
        children.insert(200, vec![300, 301, 302]); // renderer, gpu, utility
        children.insert(999, vec![1000]); // unrelated

        let tree = collect_descendants(&roots, &children);
        assert!(tree.contains(&100));
        assert!(tree.contains(&200));
        assert!(tree.contains(&201));
        assert!(tree.contains(&300));
        assert!(tree.contains(&301));
        assert!(tree.contains(&302));
        assert!(!tree.contains(&999));
        assert!(!tree.contains(&1000));
    }
}
