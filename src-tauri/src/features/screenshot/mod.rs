pub mod detect;

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use base64::Engine;
use image::{ImageFormat, RgbaImage};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, SetForegroundWindow, SetWindowPos, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_SHOWWINDOW,
};

use self::detect::{collect_targets, DetectTarget};
use crate::core::catalog;
use crate::core::debug;
use crate::core::models::{OcrResult, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::features::translate::capture::{jpeg_preview, recognize_png};
use crate::shell::{off_ui, run_on_main, window};

const MAX_VIRTUAL_SIDE: i32 = 8192;
const MAX_THUMB_CACHE: usize = 160;
const DEFAULT_HISTORY_LIMIT: usize = 60;

static OVERLAY_BUSY: AtomicBool = AtomicBool::new(false);
static OVERLAY_STARTED_MS: AtomicU64 = AtomicU64::new(0);
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct ActiveSession {
    pub seq: u64,
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub rgba: Vec<u8>,
    pub targets: Vec<DetectTarget>,
    pub reopen_main: bool,
}

#[derive(Default)]
pub struct ScreenshotState {
    pub session: Mutex<Option<ActiveSession>>,
    pub thumbs: Mutex<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotSessionMeta {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub targets: Vec<DetectTarget>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub created_at: i64,
    pub thumb: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotHistory {
    pub dir: String,
    pub default_dir: String,
    pub custom_dir: bool,
    pub total: usize,
    pub items: Vec<ScreenshotItem>,
}

struct CapturedDesktop {
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    scale: f64,
    rgba: Vec<u8>,
    targets: Vec<DetectTarget>,
}

struct MonitorSnap {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
    monitor: xcap::Monitor,
}

struct BusyGuard;

impl Drop for BusyGuard {
    fn drop(&mut self) {
        OVERLAY_BUSY.store(false, Ordering::SeqCst);
    }
}

pub fn default_dir() -> PathBuf {
    unsafe {
        if let Ok(pwstr) = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) {
            let text = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
            if let Some(base) = text {
                let trimmed = base.trim();
                if !trimmed.is_empty() {
                    return PathBuf::from(trimmed).join("lumen").join("screenshot");
                }
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("Pictures")
                .join("lumen")
                .join("screenshot");
        }
    }
    std::env::temp_dir().join("lumen").join("screenshot")
}

pub fn effective_dir(prefs: &WindowPrefs) -> (PathBuf, bool) {
    let custom = prefs.screenshot_dir.trim();
    if custom.is_empty() {
        (default_dir(), false)
    } else {
        (PathBuf::from(custom), true)
    }
}

fn current_effective_dir(app: &AppHandle) -> (PathBuf, bool) {
    app.try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            effective_dir(&prefs)
        })
        .unwrap_or_else(|| (default_dir(), false))
}

fn unique_png_path(dir: &Path) -> PathBuf {
    let lt = unsafe { GetLocalTime() };
    let stem = format!(
        "lumen_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        lt.wYear, lt.wMonth, lt.wDay, lt.wHour, lt.wMinute, lt.wSecond
    );
    let primary = dir.join(format!("{stem}.png"));
    if !primary.exists() {
        return primary;
    }
    for index in 1..=9999 {
        let candidate = dir.join(format!("{stem}_{index}.png"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}_{}.png", crate::core::models::now_ms()))
}

fn is_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            )
        })
}

fn validate_screenshot_file(dir: &Path, raw_path: &str) -> Result<PathBuf, String> {
    let canon_dir = fs::canonicalize(dir)
        .map_err(|_| "Папка скриншотов не найдена".to_string())?;
    let canon_file = fs::canonicalize(raw_path)
        .map_err(|_| "Файл скриншота не найден".to_string())?;
    if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() || !is_image_ext(&canon_file) {
        return Err("Некорректный путь к скриншоту".into());
    }
    Ok(canon_file)
}

fn open_in_explorer(path: &Path, select_file: bool) {
    if select_file {
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg(format!("/select,{}", path.to_string_lossy()))
            .creation_flags(0x0800_0000);
        let _ = cmd.spawn();
    } else {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", &path.to_string_lossy()])
            .creation_flags(0x0800_0000);
        let _ = cmd.spawn();
    }
}

