use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, WINDOW_EX_STYLE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

use super::icons::{cached_icon, hosted_exe, is_frame_host, window_icon};
use super::pins::{arrange, ArrangeResult, OpenWindow};
use super::profiles::with_profile_badge;
use super::win32::{hwnd_key, process_path, window_rect};
use super::{AppTarget, DockApp};
use crate::core::models::DockCustomPin;

pub(crate) fn app_order_key(app: &DockApp) -> &str {
    if app.order_key.is_empty() {
        &app.hwnd
    } else {
        &app.order_key
    }
}

fn app_family_key(order_key: &str, targets: &HashMap<String, AppTarget>) -> Option<String> {
    let exe = targets
        .get(order_key)
        .and_then(|target| target.exe_path.as_deref())?
        .trim()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if exe.is_empty() || is_frame_host(&exe) {
        return None;
    }
    Some(exe)
}

fn sync_session_order(order: &mut Vec<String>, saved: &[String], live: &[String]) {
    sync_session_order_with_targets(order, saved, live, &HashMap::new());
}

fn sync_session_order_with_targets(
    order: &mut Vec<String>,
    saved: &[String],
    live: &[String],
    targets: &HashMap<String, AppTarget>,
) {
    let live_set: HashSet<&str> = live.iter().map(String::as_str).collect();
    let mut seen: HashSet<String> = HashSet::new();

    if order.is_empty() && !saved.is_empty() {
        for key in saved {
            if live_set.contains(key.as_str()) && seen.insert(key.clone()) {
                order.push(key.clone());
            }
        }
    } else {
        order.retain(|key| live_set.contains(key.as_str()) && seen.insert(key.clone()));
    }

    for key in live {
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(fam) = app_family_key(key, targets) {
            if let Some(pos) = order
                .iter()
                .rposition(|existing| app_family_key(existing, targets).as_deref() == Some(fam.as_str()))
            {
                order.insert(pos + 1, key.clone());
                continue;
            }
        }
        order.push(key.clone());
    }
}

#[cfg(test)]
pub(crate) fn apply_order(
    order: &mut Vec<String>,
    saved: &[String],
    apps: Vec<DockApp>,
) -> Vec<DockApp> {
    apply_order_with_targets(order, saved, apps, &HashMap::new())
}

pub(crate) fn apply_order_with_targets(
    order: &mut Vec<String>,
    saved: &[String],
    mut apps: Vec<DockApp>,
    targets: &HashMap<String, AppTarget>,
) -> Vec<DockApp> {
    let live: Vec<String> = apps
        .iter()
        .map(|app| app_order_key(app).to_string())
        .collect();
    sync_session_order_with_targets(order, saved, &live, targets);
    apps.sort_by_key(|app| {
        let key = app_order_key(app);
        order
            .iter()
            .position(|id| id == key)
            .unwrap_or(usize::MAX)
    });
    apps
}

pub(crate) fn reorder_app_order(
    session_order: &mut Vec<String>,
    saved_order: &[String],
    current_keys: &[String],
    moved_key: &str,
    target_index: usize,
) -> Vec<String> {
    sync_session_order(session_order, saved_order, current_keys);
    if let Some(from) = session_order.iter().position(|key| key == moved_key) {
        let item = session_order.remove(from);
        let at = target_index.min(session_order.len());
        session_order.insert(at, item);
    }

    let mut seen_pins = HashSet::new();
    let mut next_saved = Vec::new();
    for key in session_order.iter() {
        if key.starts_with("pin:") && seen_pins.insert(key.clone()) {
            next_saved.push(key.clone());
        }
    }
    for key in saved_order {
        if key.starts_with("pin:") && seen_pins.insert(key.clone()) {
            next_saved.push(key.clone());
        }
    }
    next_saved
}

fn window_seen_store() -> &'static Mutex<(u64, HashMap<String, u64>)> {
    static STORE: OnceLock<Mutex<(u64, HashMap<String, u64>)>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new((0, HashMap::new())))
}

