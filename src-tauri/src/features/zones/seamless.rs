//! Убирает скругление углов и `1 px` рамку DWM (Windows 11) у окон, привязанных к зонам,
//! чтобы между соседними зонами не было просветов и двойных границ на стыках.
//! Все изменённые `HWND` отслеживаются в памяти и на диске (`zones-seamless`) с PID владельца,
//! чтобы гарантированно возвращать `DWMWCP_DEFAULT` и `DWMWA_COLOR_DEFAULT` при откреплении,
//! выключении фичи, выходе из Lumen и аварийном завершении через `guardian`.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindow, IsZoomed,
};

use super::ghost::measure_window_bounds;
use super::layout::{compute_zone_rects, find_window_zone};
use super::{is_eligible_window, monitor_work_area};
use crate::core::models::ZonesPrefs;
use crate::shell::guardian;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static TRACKED: OnceLock<Mutex<BTreeMap<isize, u32>>> = OnceLock::new();

fn tracked_map() -> &'static Mutex<BTreeMap<isize, u32>> {
    TRACKED.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn marker_path(root: &Path) -> PathBuf {
    root.join("zones-seamless")
}

fn encode_marker(owner_pid: u32, entries: &BTreeMap<isize, u32>) -> String {
    let mut out = String::new();
    out.push_str(&owner_pid.to_string());
    out.push('\n');
    for (&hwnd, &win_pid) in entries {
        out.push_str(&format!("{hwnd}:{win_pid}\n"));
    }
    out
}

fn decode_marker(raw: &str) -> Option<(u32, Vec<(isize, u32)>)> {
    let mut lines = raw.lines().map(str::trim).filter(|s| !s.is_empty());
    let owner_pid = lines.next()?.parse::<u32>().ok().filter(|&p| p > 0)?;
    let mut entries = Vec::new();
    for line in lines {
        let Some((h_str, p_str)) = line.split_once(':') else {
            continue;
        };
        let Ok(hwnd) = h_str.parse::<isize>() else {
            continue;
        };
        let Ok(win_pid) = p_str.parse::<u32>() else {
            continue;
        };
        if hwnd != 0 && win_pid != 0 {
            entries.push((hwnd, win_pid));
        }
    }
    Some((owner_pid, entries))
}

fn persist_marker(root: &Path, entries: &BTreeMap<isize, u32>) {
    let path = marker_path(root);
    if entries.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let text = encode_marker(std::process::id(), entries);
    if let Err(err) = std::fs::write(&path, text) {
        crate::core::debug::note("error", format!("zones seamless marker: {err}"));
    } else {
        guardian::ensure_guardian(root);
    }
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}

fn apply_attrs(hwnd: HWND) -> bool {
    let corner = DWMWCP_DONOTROUND.0 as u32;
    let border = DWMWA_COLOR_NONE;
    unsafe {
        let ok_corner = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const u32 as *const _,
            std::mem::size_of_val(&corner) as u32,
        )
        .is_ok();
        let ok_border = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const _,
            std::mem::size_of_val(&border) as u32,
        )
        .is_ok();
        ok_corner || ok_border
    }
}

fn restore_attrs(hwnd: HWND) {
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return;
    }
    let corner = DWMWCP_DEFAULT.0 as u32;
    let border = DWMWA_COLOR_DEFAULT;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const u32 as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const _,
            std::mem::size_of_val(&border) as u32,
        );
    }
}

fn prune_dead(map: &mut BTreeMap<isize, u32>) -> bool {
    let before = map.len();
    map.retain(|&raw, &mut pid| window_pid(HWND(raw as *mut _)) == Some(pid));
    map.len() != before
}

pub fn is_tracked(hwnd: HWND) -> bool {
    let raw = hwnd.0 as isize;
    tracked_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&raw)
}

pub fn sync_window(root: &Path, hwnd: HWND, seamless_active: bool) {
    let _ = ROOT.set(root.to_path_buf());
    if !seamless_active {
        restore_window(hwnd);
        return;
    }
    let Some(pid) = window_pid(hwnd) else {
        return;
    };
    if pid == std::process::id() || !apply_attrs(hwnd) {
        return;
    }
    let raw = hwnd.0 as isize;
    let mut map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
    let pruned = prune_dead(&mut map);
    let inserted = map.insert(raw, pid) != Some(pid);
    if pruned || inserted {
        persist_marker(root, &map);
    }
}

pub fn reapply_if_seamless(hwnd: HWND, seamless_active: bool) {
    if !seamless_active || !is_tracked(hwnd) {
        return;
    }
    let _ = apply_attrs(hwnd);
}

pub fn restore_window(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    let removed = {
        let mut map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
        let removed = map.remove(&raw);
        let pruned = prune_dead(&mut map);
        if (removed.is_some() || pruned) && ROOT.get().is_some() {
            if let Some(root) = ROOT.get() {
                persist_marker(root, &map);
            }
        }
        removed
    };
    if let Some(expected_pid) = removed {
        if window_pid(hwnd) == Some(expected_pid) {
            restore_attrs(hwnd);
        }
    }
}

struct SweepCtx<'a> {
    prefs: &'a ZonesPrefs,
    snapped: Vec<(isize, u32)>,
}

