use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetAncestor, GetCursorPos, GetForegroundWindow,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed, PostMessageW, SendNotifyMessageW,
    ShowWindowAsync, GA_ROOTOWNER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE,
};

use super::icons::is_frame_host;
use super::layout::prefer_saved_height;
use super::pins::{
    find_matching_windows_pin_key, hwnd_order_key, make_custom_pin_id, pin_order_key,
    pinned_taskbar_dir,
};
use super::tray::{
    activate_tray_target_window, compute_tray_move_order, invalidate_uia_cache,
    invoke_uia_tray_target, list_tray, sync_registry_promotion,
};
use super::win32::{
    claim_place_seq, com_init, current_lang, foreground_covers, foreground_tray_window,
    hide_dock_window, hwnd_key, net_online, parse_hwnd, place_dock, remembered_logical,
    restore_and_focus_window, show_placed, slide_dock, system_accent, volume_state, win_key,
};
use super::windows::{
    app_order_key, apply_order_with_targets, list_windows, reorder_app_order,
};
use super::{
    app_slot, flyout, sensors_dock_visible, sync, tray_slot, AppTarget, DockAppMenuInfo, DockLive,
    DockSnapshot, APPS_LABEL, APP_DRAGGING, FLYOUT_LABEL, ORDER, REVEALED, SENSORS_LABEL, SHOWN,
    TOOLS_LABEL,
};
use crate::core::models::{DockCustomPin, DockPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window;

static LAST_FULLSCREEN: AtomicBool = AtomicBool::new(false);

fn app_menu_slot() -> &'static Mutex<Option<DockAppMenuInfo>> {
    static SLOT: OnceLock<Mutex<Option<DockAppMenuInfo>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub fn dock_boot(state: State<'_, AppState>) -> DockLive {
    let prefs = guard(&state.prefs);
    DockLive {
        taskbar_shown: crate::shell::effective_taskbar_shown(&prefs),
        dock: prefs.dock.clone(),
        shell_layout: prefs.shell_layout.clone(),
        sensors_enabled: prefs.features.on("sensors"),
        phone_enabled: prefs.features.on("phone"),
        media_enabled: prefs.features.on("media"),
        prayer_enabled: prefs.features.on("prayer"),
        weather_enabled: prefs.features.on("weather"),
        ups_enabled: prefs.features.on("ups"),
        fullscreen: foreground_covers(),
    }
}

#[tauri::command]
pub async fn dock_place(
    window: tauri::WebviewWindow,
    app: AppHandle,
    width: f64,
    height: f64,
    seq: u64,
) -> Result<f64, String> {
    let label = window.label().to_string();
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        if super::editor::is_open() {
            if let Some(window) = handle.get_webview_window(&label) {
                let _ = window.hide();
            }
            return 0.0;
        }
        if !claim_place_seq(&label, seq) {
            return remembered_logical(&label);
        }
        let state = handle.state::<AppState>();
        let (full_prefs, prefs, allow_sensors) = {
            let guard_prefs = guard(&state.prefs);
            (
                guard_prefs.clone(),
                guard_prefs.dock.clone(),
                sensors_dock_visible(&guard_prefs) && guard_prefs.shell_layout.is_none(),
            )
        };
        let Some(window) = handle.get_webview_window(&label) else {
            return 0.0;
        };
        if label == SENSORS_LABEL && !allow_sensors {
            super::placed_remove(SENSORS_LABEL);
            hide_dock_window(&window);
            return 0.0;
        }
        // Высоту берём из сохранённых настроек: замер окна часто ещё старый и откатывал ползунок.
        let height = prefer_saved_height(prefs.height, height);
        let Some(logical) = place_dock(
            &window,
            &prefs,
            width,
            height,
            full_prefs.shell_layout.as_ref(),
        ) else {
            return 0.0;
        };
        if SHOWN.load(Ordering::SeqCst) {
            show_placed(&handle, &window);
        }
        if (label == APPS_LABEL || label == TOOLS_LABEL) && full_prefs.shell_layout.is_some() {
            let show = super::layout::dock_visible(
                crate::shell::effective_taskbar_shown(&full_prefs),
                full_prefs.dock.enabled,
            ) && !super::editor::is_open();
            super::modules::sync_toolbar_modules(&handle, &full_prefs, show);
        }
        logical
    })
    .await
}

#[tauri::command]
pub async fn dock_reveal(app: AppHandle, open: bool, ms: u32) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        if super::editor::is_open() || (open && crate::features::screenshot::is_overlay_active()) {
            return;
        }
        let state = handle.state::<AppState>();
        let auto_hide = guard(&state.prefs).dock.auto_hide;
        let ms = ms.min(10000);
        if !auto_hide {
            REVEALED.store(true, Ordering::SeqCst);
            slide_dock(&handle, true, 0, false);
            return;
        }
        REVEALED.store(open, Ordering::SeqCst);
        slide_dock(&handle, open, ms, true);
    })
    .await
}