fn assign_seen_orders(open: &mut [OpenWindow]) {
    let mut guard = window_seen_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    let (seq, map) = &mut *guard;
    let live: HashSet<String> = open.iter().map(|w| w.hwnd.clone()).collect();
    map.retain(|k, _| live.contains(k));
    for win in open.iter_mut() {
        let order = *map.entry(win.hwnd.clone()).or_insert_with(|| {
            *seq += 1;
            *seq
        });
        win.seen_order = order;
    }
}

fn active_root_hwnd(foreground: HWND) -> HWND {
    if foreground.0.is_null() {
        return foreground;
    }
    let owner = unsafe { GetAncestor(foreground, GA_ROOTOWNER) };
    if owner.0.is_null() {
        foreground
    } else {
        owner
    }
}

pub(crate) fn list_windows(
    custom_pins: &[DockCustomPin],
    unpinned: &[String],
    group_apps: bool,
) -> ArrangeResult {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_window),
            LPARAM(&mut found as *mut Vec<HWND> as isize),
        );
    }
    let foreground = unsafe { GetForegroundWindow() };
    let active_root = active_root_hwnd(foreground);
    let mine = std::process::id();
    let mut open = Vec::new();
    for hwnd in found {
        if open.len() >= 128 {
            break;
        }
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 || pid == mine || !is_task_window(hwnd) {
            continue;
        }
        let title = window_text(hwnd);
        if title.trim().is_empty() {
            continue;
        }
        let mut path = process_path(pid).unwrap_or_default();
        if is_frame_host(&path) {
            if let Some(hosted) = hosted_exe(hwnd, pid) {
                path = hosted;
            }
        }
        let key = if path.is_empty() || is_frame_host(&path) {
            format!("{pid}:{}", hwnd_key(hwnd))
        } else {
            path.clone()
        };
        let base = cached_icon(&key, || window_icon(hwnd, pid));
        let icon = with_profile_badge(&base, &title);
        open.push(OpenWindow {
            hwnd: hwnd_key(hwnd),
            title,
            icon,
            active: hwnd == foreground || hwnd == active_root,
            exe: path,
            seen_order: 0,
        });
    }
    assign_seen_orders(&mut open);
    arrange(open, custom_pins, unpinned, group_apps)
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if found.len() < 2048 && unsafe { IsWindowVisible(hwnd).as_bool() } {
        found.push(hwnd);
    }
    BOOL(1)
}

/// Как кнопка панели задач: видимое окно (включая свёрнутое на панель), не служебное.
/// Окна, скрытые в трей (`!visible`, даже если `iconic`), на панель попадать не должны.
pub(crate) fn task_window_flags(visible: bool, _iconic: bool, tool: bool, appwindow: bool) -> bool {
    visible && (!tool || appwindow)
}

pub(crate) fn is_taskbar_style(
    visible: bool,
    iconic: bool,
    tool: bool,
    appwindow: bool,
    noactivate: bool,
    owned: bool,
) -> bool {
    task_window_flags(visible, iconic, tool, appwindow) && (appwindow || (!noactivate && !owned))
}

pub(crate) fn is_task_window(hwnd: HWND) -> bool {
    unsafe {
        let iconic = IsIconic(hwnd).as_bool();
        let visible = IsWindowVisible(hwnd).as_bool();
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let owned = GetWindow(hwnd, GW_OWNER)
            .ok()
            .is_some_and(|owner| !owner.0.is_null());
        if !is_taskbar_style(
            visible,
            iconic,
            ex.contains(WS_EX_TOOLWINDOW),
            ex.contains(WS_EX_APPWINDOW),
            ex.contains(WS_EX_NOACTIVATE),
            owned,
        ) {
            return false;
        }
        // Чужой рабочий стол прячет окно. Свёрнутое приложение панели всё равно показывает.
        let mut cloaked = 0u32;
        if !iconic
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
            && cloaked != 0
        {
            return false;
        }
        if !iconic {
            let mut rect = RECT::default();
            if window_rect(hwnd, &mut rect).is_ok()
                && (rect.right <= rect.left || rect.bottom <= rect.top)
            {
                return false;
            }
        }
        !is_shell_class(&class_name(hwnd))
    }
}

