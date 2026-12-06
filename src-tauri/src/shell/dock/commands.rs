use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
    IsIconic, IsWindow, PostMessageW, SendNotifyMessageW, SetForegroundWindow, ShowWindowAsync,
    SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE,
};

use super::layout::prefer_saved_height;
use super::pins::pinned_taskbar_dir;
use super::tray::{compute_tray_move_order, list_tray, sync_registry_promotion};
use super::win32::{
    claim_place_seq, com_init, current_lang, focus_window, foreground_covers, net_online,
    parse_hwnd, place_dock, remembered_logical, show_placed, slide_dock, system_accent,
    volume_state, win_key,
};
use super::windows::{apply_order, list_windows};
use super::{
    sync, tray_slot, DockLive, DockSnapshot, FLYOUT_LABEL, ORDER, REVEALED, SHOWN, TOOLS_LABEL,
};
use crate::core::models::{DockPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window;

#[tauri::command]
pub fn dock_boot(state: State<'_, AppState>) -> DockLive {
    let prefs = guard(&state.prefs);
    DockLive {
        taskbar_shown: prefs.taskbar_shown,
        dock: prefs.dock.clone(),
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
        if !claim_place_seq(&label, seq) {
            return remembered_logical(&label);
        }
        let state = handle.state::<AppState>();
        let prefs = guard(&state.prefs).dock.clone();
        let Some(window) = handle.get_webview_window(&label) else {
            return 0.0;
        };
        // Высоту берём из сохранённых настроек: замер окна часто ещё старый и откатывал ползунок.
        let height = prefer_saved_height(prefs.height, height);
        let Some(logical) = place_dock(&window, &prefs, width, height) else {
            return 0.0;
        };
        if SHOWN.load(Ordering::SeqCst) {
            show_placed(&handle, &window);
        }
        logical
    })
    .await
}

#[tauri::command]
pub async fn dock_reveal(app: AppHandle, open: bool, ms: u32) -> Result<(), String> {
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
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
            prefs.clone()
        };
        window::write_prefs(&state.root, &snapshot)?;
        Ok::<_, String>(snapshot)
    })
    .await??;
    let handle = app.clone();
    let snap_for_sync = snapshot.clone();
    crate::shell::run_on_main(&app, move || sync(&handle, &snap_for_sync)).await?;
    Ok(snapshot)
}

fn dock_snapshot_sync(visibility: HashMap<String, bool>, order: Vec<String>) -> DockSnapshot {
    com_init();
    let mut apps = list_windows();
    {
        let mut order = ORDER.lock().unwrap_or_else(|err| err.into_inner());
        *order = apps.iter().map(|app| app.hwnd.clone()).collect();
        apps = apply_order(&mut order, apps);
    }
    let (tray, targets) = list_tray(&visibility, &order);
    {
        let mut slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
        *slot = targets;
    }
    let (volume, muted) = volume_state();
    DockSnapshot {
        apps,
        tray,
        lang: current_lang(),
        online: net_online(),
        volume,
        muted,
        accent: system_accent(),
        fullscreen: foreground_covers(),
    }
}

#[tauri::command]
pub async fn dock_snapshot(state: State<'_, AppState>) -> Result<DockSnapshot, String> {
    let (visibility, order) = {
        let prefs = guard(&state.prefs);
        (
            prefs.dock_tray_visibility.clone(),
            prefs.dock_tray_order.clone(),
        )
    };
    crate::shell::off_ui(move || dock_snapshot_sync(visibility, order)).await
}

#[tauri::command]
pub async fn dock_activate(hwnd: String, minimize: bool) -> Result<(), String> {
    crate::shell::off_ui(move || {
        let hwnd = parse_hwnd(&hwnd).ok_or("Окно уже закрыто")?;
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err("Окно уже закрыто".into());
            }
            if minimize && GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                return Ok(());
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            focus_window(hwnd);
        }
        Ok(())
    })
    .await?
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

fn shell_open(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Ярлык не найден".into());
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let op: Vec<u16> = "open\0".encode_utf16().collect();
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

fn dock_launch_sync(path: String) -> Result<(), String> {
    let verified = validate_pinned_launch(&path)?;
    shell_open(&verified.to_string_lossy())
}

#[tauri::command]
pub async fn dock_launch(path: String) -> Result<(), String> {
    crate::shell::off_ui(move || dock_launch_sync(path)).await?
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
        .is_some_and(|state| !guard(&state.prefs).win_menu);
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
pub async fn dock_search() -> Result<(), String> {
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

#[tauri::command]
pub async fn dock_tray_action(app: AppHandle, id: String, action: String) -> Result<(), String> {
    if should_close_flyout_on_tray_action(&action) {
        let handle = app.clone();
        crate::shell::run_on_main(&app, move || super::flyout::close(&handle)).await?;
    }
    crate::shell::off_ui(move || {
        let target = {
            let slot = tray_slot().lock().unwrap_or_else(|err| err.into_inner());
            slot.get(&id).cloned()
        };
        let Some(target) = target else {
            return Ok(());
        };
        let hwnd = HWND(target.hwnd as *mut std::ffi::c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || !(0x400..=0xFFFF).contains(&target.callback) {
                return Ok(());
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 {
                let _ = AllowSetForegroundWindow(pid);
            }
            let _ = SetForegroundWindow(hwnd);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let send = |msg: u32| {
                let (wparam, lparam) =
                    tray_callback_params(target.uid, target.version, pt.x, pt.y, msg);
                let _ = SendNotifyMessageW(hwnd, target.callback, wparam, lparam);
            };
            match action.as_str() {
                "right" => {
                    send(0x0204);
                    send(0x0205);
                    send(0x007B);
                }
                "double" => {
                    send(0x0203);
                    send(0x0202);
                    if target.version >= 4 {
                        send(0x0400);
                    }
                }
                _ => {
                    send(0x0201);
                    send(0x0202);
                    if target.version >= 4 {
                        send(0x0400);
                    }
                }
            }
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
        for label in [TOOLS_LABEL, FLYOUT_LABEL, "main"] {
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.emit("dock-tray-changed", ());
            }
        }
        Ok(())
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::{
        dock_launch_sync, should_close_flyout_on_tray_action, tray_callback_params,
        validate_pinned_launch, validate_pinned_launch_in,
    };

    #[test]
    fn right_click_tray_action_keeps_flyout_open() {
        assert!(!should_close_flyout_on_tray_action("right"));
        assert!(should_close_flyout_on_tray_action("left"));
        assert!(should_close_flyout_on_tray_action("double"));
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

        assert!(dock_launch_sync("cmd.exe".into()).is_err());
        assert!(dock_launch_sync("https://example.com".into()).is_err());
        assert!(dock_launch_sync(r"..\..\foo.lnk".into()).is_err());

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