fn monitor_info(monitor: xcap::Monitor) -> Result<MonitorSnap, String> {
    Ok(MonitorSnap {
        x: monitor.x().map_err(|e| e.to_string())?,
        y: monitor.y().map_err(|e| e.to_string())?,
        width: monitor.width().map_err(|e| e.to_string())?,
        height: monitor.height().map_err(|e| e.to_string())?,
        scale: f64::from(monitor.scale_factor().map_err(|e| e.to_string())?).max(1.0),
        monitor,
    })
}

fn cursor_pos() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

fn blit_rgba(dst: &mut RgbaImage, src: &RgbaImage, dst_x: i32, dst_y: i32) {
    let dst_w = dst.width() as i32;
    let dst_h = dst.height() as i32;
    let src_w = src.width() as i32;
    let src_h = src.height() as i32;
    let dst_raw = dst.as_mut();
    let src_raw = src.as_raw();

    for sy in 0..src_h {
        let ty = dst_y + sy;
        if ty < 0 || ty >= dst_h {
            continue;
        }
        let x_start = (-dst_x).max(0);
        let x_end = (dst_w - dst_x).min(src_w);
        if x_end <= x_start {
            continue;
        }
        let copy_px = (x_end - x_start) as usize;
        let src_off = ((sy as usize) * (src_w as usize) + (x_start as usize)) * 4;
        let dst_off = ((ty as usize) * (dst_w as usize) + ((dst_x + x_start) as usize)) * 4;
        dst_raw[dst_off..dst_off + copy_px * 4]
            .copy_from_slice(&src_raw[src_off..src_off + copy_px * 4]);
    }
}

fn capture_desktop(skip_hwnds: &[isize]) -> Result<CapturedDesktop, String> {
    let (cx, cy) = cursor_pos();
    let raw_monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mut monitors = Vec::with_capacity(raw_monitors.len());
    for m in raw_monitors {
        monitors.push(monitor_info(m)?);
    }
    if monitors.is_empty() {
        return Err("Мониторы не найдены".into());
    }

    let first_scale = monitors[0].scale;
    let same_scale = monitors
        .iter()
        .all(|m| (m.scale - first_scale).abs() <= 0.01);

    let min_x = monitors.iter().map(|m| m.x).min().unwrap_or(0);
    let min_y = monitors.iter().map(|m| m.y).min().unwrap_or(0);
    let max_x = monitors
        .iter()
        .map(|m| m.x.saturating_add(m.width as i32))
        .max()
        .unwrap_or(0);
    let max_y = monitors
        .iter()
        .map(|m| m.y.saturating_add(m.height as i32))
        .max()
        .unwrap_or(0);
    let total_w = max_x.saturating_sub(min_x);
    let total_h = max_y.saturating_sub(min_y);

    let (origin_x, origin_y, width, height, scale, rgba) =
        if same_scale && total_w > 0 && total_h > 0 && total_w <= MAX_VIRTUAL_SIDE && total_h <= MAX_VIRTUAL_SIDE {
            let mut canvas =
                RgbaImage::from_pixel(total_w as u32, total_h as u32, image::Rgba([0, 0, 0, 255]));
            for m in &monitors {
                let shot = m.monitor.capture_image().map_err(|e| e.to_string())?;
                blit_rgba(&mut canvas, &shot, m.x - min_x, m.y - min_y);
            }
            (
                min_x,
                min_y,
                canvas.width(),
                canvas.height(),
                first_scale,
                canvas.into_raw(),
            )
        } else {
            let chosen = monitors
                .iter()
                .find(|m| {
                    cx >= m.x
                        && cy >= m.y
                        && cx < m.x.saturating_add(m.width as i32)
                        && cy < m.y.saturating_add(m.height as i32)
                })
                .unwrap_or(&monitors[0]);
            let shot = chosen.monitor.capture_image().map_err(|e| e.to_string())?;
            (
                chosen.x,
                chosen.y,
                shot.width(),
                shot.height(),
                chosen.scale,
                shot.into_raw(),
            )
        };

    let targets = collect_targets(
        origin_x,
        origin_y,
        width as i32,
        height as i32,
        skip_hwnds,
        cx,
        cy,
    );

    Ok(CapturedDesktop {
        origin_x,
        origin_y,
        width,
        height,
        scale,
        rgba,
        targets,
    })
}

