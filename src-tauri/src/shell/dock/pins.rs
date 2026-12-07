//! Кнопки своего тулбара повторяют панель Windows, а не все верхние окна.
//! Закреплённые без окна остаются на месте.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
};
use windows::Win32::UI::Shell::{IShellLinkW, SHGetFileInfoW, SHFILEINFOW, SHGFI_DISPLAYNAME, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;

use super::icons::{cached_icon, expand_env_vars, file_icon_cached, icon_at, is_frame_host, shell_icon};
use super::win32::parse_hwnd;
use super::{AppTarget, DockApp};
use crate::core::models::DockCustomPin;

pub struct OpenWindow {
    pub hwnd: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
    pub exe: String,
}

pub(crate) fn pin_order_key(id: &str) -> String {
    format!("pin:{}", id.trim().to_ascii_lowercase())
}

pub(crate) fn hwnd_order_key(hwnd: &str) -> String {
    format!("hwnd:{}", hwnd.trim().to_ascii_lowercase())
}

impl OpenWindow {
    fn to_app(&self) -> DockApp {
        DockApp {
            hwnd: self.hwnd.clone(),
            title: self.title.clone(),
            icon: self.icon.clone(),
            active: self.active,
            launch: String::new(),
            order_key: hwnd_order_key(&self.hwnd),
        }
    }

    fn to_app_for_pin(&self, pin_id: &str) -> DockApp {
        DockApp {
            hwnd: self.hwnd.clone(),
            title: self.title.clone(),
            icon: self.icon.clone(),
            active: self.active,
            launch: String::new(),
            order_key: pin_order_key(pin_id),
        }
    }
}

pub struct TaskLabel {
    pub name: String,
    pub running: bool,
}

pub(crate) struct ArrangeResult {
    pub apps: Vec<DockApp>,
    pub targets: HashMap<String, AppTarget>,
}

pub(crate) fn make_custom_pin_id(title: &str, path: &str, existing: &[String]) -> String {
    let base_raw = stem_of(path);
    let source = if base_raw.is_empty() {
        title.to_ascii_lowercase()
    } else {
        base_raw
    };
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in source.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let base = if slug.is_empty() {
        "custom-app".to_string()
    } else {
        format!("custom-{slug}")
    };
    let taken: HashSet<String> = existing.iter().map(|s| s.to_ascii_lowercase()).collect();
    if !taken.contains(&base) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if !taken.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

pub(crate) fn friendly_app_title(title: &str, exe_path: &str) -> String {
    if !exe_path.trim().is_empty() && !is_frame_host(exe_path) {
        let path = Path::new(exe_path);
        if let Some(name) = display_name(path) {
            let trimmed = name
                .trim()
                .strip_suffix(".exe")
                .or_else(|| name.trim().strip_suffix(".EXE"))
                .unwrap_or(name.trim());
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .unwrap_or("");
        if !stem.is_empty() {
            return stem.to_string();
        }
    }
    title.trim().to_string()
}

pub(crate) fn find_matching_windows_pin_key(exe_path: &str, unpinned: &[String]) -> Option<String> {
    if exe_path.trim().is_empty() || unpinned.is_empty() {
        return None;
    }
    let unpinned_set: HashSet<String> = unpinned.iter().map(|s| s.to_ascii_lowercase()).collect();
    let pins = pinned_ordered(&[]);
    for pin in pins {
        let key = pin_order_key(&pin.id);
        if !unpinned_set.contains(&key) {
            continue;
        }
        if let Some(target) = pin.target.as_deref() {
            if paths_eq(target, exe_path) || stems_eq(target, exe_path) {
                return Some(key);
            }
        }
    }
    None
}

fn arrange_with_pins(
    open: Vec<OpenWindow>,
    mut pins: Vec<Pin>,
    blob: &[u8],
    buttons: Option<Vec<TaskLabel>>,
    custom_pins: &[DockCustomPin],
    unpinned: &[String],
) -> ArrangeResult {
    let open: Vec<OpenWindow> = open
        .into_iter()
        .filter(|window| !is_find_exe(&window.exe))
        .collect();
    let unpinned_set: HashSet<String> = unpinned.iter().map(|s| s.to_ascii_lowercase()).collect();
    pins.retain(|pin| !unpinned_set.contains(&pin_order_key(&pin.id)));

    let mut seen_pin_keys: HashSet<String> = pins.iter().map(|p| pin_order_key(&p.id)).collect();
    for (idx, cp) in custom_pins.iter().enumerate() {
        let p = Path::new(&cp.path);
        if !p.exists() {
            continue;
        }
        let key = pin_order_key(&cp.id);
        if !seen_pin_keys.insert(key) {
            continue;
        }
        let icon = pin_icon(p, &cp.title, Some(&cp.path), None);
        let mut names = names_of(&cp.title);
        let stem = stem_of(&cp.path);
        if !stem.is_empty() && !names.iter().any(|n| n == &stem) {
            names.push(stem);
        }
        pins.push(Pin {
            id: cp.id.clone(),
            path: cp.path.clone(),
            icon,
            title: cp.title.clone(),
            names,
            target: Some(cp.path.clone()),
            rank: Some(1_500_000 + idx),
            custom: true,
        });
    }

    let mut used = vec![false; open.len()];
    let mut rows: Vec<(usize, usize, DockApp)> = Vec::new();
    let mut targets: HashMap<String, AppTarget> = HashMap::new();

    for (index, pin) in pins.iter().enumerate() {
        let rank = pin.rank.unwrap_or(1_000_000 + index);
        let avoid = buttons.as_ref().map(|list| {
            list.iter()
                .filter(|button| !pin.matches(&button.name) && !is_find_name(&button.name))
                .map(|button| button.name.clone())
                .collect::<Vec<_>>()
        });
        let matched = take_best(
            &pin.names,
            pin.target.as_deref(),
            avoid.as_deref().unwrap_or(&[]),
            &open,
            &mut used,
        );
        let (app, target) = if let Some(slot) = matched {
            let win = &open[slot];
            let app = win.to_app_for_pin(&pin.id);
            let hwnd_usize = parse_hwnd(&win.hwnd).map(|h| h.0 as usize);
            let exe_path = (!win.exe.is_empty() && !is_frame_host(&win.exe))
                .then(|| win.exe.clone())
                .or_else(|| pin.target.clone())
                .or_else(|| pin.custom.then(|| pin.path.clone()));
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: hwnd_usize,
                title: pin.title.clone(),
                icon: app.icon.clone(),
                exe_path,
                lnk_path: (!pin.custom).then(|| pin.path.clone()),
                pinned: true,
                pin_id: Some(pin.id.clone()),
                custom_pin: pin.custom,
            };
            (app, target)
        } else {
            let app = pin.to_app();
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: None,
                title: pin.title.clone(),
                icon: app.icon.clone(),
                exe_path: pin
                    .target
                    .clone()
                    .or_else(|| pin.custom.then(|| pin.path.clone())),
                lnk_path: (!pin.custom).then(|| pin.path.clone()),
                pinned: true,
                pin_id: Some(pin.id.clone()),
                custom_pin: pin.custom,
            };
            (app, target)
        };
        targets.insert(target.order_key.clone(), target);
        rows.push((rank, index, app));
    }

    if let Some(buttons) = buttons {
        for (index, button) in buttons.into_iter().enumerate() {
            if is_find_name(&button.name) || pins.iter().any(|pin| pin.matches(&button.name)) {
                continue;
            }
            if !button.running && pin_rank(blob, &button.name).is_none() {
                continue;
            }
            let Some(slot) = take_best(&[button.name.clone()], None, &[], &open, &mut used) else {
                continue;
            };
            let win = &open[slot];
            let rank = pin_rank(blob, &button.name).unwrap_or(2_000_000 + index);
            let app = win.to_app();
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: parse_hwnd(&win.hwnd).map(|h| h.0 as usize),
                title: friendly_app_title(&win.title, &win.exe),
                icon: app.icon.clone(),
                exe_path: (!win.exe.is_empty()).then(|| win.exe.clone()),
                lnk_path: None,
                pinned: false,
                pin_id: None,
                custom_pin: false,
            };
            targets.insert(target.order_key.clone(), target);
            rows.push((rank, 1_000 + index, app));
        }
    } else {
        for (index, win) in open.iter().enumerate() {
            if used[index] {
                continue;
            }
            let app = win.to_app();
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: parse_hwnd(&win.hwnd).map(|h| h.0 as usize),
                title: friendly_app_title(&win.title, &win.exe),
                icon: app.icon.clone(),
                exe_path: (!win.exe.is_empty()).then(|| win.exe.clone()),
                lnk_path: None,
                pinned: false,
                pin_id: None,
                custom_pin: false,
            };
            targets.insert(target.order_key.clone(), target);
            rows.push((3_000_000 + index, index, app));
        }
    }
    rows.sort_by_key(|row| (row.0, row.1));
    ArrangeResult {
        apps: rows.into_iter().map(|row| row.2).collect(),
        targets,
    }
}

