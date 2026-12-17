//! Кнопки своего тулбара повторяют панель Windows, а не все верхние окна.
//! Закреплённые без окна остаются на месте.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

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
use super::{AppTarget, DockApp, DockAppWindow};
use crate::core::models::DockCustomPin;

pub struct OpenWindow {
    pub hwnd: String,
    pub title: String,
    pub icon: String,
    pub active: bool,
    pub exe: String,
    pub seen_order: u64,
}

pub(crate) fn pin_order_key(id: &str) -> String {
    format!("pin:{}", id.trim().to_ascii_lowercase())
}

pub(crate) fn hwnd_order_key(hwnd: &str) -> String {
    format!("hwnd:{}", hwnd.trim().to_ascii_lowercase())
}

pub(crate) fn app_group_key(win: &OpenWindow) -> String {
    let exe = win.exe.trim().replace('/', "\\").to_ascii_lowercase();
    if exe.is_empty() || is_frame_host(&exe) {
        return format!("hwnd:{}", win.hwnd.trim().to_ascii_lowercase());
    }
    if let Some(profile) = profile_token(&win.title) {
        return format!("exe:{exe}#profile:{}", profile.to_lowercase());
    }
    format!("exe:{exe}")
}

pub(crate) fn group_order_key(group_key: &str) -> String {
    if group_key.starts_with("hwnd:") {
        group_key.to_string()
    } else {
        format!("group:{group_key}")
    }
}

fn collect_same_group(seed: usize, open: &[OpenWindow], used: &mut [bool]) -> Vec<usize> {
    used[seed] = true;
    let mut group = vec![seed];
    let key = app_group_key(&open[seed]);
    for (idx, win) in open.iter().enumerate() {
        if !used[idx] && app_group_key(win) == key {
            used[idx] = true;
            group.push(idx);
        }
    }
    group
}

