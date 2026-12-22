use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use image::RgbaImage;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::models::RegionArgs;
use crate::core::state::{guard, AppState, CaptureState};
use crate::features::translate::ocr::{self, OcrLineInfo, RectI};
use crate::features::translate::{capture, overlay_render, overlay_win, text as translate};
use crate::shell::{hotkeys, window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CaptureIntent {
    Overlay,
    Copy,
}

struct ScreenRuntime {
    intent: Option<CaptureIntent>,
    last_area: Option<RectI>,
    last_overlay: Option<(RectI, RgbaImage)>,
    watch: bool,
    watch_text: String,
    working: bool,
}

impl Default for ScreenRuntime {
    fn default() -> Self {
        Self {
            intent: None,
            last_area: None,
            last_overlay: None,
            watch: false,
            watch_text: String::new(),
            working: false,
        }
    }
}

static RUNTIME: Mutex<ScreenRuntime> = Mutex::new(ScreenRuntime {
    intent: None,
    last_area: None,
    last_overlay: None,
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
    let mut best: Option<(xcap::Monitor, i32, i32, i64)> = None;
    for monitor in monitors {
        let (mx, my, mw, mh, _) = monitor_geom(&monitor)?;
        let inter = area.intersect(RectI {
            x: mx,
            y: my,
            w: mw as i32,
            h: mh as i32,
        });
        let overlap = i64::from(inter.w.max(0)) * i64::from(inter.h.max(0));
        if overlap <= 0 {
            continue;
        }
        if best.as_ref().is_none_or(|item| overlap > item.3) {
            best = Some((monitor, mx, my, overlap));
        }
    }
    let Some((monitor, mx, my, _)) = best else {
        return Err("Монитор для области не найден".into());
    };
    let (_, _, mw, mh, _) = monitor_geom(&monitor)?;
    let x = (area.x - mx).max(0) as u32;
    let y = (area.y - my).max(0) as u32;
    let w = (area.w.max(1) as u32).min(mw.saturating_sub(x)).max(1);
    let h = (area.h.max(1) as u32).min(mh.saturating_sub(y)).max(1);
    monitor
        .capture_region(x, y, w, h)
        .map_err(|e| e.to_string())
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
    let vertical_overlap =
        previous.bottom().min(current.bottom()) - previous.top().max(current.top());
    if vertical_overlap > (smaller as f64 * 0.45) as i32 {
        return None;
    }
    let vertical_gap = current.top() - previous.bottom();
    let allowed = (larger as f64 * if scattered { 0.85 } else { 1.45 }) as i32 + 4;
    if vertical_gap < -smaller / 2 || vertical_gap > allowed {
        return None;
    }
    let horizontal_overlap =
        previous.right().min(current.right()) - previous.left().max(current.left());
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

fn translate_blocks<F>(
    lines: Vec<OcrLineInfo>,
    mut translate: F,
) -> Result<Vec<OcrLineInfo>, String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    let useful: Vec<_> = lines
        .into_iter()
        .filter(|line| line.text.chars().any(|ch| ch.is_alphabetic()))
        .collect();
    let mut blocks = build_paragraphs(&useful);
    blocks.truncate(40);
    for block in &mut blocks {
        block.translation = translate(&block.text)?;
    }
    Ok(blocks
        .into_iter()
        .filter(|block| !block.translation.trim().is_empty())
        .collect())
}

fn translate_lines(lines: Vec<OcrLineInfo>) -> Result<Vec<OcrLineInfo>, String> {
    translate_blocks(lines, |text| {
        translate::translate_chunk(text, "auto", TARGET_LANG)
    })
}

struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        if let Ok(mut runtime) = RUNTIME.lock() {
            runtime.working = false;
        }
    }
}

fn fail(app: &AppHandle, err: String) {
    crate::core::debug::note("error", format!("область: {err}"));
    crate::shell::notify::show(
        app,
        crate::shell::notify::NoticeRequest::error("Перевод области", err).with_source("Перевод"),
    );
    window::open(app, "translate");
}