pub(crate) fn arrange(
    open: Vec<OpenWindow>,
    custom_pins: &[DockCustomPin],
    unpinned: &[String],
) -> ArrangeResult {
    let blob = taskband_favorites();
    let pins = pinned_ordered(&blob);
    let buttons = taskbar_buttons();
    arrange_with_pins(open, pins, &blob, buttons, custom_pins, unpinned)
}

fn take_best(
    names: &[String],
    target: Option<&str>,
    avoid: &[String],
    open: &[OpenWindow],
    used: &mut [bool],
) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (index, window) in open.iter().enumerate() {
        if used[index] {
            continue;
        }
        let score = bind_score(names, target, avoid, window);
        if score < 50 {
            continue;
        }
        if best.is_none_or(|current| score > current.0) {
            best = Some((score, index));
        }
    }
    let slot = best.map(|pair| pair.1)?;
    used[slot] = true;
    Some(slot)
}

fn bind_score(
    names: &[String],
    target: Option<&str>,
    avoid: &[String],
    window: &OpenWindow,
) -> i32 {
    let mut score = names
        .iter()
        .map(|name| match_score(name, &window.title, &window.exe))
        .max()
        .unwrap_or(0);
    if let Some(target) = target {
        if paths_eq(target, &window.exe) {
            score += 120;
        } else if stems_eq(target, &window.exe) {
            score += 70;
        }
    }
    if avoid
        .iter()
        .any(|label| match_score(label, &window.title, &window.exe) >= 100)
    {
        score -= 80;
    }
    score
}