fn collect_lumen_hwnds(app: &AppHandle) -> Vec<isize> {
    app.webview_windows()
        .values()
        .filter_map(|w| w.hwnd().ok().map(|h| h.0 as isize))
        .collect()
}

fn hide_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }
}

fn finish_session(app: &AppHandle, reopen_only_if_flagged: bool) {
    let reopen = app
        .try_state::<ScreenshotState>()
        .and_then(|ss| guard(&ss.session).take())
        .is_some_and(|s| s.reopen_main);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        hide_overlay_window(&handle);
        if reopen_only_if_flagged && reopen {
            window::open(&handle, "capture");
        }
    });
    OVERLAY_BUSY.store(false, Ordering::SeqCst);
}

fn start_capture_worker(app: AppHandle, reopen_main: bool, hide_delay_ms: u64) {
    thread::spawn(move || {
        let mut guard_busy = Some(BusyGuard);
        if hide_delay_ms > 0 {
            thread::sleep(Duration::from_millis(hide_delay_ms));
        }
        let skip = collect_lumen_hwnds(&app);
        let captured = match capture_desktop(&skip) {
            Ok(data) => data,
            Err(err) => {
                debug::note("error", format!("скриншот: {err}"));
                let _ = app.emit("screen-toast", format!("Не удалось снять экран: {err}"));
                if reopen_main {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || window::open(&handle, "capture"));
                }
                return;
            }
        };

        let seq = SESSION_SEQ.fetch_add(1, Ordering::SeqCst);
        let meta = ScreenshotSessionMeta {
            seq,
            width: captured.width,
            height: captured.height,
            scale: captured.scale,
            targets: captured.targets.clone(),
        };

        if let Some(ss) = app.try_state::<ScreenshotState>() {
            *guard(&ss.session) = Some(ActiveSession {
                seq,
                origin_x: captured.origin_x,
                origin_y: captured.origin_y,
                width: captured.width,
                height: captured.height,
                scale: captured.scale,
                rgba: captured.rgba,
                targets: captured.targets,
                reopen_main,
            });
        } else {
            return;
        }

        // Keep OVERLAY_BUSY true until reveal/cancel/save completes.
        std::mem::forget(guard_busy.take());
        if let Some(win) = app.get_webview_window("screenshot") {
            if win.emit("screenshot-session", &meta).is_err() {
                let _ = app.emit("screenshot-session", &meta);
            }
        } else {
            let _ = app.emit("screenshot-session", &meta);
        }
    });
}

fn try_acquire_overlay(app: &AppHandle) -> bool {
    let now = crate::core::models::now_ms().max(0) as u64;
    if OVERLAY_BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        OVERLAY_STARTED_MS.store(now, Ordering::SeqCst);
        return true;
    }
    let visible = app
        .get_webview_window("screenshot")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let started = OVERLAY_STARTED_MS.load(Ordering::SeqCst);
    if !visible && now.saturating_sub(started) > 3000 {
        OVERLAY_STARTED_MS.store(now, Ordering::SeqCst);
        OVERLAY_BUSY.store(true, Ordering::SeqCst);
        return true;
    }
    false
}

pub fn start_from_hotkey(app: &AppHandle) {
    if !catalog::enabled(app, "capture") {
        return;
    }
    if !try_acquire_overlay(app) {
        return;
    }
    start_capture_worker(app.clone(), false, 0);
}

pub fn cancel_overlay(app: &AppHandle) {
    if let Some(ss) = app.try_state::<ScreenshotState>() {
        *guard(&ss.session) = None;
    }
    hide_overlay_window(app);
    OVERLAY_BUSY.store(false, Ordering::SeqCst);
}