fn spawn_process(app: AppHandle, area: RectI, copy_only: bool, watch_scan: bool) {
    thread::spawn(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            process_area(area, copy_only, watch_scan)
        }));
        match outcome {
            Ok(Ok(Some(text))) => crate::shell::notify::show(
                &app,
                crate::shell::notify::NoticeRequest::success("Скопировано", text)
                    .with_source("Перевод"),
            ),
            Ok(Ok(None)) => {}
            Ok(Err(err)) if copy_only => crate::shell::notify::show(
                &app,
                crate::shell::notify::NoticeRequest::error("Не скопировалось", err)
                    .with_source("Перевод"),
            ),
            Ok(Err(err)) => fail(&app, err),
            Err(_) if copy_only => crate::shell::notify::show(
                &app,
                crate::shell::notify::NoticeRequest::error(
                    "Не скопировалось",
                    "Копирование области прервалось",
                )
                .with_source("Перевод"),
            ),
            Err(_) => fail(&app, "Перевод области прервался".into()),
        }
    });
}

fn process_area(area: RectI, copy_only: bool, watch_scan: bool) -> Result<Option<String>, String> {
    {
        let mut runtime = RUNTIME.lock().map_err(|e| e.to_string())?;
        if runtime.working {
            return Ok(None);
        }
        runtime.working = true;
    }
    let _busy = Busy;

    let result = (|| {
        // Убрать прошлый оверлей, чтобы скриншот был чистым.
        overlay_win::hide();
        thread::sleep(Duration::from_millis(16));
        let image = capture_area(area)?;
        // После снимка — пульсирующая рамка, пока идут OCR и перевод.
        if !copy_only && !watch_scan {
            if let Err(err) = overlay_win::show_loading(area) {
                crate::core::debug::note("error", format!("рамка загрузки: {err}"));
            }
        }
        let lines = ocr::recognize_lines(&image)?;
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
            let cached = RUNTIME.lock().ok().map(|runtime| {
                (
                    runtime.watch_text == source_text,
                    runtime.last_overlay.clone(),
                )
            });
            if let Some((true, Some((cached_area, cached_image)))) = cached {
                let _ = overlay_win::show(cached_area, &cached_image, 86_400);
                return Ok(None);
            }
            if let Some((true, None)) = cached {
                overlay_win::hide();
                return Ok(None);
            }
            if let Ok(mut runtime) = RUNTIME.lock() {
                runtime.watch_text = source_text.clone();
            }
        } else if let Ok(mut runtime) = RUNTIME.lock() {
            runtime.watch_text = source_text.clone();
        }
        if copy_only {
            let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            clipboard
                .set_text(source_text.clone())
                .map_err(|e| e.to_string())?;
            overlay_win::hide();
            return Ok(Some(source_text));
        }
        let translated = translate_lines(lines)?;
        if translated.is_empty() {
            return Err("Сервис перевода не вернул результат".into());
        }
        let overlay = overlay_render::render(&image, &translated);
        let seconds = if watch_scan { 86_400 } else { OVERLAY_SECONDS };
        if let Ok(mut runtime) = RUNTIME.lock() {
            runtime.last_overlay = Some((area, overlay.clone()));
        }
        overlay_win::show(area, &overlay, seconds)?;
        Ok(None)
    })();

    if result.is_err() {
        overlay_win::hide();
    }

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

fn map_region(origin_x: i32, origin_y: i32, scale: f64, region: &RegionArgs) -> RectI {
    RectI {
        x: origin_x + (region.x * scale).round() as i32,
        y: origin_y + (region.y * scale).round() as i32,
        w: (region.width * scale).round().max(1.0) as i32,
        h: (region.height * scale).round().max(1.0) as i32,
    }
}

fn logical_to_screen(capture_state: &CaptureState, region: &RegionArgs) -> Result<RectI, String> {
    let session = guard(&capture_state.session)
        .clone()
        .ok_or("Сначала выделите область")?;
    Ok(map_region(
        session.origin_x,
        session.origin_y,
        session.scale,
        region,
    ))
}

