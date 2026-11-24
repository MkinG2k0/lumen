use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use image::RgbaImage;
use tauri::{AppHandle, Emitter, Manager, State};
use crate::models::RegionArgs;
use crate::overlay_render;
use crate::overlay_win;
use crate::screen_ocr::{self, OcrLineInfo, RectI};
use crate::state::{guard, AppState};
use crate::translate;
use crate::window;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CaptureIntent {
    Overlay,
    Copy,
}

struct ScreenRuntime {
    intent: Option<CaptureIntent>,
    last_area: Option<RectI>,
    watch: bool,
    watch_text: String,
    working: bool,
}

impl Default for ScreenRuntime {
    fn default() -> Self {
        Self {
            intent: None,
            last_area: None,
            watch: false,
            watch_text: String::new(),
            working: false,
        }
    }
}

static RUNTIME: Mutex<ScreenRuntime> = Mutex::new(ScreenRuntime {
    intent: None,
    last_area: None,
    watch: false,
    watch_text: String::new(),
    working: false,
});

const OVERLAY_SECONDS: u32 = 18;
const WATCH_INTERVAL_MS: u64 = 4500;
const TARGET_LANG: &str = "ru";

fn monitor_geom(monitor: &xcap::Monitor) -> Result<(i32, i32, u32, u32, f64), String> {
    Ok((
        monitor.x().map_err(|e| e.to_string())?,
        monitor.y().map_err(|e| e.to_string())?,
        monitor.width().map_err(|e| e.to_string())?,
        monitor.height().map_err(|e| e.to_string())?,
        f64::from(monitor.scale_factor().map_err(|e| e.to_string())?).max(1.0),
    ))
}

fn capture_area(area: RectI) -> Result<RgbaImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    for monitor in monitors {
        let (mx, my, mw, mh, _) = monitor_geom(&monitor)?;
        if area.x >= mx
            && area.y >= my
            && area.right() <= mx + mw as i32
            && area.bottom() <= my + mh as i32
        {
            let shot = monitor.capture_image().map_err(|e| e.to_string())?;
            let x = (area.x - mx).max(0) as u32;
            let y = (area.y - my).max(0) as u32;
            let w = area.w.max(1) as u32;
            let h = area.h.max(1) as u32;
            let x = x.min(shot.width().saturating_sub(1));
            let y = y.min(shot.height().saturating_sub(1));
            let w = w.min(shot.width() - x);
            let h = h.min(shot.height() - y);
            return Ok(image::imageops::crop_imm(&shot, x, y, w, h).to_image());
        }
    }
    Err("Монитор для области не найден".into())
}

fn is_scattered(lines: &[OcrLineInfo]) -> bool {
    let mut separated = 0;
    for first in 0..lines.len() {
        for second in first + 1..lines.len() {
            let a = lines[first].bounds;
            let b = lines[second].bounds;
            if b.top() > a.bottom() {
                break;
            }
            let overlap = a.bottom().min(b.bottom()) - a.top().max(b.top());
            let smaller = a.h.min(b.h).max(1);
            let gap = (a.left().max(b.left()) - a.right().min(b.right())).max(0);
            if overlap > (smaller as f64 * 0.3) as i32 && gap > smaller.max(18) {
                separated += 1;
                if separated >= 2 {
                    return true;
                }
            }
        }
    }
    false
}

fn can_join(previous: RectI, group: RectI, current: RectI, scattered: bool) -> Option<f64> {
    let smaller = previous.h.min(current.h).max(1);
    let larger = previous.h.max(current.h);
    let vertical_overlap = previous.bottom().min(current.bottom()) - previous.top().max(current.top());
    if vertical_overlap > (smaller as f64 * 0.45) as i32 {
        return None;
    }
    let vertical_gap = current.top() - previous.bottom();
    let allowed = (larger as f64 * if scattered { 0.85 } else { 1.45 }) as i32 + 4;
    if vertical_gap < -smaller / 2 || vertical_gap > allowed {
        return None;
    }
    let horizontal_overlap = previous.right().min(current.right()) - previous.left().max(current.left());
    let minimum_width = previous.w.min(current.w).max(1);
    let previous_center = previous.left() + previous.w / 2;
    let current_center = current.left() + current.w / 2;
    let left_diff = (previous.left() - current.left()).abs();
    let center_diff = (previous_center - current_center).abs();
    let overlaps = horizontal_overlap >= (minimum_width as f64 * 0.18) as i32;
    let left_aligned = left_diff <= (larger * 2).max(22);
    let center_aligned = center_diff <= (previous.w.max(current.w) / 3).max(28);
    if scattered {
        let strong_overlap = horizontal_overlap >= (minimum_width as f64 * 0.25) as i32;
        let strong_center = center_diff <= (previous.w.max(current.w) / 4).max(22);
        if !strong_overlap && !strong_center {
            return None;
        }
    } else if !overlaps && !left_aligned && !center_aligned {
        return None;
    }
    let group_center = group.left() + group.w / 2;
    let distance = (current_center - group_center).abs();
    if group.w > 0
        && f64::from(distance) > f64::from(group.w.max(current.w)) * 0.8 + f64::from(larger)
    {
        return None;
    }
    Some(vertical_gap.max(0) as f64 * 4.0 + left_diff.min(center_diff) as f64)
}