fn decode_png_rgba(png_base64: &str) -> Result<(Vec<u8>, RgbaImage), String> {
    let clean = png_base64
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or_else(|| png_base64.trim());
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean)
        .map_err(|e| format!("Некорректные данные PNG: {e}"))?;
    let img = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .map_err(|e| format!("Не удалось прочитать PNG: {e}"))?
        .to_rgba8();
    Ok((bytes, img))
}

fn set_clipboard_dib_on_main(app: &AppHandle, dib: Vec<u8>) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };

    const CF_DIB: u32 = 8;
    let owner_hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));

    unsafe {
        let mut opened = false;
        let mut last_open_err = String::new();
        for _ in 0..8 {
            match OpenClipboard(owner_hwnd) {
                Ok(()) => {
                    opened = true;
                    break;
                }
                Err(err) => {
                    last_open_err = err.to_string();
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
        if !opened && owner_hwnd.is_some() && OpenClipboard(None).is_ok() {
            opened = true;
        }
        if !opened {
            return Err(format!("Буфер обмена занят: {last_open_err}"));
        }

        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("Не удалось очистить буфер: {e}"))?;
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, dib.len())
                .map_err(|e| format!("Ошибка памяти буфера: {e}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = GlobalFree(Some(hmem));
                return Err("Не удалось заблокировать память буфера".into());
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr.cast::<u8>(), dib.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(CF_DIB, Some(HANDLE(hmem.0))) {
                let _ = GlobalFree(Some(hmem));
                return Err(format!("Не удалось записать изображение в буфер: {err}"));
            }
            Ok(())
        })();

        let _ = CloseClipboard();
        res
    }
}

async fn copy_dib_to_clipboard(app: &AppHandle, dib: Vec<u8>) -> Result<(), String> {
    let handle = app.clone();
    run_on_main(app, move || set_clipboard_dib_on_main(&handle, dib)).await?
}

fn thumb_cache_key(path: &Path, modified_ms: i64, size: u64) -> String {
    format!("{}|{modified_ms}|{size}", path.to_string_lossy())
}