fn build_grouped_app(
    group_indices: &[usize],
    open: &[OpenWindow],
    pin_id: Option<&str>,
    group_apps: bool,
) -> (DockApp, Vec<usize>, usize) {
    let mut sorted = group_indices.to_vec();
    sorted.sort_by(|&a, &b| {
        open[a]
            .seen_order
            .cmp(&open[b].seen_order)
            .then_with(|| open[a].hwnd.cmp(&open[b].hwnd))
    });
    let rep_idx = sorted
        .iter()
        .copied()
        .find(|&idx| open[idx].active)
        .unwrap_or(sorted[0]);
    let rep = &open[rep_idx];
    let active = sorted.iter().any(|&idx| open[idx].active);
    let order_key = if let Some(pid) = pin_id {
        pin_order_key(pid)
    } else if group_apps {
        group_order_key(&app_group_key(rep))
    } else {
        hwnd_order_key(&rep.hwnd)
    };
    let windows: Vec<DockAppWindow> = sorted
        .iter()
        .map(|&idx| DockAppWindow {
            hwnd: open[idx].hwnd.clone(),
            title: open[idx].title.clone(),
            active: open[idx].active,
        })
        .collect();
    let hwnds: Vec<usize> = sorted
        .iter()
        .filter_map(|&idx| parse_hwnd(&open[idx].hwnd).map(|h| h.0 as usize))
        .collect();
    (
        DockApp {
            hwnd: rep.hwnd.clone(),
            title: rep.title.clone(),
            icon: rep.icon.clone(),
            active,
            launch: String::new(),
            order_key,
            windows,
        },
        hwnds,
        rep_idx,
    )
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

fn pin_bindings_store() -> &'static Mutex<HashMap<String, String>> {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(test)]
fn arrange_with_pins(
    open: Vec<OpenWindow>,
    pins: Vec<Pin>,
    blob: &[u8],
    buttons: Option<Vec<TaskLabel>>,
    custom_pins: &[DockCustomPin],
    unpinned: &[String],
    group_apps: bool,
) -> ArrangeResult {
    let mut bindings = HashMap::new();
    arrange_with_pins_and_bindings(
        open,
        pins,
        blob,
        buttons,
        custom_pins,
        unpinned,
        group_apps,
        &mut bindings,
    )
}

#[allow(clippy::too_many_arguments)]
fn arrange_with_pins_and_bindings(
    open: Vec<OpenWindow>,
    mut pins: Vec<Pin>,
    blob: &[u8],
    buttons: Option<Vec<TaskLabel>>,
    custom_pins: &[DockCustomPin],
    unpinned: &[String],
    group_apps: bool,
    pin_bindings: &mut HashMap<String, String>,
) -> ArrangeResult {
    let mut open: Vec<OpenWindow> = open
        .into_iter()
        .filter(|window| !is_find_exe(&window.exe))
        .collect();
    open.sort_by(|a, b| {
        a.seen_order
            .cmp(&b.seen_order)
            .then_with(|| a.hwnd.cmp(&b.hwnd))
    });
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

    pin_bindings.retain(|k, _| seen_pin_keys.contains(k));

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
        let pin_key = pin_order_key(&pin.id);
        let bound_slot = pin_bindings.get(&pin_key).and_then(|bound_hwnd| {
            open.iter().enumerate().find_map(|(idx, window)| {
                if !used[idx]
                    && window.hwnd == *bound_hwnd
                    && bind_score(
                        &pin.names,
                        pin.target.as_deref(),
                        avoid.as_deref().unwrap_or(&[]),
                        window,
                    ) >= 50
                {
                    Some(idx)
                } else {
                    None
                }
            })
        });
        let matched = if let Some(slot) = bound_slot {
            used[slot] = true;
            Some(slot)
        } else {
            take_best(
                &pin.names,
                pin.target.as_deref(),
                avoid.as_deref().unwrap_or(&[]),
                &open,
                &mut used,
            )
        };
        let (app, target) = if let Some(slot) = matched {
            let group = if group_apps {
                collect_same_group(slot, &open, &mut used)
            } else {
                vec![slot]
            };
            let (app, hwnds, rep_idx) = build_grouped_app(&group, &open, Some(&pin.id), group_apps);
            let win = &open[rep_idx];
            pin_bindings.insert(pin_key, win.hwnd.clone());
            let hwnd_usize = parse_hwnd(&win.hwnd).map(|h| h.0 as usize);
            let exe_path = (!win.exe.is_empty() && !is_frame_host(&win.exe))
                .then(|| win.exe.clone())
                .or_else(|| pin.target.clone())
                .or_else(|| pin.custom.then(|| pin.path.clone()));
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: hwnd_usize,
                hwnds,
                title: pin.title.clone(),
                icon: app.icon.clone(),
                exe_path,
                lnk_path: (!pin.custom).then(|| pin.path.clone()),
                pinned: true,
                custom_pin: pin.custom,
            };
            (app, target)
        } else {
            pin_bindings.remove(&pin_key);
            let app = pin.to_app();
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: None,
                hwnds: Vec::new(),
                title: pin.title.clone(),
                icon: app.icon.clone(),
                exe_path: pin
                    .target
                    .clone()
                    .or_else(|| pin.custom.then(|| pin.path.clone())),
                lnk_path: (!pin.custom).then(|| pin.path.clone()),
                pinned: true,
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
            let group = if group_apps {
                collect_same_group(slot, &open, &mut used)
            } else {
                vec![slot]
            };
            let (app, hwnds, rep_idx) = build_grouped_app(&group, &open, None, group_apps);
            let win = &open[rep_idx];
            let rank = pin_rank(blob, &button.name).unwrap_or(2_000_000 + index);
            let target = AppTarget {
                order_key: app.order_key.clone(),
                hwnd: parse_hwnd(&win.hwnd).map(|h| h.0 as usize),
                hwnds,
                title: friendly_app_title(&win.title, &win.exe),
                icon: app.icon.clone(),
                exe_path: (!win.exe.is_empty()).then(|| win.exe.clone()),
                lnk_path: None,
                pinned: false,
                custom_pin: false,
            };
            targets.insert(target.order_key.clone(), target);
            rows.push((rank, 1_000 + index, app));
        }
    }
    for index in 0..open.len() {
        if used[index] {
            continue;
        }
        let group = if group_apps {
            collect_same_group(index, &open, &mut used)
        } else {
            used[index] = true;
            vec![index]
        };
        let (app, hwnds, rep_idx) = build_grouped_app(&group, &open, None, group_apps);
        let win = &open[rep_idx];
        let target = AppTarget {
            order_key: app.order_key.clone(),
            hwnd: parse_hwnd(&win.hwnd).map(|h| h.0 as usize),
            hwnds,
            title: friendly_app_title(&win.title, &win.exe),
            icon: app.icon.clone(),
            exe_path: (!win.exe.is_empty()).then(|| win.exe.clone()),
            lnk_path: None,
            pinned: false,
            custom_pin: false,
        };
        targets.insert(target.order_key.clone(), target);
        rows.push((3_000_000 + index, index, app));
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
    group_apps: bool,
) -> ArrangeResult {
    let blob = taskband_favorites();
    let pins = pinned_ordered(&blob);
    let buttons = taskbar_buttons();
    let mut bindings = pin_bindings_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    arrange_with_pins_and_bindings(
        open,
        pins,
        &blob,
        buttons,
        custom_pins,
        unpinned,
        group_apps,
        &mut bindings,
    )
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
    let raw_lower = raw.to_lowercase();
    let running = raw_lower.contains("запущ") || raw_lower.contains("running window");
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

fn compact_alnum(s: &str) -> String {
    s.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn strip_arch_suffix(stem: &str) -> &str {
    for suffix in ["_x64", "-x64", "_x86", "-x86", "64", "32"] {
        if let Some(prefix) = stem.strip_suffix(suffix) {
            if prefix.chars().count() >= 2 {
                return prefix;
            }
        }
    }
    stem
}

fn has_word(haystack: &str, needle: &str) -> bool {
    !needle.is_empty()
        && haystack
            .split(|ch: char| !ch.is_alphanumeric())
            .any(|word| word == needle)
}

fn word_overlap(a: &str, b: &str) -> bool {
    a.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .any(|word| has_word(b, word))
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
    let stem_base = strip_arch_suffix(&stem);
    let label_compact = compact_alnum(&label_l);
    let stem_compact = compact_alnum(&stem);
    let mut score = 0;
    if !stem.is_empty()
        && stem.len() >= 4
        && (label_l.contains(&stem)
            || (!stem_compact.is_empty() && label_compact.contains(&stem_compact)))
    {
        score += 60;
    } else if stem_base.chars().count() >= 2 && has_word(&label_l, stem_base) {
        score += 55;
    }
    if (label_l.contains("терминал") || label_l.contains("terminal")) && stem == "windowsterminal" {
        score += 60;
    }
    if shell_name(&label_l) && stem == "explorer" {
        score += 80;
    }
    if let Some(token) = profile_token(title) {
        if label_l.contains(&token.to_lowercase()) {
            score += 100;
        }
    }
    if !label_l.is_empty() && title_l == label_l {
        score += 70;
    } else if !label_l.is_empty() && title_l.contains(&label_l) {
        score += 55;
    } else if title_l.chars().count() >= 4 && label_l.contains(&title_l) {
        score += 50;
    }
    if word_overlap(&label_l, &title_l) {
        score += 35;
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
            windows: Vec::new(),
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
        let mut budget = 1500usize;
        if let Ok(root) = uia.ElementFromHandle(tray) {
            collect_buttons(&walker, &root, 0, &mut budget, &mut buttons);
        }
        if buttons.is_empty() {
            if let Ok(host) = FindWindowExW(
                Some(tray),
                None,
                windows::core::w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                None,
            ) {
                if let Ok(root) = uia.ElementFromHandle(host) {
                    collect_buttons(&walker, &root, 0, &mut budget, &mut buttons);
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
    budget: &mut usize,
    buttons: &mut Vec<TaskLabel>,
) {
    if depth > 14 || buttons.len() >= 64 || *budget == 0 {
        return;
    }
    unsafe {
        let mut child = walker.GetFirstChildElement(element).ok();
        let mut seen = 0u32;
        while let Some(node) = child {
            if buttons.len() >= 64 || *budget == 0 {
                break;
            }
            *budget -= 1;
            seen += 1;
            if seen > 128 {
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
                collect_buttons(walker, &node, depth + 1, budget, buttons);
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
        let res = super::arrange_with_pins(vec![], win_pins, &[], None, &custom_pins, &unpinned, true);

        let keys: Vec<&str> = res.apps.iter().map(|a| a.order_key.as_str()).collect();
        assert_eq!(keys, vec!["pin:browser", "pin:custom-mytool"]);
        assert!(res.targets.contains_key("pin:browser"));
        assert!(res.targets["pin:custom-mytool"].custom_pin);
        assert!(!res.targets["pin:browser"].custom_pin);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn match_score_handles_terminal_obs_and_sotavpn_names() {
        assert!(
            match_score(
                "Терминал",
                "PowerShell",
                r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe"
            ) >= 50
        );
        assert!(
            match_score(
                "Windows Terminal",
                "Administrator: Command Prompt",
                r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe"
            ) >= 50
        );
        assert!(
            match_score(
                "OBS Studio",
                "OBS 31.0.0 - Profile: Untitled",
                r"C:\Program Files\obs-studio\bin\64bit\obs64.exe"
            ) >= 50
        );
        assert!(
            match_score(
                "SotaConnect",
                "SotaConnect",
                r"C:\Program Files\SotaConnect\SotaVPN.exe"
            ) >= 50
        );
        assert!(parse_task_button("Терминал —2 запущенных окна").running);
        assert!(parse_task_button("OBS Studio — 1 running window").running);
    }

    #[test]
    fn arrange_keeps_unmatched_open_windows_and_preserves_button_order_without_duplicates() {
        let win_pins = vec![super::Pin {
            id: "Browser".into(),
            path: r"C:\Fake\Browser.lnk".into(),
            icon: String::new(),
            title: "Browser".into(),
            names: vec!["browser".into()],
            target: Some(r"C:\Fake\browser.exe".into()),
            rank: Some(0),
            custom: false,
        }];
        let open = vec![
            super::OpenWindow {
                hwnd: "100".into(),
                title: "Main Page".into(),
                icon: String::new(),
                active: false,
                exe: r"C:\Fake\browser.exe".into(),
                seen_order: 1,
            },
            super::OpenWindow {
                hwnd: "200".into(),
                title: "SotaConnect".into(),
                icon: String::new(),
                active: false,
                exe: r"C:\Program Files\SotaConnect\SotaVPN.exe".into(),
                seen_order: 2,
            },
            super::OpenWindow {
                hwnd: "300".into(),
                title: "OBS 31.0.0".into(),
                icon: String::new(),
                active: false,
                exe: r"C:\Program Files\obs-studio\bin\64bit\obs64.exe".into(),
                seen_order: 3,
            },
            super::OpenWindow {
                hwnd: "400".into(),
                title: "PowerShell".into(),
                icon: String::new(),
                active: true,
                exe: r"C:\Apps\WindowsTerminal.exe".into(),
                seen_order: 4,
            },
            super::OpenWindow {
                hwnd: "500".into(),
                title: "Totally Custom App".into(),
                icon: String::new(),
                active: false,
                exe: r"C:\Apps\WeirdBinaryName.exe".into(),
                seen_order: 5,
            },
            super::OpenWindow {
                hwnd: "600".into(),
                title: "Search".into(),
                icon: String::new(),
                active: false,
                exe: r"C:\Windows\SystemApps\SearchHost.exe".into(),
                seen_order: 6,
            },
        ];
        let buttons = Some(vec![
            super::TaskLabel {
                name: "Browser".into(),
                running: true,
            },
            super::TaskLabel {
                name: "Терминал".into(),
                running: true,
            },
            super::TaskLabel {
                name: "OBS Studio".into(),
                running: true,
            },
            super::TaskLabel {
                name: "SotaConnect".into(),
                running: true,
            },
        ]);

        let res = super::arrange_with_pins(open, win_pins, &[], buttons, &[], &[], false);
        let hwnds: Vec<&str> = res.apps.iter().map(|a| a.hwnd.as_str()).collect();
        assert_eq!(hwnds, vec!["100", "400", "300", "200", "500"]);
    }

    #[test]
    fn arrange_groups_windows_by_app_and_profile_when_enabled_and_splits_when_disabled() {
        let make_open = || {
            vec![
                super::OpenWindow {
                    hwnd: "10".into(),
                    title: "solidcraft".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Apps\WindowsTerminal.exe".into(),
                    seen_order: 3,
                },
                super::OpenWindow {
                    hwnd: "20".into(),
                    title: "cargo".into(),
                    icon: String::new(),
                    active: true,
                    exe: r"C:\Apps\WindowsTerminal.exe".into(),
                    seen_order: 1,
                },
                super::OpenWindow {
                    hwnd: "30".into(),
                    title: "cmd".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Apps\WindowsTerminal.exe".into(),
                    seen_order: 2,
                },
                super::OpenWindow {
                    hwnd: "40".into(),
                    title: "Work, профиль Пользователь — Яндекс Браузер".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Yandex\browser.exe".into(),
                    seen_order: 4,
                },
                super::OpenWindow {
                    hwnd: "50".into(),
                    title: "Docs, профиль Пользователь — Яндекс Браузер".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Yandex\browser.exe".into(),
                    seen_order: 5,
                },
                super::OpenWindow {
                    hwnd: "60".into(),
                    title: "Home, профиль МК — Яндекс Браузер".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Yandex\browser.exe".into(),
                    seen_order: 6,
                },
            ]
        };

        let grouped = super::arrange_with_pins(make_open(), vec![], &[], None, &[], &[], true);
        assert_eq!(grouped.apps.len(), 3);

        let term = &grouped.apps[0];
        assert_eq!(term.hwnd, "20");
        assert!(term.active);
        assert_eq!(term.order_key, r"group:exe:c:\apps\windowsterminal.exe");
        let term_wins: Vec<&str> = term.windows.iter().map(|w| w.hwnd.as_str()).collect();
        assert_eq!(term_wins, vec!["20", "30", "10"]);
        assert_eq!(grouped.targets[&term.order_key].hwnds, vec![20, 30, 10]);

        let yandex_user = &grouped.apps[1];
        assert_eq!(yandex_user.windows.len(), 2);
        assert_eq!(
            yandex_user.windows.iter().map(|w| w.hwnd.as_str()).collect::<Vec<_>>(),
            vec!["40", "50"]
        );

        let yandex_mk = &grouped.apps[2];
        assert_eq!(yandex_mk.windows.len(), 1);
        assert_eq!(yandex_mk.hwnd, "60");

        let ungrouped = super::arrange_with_pins(make_open(), vec![], &[], None, &[], &[], false);
        assert_eq!(ungrouped.apps.len(), 6);
        assert!(ungrouped.apps.iter().all(|a| a.windows.len() == 1));
    }

    #[test]
    fn pinned_app_keeps_its_bound_hwnd_when_second_window_takes_z_order_top() {
        let make_pins = || {
            vec![super::Pin {
                id: "Yandex".into(),
                path: r"C:\Yandex\Yandex.lnk".into(),
                icon: String::new(),
                title: "Yandex".into(),
                names: vec!["yandex".into(), "browser".into()],
                target: Some(r"C:\Yandex\browser.exe".into()),
                rank: Some(0),
                custom: false,
            }]
        };
        let mut bindings = std::collections::HashMap::new();

        // First poll: only window 100 is open.
        let first = super::arrange_with_pins_and_bindings(
            vec![super::OpenWindow {
                hwnd: "100".into(),
                title: "Tab 1 — Яндекс Браузер".into(),
                icon: String::new(),
                active: true,
                exe: r"C:\Yandex\browser.exe".into(),
                seen_order: 1,
            }],
            make_pins(),
            &[],
            None,
            &[],
            &[],
            false,
            &mut bindings,
        );
        assert_eq!(first.apps[0].hwnd, "100");

        // Second poll: window 200 opens and takes Z-order top (listed before 100).
        let second = super::arrange_with_pins_and_bindings(
            vec![
                super::OpenWindow {
                    hwnd: "200".into(),
                    title: "Tab 2 — Яндекс Браузер".into(),
                    icon: String::new(),
                    active: true,
                    exe: r"C:\Yandex\browser.exe".into(),
                    seen_order: 2,
                },
                super::OpenWindow {
                    hwnd: "100".into(),
                    title: "Tab 1 — Яндекс Браузер".into(),
                    icon: String::new(),
                    active: false,
                    exe: r"C:\Yandex\browser.exe".into(),
                    seen_order: 1,
                },
            ],
            make_pins(),
            &[],
            None,
            &[],
            &[],
            false,
            &mut bindings,
        );
        assert_eq!(second.apps.len(), 2);
        assert_eq!(second.apps[0].order_key, "pin:yandex");
        assert_eq!(second.apps[0].hwnd, "100");
        assert_eq!(second.apps[1].hwnd, "200");
    }
}