pub fn begin_select(app: &AppHandle, intent: CaptureIntent) {
    if let Ok(mut runtime) = RUNTIME.lock() {
        if runtime.working {
            crate::shell::notify::show(
                app,
                crate::shell::notify::NoticeRequest::warn(
                    "Перевод занят",
                    "Ещё перевожу предыдущую область…",
                )
                .with_source("Перевод"),
            );
            return;
        }
        runtime.intent = Some(intent);
    }
    let purpose = match intent {
        CaptureIntent::Overlay => "overlay",
        CaptureIntent::Copy => "copy",
    };
    let handle = app.clone();
    crate::shell::post_to_main(app, move || match capture::open_select(&handle) {
        Ok(()) => {
            let _ = handle.emit("screen-select-start", purpose);
        }
        Err(err) => {
            if let Ok(mut runtime) = RUNTIME.lock() {
                runtime.intent = None;
            }
            crate::shell::notify::show(
                &handle,
                crate::shell::notify::NoticeRequest::error("Не удалось начать выделение", err)
                    .with_source("Перевод"),
            );
        }
    });
}

pub fn repeat_last(app: &AppHandle) {
    let area = RUNTIME.lock().ok().and_then(|runtime| runtime.last_area);
    let Some(area) = area else {
        let hint = app
            .try_state::<AppState>()
            .map(|state| {
                let prefs = guard(&state.prefs);
                let key = hotkeys::resolve(&prefs, "translate.overlay");
                if key.is_empty() {
                    "хоткеем области".to_string()
                } else {
                    hotkeys::format_hotkey(&key)
                }
            })
            .unwrap_or_else(|| "Ctrl+Shift+T".into());
        crate::shell::notify::show(
            app,
            crate::shell::notify::NoticeRequest::info(
                "Нет выбранной области",
                format!("Сначала выделите область с помощью {hint}"),
            )
            .with_source("Перевод"),
        );
        return;
    };
    spawn_process(app.clone(), area, false, false);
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
        crate::shell::notify::show(
            app,
            crate::shell::notify::NoticeRequest::info("Наблюдение выключено", "")
                .with_source("Перевод"),
        );
        return;
    }
    crate::shell::notify::show(
        app,
        crate::shell::notify::NoticeRequest::info("Наблюдение за областью", "Автоперевод включён")
            .with_source("Перевод"),
    );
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
        if let Err(err) = process_area(area, false, true) {
            fail(&handle, err);
            break;
        }
        crate::core::debug::event("перевод области");
        let _ = handle.emit("screen-watch-tick", ());
    });
}

#[tauri::command]
pub async fn screen_translate_begin(app: AppHandle, purpose: String) -> Result<(), String> {
    if !crate::core::catalog::enabled(&app, "translate") {
        return Err("Фича выключена".into());
    }
    let intent = if purpose == "copy" {
        CaptureIntent::Copy
    } else {
        CaptureIntent::Overlay
    };
    begin_select(&app, intent);
    Ok(())
}

#[tauri::command]
pub async fn screen_translate_region(
    app: AppHandle,
    region: RegionArgs,
) -> Result<(), String> {
    let (intent, area) = {
        let state = app.state::<AppState>();
        let capture_state = app.state::<CaptureState>();
        crate::core::catalog::require(&state, "translate")?;
        let intent = RUNTIME
            .lock()
            .ok()
            .and_then(|runtime| runtime.intent)
            .unwrap_or(CaptureIntent::Overlay);
        let area = logical_to_screen(&capture_state, &region)?;
        *guard(&capture_state.session) = None;
        (intent, area)
    };
    // Пока сессия жива, hide не запишет полноэкранный размер как обычное окно.
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || window::hide_main(&handle)).await?;
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.intent = None;
        runtime.last_area = Some(area);
    }
    let copy_only = intent == CaptureIntent::Copy;
    spawn_process(app, area, copy_only, false);
    Ok(())
}

#[tauri::command]
pub async fn screen_translate_cancel(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let capture_state = app.state::<CaptureState>();
        crate::core::catalog::require(&state, "translate")?;
        if let Ok(mut runtime) = RUNTIME.lock() {
            runtime.intent = None;
        }
        *guard(&capture_state.session) = None;
    }
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || window::open(&handle, "translate")).await?;
    Ok(())
}