fn paths_eq(left: &str, right: &str) -> bool {
    !left.is_empty() && left.eq_ignore_ascii_case(right)
}

fn stems_eq(left: &str, right: &str) -> bool {
    let left = stem_of(left);
    let right = stem_of(right);
    left.len() >= 4 && left == right
}

fn stem_of(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_lowercase()
}

pub fn is_find_name(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "поиск" | "search" | "find" | "найти" | "type here to search" | "введите здесь текст для поиска"
    )
}

fn is_find_exe(path: &str) -> bool {
    let path = path.to_lowercase();
    path.contains("searchhost") || path.contains("searchapp") || path.contains("searchui")
}

pub fn parse_task_button(raw: &str) -> TaskLabel {
    let raw = raw.trim();
    let running = raw.contains("запущен") || raw.to_lowercase().contains("running window");
    let mut name = raw.to_string();
    for prefix in ["Приложение ", "Application "] {
        if let Some(rest) = name.strip_prefix(prefix) {
            name = rest.to_string();
        }
    }
    for sep in [" —", " –", " - "] {
        if let Some(idx) = name.find(sep) {
            let tail = &name[idx..];
            let tail_l = tail.to_lowercase();
            if tail.contains("запущ")
                || tail.contains("закреп")
                || tail_l.contains("running")
                || tail_l.contains("pinned")
            {
                name = name[..idx].trim().to_string();
                break;
            }
        }
    }
    for suffix in [" закреплено", " pinned"] {
        if let Some(rest) = name.strip_suffix(suffix) {
            name = rest.trim().to_string();
        }
    }
    TaskLabel { name, running }
}