fn build_thumb(ss: &ScreenshotState, path: &Path, modified_ms: i64, size: u64) -> Option<(u32, u32, String)> {
    let (w, h) = image::image_dimensions(path).ok()?;
    let key = thumb_cache_key(path, modified_ms, size);
    if let Some(hit) = guard(&ss.thumbs).get(&key).cloned() {
        return Some((w, h, hit));
    }
    let img = image::open(path).ok()?.to_rgba8();
    let thumb = if img.width() > 360 {
        let th = ((img.height() as f32) * 360.0 / img.width() as f32)
            .round()
            .max(1.0) as u32;
        image::imageops::resize(&img, 360, th, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let data = jpeg_preview(&thumb).ok()?;
    let mut cache = guard(&ss.thumbs);
    if cache.len() >= MAX_THUMB_CACHE {
        cache.clear();
    }
    cache.insert(key, data.clone());
    Some((w, h, data))
}

fn modified_ms_of(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub async fn screenshot_begin(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    if !try_acquire_overlay(&app) {
        return Err("Режим скриншота уже открыт".into());
    }
    let handle = app.clone();
    let was_visible = run_on_main(&app, move || {
        let visible = handle
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if visible {
            window::hide_main(&handle);
        }
        visible
    })
    .await
    .unwrap_or(false);
    start_capture_worker(app, was_visible, if was_visible { 110 } else { 0 });
    Ok(())
}

#[tauri::command]
pub fn screenshot_pending(ss: State<'_, ScreenshotState>) -> Option<ScreenshotSessionMeta> {
    guard(&ss.session).as_ref().map(|s| ScreenshotSessionMeta {
        seq: s.seq,
        width: s.width,
        height: s.height,
        scale: s.scale,
        targets: s.targets.clone(),
    })
}

#[tauri::command]
pub fn screenshot_frame(
    ss: State<'_, ScreenshotState>,
    seq: u64,
) -> Result<tauri::ipc::Response, String> {
    let slot = guard(&ss.session);
    let session = slot.as_ref().ok_or("Сессия скриншота не найдена")?;
    if session.seq != seq {
        return Err("Сессия скриншота устарела".into());
    }
    Ok(tauri::ipc::Response::new(session.rgba.clone()))
}

#[tauri::command]
pub async fn screenshot_reveal(app: AppHandle, seq: u64) -> Result<(), String> {
    let geom = {
        let ss = app.state::<ScreenshotState>();
        let slot = guard(&ss.session);
        let session = slot.as_ref().ok_or("Сессия скриншота не найдена")?;
        if session.seq != seq {
            return Err("Сессия скриншота устарела".into());
        }
        (
            session.origin_x,
            session.origin_y,
            session.width,
            session.height,
        )
    };
    let handle = app.clone();
    run_on_main(&app, move || {
        let win = handle
            .get_webview_window("screenshot")
            .ok_or_else(|| "Окно скриншота не найдено".to_string())?;
        window::fit_shape(&win, false);
        let _ = win.set_position(PhysicalPosition::new(geom.0, geom.1));
        let _ = win.set_size(PhysicalSize::new(geom.2, geom.3));
        let raw = win.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(raw.0);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                geom.0,
                geom.1,
                geom.2 as i32,
                geom.3 as i32,
                SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            );
        }
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        Ok::<(), String>(())
    })
    .await?
}

#[tauri::command]
pub fn screenshot_cancel(app: AppHandle) -> Result<(), String> {
    finish_session(&app, true);
    Ok(())
}

#[tauri::command]
pub async fn screenshot_save(
    app: AppHandle,
    png_base64: String,
    copy_to_clipboard: bool,
) -> Result<ScreenshotItem, String> {
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    let handle = app.clone();
    let (item, dib) = off_ui(move || {
        let (bytes, img) = decode_png_rgba(&png_base64)?;
        let width = img.width();
        let height = img.height();
        let (dir, _) = current_effective_dir(&handle);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", dir.display()))?;
        let path = unique_png_path(&dir);
        fs::write(&path, &bytes).map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
        let size_bytes = bytes.len() as u64;
        let dib = if copy_to_clipboard {
            Some(crate::features::phone_companion::build_cf_dib(
                width,
                height,
                img.as_raw(),
            )?)
        } else {
            None
        };

        let meta = fs::metadata(&path).ok();
        let created_at = meta
            .as_ref()
            .map(modified_ms_of)
            .unwrap_or_else(crate::core::models::now_ms);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("screenshot.png")
            .to_string();
        let thumb = {
            let thumb_img = if img.width() > 360 {
                let th = ((img.height() as f32) * 360.0 / img.width() as f32)
                    .round()
                    .max(1.0) as u32;
                image::imageops::resize(&img, 360, th, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            jpeg_preview(&thumb_img).unwrap_or_default()
        };
        if !thumb.is_empty() {
            if let Some(ss) = handle.try_state::<ScreenshotState>() {
                let key = thumb_cache_key(&path, created_at, size_bytes);
                guard(&ss.thumbs).insert(key, thumb.clone());
            }
        }

        let item = ScreenshotItem {
            id: path.to_string_lossy().to_string(),
            name,
            path: path.to_string_lossy().to_string(),
            width,
            height,
            size_bytes,
            created_at,
            thumb,
        };
        Ok::<_, String>((item, dib))
    })
    .await??;

    let mut copied = false;
    if let Some(dib_bytes) = dib {
        match copy_dib_to_clipboard(&app, dib_bytes).await {
            Ok(()) => copied = true,
            Err(err) => debug::note("error", format!("буфер скриншота: {err}")),
        }
    }

    finish_session(&app, true);
    let _ = app.emit("screenshot-history-changed", ());
    let notice = if copied {
        format!("{} · скопировано", item.name)
    } else {
        item.name.clone()
    };
    window::show_notice(&app, "Скриншот сохранён", &notice, true);
    Ok(item)
}

#[tauri::command]
pub async fn screenshot_copy_only(app: AppHandle, png_base64: String) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    let (dims, dib) = off_ui(move || {
        let (_, img) = decode_png_rgba(&png_base64)?;
        let dims = format!("{}×{}", img.width(), img.height());
        let dib = crate::features::phone_companion::build_cf_dib(
            img.width(),
            img.height(),
            img.as_raw(),
        )?;
        Ok::<_, String>((dims, dib))
    })
    .await??;

    copy_dib_to_clipboard(&app, dib).await?;
    finish_session(&app, true);
    window::show_notice(&app, "Скопировано", &dims, true);
    Ok(())
}

#[tauri::command]
pub async fn screenshot_ocr_png(app: AppHandle, png_base64: String) -> Result<OcrResult, String> {
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    let handle = app.clone();
    off_ui(move || {
        let (bytes, img) = decode_png_rgba(&png_base64)?;
        let preview = jpeg_preview(&img)?;
        let result = match recognize_png(&bytes) {
            Ok(text) => {
                let error = if text.trim().is_empty() {
                    Some("В области не нашлось текста".into())
                } else {
                    None
                };
                OcrResult {
                    text,
                    preview,
                    error,
                }
            }
            Err(err) => OcrResult {
                text: String::new(),
                preview,
                error: Some(err),
            },
        };
        finish_session(&handle, false);
        let _ = handle.emit("screenshot-ocr-result", &result);
        let open_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            window::open(&open_handle, "capture");
        });
        Ok(result)
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_list(
    app: AppHandle,
    limit: Option<usize>,
) -> Result<ScreenshotHistory, String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, custom_dir) = current_effective_dir(&handle);
        let default_dir_str = default_dir().to_string_lossy().to_string();
        let dir_str = dir.to_string_lossy().to_string();
        if !dir.exists() {
            return Ok(ScreenshotHistory {
                dir: dir_str,
                default_dir: default_dir_str,
                custom_dir,
                total: 0,
                items: Vec::new(),
            });
        }
        let mut entries: Vec<(PathBuf, i64, u64)> = Vec::new();
        let read = fs::read_dir(&dir)
            .map_err(|e| format!("Не удалось прочитать папку скриншотов: {e}"))?;
        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_image_ext(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            entries.push((path, modified_ms_of(&meta), meta.len()));
        }
        entries.sort_by(|a, b| b.1.cmp(&a.1));
        let total = entries.len();
        let cap = limit.unwrap_or(DEFAULT_HISTORY_LIMIT).clamp(1, 200);
        let ss = handle.state::<ScreenshotState>();
        let mut items = Vec::with_capacity(entries.len().min(cap));
        for (path, created_at, size_bytes) in entries.into_iter().take(cap) {
            let Some((width, height, thumb)) = build_thumb(&ss, &path, created_at, size_bytes) else {
                continue;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("screenshot")
                .to_string();
            let path_str = path.to_string_lossy().to_string();
            items.push(ScreenshotItem {
                id: path_str.clone(),
                name,
                path: path_str,
                width,
                height,
                size_bytes,
                created_at,
                thumb,
            });
        }
        Ok(ScreenshotHistory {
            dir: dir_str,
            default_dir: default_dir_str,
            custom_dir,
            total,
            items,
        })
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_read(app: AppHandle, path: String) -> Result<String, String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        let valid = validate_screenshot_file(&dir, &path)?;
        let bytes = fs::read(&valid).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
        let mime = match valid
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            _ => "image/png",
        };
        Ok(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_copy_file(app: AppHandle, path: String) -> Result<(), String> {
    let handle = app.clone();
    let dib = off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        let valid = validate_screenshot_file(&dir, &path)?;
        let img = image::open(&valid)
            .map_err(|e| format!("Не удалось открыть изображение: {e}"))?
            .to_rgba8();
        crate::features::phone_companion::build_cf_dib(img.width(), img.height(), img.as_raw())
    })
    .await??;
    copy_dib_to_clipboard(&app, dib).await
}

#[tauri::command]
pub async fn screenshot_ocr_file(app: AppHandle, path: String) -> Result<OcrResult, String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        let valid = validate_screenshot_file(&dir, &path)?;
        let img = image::open(&valid)
            .map_err(|e| format!("Не удалось открыть изображение: {e}"))?
            .to_rgba8();
        let preview = jpeg_preview(&img)?;
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        match recognize_png(png.get_ref()) {
            Ok(text) => {
                let error = if text.trim().is_empty() {
                    Some("На скриншоте не нашлось текста".into())
                } else {
                    None
                };
                Ok(OcrResult {
                    text,
                    preview,
                    error,
                })
            }
            Err(err) => Ok(OcrResult {
                text: String::new(),
                preview,
                error: Some(err),
            }),
        }
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_open_file(
    app: AppHandle,
    path: String,
    reveal: Option<bool>,
) -> Result<(), String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        let valid = validate_screenshot_file(&dir, &path)?;
        open_in_explorer(&valid, reveal.unwrap_or(true));
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_delete_file(app: AppHandle, path: String) -> Result<(), String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        let valid = validate_screenshot_file(&dir, &path)?;
        fs::remove_file(&valid).map_err(|e| format!("Не удалось удалить файл: {e}"))?;
        if let Some(ss) = handle.try_state::<ScreenshotState>() {
            let needle = format!("{}|", valid.to_string_lossy());
            guard(&ss.thumbs).retain(|k, _| !k.starts_with(&needle));
        }
        let _ = handle.emit("screenshot-history-changed", ());
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn screenshot_open_dir(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    off_ui(move || {
        let (dir, _) = current_effective_dir(&handle);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Не удалось открыть папку {}: {e}", dir.display()))?;
        open_in_explorer(&dir, false);
        Ok(())
    })
    .await?
}

fn pick_folder_dialog_blocking() -> Result<Option<String>, String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    const ERROR_CANCELLED_HRESULT: i32 = 0x8007_04C7u32 as i32;

    let (tx, rx) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("lumen-screenshot-folder".into())
        .spawn(move || {
            let res = unsafe {
                let com_res = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let result = (|| -> Result<Option<String>, String> {
                    let dialog: IFileOpenDialog =
                        CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
                            .map_err(|e| format!("Не удалось открыть выбор папки: {e}"))?;
                    let opts = dialog.GetOptions().map_err(|e| e.to_string())?;
                    dialog
                        .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                        .map_err(|e| e.to_string())?;
                    match dialog.Show(None) {
                        Ok(()) => {}
                        Err(err) if err.code().0 == ERROR_CANCELLED_HRESULT => return Ok(None),
                        Err(err) => return Err(format!("Ошибка выбора папки: {err}")),
                    }
                    let item = dialog.GetResult().map_err(|e| e.to_string())?;
                    let raw_ptr = item
                        .GetDisplayName(SIGDN_FILESYSPATH)
                        .map_err(|e| e.to_string())?;
                    let chosen = raw_ptr.to_string().map_err(|e| e.to_string());
                    CoTaskMemFree(Some(raw_ptr.0 as *const std::ffi::c_void));
                    Ok(Some(chosen?))
                })();
                if com_res.is_ok() {
                    CoUninitialize();
                }
                result
            };
            let _ = tx.send(res);
        })
        .map_err(|e| format!("Не удалось запустить диалог выбора папки: {e}"))?;
    rx.recv()
        .map_err(|_| "Диалог выбора папки завершился неожиданно".to_string())?
}

#[tauri::command]
pub async fn screenshot_pick_dir() -> Result<Option<String>, String> {
    off_ui(pick_folder_dialog_blocking).await?
}

#[tauri::command]
pub async fn screenshot_set_dir(
    app: AppHandle,
    path: Option<String>,
) -> Result<WindowPrefs, String> {
    let handle = app.clone();
    off_ui(move || {
        let normalized = path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_default();
        if !normalized.is_empty() {
            fs::create_dir_all(&normalized)
                .map_err(|e| format!("Не удалось использовать эту папку: {e}"))?;
        }
        let state = handle.state::<AppState>();
        let snapshot = {
            let mut prefs = guard(&state.prefs);
            prefs.screenshot_dir = normalized;
            let snap = prefs.clone();
            window::write_prefs(&state.root, &snap)?;
            snap
        };
        if let Some(ss) = handle.try_state::<ScreenshotState>() {
            guard(&ss.thumbs).clear();
        }
        let _ = handle.emit("screenshot-history-changed", ());
        Ok(snapshot)
    })
    .await?
}
