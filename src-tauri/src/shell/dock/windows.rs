use std::collections::HashSet;

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetLastActivePopup, GetWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, WINDOW_EX_STYLE, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW,
};

use super::icons::{cached_icon, is_frame_host, window_icon};
use super::pins::{arrange, ArrangeResult, OpenWindow};
use super::profiles::with_profile_badge;
use super::win32::{hwnd_key, process_path};
use super::DockApp;
use crate::core::models::DockCustomPin;

pub(crate) fn app_order_key(app: &DockApp) -> &str {
    if app.order_key.is_empty() {
        &app.hwnd
    } else {
        &app.order_key
    }
}

fn sync_session_order(order: &mut Vec<String>, saved: &[String], live: &[String]) {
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
        if seen.insert(key.clone()) {
            order.push(key.clone());
        }
    }
}

pub(crate) fn apply_order(
    order: &mut Vec<String>,
    saved: &[String],
    mut apps: Vec<DockApp>,
) -> Vec<DockApp> {
    let live: Vec<String> = apps
        .iter()
        .map(|app| app_order_key(app).to_string())
        .collect();
    sync_session_order(order, saved, &live);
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

pub(crate) fn list_windows(custom_pins: &[DockCustomPin], unpinned: &[String]) -> ArrangeResult {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_window),
            LPARAM(&mut found as *mut Vec<HWND> as isize),
        );
    }
    let foreground = unsafe { GetForegroundWindow() };
    let mine = std::process::id();
    let mut open = Vec::new();
    for hwnd in found {
        if open.len() >= 64 {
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
        let path = process_path(pid).unwrap_or_default();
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
            active: hwnd == foreground,
            exe: path,
        });
    }
    arrange(open, custom_pins, unpinned)
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if found.len() < 512 {
        found.push(hwnd);
    }
    BOOL(1)
}

/// Как кнопка панели задач: видимое или свёрнутое окно, не служебное.
pub(crate) fn task_window_flags(visible: bool, iconic: bool, tool: bool, appwindow: bool) -> bool {
    (visible || iconic) && (!tool || appwindow)
}

pub(crate) fn is_task_window(hwnd: HWND) -> bool {
    unsafe {
        let iconic = IsIconic(hwnd).as_bool();
        let visible = IsWindowVisible(hwnd).as_bool();
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if !task_window_flags(
            visible,
            iconic,
            ex.contains(WS_EX_TOOLWINDOW),
            ex.contains(WS_EX_APPWINDOW),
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
        // Панель задач не показывает чужое окно: у ClickMate есть владелец.
        let owned = GetWindow(hwnd, GW_OWNER)
            .ok()
            .is_some_and(|owner| !owner.0.is_null());
        if owned && !ex.contains(WS_EX_APPWINDOW) {
            return false;
        }
        if !is_listed_root(hwnd) {
            return false;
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
            | "Dwm"
    )
}

/// Корень, который Alt+Tab и панель задач считают одним окном.
pub(crate) fn is_listed_root(hwnd: HWND) -> bool {
    unsafe {
        let mut walk = GetAncestor(hwnd, GA_ROOTOWNER);
        if walk.0.is_null() {
            walk = hwnd;
        }
        for _ in 0..8 {
            let popup = GetLastActivePopup(walk);
            if popup.0.is_null() || popup == walk {
                break;
            }
            if IsWindowVisible(popup).as_bool() {
                walk = popup;
                break;
            }
            walk = popup;
        }
        walk == hwnd
    }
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
    use super::{apply_order, reorder_app_order, task_window_flags};
    use crate::shell::dock::DockApp;

    fn app(hwnd: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: hwnd.into(),
            icon: String::new(),
            active: false,
            launch: String::new(),
            order_key: format!("hwnd:{hwnd}"),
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
    fn minimized_app_stays_on_the_bar_and_a_tool_does_not() {
        assert!(task_window_flags(true, false, false, false));
        assert!(task_window_flags(false, true, false, false));
        assert!(task_window_flags(true, false, true, true));
        assert!(!task_window_flags(true, false, true, false));
        assert!(!task_window_flags(false, false, false, false));
    }
}