fn build_paragraphs(lines: &[OcrLineInfo]) -> Vec<OcrLineInfo> {
    let mut ordered = lines.to_vec();
    ordered.sort_by_key(|line| (line.bounds.top(), line.bounds.left()));
    let scattered = is_scattered(&ordered);
    let mut groups: Vec<Vec<OcrLineInfo>> = Vec::new();
    let mut group_bounds: Vec<RectI> = Vec::new();

    for line in ordered {
        let mut best_group = None;
        let mut best_score = f64::MAX;
        for (index, group) in groups.iter().enumerate() {
            if scattered && group.len() >= 2 {
                continue;
            }
            let previous = group
                .iter()
                .max_by_key(|item| item.bounds.bottom())
                .map(|item| item.bounds)
                .unwrap_or(line.bounds);
            if let Some(score) = can_join(previous, group_bounds[index], line.bounds, scattered) {
                if score < best_score {
                    best_score = score;
                    best_group = Some(index);
                }
            }
        }
        if let Some(index) = best_group {
            group_bounds[index] = group_bounds[index].union(line.bounds);
            groups[index].push(line);
        } else {
            group_bounds.push(line.bounds);
            groups.push(vec![line]);
        }
    }

    let mut blocks = Vec::new();
    for (index, mut group) in groups.into_iter().enumerate() {
        group.sort_by_key(|line| (line.bounds.top(), line.bounds.left()));
        let text = group
            .iter()
            .map(|line| line.text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let word_bounds = group
            .iter()
            .flat_map(|line| line.word_bounds.iter().copied())
            .collect();
        let line_bounds = group
            .iter()
            .flat_map(|line| line.line_bounds.iter().copied())
            .collect();
        blocks.push(OcrLineInfo {
            text,
            translation: String::new(),
            bounds: group_bounds[index],
            word_bounds,
            line_bounds,
        });
    }
    blocks.sort_by_key(|line| (line.bounds.top(), line.bounds.left()));
    blocks
}

fn translate_lines(lines: Vec<OcrLineInfo>) -> Result<Vec<OcrLineInfo>, String> {
    let useful: Vec<_> = lines
        .into_iter()
        .filter(|line| line.text.chars().any(|ch| ch.is_alphabetic()))
        .collect();
    let mut blocks = build_paragraphs(&useful);
    blocks.truncate(40);
    for block in &mut blocks {
        block.translation = translate::translate_chunk(&block.text, "auto", TARGET_LANG)?;
    }
    Ok(blocks
        .into_iter()
        .filter(|block| !block.translation.trim().is_empty())
        .collect())
}

fn process_area(area: RectI, copy_only: bool, watch_scan: bool) -> Result<(), String> {
    {
        let mut runtime = RUNTIME.lock().map_err(|e| e.to_string())?;
        if runtime.working {
            return Ok(());
        }
        runtime.working = true;
    }

    let result = (|| {
        if !watch_scan {
            overlay_win::hide();
        } else if overlay_win::visible() {
            overlay_win::hide();
        }
        thread::sleep(Duration::from_millis(90));
        let image = capture_area(area)?;
        let lines = screen_ocr::recognize_lines(&image)?;
        if lines.is_empty() {
            if watch_scan {
                if let Ok(mut runtime) = RUNTIME.lock() {
                    runtime.watch_text.clear();
                }
            }
            return Err("В области не нашлось текста".into());
        }
        let source_text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if watch_scan {
            let same = RUNTIME
                .lock()
                .ok()
                .is_some_and(|runtime| runtime.watch_text == source_text);
            if same {
                return Ok(());
            }
            if let Ok(mut runtime) = RUNTIME.lock() {
                runtime.watch_text = source_text.clone();
            }
        }
        if copy_only {
            let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            clipboard.set_text(source_text).map_err(|e| e.to_string())?;
            return Ok(());
        }
        let translated = translate_lines(lines)?;
        if translated.is_empty() {
            return Err("Сервис перевода не вернул результат".into());
        }
        let overlay = overlay_render::render(&image, &translated);
        let seconds = if watch_scan { 86_400 } else { OVERLAY_SECONDS };
        overlay_win::show(area, &overlay, seconds)?;
        Ok(())
    })();

    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.working = false;
        if result.is_ok() && !copy_only {
            runtime.last_area = Some(area);
        }
        if result.is_err() && watch_scan {
            runtime.watch = false;
            runtime.watch_text.clear();
        }
    }
    result
}