pub fn profile_token(title: &str) -> Option<String> {
    let lower = title.to_lowercase();
    let marker = ["профиль ", "profile "]
        .into_iter()
        .find_map(|item| lower.find(item).map(|idx| (idx, item.len())))?;
    let rest = title[marker.0 + marker.1..].trim();
    let end = rest.find(['—', '–', '-', ',']).unwrap_or(rest.len());
    let name = rest[..end]
        .trim()
        .trim_matches(|ch: char| ch == '"' || ch == '«' || ch == '»');
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

pub fn match_score(label: &str, title: &str, exe: &str) -> i32 {
    let label_l = label.to_lowercase();
    let title_l = title.to_lowercase();
    let stem = exe
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    let stem = stem.trim_end_matches(".exe").to_string();
    let mut score = 0;
    if !stem.is_empty() && stem.len() >= 4 && label_l.contains(&stem) {
        score += 50;
    }
    if shell_name(&label_l) && stem == "explorer" {
        score += 80;
    }
    if let Some(token) = profile_token(title) {
        if label_l.contains(&token.to_lowercase()) {
            score += 100;
        }
    }
    if !label_l.is_empty() && title_l.contains(&label_l) {
        score += 40;
    }
    if label_l.contains("yandex") && exe.to_lowercase().contains("yandex") {
        score += 20;
    }
    score
}

fn shell_name(label: &str) -> bool {
    matches!(label, "проводник" | "file explorer" | "explorer")
}

fn same_app(button: &str, candidate: &str) -> bool {
    let left = names_of(button);
    let right = names_of(candidate);
    left.iter()
        .any(|item| right.iter().any(|other| item == other))
}

fn names_of(name: &str) -> Vec<String> {
    let name = name.to_lowercase();
    let mut out = vec![name.clone()];
    if shell_name(&name) {
        out.extend([
            "проводник".into(),
            "file explorer".into(),
            "explorer".into(),
        ]);
    }
    out
}

struct Pin {
    id: String,
    path: String,
    icon: String,
    title: String,
    names: Vec<String>,
    target: Option<String>,
    rank: Option<usize>,
    custom: bool,
}

impl Pin {
    fn matches(&self, button: &str) -> bool {
        self.names.iter().any(|name| same_app(button, name))
    }

    fn to_app(&self) -> DockApp {
        DockApp {
            hwnd: format!("pin:{}", self.id),
            title: self.title.clone(),
            icon: self.icon.clone(),
            active: false,
            launch: self.path.clone(),
            order_key: pin_order_key(&self.id),
        }
    }
}

pub(crate) fn pinned_taskbar_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    if appdata.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Internet Explorer")
            .join("Quick Launch")
            .join("User Pinned")
            .join("TaskBar"),
    )
}

/// Закреплённые ярлыки панели Windows. Порядок — как в реестре Taskband, не как в папке.
fn pinned_ordered(blob: &[u8]) -> Vec<Pin> {
    let Some(dir) = pinned_taskbar_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut pins = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("lnk") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let display = display_name(&path).unwrap_or_else(|| id.to_string());
        let (target, icon_loc) = link_info(&path);
        let icon = pin_icon(&path, &display, target.as_deref(), icon_loc.as_ref());
        let names = {
            let mut names = names_of(&display);
            names.extend(names_of(id));
            names
        };
        let rank = pin_rank(blob, &display).or_else(|| pin_rank(blob, id));
        pins.push(Pin {
            title: display,
            names,
            id: id.to_string(),
            path: path.to_string_lossy().into_owned(),
            icon,
            target,
            rank,
            custom: false,
        });
    }
    pins.sort_by(|left, right| {
        left.rank
            .unwrap_or(usize::MAX)
            .cmp(&right.rank.unwrap_or(usize::MAX))
            .then(left.id.cmp(&right.id))
    });
    pins
}

/// Первое вхождение имени в бинарном списке закреплений Windows. Меньше — левее на панели.
pub fn pin_rank(blob: &[u8], name: &str) -> Option<usize> {
    let name = name.trim();
    if name.chars().count() < 3 {
        return None;
    }
    let needle: Vec<u8> = name
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    if needle.len() < 6 || blob.len() < needle.len() {
        return None;
    }
    blob.windows(needle.len())
        .position(|window| window == needle.as_slice())
}

fn taskband_favorites() -> Vec<u8> {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband"),
            Some(0),
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return Vec::new();
        }
        let mut size = 0u32;
        let _ = RegQueryValueExW(
            key,
            windows::core::w!("Favorites"),
            None,
            None,
            None,
            Some(&mut size),
        );
        let mut buf = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            windows::core::w!("Favorites"),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if status.is_err() {
            return Vec::new();
        }
        buf.truncate(size as usize);
        buf
    }
}

fn is_lnk_path(path: &str) -> bool {
    path.trim().to_ascii_lowercase().ends_with(".lnk")
}

fn pin_icon(
    path: &Path,
    display: &str,
    target: Option<&str>,
    icon_loc: Option<&(String, i32)>,
) -> String {
    let key = format!("pin-icon:{}", path.to_string_lossy());
    cached_icon(&key, || {
        if let Some((raw_path, index)) = icon_loc {
            let expanded = expand_env_vars(raw_path);
            let trimmed = expanded.trim();
            if !trimmed.is_empty() && !is_lnk_path(trimmed) && Path::new(trimmed).exists() {
                if let Some(png) = icon_at(trimmed, *index) {
                    return png;
                }
            }
        }
        if let Some(target_path) = target {
            let expanded = expand_env_vars(target_path);
            let trimmed = expanded.trim();
            if !trimmed.is_empty() && !is_lnk_path(trimmed) && Path::new(trimmed).exists() {
                if let Some(png) = file_icon_cached(trimmed) {
                    return png;
                }
            }
        }
        if shell_name(&display.to_lowercase()) {
            let explorer = expand_env_vars(r"%SystemRoot%\explorer.exe");
            if Path::new(&explorer).exists() {
                if let Some(png) = icon_at(&explorer, 0) {
                    return png;
                }
            }
        }
        shell_icon(&path.to_string_lossy()).unwrap_or_default()
    })
}

