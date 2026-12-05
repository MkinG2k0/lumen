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
use super::pins::{arrange, OpenWindow};
use super::profiles::with_profile_badge;
use super::win32::{hwnd_key, process_path};
use super::DockApp;

pub(crate) fn apply_order(order: &mut Vec<String>, mut apps: Vec<DockApp>) -> Vec<DockApp> {
    let live: Vec<String> = apps.iter().map(|app| app.hwnd.clone()).collect();
    order.retain(|id| live.iter().any(|item| item == id));
    for id in &live {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    apps.sort_by_key(|app| {
        order
            .iter()
            .position(|id| id == &app.hwnd)
            .unwrap_or(usize::MAX)
    });
    apps
}

pub(crate) fn list_windows() -> Vec<DockApp> {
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
    arrange(open)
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
    use super::{apply_order, task_window_flags};
    use crate::shell::dock::DockApp;

    fn app(hwnd: &str) -> DockApp {
        DockApp {
            hwnd: hwnd.into(),
            title: hwnd.into(),
            icon: String::new(),
            active: false,
            launch: String::new(),
        }
    }

    #[test]
    fn window_order_stays_put_when_focus_changes() {
        let mut order = Vec::new();
        let first = apply_order(&mut order, vec![app("a"), app("b")]);
        assert_eq!(first[0].hwnd, "a");
        let second = apply_order(&mut order, vec![app("b"), app("a"), app("c")]);
        assert_eq!(
            second
                .iter()
                .map(|item| item.hwnd.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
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