#[tauri::command]
pub async fn dock_reveal_zone_preview(
    app: AppHandle,
    show: bool,
    reveal_zone: u32,
    reveal_width: u32,
) -> Result<(), String> {
    if !show {
        super::reveal_overlay::hide();
        return Ok(());
    }
    let prefs = {
        let state = app.state::<AppState>();
        let dock = guard(&state.prefs).dock.clone().clamped();
        dock
    };
    let spec = super::win32::reveal_preview_spec(&app, &prefs, reveal_zone, reveal_width).await;
    if let Some(spec) = spec {
        super::reveal_overlay::show(spec);
    } else {
        super::reveal_overlay::hide();
    }
    Ok(())
}

#[tauri::command]
pub async fn set_dock(app: AppHandle, value: DockPrefs) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    let snapshot = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            let next = value.clamped();
            if !next.auto_hide {
                REVEALED.store(true, Ordering::SeqCst);
            } else if !prefs.dock.auto_hide {
                REVEALED.store(false, Ordering::SeqCst);
            }
            prefs.dock = next;
            prefs.sync_toolbar_clock_format();
            prefs.clone()
        };
        window::write_prefs(&state.root, &snapshot)?;
        Ok::<_, String>(snapshot)
    })
    .await??;
    let handle = app.clone();
    let snap_for_sync = snapshot.clone();
    crate::shell::run_on_main(&app, move || {
        sync(&handle, &snap_for_sync);
        for label in [APPS_LABEL, "main"] {
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.emit("dock-apps-changed", ());
            }
        }
    })
    .await?;
    Ok(snapshot)
}

pub(crate) fn dock_snapshot_sync(
    visibility: HashMap<String, bool>,
    tray_order: Vec<String>,
    app_order: Vec<String>,
    custom_pins: Vec<DockCustomPin>,
    unpinned: Vec<String>,
    group_apps: bool,
    include_apps: bool,
    include_tray: bool,
) -> DockSnapshot {
    com_init();
    let apps = if include_apps {
        let arranged = list_windows(&custom_pins, &unpinned, group_apps);
        let apps = {
            let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
            apply_order_with_targets(&mut order, &app_order, arranged.apps, &arranged.targets)
        };
        {
            let mut slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
            *slot = arranged.targets;
        }
        apps
    } else {
        Vec::new()
    };
    let tray = if include_tray {
        let (tray, targets) = list_tray(&visibility, &tray_order);
        {
            let mut slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
            *slot = targets;
        }
        tray
    } else {
        Vec::new()
    };
    let (volume, muted) = volume_state();
    let (mic_available, _mic_level, mic_muted) = crate::features::audio::dock_mic_state();
    DockSnapshot {
        apps,
        tray,
        lang: current_lang(),
        online: net_online(),
        volume,
        muted,
        mic_available,
        mic_muted,
        accent: system_accent(),
        fullscreen: foreground_covers(),
    }
}

#[tauri::command]
pub async fn dock_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    include_apps: Option<bool>,
    include_tray: Option<bool>,
) -> Result<DockSnapshot, String> {
    let want_apps = include_apps.unwrap_or(true);
    let want_tray = include_tray.unwrap_or(true);
    let (visibility, tray_order, app_order, custom_pins, unpinned, group_apps) = {
        let prefs = guard(&state.prefs);
        (
            prefs.dock_tray_visibility.clone(),
            prefs.dock_tray_order.clone(),
            prefs.dock_app_order.clone(),
            prefs.dock_pinned_extra.clone(),
            prefs.dock_unpinned.clone(),
            prefs.dock.group_apps,
        )
    };
    let snap = crate::shell::off_ui(move || {
        dock_snapshot_sync(
            visibility,
            tray_order,
            app_order,
            custom_pins,
            unpinned,
            group_apps,
            want_apps,
            want_tray,
        )
    })
    .await?;
    let prev = LAST_FULLSCREEN.swap(snap.fullscreen, Ordering::SeqCst);
    if snap.fullscreen != prev {
        for label in super::modules::all_active_module_labels() {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.emit("dock-fullscreen", snap.fullscreen);
            }
        }
    }
    Ok(snap)
}