fn link_info(path: &Path) -> (Option<String>, Option<(String, i32)>) {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_ALL) else {
            return (None, None);
        };
        let Ok(file) = link.cast::<IPersistFile>() else {
            return (None, None);
        };
        if file
            .Load(windows::core::PCWSTR(wide.as_ptr()), STGM_READ)
            .is_err()
        {
            return (None, None);
        }
        let mut target_buf = [0u16; 1024];
        let target = link
            .GetPath(&mut target_buf, std::ptr::null_mut(), 0)
            .ok()
            .and_then(|_| {
                let end = target_buf
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(target_buf.len());
                let text = String::from_utf16_lossy(&target_buf[..end])
                    .trim()
                    .to_string();
                (!text.is_empty()).then_some(text)
            });
        let mut icon_buf = [0u16; 1024];
        let mut icon_index = 0i32;
        let icon_loc = link
            .GetIconLocation(&mut icon_buf, &mut icon_index)
            .ok()
            .and_then(|_| {
                let end = icon_buf
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(icon_buf.len());
                let text = String::from_utf16_lossy(&icon_buf[..end])
                    .trim()
                    .to_string();
                (!text.is_empty()).then_some((text, icon_index))
            });
        (target, icon_loc)
    }
}

fn display_name(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        );
        if got == 0 {
            return None;
        }
        let end = info
            .szDisplayName
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(info.szDisplayName.len());
        let name = String::from_utf16_lossy(&info.szDisplayName[..end])
            .trim()
            .to_string();
        (!name.is_empty()).then_some(name)
    }
}

/// Сырое дерево: кнопки XAML-панели не видны в обычном обходе.
fn taskbar_buttons() -> Option<Vec<TaskLabel>> {
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        let tray = crate::shell::taskbar::find_real_shell_tray_wnd()?;
        let walker = uia.RawViewWalker().ok()?;
        let mut buttons = Vec::new();
        if let Ok(root) = uia.ElementFromHandle(tray) {
            collect_buttons(&walker, &root, 0, &mut buttons);
        }
        if buttons.is_empty() {
            if let Ok(host) = FindWindowExW(
                Some(tray),
                None,
                windows::core::w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                None,
            ) {
                if let Ok(root) = uia.ElementFromHandle(host) {
                    collect_buttons(&walker, &root, 0, &mut buttons);
                }
            }
        }
        (!buttons.is_empty()).then_some(buttons)
    }
}