pub(crate) fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Shell_InputSwitchTopLevelWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
            | "Dwm"
            | "Windows.UI.Core.CoreWindow"
    )
}

pub(crate) fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
            .trim()
            .to_string()
    }
}

pub(crate) fn class_name(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_order, is_shell_class, is_taskbar_style, reorder_app_order, task_window_flags};
    use crate::shell::dock::DockApp;

    fn app(hwnd: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: hwnd.into(),
            icon: String::new(),
            active: false,
            launch: String::new(),
            order_key: format!("hwnd:{hwnd}"),
            windows: Vec::new(),
        }
    }

    fn pinned_app(hwnd: &str, pin_id: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: pin_id.into(),
            icon: String::new(),
            active: false,
            launch: if hwnd.starts_with("pin:") {
                format!(r"C:\Apps\{pin_id}.lnk")
            } else {
                String::new()
            },
            order_key: format!("pin:{}", pin_id.to_ascii_lowercase()),
            windows: Vec::new(),
        }
    }

    #[test]
    fn window_order_stays_put_when_focus_changes() {
        let mut order = Vec::new();
        let first = apply_order(&mut order, &[], vec![app("a"), app("b")]);
        assert_eq!(first[0].hwnd, "a");
        let second = apply_order(&mut order, &[], vec![app("b"), app("a"), app("c")]);
        assert_eq!(
            second
                .iter()
                .map(|item| item.hwnd.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn saved_order_seeds_on_cold_start_and_keeps_pin_slot_across_launch() {
        let mut order = Vec::new();
        let saved = vec!["pin:browser".to_string(), "pin:explorer".to_string()];
        let initial = apply_order(
            &mut order,
            &saved,
            vec![
                pinned_app("pin:Explorer", "Explorer"),
                pinned_app("pin:Browser", "Browser"),
                app("0x100"),
            ],
        );
        let initial_keys: Vec<&str> = initial.iter().map(|a| a.order_key.as_str()).collect();
        assert_eq!(initial_keys, vec!["pin:browser", "pin:explorer", "hwnd:0x100"]);

        // Launch Browser: hwnd changes from "pin:Browser" to "0x200", order_key stays "pin:browser"
        let running = apply_order(
            &mut order,
            &saved,
            vec![
                pinned_app("pin:Explorer", "Explorer"),
                pinned_app("0x200", "Browser"),
                app("0x100"),
            ],
        );
        let running_hwnds: Vec<&str> = running.iter().map(|a| a.hwnd.as_str()).collect();
        assert_eq!(running_hwnds, vec!["0x200", "pin:Explorer", "0x100"]);
    }

    #[test]
    fn reorder_app_order_moves_pins_and_unpinned_windows_without_polluting_saved_order() {
        let mut session = Vec::new();
        let saved = vec![
            "pin:a".to_string(),
            "pin:b".to_string(),
            "pin:offline".to_string(),
        ];
        let current = vec![
            "pin:a".to_string(),
            "pin:b".to_string(),
            "hwnd:0x1".to_string(),
        ];

        // Move pin:a to index 1 (after pin:b); pin:offline must stay preserved in saved order
        let next_saved = reorder_app_order(&mut session, &saved, &current, "pin:a", 1);
        assert_eq!(session, vec!["pin:b", "pin:a", "hwnd:0x1"]);
        assert_eq!(next_saved, vec!["pin:b", "pin:a", "pin:offline"]);

        // Move unpinned hwnd:0x1 to index 0; session updates, saved keeps only pin: keys
        let next_saved_2 = reorder_app_order(&mut session, &next_saved, &current, "hwnd:0x1", 0);
        assert_eq!(session, vec!["hwnd:0x1", "pin:b", "pin:a"]);
        assert_eq!(next_saved_2, vec!["pin:b", "pin:a", "pin:offline"]);
    }

    #[test]
    fn minimized_app_stays_on_the_bar_and_hidden_or_tool_does_not() {
        assert!(task_window_flags(true, false, false, false));
        assert!(task_window_flags(true, true, false, false));
        assert!(!task_window_flags(false, true, false, false));
        assert!(task_window_flags(true, false, true, true));
        assert!(!task_window_flags(true, false, true, false));
        assert!(!task_window_flags(false, false, false, false));
    }

    #[test]
    fn taskbar_style_filters_tool_noactivate_and_owned_unless_appwindow() {
        assert!(is_taskbar_style(true, false, false, false, false, false));
        assert!(is_taskbar_style(true, true, false, false, false, false));
        assert!(!is_taskbar_style(false, true, false, false, false, false));
        assert!(!is_taskbar_style(false, false, false, false, false, false));
        assert!(!is_taskbar_style(true, false, true, false, false, false));
        assert!(!is_taskbar_style(true, false, false, false, true, false));
        assert!(!is_taskbar_style(true, false, false, false, false, true));
        assert!(is_taskbar_style(true, false, false, true, false, true));
        assert!(is_taskbar_style(true, false, true, true, false, false));
    }

    #[test]
    fn shell_class_filters_windows_11_system_overlays() {
        for cls in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow",
            "TopLevelWindowForOverflowXamlIsland",
            "Shell_InputSwitchTopLevelWindow",
            "MultitaskingViewFrame",
            "ForegroundStaging",
            "TaskListThumbnailWnd",
            "Dwm",
            "Windows.UI.Core.CoreWindow",
        ] {
            assert!(is_shell_class(cls), "{cls} should be filtered");
        }
        assert!(!is_shell_class("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(!is_shell_class("Qt672QWindowIcon"));
    }

    #[test]
    fn new_window_of_same_app_inserts_next_to_existing_sibling() {
        use std::collections::HashMap;
        use super::apply_order_with_targets;
        use crate::shell::dock::AppTarget;

        let make_target = |key: &str, exe: &str| {
            (
                key.to_string(),
                AppTarget {
                    order_key: key.to_string(),
                    hwnd: None,
                    hwnds: Vec::new(),
                    title: key.to_string(),
                    icon: String::new(),
                    exe_path: Some(exe.to_string()),
                    lnk_path: None,
                    pinned: key.starts_with("pin:"),
                    custom_pin: false,
                },
            )
        };

        let mut order = vec![
            "pin:yandex".to_string(),
            "pin:explorer".to_string(),
            "pin:cursor".to_string(),
        ];
        let mut targets = HashMap::new();
        targets.insert(
            "pin:yandex".to_string(),
            make_target("pin:yandex", r"C:\Yandex\browser.exe").1,
        );
        targets.insert(
            "pin:explorer".to_string(),
            make_target("pin:explorer", r"C:\Windows\explorer.exe").1,
        );
        targets.insert(
            "pin:cursor".to_string(),
            make_target("pin:cursor", r"C:\Cursor\Cursor.exe").1,
        );
        targets.insert(
            "hwnd:0x200".to_string(),
            make_target("hwnd:0x200", r"C:\Yandex\browser.exe").1,
        );

        let result = apply_order_with_targets(
            &mut order,
            &[],
            vec![
                pinned_app("0x100", "Yandex"),
                pinned_app("pin:Explorer", "Explorer"),
                pinned_app("pin:Cursor", "Cursor"),
                app("0x200"),
            ],
            &targets,
        );
        let keys: Vec<&str> = result.iter().map(|a| a.order_key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["pin:yandex", "hwnd:0x200", "pin:explorer", "pin:cursor"]
        );
    }
}