#[tauri::command]
pub async fn screen_translate_repeat(app: AppHandle) -> Result<(), String> {
    if !crate::core::catalog::enabled(&app, "translate") {
        return Err("Фича выключена".into());
    }
    let area = RUNTIME
        .lock()
        .map_err(|e| e.to_string())?
        .last_area
        .ok_or_else(|| {
            let hint = app
                .try_state::<AppState>()
                .map(|state| {
                    let prefs = guard(&state.prefs);
                    let key = hotkeys::resolve(&prefs, "translate.overlay");
                    if key.is_empty() {
                        "хоткеем области".to_string()
                    } else {
                        hotkeys::format_hotkey(&key)
                    }
                })
                .unwrap_or_else(|| "Ctrl+Shift+T".into());
            format!("Сначала выделите область с помощью {hint}")
        })?;
    spawn_process(app, area, false, false);
    Ok(())
}

#[tauri::command]
pub async fn screen_translate_watch(app: AppHandle) -> Result<(), String> {
    if !crate::core::catalog::enabled(&app, "translate") {
        return Err("Фича выключена".into());
    }
    toggle_watch(&app);
    Ok(())
}

#[tauri::command]
pub fn screen_translate_hotkey_hint(state: State<'_, AppState>) -> String {
    let prefs = guard(&state.prefs);
    let hint = hotkeys::translate_hint(&prefs);
    if hint.is_empty() {
        "Хоткеи перевода не заданы".into()
    } else {
        hint
    }
}

pub fn start_from_hotkey(app: &AppHandle, intent: CaptureIntent) {
    begin_select(app, intent);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: i32, y: i32, w: i32, h: i32) -> OcrLineInfo {
        let bounds = RectI { x, y, w, h };
        OcrLineInfo {
            text: text.into(),
            translation: String::new(),
            bounds,
            word_bounds: vec![bounds],
            line_bounds: vec![bounds],
        }
    }

    #[test]
    fn joins_stacked_lines_into_one_paragraph() {
        let blocks =
            build_paragraphs(&[line("world", 10, 22, 90, 16), line("Hello", 12, 0, 80, 16)]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Hello world");
        assert_eq!(blocks[0].word_bounds.len(), 2);
        assert_eq!(blocks[0].bounds.top(), 0);
    }

    #[test]
    fn keeps_a_large_vertical_gap_as_two_blocks() {
        let blocks = build_paragraphs(&[line("One", 10, 0, 80, 16), line("Two", 10, 80, 80, 16)]);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, "One");
        assert_eq!(blocks[1].text, "Two");
    }

    #[test]
    fn keeps_columns_apart() {
        let blocks = build_paragraphs(&[
            line("Left one", 0, 0, 80, 16),
            line("Right one", 200, 0, 80, 16),
            line("Left two", 0, 20, 80, 16),
            line("Right two", 200, 20, 80, 16),
        ]);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, "Left one Left two");
        assert_eq!(blocks[1].text, "Right one Right two");
    }

    #[test]
    fn translates_paragraphs_and_drops_noise() {
        let mut calls = Vec::new();
        let blocks = translate_blocks(
            vec![
                line("...", 0, 0, 40, 16),
                line("42", 0, 20, 40, 16),
                line("Hello", 0, 40, 80, 16),
                line("world", 0, 60, 80, 16),
            ],
            |text| {
                calls.push(text.to_string());
                Ok(format!("ru:{text}"))
            },
        )
        .unwrap();
        assert_eq!(calls, vec!["Hello world".to_string()]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].translation, "ru:Hello world");
    }

    #[test]
    fn drops_an_empty_translation_and_caps_blocks() {
        let lines: Vec<_> = (0..41)
            .map(|index| line("Line", 0, index * 80, 60, 16))
            .collect();
        let mut calls = 0;
        let blocks = translate_blocks(lines, |_| {
            calls += 1;
            Ok("   ".into())
        })
        .unwrap();
        assert_eq!(calls, 40);
        assert!(blocks.is_empty());
    }

    #[test]
    fn returns_the_translator_error() {
        let err = translate_blocks(vec![line("Hello", 0, 0, 40, 16)], |_| Err("сеть".into()))
            .unwrap_err();
        assert_eq!(err, "сеть");
    }

    #[test]
    fn maps_css_region_into_physical_pixels() {
        let region = RegionArgs {
            x: 10.0,
            y: 4.0,
            width: 0.2,
            height: 8.0,
        };
        let rect = map_region(100, 50, 2.0, &region);
        assert_eq!((rect.x, rect.y, rect.w, rect.h), (120, 58, 1, 16));
    }
}