fn logical_to_screen(state: &AppState, region: &RegionArgs) -> Result<RectI, String> {
    let session = guard(&state.capture)
        .clone()
        .ok_or("Сначала выделите область")?;
    Ok(RectI {
        x: session.origin_x + (region.x * session.scale).round() as i32,
        y: session.origin_y + (region.y * session.scale).round() as i32,
        w: (region.width * session.scale).round().max(1.0) as i32,
        h: (region.height * session.scale).round().max(1.0) as i32,
    })
}

pub fn begin_select(app: &AppHandle, intent: CaptureIntent) {
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.intent = Some(intent);
    }
    let _ = crate::capture::capture_begin(app.clone(), app.state());
    let purpose = match intent {
        CaptureIntent::Overlay => "overlay",
        CaptureIntent::Copy => "copy",
    };
    let _ = app.emit("screen-select-start", purpose);
}

pub fn repeat_last() {
    let area = RUNTIME.lock().ok().and_then(|runtime| runtime.last_area);
    let Some(area) = area else {
        return;
    };
    thread::spawn(move || {
        let _ = process_area(area, false, false);
    });
}

pub fn toggle_watch(app: &AppHandle) {
    let start = {
        let Ok(mut runtime) = RUNTIME.lock() else {
            return;
        };
        if runtime.watch {
            runtime.watch = false;
            runtime.watch_text.clear();
            false
        } else if runtime.last_area.is_some() {
            runtime.watch = true;
            true
        } else {
            drop(runtime);
            begin_select(app, CaptureIntent::Overlay);
            return;
        }
    };
    if !start {
        overlay_win::hide();
        let _ = app.emit("screen-toast", "Наблюдение выключено");
        return;
    }
    let _ = app.emit("screen-toast", "Наблюдение за областью");
    let handle = app.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(WATCH_INTERVAL_MS));
        let area = {
            let Ok(runtime) = RUNTIME.lock() else {
                break;
            };
            if !runtime.watch {
                break;
            }
            runtime.last_area
        };
        let Some(area) = area else {
            break;
        };
        let _ = process_area(area, false, true);
        let _ = handle.emit("screen-watch-tick", ());
    });
}

#[tauri::command]
pub fn screen_translate_begin(app: AppHandle, purpose: String) -> Result<(), String> {
    let intent = if purpose == "copy" {
        CaptureIntent::Copy
    } else {
        CaptureIntent::Overlay
    };
    begin_select(&app, intent);
    Ok(())
}

#[tauri::command]
pub fn screen_translate_region(
    app: AppHandle,
    state: State<'_, AppState>,
    region: RegionArgs,
) -> Result<(), String> {
    let intent = RUNTIME
        .lock()
        .ok()
        .and_then(|runtime| runtime.intent)
        .unwrap_or(CaptureIntent::Overlay);
    let area = logical_to_screen(&state, &region)?;
    *guard(&state.capture) = None;
    window::hide_main(&app);
    thread::sleep(Duration::from_millis(120));
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.intent = None;
        runtime.last_area = Some(area);
    }
    let copy_only = intent == CaptureIntent::Copy;
    let handle = app.clone();
    thread::spawn(move || {
        match process_area(area, copy_only, false) {
            Ok(()) if copy_only => {
                let _ = handle.emit("screen-toast", "Текст скопирован");
            }
            Ok(()) => {}
            Err(err) => {
                let _ = handle.emit("screen-toast", err);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn screen_translate_cancel(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.intent = None;
    }
    *guard(&state.capture) = None;
    window::open(&app, "translate");
    Ok(())
}

#[tauri::command]
pub fn screen_translate_repeat(app: AppHandle) -> Result<(), String> {
    let area = RUNTIME
        .lock()
        .map_err(|e| e.to_string())?
        .last_area
        .ok_or_else(|| {
            let hint = app
                .try_state::<crate::state::AppState>()
                .map(|state| {
                    let prefs = crate::state::guard(&state.prefs);
                    let key = crate::hotkeys::resolve(&prefs, "translate.overlay");
                    if key.is_empty() {
                        "хоткеем области".to_string()
                    } else {
                        crate::hotkeys::format_hotkey(&key)
                    }
                })
                .unwrap_or_else(|| "Ctrl+Shift+T".into());
            format!("Сначала выделите область с помощью {hint}")
        })?;
    thread::spawn(move || {
        if let Err(err) = process_area(area, false, false) {
            let _ = app.emit("screen-toast", err);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn screen_translate_watch(app: AppHandle) -> Result<(), String> {
    toggle_watch(&app);
    Ok(())
}

#[tauri::command]
pub fn screen_translate_hotkey_hint(
    state: tauri::State<'_, crate::state::AppState>,
) -> String {
    let prefs = crate::state::guard(&state.prefs);
    let hint = crate::hotkeys::translate_hint(&prefs);
    if hint.is_empty() {
        "Хоткеи перевода не заданы".into()
    } else {
        hint
    }
}

pub fn start_from_hotkey(app: &AppHandle, intent: CaptureIntent) {
    begin_select(app, intent);
}