unsafe extern "system" fn collect_snapped_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut SweepCtx<'_>) };
    if !is_eligible_window(hwnd) || unsafe { IsZoomed(hwnd).as_bool() } {
        return BOOL(1);
    }
    let Some(work) = monitor_work_area(hwnd) else {
        return BOOL(1);
    };
    let Some((_, vis, _)) = measure_window_bounds(hwnd) else {
        return BOOL(1);
    };
    let zones = compute_zone_rects(
        work,
        &ctx.prefs.layout,
        &ctx.prefs.custom_zones,
        ctx.prefs.gap,
        ctx.prefs.outer_gap,
    );
    if find_window_zone(vis, &zones).is_some() {
        if let Some(pid) = window_pid(hwnd) {
            ctx.snapped.push((hwnd.0 as isize, pid));
        }
    }
    BOOL(1)
}

pub fn sync_all(root: &Path, seamless_active: bool, prefs: &ZonesPrefs) {
    let _ = ROOT.set(root.to_path_buf());
    if !seamless_active {
        let entries: Vec<(isize, u32)> = {
            let mut map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
            let list = map.iter().map(|(&k, &v)| (k, v)).collect();
            map.clear();
            let _ = std::fs::remove_file(marker_path(root));
            list
        };
        for (raw, pid) in entries {
            let hwnd = HWND(raw as *mut _);
            if window_pid(hwnd) == Some(pid) {
                restore_attrs(hwnd);
            }
        }
        return;
    }

    let prefs = prefs.clone().clamped();
    let mut ctx = SweepCtx {
        prefs: &prefs,
        snapped: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_snapped_window),
            LPARAM(&mut ctx as *mut SweepCtx<'_> as isize),
        );
    }

    let snapped_set: HashSet<(isize, u32)> = ctx.snapped.iter().copied().collect();
    let to_restore: Vec<(isize, u32)> = {
        let map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
        map.iter()
            .filter(|&(&raw, &pid)| !snapped_set.contains(&(raw, pid)))
            .map(|(&raw, &pid)| (raw, pid))
            .collect()
    };
    for (raw, pid) in to_restore {
        let hwnd = HWND(raw as *mut _);
        if window_pid(hwnd) == Some(pid) {
            restore_attrs(hwnd);
        }
    }

    let mut next_map = BTreeMap::new();
    for (raw, pid) in ctx.snapped {
        let hwnd = HWND(raw as *mut _);
        if pid != std::process::id() && apply_attrs(hwnd) {
            next_map.insert(raw, pid);
        }
    }

    let mut map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
    *map = next_map;
    persist_marker(root, &map);
}

fn restore_marker_entries(entries: &[(isize, u32)]) {
    for &(raw, pid) in entries {
        let hwnd = HWND(raw as *mut _);
        if window_pid(hwnd) == Some(pid) {
            restore_attrs(hwnd);
        }
    }
}

pub fn boot(root: &Path, seamless_active: bool, prefs: &ZonesPrefs) {
    let _ = ROOT.set(root.to_path_buf());
    let path = marker_path(root);
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Some((owner_pid, entries)) = decode_marker(&text) {
            let other_owns =
                owner_pid != std::process::id() && guardian::process_alive(owner_pid);
            if other_owns {
                return;
            }
            restore_marker_entries(&entries);
            crate::core::debug::note("info", "zones seamless: окна восстановлены на старте");
        }
        let _ = std::fs::remove_file(&path);
    }

    if seamless_active {
        sync_all(root, true, prefs);
    }
}

pub fn restore_on_exit() {
    let entries: Vec<(isize, u32)> = {
        let mut map = tracked_map().lock().unwrap_or_else(|e| e.into_inner());
        let list = map.iter().map(|(&k, &v)| (k, v)).collect();
        map.clear();
        list
    };
    restore_marker_entries(&entries);

    if let Some(root) = ROOT.get() {
        let path = marker_path(root);
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some((owner_pid, file_entries)) = decode_marker(&text) {
                if owner_pid == std::process::id() {
                    restore_marker_entries(&file_entries);
                }
            }
        }
        let _ = std::fs::remove_file(&path);
    }
}

pub fn restore_for_dead_owner(root: &Path, pid: u32) {
    let path = marker_path(root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Some((owner_pid, entries)) = decode_marker(&text) else {
        let _ = std::fs::remove_file(&path);
        return;
    };
    if owner_pid != pid {
        return;
    }
    restore_marker_entries(&entries);
    let _ = std::fs::remove_file(&path);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{decode_marker, encode_marker};

    #[test]
    fn encodes_and_decodes_marker_with_pid_and_window_entries() {
        let mut map = BTreeMap::new();
        map.insert(1024, 5500);
        map.insert(4096, 8820);

        let encoded = encode_marker(4242, &map);
        let decoded = decode_marker(&encoded).expect("decode marker");
        assert_eq!(decoded.0, 4242);
        assert_eq!(decoded.1, vec![(1024, 5500), (4096, 8820)]);
    }

    #[test]
    fn decode_marker_ignores_malformed_lines_and_rejects_zero_owner() {
        assert!(decode_marker("").is_none());
        assert!(decode_marker("0\n123:456\n").is_none());
        assert!(decode_marker("not-a-pid\n123:456\n").is_none());

        let parsed = decode_marker("9001\nbadline\n0:100\n100:0\n777:333\n").expect("valid");
        assert_eq!(parsed.0, 9001);
        assert_eq!(parsed.1, vec![(777, 333)]);
    }
}