#[tauri::command]
pub async fn dock_activate(app: AppHandle, hwnd: String, minimize: bool) -> Result<(), String> {
    crate::shell::off_ui(move || {
        let hwnd = parse_hwnd(&hwnd).ok_or("Окно уже закрыто")?;
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err("Окно уже закрыто".into());
            }
            let fg = GetForegroundWindow();
            let is_active = !fg.0.is_null() && (fg == hwnd || GetAncestor(fg, GA_ROOTOWNER) == hwnd);
            if minimize && is_active && !IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                return Ok(());
            }
            let was_iconic = IsIconic(hwnd).as_bool();
            restore_and_focus_window(hwnd);
            if was_iconic && IsIconic(hwnd).as_bool() {
                crate::core::debug::note(
                    "debug",
                    format!(
                        "dock_activate: hwnd=0x{:x} remained iconic after restore",
                        hwnd.0 as usize
                    ),
                );
            }
        }
        Ok::<(), String>(())
    })
    .await??;
    if let Some(win) = app.get_webview_window(APPS_LABEL) {
        let _ = win.emit("dock-apps-changed", ());
    }
    Ok(())
}

pub(crate) fn validate_pinned_launch_in(raw: &str, base_dir: &Path) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Ярлык не найден".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.starts_with("\\\\")
        || trimmed.starts_with("//")
        || lower.contains("://")
        || lower.starts_with("search-ms:")
    {
        return Err("Ярлык не найден".into());
    }
    let candidate = Path::new(trimmed);
    if !candidate.is_absolute()
        || candidate
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Ярлык не найден".into());
    }
    let ext_ok = candidate
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
    if !ext_ok {
        return Err("Ярлык не найден".into());
    }
    let canonical_base =
        std::fs::canonicalize(base_dir).map_err(|_| "Ярлык не найден".to_string())?;
    let canonical_target =
        std::fs::canonicalize(candidate).map_err(|_| "Ярлык не найден".to_string())?;
    if !canonical_target.is_file() || !canonical_target.starts_with(&canonical_base) {
        return Err("Ярлык не найден".into());
    }
    let target_ext_ok = canonical_target
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
    if !target_ext_ok {
        return Err("Ярлык не найден".into());
    }
    Ok(canonical_target)
}

pub(crate) fn validate_pinned_launch(raw: &str) -> Result<PathBuf, String> {
    let dir = pinned_taskbar_dir().ok_or_else(|| "Ярлык не найден".to_string())?;
    validate_pinned_launch_in(raw, &dir)
}

fn shell_open_verb(verb: &str, target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Ярлык не найден".into());
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let op: Vec<u16> = format!("{verb}\0").encode_utf16().collect();
    let code = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::PCWSTR(op.as_ptr()),
            windows::core::PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (code.0 as isize) <= 32 {
        return Err("Не удалось открыть".into());
    }
    Ok(())
}

fn shell_open(target: &str) -> Result<(), String> {
    shell_open_verb("open", target)
}

pub(crate) fn validate_custom_pin_launch(
    raw: &str,
    custom_pins: &[DockCustomPin],
) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Ярлык не найден".into());
    }
    let candidate = Path::new(trimmed);
    if !candidate.is_absolute()
        || candidate
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Ярлык не найден".into());
    }
    let canonical_target =
        std::fs::canonicalize(candidate).map_err(|_| "Ярлык не найден".to_string())?;
    if !canonical_target.is_file() {
        return Err("Ярлык не найден".into());
    }
    let allowed = custom_pins.iter().any(|pin| {
        std::fs::canonicalize(Path::new(&pin.path))
            .is_ok_and(|pinned_path| pinned_path == canonical_target)
    });
    if !allowed {
        return Err("Ярлык не найден".into());
    }
    Ok(canonical_target)
}

fn dock_launch_sync(path: String, custom_pins: &[DockCustomPin]) -> Result<(), String> {
    let verified = validate_pinned_launch(&path)
        .or_else(|_| validate_custom_pin_launch(&path, custom_pins))?;
    shell_open(&verified.to_string_lossy())
}

pub(crate) fn launch_pinned_path(app: &AppHandle, raw: &str) -> Result<(), String> {
    let custom_pins = app
        .try_state::<AppState>()
        .map(|s| guard(&s.prefs).dock_pinned_extra.clone())
        .unwrap_or_default();
    dock_launch_sync(raw.to_string(), &custom_pins)
}

#[tauri::command]
pub async fn dock_launch(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let custom_pins = guard(&state.prefs).dock_pinned_extra.clone();
    crate::shell::off_ui(move || dock_launch_sync(path, &custom_pins)).await?
}