fn collect_buttons(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    depth: u32,
    buttons: &mut Vec<TaskLabel>,
) {
    if depth > 8 || buttons.len() >= 32 {
        return;
    }
    unsafe {
        let mut child = walker.GetFirstChildElement(element).ok();
        let mut seen = 0u32;
        while let Some(node) = child {
            seen += 1;
            if seen > 80 {
                break;
            }
            let class = node
                .CurrentClassName()
                .map(|value| value.to_string())
                .unwrap_or_default();
            if class == "Taskbar.TaskListButtonAutomationPeer" {
                if let Ok(name) = node.CurrentName() {
                    let text = name.to_string();
                    if !text.trim().is_empty() {
                        buttons.push(parse_task_button(&text));
                    }
                }
            } else {
                collect_buttons(walker, &node, depth + 1, buttons);
            }
            child = walker.GetNextSiblingElement(&node).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_find_name, match_score, parse_task_button, pin_rank, profile_token, same_app};

    #[test]
    fn taskbar_caption_keeps_the_app_name() {
        let alice = parse_task_button(
            "Приложение Yandex with voice assistant Alice —1 запущенное окно закреплено",
        );
        assert_eq!(alice.name, "Yandex with voice assistant Alice");
        assert!(alice.running);
        let explorer = parse_task_button("Приложение Проводник закреплено");
        assert_eq!(explorer.name, "Проводник");
        assert!(!explorer.running);
        let mut blob = Vec::new();
        for name in ["Yandex", "File Explorer", "Obsidian"] {
            blob.extend_from_slice(&[0, 0, 0, 0]);
            blob.extend(name.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
        }
        let mut ranked = ["Obsidian", "Yandex", "File Explorer", "Новая папка"];
        ranked.sort_by_key(|name| pin_rank(&blob, name).unwrap_or(usize::MAX));
        assert_eq!(
            ranked,
            ["Yandex", "File Explorer", "Obsidian", "Новая папка"]
        );
        assert!(is_find_name(&parse_task_button("Поиск").name));
        assert!(is_find_name("Search"));
        assert!(!is_find_name("Yandex"));
        let user = parse_task_button("Пользователь - Yandex —1 запущенное окно");
        assert_eq!(user.name, "Пользователь - Yandex");
        assert!(user.running);
    }

    #[test]
    fn profile_name_comes_from_the_window_title() {
        assert_eq!(
            profile_token("Usage · Grok Dashboard, профиль Пользователь — Яндекс Браузер")
                .as_deref(),
            Some("Пользователь")
        );
        assert_eq!(
            profile_token("YouTube, группа 🏠, профиль МК — Яндекс Браузер").as_deref(),
            Some("МК")
        );
        assert!(profile_token("Telegram").is_none());
    }

    #[test]
    fn running_buttons_prefer_the_matching_window() {
        let user = match_score(
            "Пользователь - Yandex",
            "Usage, профиль Пользователь — Яндекс Браузер",
            r"C:\Yandex\YandexBrowser\Application\browser.exe",
        );
        let other = match_score(
            "Пользователь - Yandex",
            "YouTube, профиль МК — Яндекс Браузер",
            r"C:\Yandex\YandexBrowser\Application\browser.exe",
        );
        assert!(user > other);
        assert!(
            match_score("Проводник", "Этот компьютер", r"C:\Windows\explorer.exe") >= 80
        );
        assert!(same_app("Проводник", "File Explorer"));
        assert!(match_score("Cursor", "Grok Build Agents", r"C:\cursor\Cursor.exe") >= 50);
    }

    #[test]
    fn custom_pin_id_slugifies_and_deduplicates() {
        let id1 = super::make_custom_pin_id("Telegram Desktop", r"C:\Apps\Telegram.exe", &[]);
        assert_eq!(id1, "custom-telegram");

        let id2 = super::make_custom_pin_id(
            "Telegram Desktop",
            r"C:\Apps\Telegram.exe",
            &["custom-telegram".into()],
        );
        assert_eq!(id2, "custom-telegram-2");

        let id3 = super::make_custom_pin_id("App", "", &[]);
        assert_eq!(id3, "custom-app");
    }

    #[test]
    fn arrange_filters_unpinned_windows_pins_and_includes_existing_custom_pins() {
        let dir = std::env::temp_dir().join(format!("lumen-pins-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let custom_exe = dir.join("MyTool.exe");
        std::fs::write(&custom_exe, b"mz").unwrap();
        let missing_exe = dir.join("Missing.exe");

        let win_pins = vec![
            super::Pin {
                id: "Browser".into(),
                path: r"C:\Fake\Browser.lnk".into(),
                icon: String::new(),
                title: "Browser".into(),
                names: vec!["browser".into()],
                target: Some(r"C:\Fake\browser.exe".into()),
                rank: Some(0),
                custom: false,
            },
            super::Pin {
                id: "HiddenWinPin".into(),
                path: r"C:\Fake\Hidden.lnk".into(),
                icon: String::new(),
                title: "Hidden".into(),
                names: vec!["hidden".into()],
                target: Some(r"C:\Fake\hidden.exe".into()),
                rank: Some(4),
                custom: false,
            },
        ];

        let custom_pins = vec![
            super::DockCustomPin {
                id: "custom-mytool".into(),
                title: "MyTool".into(),
                path: custom_exe.to_string_lossy().into_owned(),
            },
            super::DockCustomPin {
                id: "custom-missing".into(),
                title: "Missing".into(),
                path: missing_exe.to_string_lossy().into_owned(),
            },
        ];

        let unpinned = vec!["pin:hiddenwinpin".to_string()];
        let res = super::arrange_with_pins(vec![], win_pins, &[], None, &custom_pins, &unpinned);

        let keys: Vec<&str> = res.apps.iter().map(|a| a.order_key.as_str()).collect();
        assert_eq!(keys, vec!["pin:browser", "pin:custom-mytool"]);
        assert!(res.targets.contains_key("pin:browser"));
        assert!(res.targets["pin:custom-mytool"].custom_pin);
        assert!(!res.targets["pin:browser"].custom_pin);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