#[tauri::command]
pub async fn dock_close(hwnd: String) -> Result<(), String> {
    crate::shell::off_ui(move || {
        let hwnd = parse_hwnd(&hwnd).ok_or("Окно уже закрыто")?;
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn dock_start(app: AppHandle) -> Result<(), String> {
    let custom = app
        .try_state::<AppState>()
        .is_some_and(|state| crate::shell::effective_block_win_menu(&guard(&state.prefs)));
    if custom {
        let handle = app.clone();
        crate::shell::run_on_main(&app, move || {
            let _ = super::start_menu::toggle(&handle);
        })
        .await?;
        return Ok(());
    }
    crate::shell::off_ui(|| {
        let down = win_key(false);
        let up = win_key(true);
        unsafe {
            let _ = SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
        }
    })
    .await
}

#[tauri::command]
pub async fn dock_search(app: AppHandle) -> Result<(), String> {
    let custom = app
        .try_state::<AppState>()
        .is_some_and(|state| crate::shell::effective_block_win_menu(&guard(&state.prefs)));
    if custom {
        let handle = app.clone();
        crate::shell::run_on_main(&app, move || {
            let _ = super::start_menu::open_search(&handle);
        })
        .await?;
        return Ok(());
    }
    crate::shell::off_ui(|| {
        let _ = shell_open("search-ms:");
    })
    .await
}

#[tauri::command]
pub async fn dock_tray_click(app: AppHandle, id: String) -> Result<(), String> {
    dock_tray_action(app, id, "left".into()).await
}

pub(crate) fn tray_callback_params(
    uid: u32,
    version: u32,
    x: i32,
    y: i32,
    msg: u32,
) -> (WPARAM, LPARAM) {
    if version >= 4 {
        let wp = (((y as u16) as usize) << 16) | ((x as u16) as usize);
        let lp = (((uid as u16) as isize) << 16) | ((msg & 0xFFFF) as isize);
        (WPARAM(wp), LPARAM(lp))
    } else {
        (WPARAM(uid as usize), LPARAM(msg as isize))
    }
}

fn should_close_flyout_on_tray_action(action: &str) -> bool {
    action != "right"
}

fn should_foreground_before_tray_action(action: &str) -> bool {
    action == "right"
}

fn tray_action_messages(action: &str, version: u32) -> &'static [u32] {
    match action {
        "right" if version >= 3 => &[0x0204, 0x0205, 0x007B],
        "right" => &[0x0204, 0x0205],
        "double" => &[0x0203, 0x0202],
        _ if version >= 4 => &[0x0201, 0x0202, 0x0400],
        _ => &[0x0201, 0x0202],
    }
}

#[tauri::command]
pub async fn dock_tray_action(app: AppHandle, id: String, action: String) -> Result<(), String> {
    if should_close_flyout_on_tray_action(&action) {
        let handle = app.clone();
        crate::shell::run_on_main(&app, move || super::flyout::close_immediate(&handle)).await?;
    }
    crate::shell::off_ui(move || {
        let target = {
            let slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
            slot.get(&id).cloned()
        };
        let Some(target) = target else {
            crate::core::debug::note("debug", format!("tray {action} {id} → miss"));
            return Ok(());
        };
        let hwnd = HWND(target.hwnd as *mut std::ffi::c_void);
        let has_hwnd = target.hwnd != 0
            && (0x400..=0xFFFF).contains(&target.callback)
            && unsafe { IsWindow(Some(hwnd)).as_bool() };
        if !has_hwnd {
            unsafe {
                let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
            }
            let uia_ok = invoke_uia_tray_target(&target, &action);
            let fallback_ok = if !uia_ok && action != "right" {
                activate_tray_target_window(&target)
            } else {
                false
            };
            crate::core::debug::note(
                "debug",
                format!("tray {action} {id} → uia={uia_ok} fallback={fallback_ok}"),
            );
            return Ok(());
        }
        unsafe {
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let fg_ok = if should_foreground_before_tray_action(&action) {
                foreground_tray_window(hwnd)
            } else {
                false
            };
            if pid != 0 {
                let _ = AllowSetForegroundWindow(pid);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let msgs = tray_action_messages(&action, target.version);
            for &msg in msgs {
                let (wparam, lparam) =
                    tray_callback_params(target.uid, target.version, pt.x, pt.y, msg);
                if PostMessageW(Some(hwnd), target.callback, wparam, lparam).is_err() {
                    let _ = SendNotifyMessageW(hwnd, target.callback, wparam, lparam);
                }
            }
            crate::core::debug::note(
                "debug",
                format!(
                    "tray {action} {id} → hwnd=0x{:x} v={} fg={fg_ok} msgs={}",
                    target.hwnd,
                    target.version,
                    msgs.len()
                ),
            );
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn dock_tray_move(
    app: AppHandle,
    id: String,
    hidden: bool,
    target_index: Option<usize>,
) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::off_ui(move || {
        let target = {
            let slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
            slot.get(&id).cloned()
        };
        let Some(target) = target else {
            return Ok(());
        };
        let state = handle.state::<AppState>();
        let (prev_vis, prev_order) = {
            let prefs = guard(&state.prefs);
            (
                prefs.dock_tray_visibility.clone(),
                prefs.dock_tray_order.clone(),
            )
        };
        let (icons, targets) = list_tray(&prev_vis, &prev_order);
        let current: Vec<(String, String, bool)> = icons
            .into_iter()
            .map(|icon| {
                let key = targets
                    .get(&icon.id)
                    .map(|t| t.pref_key.clone())
                    .unwrap_or_else(|| icon.id.clone());
                (icon.id, key, icon.hidden)
            })
            .collect();
        let next_order =
            compute_tray_move_order(&current, &prev_order, &id, hidden, target_index);

        let snapshot = {
            let mut prefs = guard(&state.prefs);
            prefs
                .dock_tray_visibility
                .insert(target.pref_key.clone(), !hidden);
            prefs.dock_tray_order = next_order;
            prefs.clone()
        };
        window::write_prefs(&state.root, &snapshot)?;
        sync_registry_promotion(
            target.guid.as_deref(),
            target.exe_path.as_deref(),
            target.uid,
            !hidden,
        );
        invalidate_uia_cache();
        for label in [TOOLS_LABEL, FLYOUT_LABEL, "main"] {
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.emit("dock-tray-changed", ());
            }
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
pub fn dock_apps_dragging(active: bool) {
    APP_DRAGGING.store(active, Ordering::SeqCst);
}

#[tauri::command]
pub async fn dock_apps_reorder(
    app: AppHandle,
    key: String,
    target_index: usize,
) -> Result<(), String> {
    APP_DRAGGING.store(false, Ordering::SeqCst);
    let handle = app.clone();
    crate::shell::off_ui(move || {
        com_init();
        let state = handle.state::<AppState>();
        let (prev_saved, custom_pins, unpinned, group_apps) = {
            let prefs = guard(&state.prefs);
            (
                prefs.dock_app_order.clone(),
                prefs.dock_pinned_extra.clone(),
                prefs.dock_unpinned.clone(),
                prefs.dock.group_apps,
            )
        };
        let arranged = list_windows(&custom_pins, &unpinned, group_apps);
        let current_keys: Vec<String> = arranged
            .apps
            .iter()
            .map(|item| app_order_key(item).to_string())
            .collect();
        {
            let mut slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
            *slot = arranged.targets;
        }
        let next_saved = {
            let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
            reorder_app_order(&mut order, &prev_saved, &current_keys, &key, target_index)
        };
        if next_saved != prev_saved {
            let snapshot = {
                let mut prefs = guard(&state.prefs);
                prefs.dock_app_order = next_saved;
                prefs.clone()
            };
            window::write_prefs(&state.root, &snapshot)?;
        }
        for label in [APPS_LABEL, "main"] {
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.emit("dock-apps-changed", ());
            }
        }
        Ok(())
    })
    .await?
}

pub(crate) fn is_allowed_app_menu_action(action: &str) -> bool {
    matches!(
        action,
        "open"
            | "run_admin"
            | "open_location"
            | "pin"
            | "unpin"
            | "minimize"
            | "restore"
            | "maximize"
            | "close"
    )
}

fn live_target_hwnds(target: &AppTarget) -> Vec<HWND> {
    let mut out = Vec::new();
    for &raw in &target.hwnds {
        if raw != 0 {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            if unsafe { IsWindow(Some(hwnd)).as_bool() } && !out.contains(&hwnd) {
                out.push(hwnd);
            }
        }
    }
    if out.is_empty() {
        if let Some(raw) = target.hwnd {
            if raw != 0 {
                let hwnd = HWND(raw as *mut std::ffi::c_void);
                if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    out.push(hwnd);
                }
            }
        }
    }
    out
}

fn build_app_menu_info(target: &AppTarget) -> DockAppMenuInfo {
    let live_hwnds = live_target_hwnds(target);
    let primary_hwnd = target
        .hwnd
        .map(|raw| HWND(raw as *mut std::ffi::c_void))
        .filter(|hwnd| unsafe { IsWindow(Some(*hwnd)).as_bool() })
        .or_else(|| live_hwnds.first().copied());
    let running = !live_hwnds.is_empty();
    let minimized =
        running && live_hwnds.iter().all(|hwnd| unsafe { IsIconic(*hwnd).as_bool() });
    let maximized = primary_hwnd.is_some_and(|hwnd| unsafe { IsZoomed(hwnd).as_bool() });

    let exe_ok = target
        .exe_path
        .as_deref()
        .is_some_and(|p| !p.is_empty() && !is_frame_host(p) && Path::new(p).exists());
    let lnk_ok = target
        .lnk_path
        .as_deref()
        .is_some_and(|p| !p.is_empty() && Path::new(p).exists());

    DockAppMenuInfo {
        order_key: target.order_key.clone(),
        title: target.title.clone(),
        icon: target.icon.clone(),
        running,
        pinned: target.pinned,
        minimized,
        maximized,
        can_launch: lnk_ok || exe_ok,
        can_run_as_admin: lnk_ok || exe_ok,
        can_open_location: exe_ok || lnk_ok,
        can_pin: !target.pinned && exe_ok,
        window_count: live_hwnds.len(),
    }
}

fn refresh_app_targets_for(app: &AppHandle) {
    com_init();
    let (custom_pins, unpinned, group_apps) = {
        let state = app.state::<AppState>();
        let prefs = guard(&state.prefs);
        (
            prefs.dock_pinned_extra.clone(),
            prefs.dock_unpinned.clone(),
            prefs.dock.group_apps,
        )
    };
    let arranged = list_windows(&custom_pins, &unpinned, group_apps);
    let mut slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
    *slot = arranged.targets;
}

#[tauri::command]
pub async fn dock_app_menu_open(
    app: AppHandle,
    key: String,
    anchor_x: f64,
    anchor_y: f64,
) -> Result<bool, String> {
    let same_open = flyout::open_kind().as_deref() == Some("app-menu")
        && app_menu_slot()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .as_ref()
            .is_some_and(|info| info.order_key == key);
    if same_open {
        let handle = app.clone();
        crate::shell::run_on_main(&app, move || flyout::close(&handle)).await?;
        return Ok(false);
    }

    let handle = app.clone();
    let key_for_lookup = key.clone();
    let info = crate::shell::off_ui(move || {
        let mut target = {
            let slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
            slot.get(&key_for_lookup).cloned()
        };
        if target.is_none() {
            refresh_app_targets_for(&handle);
            let slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
            target = slot.get(&key_for_lookup).cloned();
        }
        Ok::<_, String>(target.map(|t| build_app_menu_info(&t)))
    })
    .await??;

    let Some(info) = info else {
        return Ok(false);
    };
    {
        let mut slot = app_menu_slot().lock().unwrap_or_else(|err| err.into_inner());
        *slot = Some(info);
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        flyout::open_anchored(&handle, "app-menu", 232.0, 220.0, APPS_LABEL, anchor_x, anchor_y);
    })
    .await?;
    Ok(true)
}

#[tauri::command]
pub fn dock_app_menu_info() -> Option<DockAppMenuInfo> {
    app_menu_slot()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

fn sync_saved_pin_order(order: &[String], prev_saved: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for k in order {
        if k.starts_with("pin:") && seen.insert(k.clone()) {
            out.push(k.clone());
        }
    }
    for k in prev_saved {
        if k.starts_with("pin:") && seen.insert(k.clone()) {
            out.push(k.clone());
        }
    }
    out
}

#[tauri::command]
pub async fn dock_app_menu_action(
    app: AppHandle,
    key: String,
    action: String,
) -> Result<(), String> {
    if !is_allowed_app_menu_action(&action) {
        return Err("Недопустимое действие".into());
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || flyout::close(&handle)).await?;

    let handle = app.clone();
    crate::shell::off_ui(move || {
        let target = {
            let slot = app_slot().lock().unwrap_or_else(|err| err.into_inner());
            slot.get(&key).cloned()
        };
        let Some(target) = target else {
            return Ok(());
        };

        let launch_target = || {
            target
                .lnk_path
                .as_deref()
                .filter(|p| !p.is_empty() && Path::new(p).exists())
                .or_else(|| {
                    target
                        .exe_path
                        .as_deref()
                        .filter(|p| !p.is_empty() && !is_frame_host(p) && Path::new(p).exists())
                })
                .map(str::to_string)
        };

        let emit_changed = || {
            for label in [APPS_LABEL, "main"] {
                if let Some(win) = handle.get_webview_window(label) {
                    let _ = win.emit("dock-apps-changed", ());
                }
            }
        };

        match action.as_str() {
            "open" | "run_admin" => {
                let path = launch_target().ok_or_else(|| "Путь запуска недоступен".to_string())?;
                unsafe {
                    let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
                }
                let verb = if action == "run_admin" { "runas" } else { "open" };
                shell_open_verb(verb, &path)?;
            }
            "open_location" => {
                let path = target
                    .exe_path
                    .as_deref()
                    .filter(|p| !p.is_empty() && !is_frame_host(p) && Path::new(p).exists())
                    .or_else(|| {
                        target
                            .lnk_path
                            .as_deref()
                            .filter(|p| !p.is_empty() && Path::new(p).exists())
                    })
                    .ok_or_else(|| "Расположение файла недоступно".to_string())?;
                std::process::Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{path}\""))
                    .spawn()
                    .map_err(|_| "Не удалось открыть Проводник".to_string())?;
            }
            "minimize" | "restore" | "maximize" | "close" => {
                let hwnds = live_target_hwnds(&target);
                if hwnds.is_empty() {
                    return Ok(());
                }
                let primary = target
                    .hwnd
                    .map(|raw| HWND(raw as *mut std::ffi::c_void))
                    .filter(|hwnd| unsafe { IsWindow(Some(*hwnd)).as_bool() })
                    .unwrap_or(hwnds[0]);
                unsafe {
                    match action.as_str() {
                        "minimize" => {
                            for hwnd in hwnds {
                                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                            }
                        }
                        "restore" => {
                            for &hwnd in &hwnds {
                                if hwnd != primary && IsIconic(hwnd).as_bool() {
                                    let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                                }
                            }
                            restore_and_focus_window(primary);
                        }
                        "maximize" => {
                            let _ = ShowWindowAsync(primary, SW_MAXIMIZE);
                            restore_and_focus_window(primary);
                        }
                        "close" => {
                            for hwnd in hwnds {
                                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            emit_changed();
                        }
                        _ => {}
                    }
                }
            }
            "pin" => {
                let exe_path = target
                    .exe_path
                    .as_deref()
                    .filter(|p| !p.is_empty() && !is_frame_host(p) && Path::new(p).exists())
                    .ok_or_else(|| "Это приложение нельзя закрепить".to_string())?
                    .to_string();

                let state = handle.state::<AppState>();
                let snapshot = {
                    let mut prefs = guard(&state.prefs);
                    let new_key = if let Some(win_pin_key) =
                        find_matching_windows_pin_key(&exe_path, &prefs.dock_unpinned)
                    {
                        prefs
                            .dock_unpinned
                            .retain(|k| !k.eq_ignore_ascii_case(&win_pin_key));
                        win_pin_key
                    } else {
                        let existing_ids: Vec<String> = prefs
                            .dock_pinned_extra
                            .iter()
                            .map(|cp| cp.id.clone())
                            .collect();
                        let id = make_custom_pin_id(&target.title, &exe_path, &existing_ids);
                        let new_key = pin_order_key(&id);
                        prefs.dock_pinned_extra.push(DockCustomPin {
                            id,
                            title: target.title.clone(),
                            path: exe_path,
                        });
                        new_key
                    };

                    let prev_saved = prefs.dock_app_order.clone();
                    let next_saved = {
                        let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
                        if let Some(pos) = order.iter().position(|item| item == &key) {
                            order[pos] = new_key.clone();
                        } else if !order.contains(&new_key) {
                            order.push(new_key);
                        }
                        sync_saved_pin_order(&order, &prev_saved)
                    };
                    prefs.dock_app_order = next_saved;
                    prefs.clone()
                };
                window::write_prefs(&state.root, &snapshot)?;
                emit_changed();
            }
            "unpin" => {
                let pin_key = target.order_key.clone();
                let state = handle.state::<AppState>();
                let snapshot = {
                    let mut prefs = guard(&state.prefs);
                    if target.custom_pin {
                        prefs
                            .dock_pinned_extra
                            .retain(|cp| !pin_order_key(&cp.id).eq_ignore_ascii_case(&pin_key));
                    } else if !prefs
                        .dock_unpinned
                        .iter()
                        .any(|k| k.eq_ignore_ascii_case(&pin_key))
                    {
                        prefs.dock_unpinned.push(pin_key.clone());
                    }
                    prefs
                        .dock_app_order
                        .retain(|k| !k.eq_ignore_ascii_case(&pin_key));
                    prefs.clone()
                };
                window::write_prefs(&state.root, &snapshot)?;

                let running_key = target.hwnd.and_then(|raw| {
                    let hwnd = HWND(raw as *mut std::ffi::c_void);
                    unsafe { IsWindow(Some(hwnd)).as_bool() }.then(|| hwnd_order_key(&hwnd_key(hwnd)))
                });
                {
                    let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
                    if let Some(pos) = order.iter().position(|k| k.eq_ignore_ascii_case(&pin_key)) {
                        if let Some(rk) = running_key {
                            order[pos] = rk;
                        } else {
                            order.remove(pos);
                        }
                    }
                }
                emit_changed();
            }
            _ => {}
        }

        Ok(())
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::{
        dock_launch_sync, is_allowed_app_menu_action, should_close_flyout_on_tray_action,
        should_foreground_before_tray_action, tray_action_messages, tray_callback_params,
        validate_custom_pin_launch, validate_pinned_launch, validate_pinned_launch_in,
    };
    use crate::core::models::DockCustomPin;

    #[test]
    fn app_menu_action_allowlist_accepts_known_and_rejects_unknown() {
        for action in [
            "open",
            "run_admin",
            "open_location",
            "pin",
            "unpin",
            "minimize",
            "restore",
            "maximize",
            "close",
        ] {
            assert!(is_allowed_app_menu_action(action), "{action}");
        }
        assert!(!is_allowed_app_menu_action("delete"));
        assert!(!is_allowed_app_menu_action("cmd"));
        assert!(!is_allowed_app_menu_action(""));
    }

    #[test]
    fn custom_pin_launch_only_allows_registered_paths() {
        let dir = std::env::temp_dir().join(format!("lumen-custom-pin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let allowed = dir.join("Allowed.exe");
        let other = dir.join("Other.exe");
        std::fs::write(&allowed, b"exe").unwrap();
        std::fs::write(&other, b"exe").unwrap();

        let pins = vec![DockCustomPin {
            id: "custom-allowed".into(),
            title: "Allowed".into(),
            path: allowed.to_string_lossy().into_owned(),
        }];

        assert!(validate_custom_pin_launch(&allowed.to_string_lossy(), &pins).is_ok());
        assert!(validate_custom_pin_launch(&other.to_string_lossy(), &pins).is_err());
        assert!(validate_custom_pin_launch("cmd.exe", &pins).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn right_click_tray_action_keeps_flyout_open() {
        assert!(!should_close_flyout_on_tray_action("right"));
        assert!(should_close_flyout_on_tray_action("left"));
        assert!(should_close_flyout_on_tray_action("double"));
    }

    #[test]
    fn tray_action_only_pre_foregrounds_right_click_and_avoids_duplicate_double_select() {
        assert!(should_foreground_before_tray_action("right"));
        assert!(!should_foreground_before_tray_action("left"));
        assert!(!should_foreground_before_tray_action("double"));

        assert_eq!(tray_action_messages("right", 0), &[0x0204, 0x0205]);
        assert_eq!(tray_action_messages("right", 3), &[0x0204, 0x0205, 0x007B]);
        assert_eq!(tray_action_messages("right", 4), &[0x0204, 0x0205, 0x007B]);
        assert_eq!(tray_action_messages("left", 0), &[0x0201, 0x0202]);
        assert_eq!(tray_action_messages("left", 4), &[0x0201, 0x0202, 0x0400]);
        assert_eq!(tray_action_messages("double", 0), &[0x0203, 0x0202]);
        assert_eq!(tray_action_messages("double", 4), &[0x0203, 0x0202]);
    }

    #[test]
    fn tray_callback_params_packs_legacy_and_v4_formats() {
        let (wp, lp) = tray_callback_params(42, 0, 100, 200, 0x0201);
        assert_eq!(wp.0, 42);
        assert_eq!(lp.0, 0x0201);

        let (wp4, lp4) = tray_callback_params(0x1234, 4, 0x0123, 0x0456, 0x0205);
        assert_eq!(wp4.0, (0x0456usize << 16) | 0x0123usize);
        assert_eq!(lp4.0, (0x1234isize << 16) | 0x0205isize);
    }

    #[test]
    fn dock_launch_rejects_arbitrary_paths_and_allows_pinned_lnk() {
        assert!(validate_pinned_launch("cmd.exe").is_err());
        assert!(validate_pinned_launch(r"C:\Windows\System32\cmd.exe").is_err());
        assert!(validate_pinned_launch("https://example.com").is_err());
        assert!(validate_pinned_launch(r"..\..\foo.lnk").is_err());
        assert!(validate_pinned_launch(r"\\server\share\foo.lnk").is_err());
        assert!(validate_pinned_launch("search-ms:").is_err());

        assert!(dock_launch_sync("cmd.exe".into(), &[]).is_err());
        assert!(dock_launch_sync("https://example.com".into(), &[]).is_err());
        assert!(dock_launch_sync(r"..\..\foo.lnk".into(), &[]).is_err());

        let dir = std::env::temp_dir().join(format!("lumen-dock-pin-{}", std::process::id()));
        let pinned = dir.join("TaskBar");
        let outside = dir.join("Outside");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&pinned).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let valid_lnk = pinned.join("App.lnk");
        let bad_ext = pinned.join("script.bat");
        let outside_lnk = outside.join("Escape.lnk");
        std::fs::write(&valid_lnk, b"lnk").unwrap();
        std::fs::write(&bad_ext, b"@echo off").unwrap();
        std::fs::write(&outside_lnk, b"lnk").unwrap();

        assert!(validate_pinned_launch_in(&valid_lnk.to_string_lossy(), &pinned).is_ok());
        assert!(validate_pinned_launch_in(&bad_ext.to_string_lossy(), &pinned).is_err());
        assert!(validate_pinned_launch_in(&outside_lnk.to_string_lossy(), &pinned).is_err());
        let traversal = format!(
            "{}\\..\\Outside\\Escape.lnk",
            pinned.to_string_lossy()
        );
        assert!(validate_pinned_launch_in(&traversal, &pinned).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
