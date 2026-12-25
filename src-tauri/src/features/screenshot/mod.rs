pub mod backdrop;
pub mod detect;

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetCursorPos, GetForegroundWindow,
    GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow,
    ASFW_ANY, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
};

use self::detect::{collect_fast_targets, collect_uia_targets, DetectTarget, FastDetectResult};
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
    pub started_at: Instant,
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub bgra: Arc<Vec<u8>>,
    pub targets: Vec<DetectTarget>,
    pub reopen_main: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub struct ScreenshotState {
    pub session: Mutex<Option<ActiveSession>>,
    pub thumbs: Mutex<HashMap<String, String>>,
}

static SHOT_IDLE_GEN: AtomicU64 = AtomicU64::new(0);
static SHOT_WARMUP_ACTIVE: AtomicBool = AtomicBool::new(false);
static SHOT_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static SHOT_BUILD_LOCK: Mutex<()> = Mutex::new(());

const SHOT_IDLE_SLEEP: Duration = Duration::from_secs(5);

fn record_shot_hwnd(win: &tauri::WebviewWindow) {
    let raw = win.hwnd().ok().map(|h| h.0 as isize).unwrap_or(0);
    SHOT_HWND.store(raw, Ordering::Release);
}

fn is_shot_visible_fast() -> bool {
    let raw = SHOT_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(raw as *mut std::ffi::c_void)).as_bool() }
}

pub(crate) fn cache_stats(ss: &ScreenshotState) -> (usize, usize) {
    let mut entries = 0usize;
    let mut bytes = backdrop::frame_bytes();
    if let Some(sess) = guard(&ss.session).as_ref() {
        entries += 1;
        bytes += sess.bgra.len();
    }
    let cache = guard(&ss.thumbs);
    entries += cache.len();
    bytes += cache.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>();
    (entries, bytes)
}

pub(crate) fn clear_thumb_cache(ss: &ScreenshotState) {
    let mut cache = guard(&ss.thumbs);
    cache.clear();
    cache.shrink_to_fit();
}

fn ensure_overlay_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let _build_guard = guard(&SHOT_BUILD_LOCK);
    if let Some(existing) = app.get_webview_window("screenshot") {
        record_shot_hwnd(&existing);
        return Some(existing);
    }
    let built = tauri::WebviewWindowBuilder::new(
        app,
        "screenshot",
        tauri::WebviewUrl::App("index.html?screenshot=1".into()),
    )
    .title("Скриншот")
    .inner_size(800.0, 600.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    record_shot_hwnd(&built);
    let handle = app.clone();
    built.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            cancel_overlay(&handle);
        }
        tauri::WindowEvent::Destroyed => {
            SHOT_HWND.store(0, Ordering::Release);
        }
        _ => {}
    });
    Some(built)
}

pub fn warmup(app: AppHandle) {
    if SHOT_WARMUP_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(3));
        if catalog::enabled(&app, "capture")
            && !OVERLAY_BUSY.load(Ordering::SeqCst)
            && app.get_webview_window("screenshot").is_none()
        {
            let _ = ensure_overlay_window(&app);
            window::webview_power::schedule_idle_sleep(
                &app,
                "screenshot",
                &SHOT_IDLE_GEN,
                Duration::from_secs(4),
            );
        }
        SHOT_WARMUP_ACTIVE.store(false, Ordering::SeqCst);
    });
}

pub fn destroy_if_idle(app: &AppHandle) {
    if OVERLAY_BUSY.load(Ordering::SeqCst) {
        return;
    }
    SHOT_IDLE_GEN.fetch_add(1, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("screenshot") {
        if !win.is_visible().unwrap_or(false) {
            let _ = win.destroy();
            SHOT_HWND.store(0, Ordering::Release);
        }
    }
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
pub struct ScreenshotTargetsUpdate {
    pub seq: u64,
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

struct CaptureTiming {
    monitors_ms: f64,
    bitblt_ms: f64,
    getdibits_ms: f64,
    swizzle_ms: f64,
    fast_detect_ms: f64,
    fast_join_wait_ms: f64,
}

struct CapturedDesktop {
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    scale: f64,
    bgra: Arc<Vec<u8>>,
    fast: FastDetectResult,
    timing: CaptureTiming,
}

fn elapsed_ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

#[derive(Clone, Copy)]
struct MonitorRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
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

fn collect_monitors(app: &AppHandle) -> Result<Vec<MonitorRect>, String> {
    if let Ok(list) = app.available_monitors() {
        if !list.is_empty() {
            return Ok(list
                .into_iter()
                .map(|m| {
                    let pos = m.position();
                    let size = m.size();
                    MonitorRect {
                        x: pos.x,
                        y: pos.y,
                        width: size.width,
                        height: size.height,
                        scale: m.scale_factor().max(1.0),
                    }
                })
                .collect());
        }
    }
    let raw_monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mut monitors = Vec::with_capacity(raw_monitors.len());
    for m in raw_monitors {
        monitors.push(MonitorRect {
            x: m.x().map_err(|e| e.to_string())?,
            y: m.y().map_err(|e| e.to_string())?,
            width: m.width().map_err(|e| e.to_string())?,
            height: m.height().map_err(|e| e.to_string())?,
            scale: f64::from(m.scale_factor().map_err(|e| e.to_string())?).max(1.0),
        });
    }
    Ok(monitors)
}

fn cursor_pos() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

fn force_opaque_alpha_inplace(buf: &mut [u8]) {
    const ALPHA_MASK: u64 = 0xFF00_0000_FF00_0000;
    let (prefix, words, suffix) = unsafe { buf.align_to_mut::<u64>() };
    if prefix.len() % 4 == 0 {
        for px in prefix.chunks_exact_mut(4) {
            px[3] = 0xFF;
        }
        for w in words {
            *w |= ALPHA_MASK;
        }
        for px in suffix.chunks_exact_mut(4) {
            px[3] = 0xFF;
        }
    } else {
        for px in buf.chunks_exact_mut(4) {
            px[3] = 0xFF;
        }
    }
}

fn bgra_to_rgba_bytes(bgra: &[u8]) -> Vec<u8> {
    let mut out = bgra.to_vec();
    const GA_MASK: u64 = 0xFF00_FF00_FF00_FF00;
    const R_MASK: u64 = 0x00FF_0000_00FF_0000;
    const B_MASK: u64 = 0x0000_00FF_0000_00FF;
    let (prefix, words, suffix) = unsafe { out.align_to_mut::<u64>() };
    if prefix.len() % 4 == 0 {
        for px in prefix.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 0xFF;
        }
        for w in words {
            let v = *w;
            *w = (v & GA_MASK) | ((v & R_MASK) >> 16) | ((v & B_MASK) << 16) | 0xFF00_0000_FF00_0000;
        }
        for px in suffix.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 0xFF;
        }
    } else {
        for px in out.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 0xFF;
        }
    }
    out
}

fn capture_rect_bgra(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, f64, f64, f64), String> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ,
        SRCCOPY,
    };

    let w = i32::try_from(width).map_err(|_| "Слишком большая ширина экрана".to_string())?;
    let h = i32::try_from(height).map_err(|_| "Слишком большая высота экрана".to_string())?;
    if w <= 0 || h <= 0 {
        return Err("Некорректный размер области экрана".into());
    }
    let byte_len = (w as usize)
        .checked_mul(h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "Переполнение буфера экрана".to_string())?;

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("Не удалось получить DC экрана".into());
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return Err("Не удалось создать совместимый DC".into());
        }
        let hbmp = CreateCompatibleBitmap(hdc_screen, w, h);
        if hbmp.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return Err("Не удалось создать bitmap экрана".into());
        }
        let prev_obj = SelectObject(hdc_mem, HGDIOBJ(hbmp.0));
        let t_blt = Instant::now();
        let blt_res = BitBlt(hdc_mem, 0, 0, w, h, Some(hdc_screen), x, y, SRCCOPY);
        let bitblt_ms = elapsed_ms(t_blt);
        let mut buf = vec![0u8; byte_len];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: byte_len as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let t_dib = Instant::now();
        let rows = if blt_res.is_ok() {
            GetDIBits(
                hdc_mem,
                hbmp,
                0,
                h as u32,
                Some(buf.as_mut_ptr().cast()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let getdibits_ms = elapsed_ms(t_dib);
        if !prev_obj.is_invalid() {
            SelectObject(hdc_mem, prev_obj);
        }
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        blt_res.map_err(|e| format!("BitBlt: {e}"))?;
        if rows == 0 {
            return Err("Не удалось прочитать пиксели экрана".into());
        }
        let t_swizzle = Instant::now();
        force_opaque_alpha_inplace(&mut buf);
        let swizzle_ms = elapsed_ms(t_swizzle);
        Ok((buf, bitblt_ms, getdibits_ms, swizzle_ms))
    }
}

fn capture_desktop(
    app: &AppHandle,
    skip_hwnds: Vec<isize>,
) -> Result<(CapturedDesktop, i32, i32), String> {
    let (cx, cy) = cursor_pos();
    let t_mon = Instant::now();
    let monitors = collect_monitors(app)?;
    let monitors_ms = elapsed_ms(t_mon);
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

    let (origin_x, origin_y, width, height, scale) =
        if same_scale && total_w > 0 && total_h > 0 && total_w <= MAX_VIRTUAL_SIDE && total_h <= MAX_VIRTUAL_SIDE {
            (min_x, min_y, total_w as u32, total_h as u32, first_scale)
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
            (chosen.x, chosen.y, chosen.width, chosen.height, chosen.scale)
        };

    // Захват пикселей и быстрый сбор HWND-окон идут параллельно.
    let fast_handle = thread::spawn(move || {
        let t_fast = Instant::now();
        let res = collect_fast_targets(origin_x, origin_y, width as i32, height as i32, &skip_hwnds);
        (res, elapsed_ms(t_fast))
    });
    let (bgra, bitblt_ms, getdibits_ms, swizzle_ms) =
        capture_rect_bgra(origin_x, origin_y, width, height)?;
    let t_join = Instant::now();
    let (fast, fast_detect_ms) = fast_handle.join().unwrap_or_else(|_| {
        let t_fast = Instant::now();
        let res = collect_fast_targets(origin_x, origin_y, width as i32, height as i32, &[]);
        (res, elapsed_ms(t_fast))
    });
    let fast_join_wait_ms = elapsed_ms(t_join);

    Ok((
        CapturedDesktop {
            origin_x,
            origin_y,
            width,
            height,
            scale,
            bgra: Arc::new(bgra),
            fast,
            timing: CaptureTiming {
                monitors_ms,
                bitblt_ms,
                getdibits_ms,
                swizzle_ms,
                fast_detect_ms,
                fast_join_wait_ms,
            },
        },
        cx,
        cy,
    ))
}

fn collect_lumen_hwnds(app: &AppHandle) -> Vec<isize> {
    let mut hwnds: Vec<isize> = app
        .webview_windows()
        .values()
        .filter_map(|w| w.hwnd().ok().map(|h| h.0 as isize))
        .collect();
    if let Some(bg) = backdrop::hwnd_raw() {
        hwnds.push(bg);
    }
    hwnds
}

fn prepare_overlay_window(win: &tauri::WebviewWindow, geom: (i32, i32, u32, u32)) {
    let same_pos = win
        .outer_position()
        .ok()
        .is_some_and(|p| p.x == geom.0 && p.y == geom.1);
    let same_size = win
        .outer_size()
        .ok()
        .is_some_and(|s| s.width == geom.2 && s.height == geom.3);
    if !same_pos {
        let _ = win.set_position(PhysicalPosition::new(geom.0, geom.1));
    }
    if !same_size {
        let _ = win.set_size(PhysicalSize::new(geom.2, geom.3));
    }
    window::fit_shape(win, false);
}

fn force_foreground_focus(hwnd: HWND) {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg = GetForegroundWindow();
        if fg == hwnd {
            let _ = SetFocus(Some(hwnd));
            return;
        }
        let current_tid = GetCurrentThreadId();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = fg_tid != 0
            && fg_tid != current_tid
            && AttachThreadInput(current_tid, fg_tid, true).as_bool();
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if attached {
            let _ = AttachThreadInput(current_tid, fg_tid, false);
        }
    }
}

fn hide_overlay_window(app: &AppHandle) {
    let mut shot_vis = false;
    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.emit("screenshot-clear", ());
        if let Ok(raw) = win.hwnd() {
            let hwnd = HWND(raw.0);
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        let _ = win.hide();
        if let Ok(raw) = win.hwnd() {
            shot_vis = unsafe { IsWindowVisible(HWND(raw.0)).as_bool() };
        }
    }
    backdrop::hide_on_main();
    let bd_vis = backdrop::hwnd_raw()
        .map(|raw| unsafe { IsWindowVisible(HWND(raw as *mut std::ffi::c_void)).as_bool() })
        .unwrap_or(false);
    debug::note(
        "info",
        format!("[perf:shot] hide_overlay shot_vis={shot_vis} bd_vis={bd_vis}"),
    );
    if let Some(win) = app.get_webview_window("screenshot") {
        window::webview_power::set_low_memory(&win, true);
    }
    window::webview_power::schedule_idle_sleep(app, "screenshot", &SHOT_IDLE_GEN, SHOT_IDLE_SLEEP);
    crate::core::debug::trim_working_set();
}

fn finish_session(app: &AppHandle, reopen_only_if_flagged: bool) {
    let reopen = app
        .try_state::<ScreenshotState>()
        .and_then(|ss| guard(&ss.session).take())
        .is_some_and(|s| s.reopen_main);
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        hide_overlay_window(&handle);
        if reopen_only_if_flagged && reopen {
            window::open(&handle, "capture");
        }
    });
    OVERLAY_BUSY.store(false, Ordering::SeqCst);
}

fn start_capture_worker(
    app: AppHandle,
    reopen_main: bool,
    wait_for_hide: bool,
    started_at: Instant,
    hide_main_ms: f64,
) {
    thread::spawn(move || {
        let mut guard_busy = Some(BusyGuard);
        let t_wait = Instant::now();
        if wait_for_hide {
            unsafe {
                let _ = DwmFlush();
            }
            thread::sleep(Duration::from_millis(16));
        }
        let wait_hide_ms = elapsed_ms(t_wait);
        let skip = collect_lumen_hwnds(&app);
        let (captured, cx, cy) = match capture_desktop(&app, skip) {
            Ok(data) => data,
            Err(err) => {
                debug::note("error", format!("скриншот: {err}"));
                crate::shell::notify::show(
                    &app,
                    crate::shell::notify::NoticeRequest::error("Не удалось снять экран", err)
                        .with_source("Скриншот"),
                );
                if reopen_main {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || window::open(&handle, "capture"));
                }
                return;
            }
        };

        let seq = SESSION_SEQ.fetch_add(1, Ordering::SeqCst);
        let geom = (
            captured.origin_x,
            captured.origin_y,
            captured.width,
            captured.height,
        );
        let meta = ScreenshotSessionMeta {
            seq,
            width: captured.width,
            height: captured.height,
            scale: captured.scale,
            targets: captured.fast.targets.clone(),
        };
        let byte_mb = captured.bgra.len() as f64 / (1024.0 * 1024.0);
        let ct = captured.timing;

        backdrop::set_frame(
            captured.width,
            captured.height,
            Arc::clone(&captured.bgra),
        );

        if let Some(ss) = app.try_state::<ScreenshotState>() {
            *guard(&ss.session) = Some(ActiveSession {
                seq,
                started_at,
                origin_x: captured.origin_x,
                origin_y: captured.origin_y,
                width: captured.width,
                height: captured.height,
                scale: captured.scale,
                bgra: captured.bgra,
                targets: captured.fast.targets.clone(),
                reopen_main,
            });
        } else {
            return;
        }

        // Keep OVERLAY_BUSY true until reveal/cancel/save completes.
        std::mem::forget(guard_busy.take());

        // Сначала безопасно создаём скрытое окно с фонового потока (через CreateWindow, вне Message::Task),
        // затем асинхронно будим WebView2, подгоняем backdrop/геометрию и отправляем событие на главном потоке.
        window::webview_power::cancel_idle_sleep(&SHOT_IDLE_GEN);
        let _ensured = ensure_overlay_window(&app);
        let prep_app = app.clone();
        let meta_for_main = meta.clone();
        let t_dispatch = Instant::now();
        crate::shell::post_to_main(&app, move || {
            let t_prep = Instant::now();
            backdrop::prepare_on_main(geom);
            if let Some(win) = prep_app.get_webview_window("screenshot") {
                window::webview_power::wake(&win);
                prepare_overlay_window(&win, geom);
                if win.emit("screenshot-session", &meta_for_main).is_err() {
                    let _ = prep_app.emit("screenshot-session", &meta_for_main);
                }
            } else {
                let _ = prep_app.emit("screenshot-session", &meta_for_main);
            }
            debug::note(
                "info",
                format!(
                    "[perf:shot] seq={seq} pre_prep_win={:.1}ms",
                    elapsed_ms(t_prep)
                ),
            );
        });

        let dispatch_ms = elapsed_ms(t_dispatch);
        let trigger_to_dispatch_ms = elapsed_ms(started_at);
        debug::note(
            "info",
            format!(
                "[perf:shot] seq={seq} trigger->dispatch={trigger_to_dispatch_ms:.1}ms (hide_main={hide_main_ms:.1} wait_hide={wait_hide_ms:.1} monitors={:.1} bitblt={:.1} getdibits={:.1} swizzle={:.1} fast_detect={:.1} fast_wait={:.1} dispatch={dispatch_ms:.1}) {}x{} ({byte_mb:.1}MB)",
                ct.monitors_ms,
                ct.bitblt_ms,
                ct.getdibits_ms,
                ct.swizzle_ms,
                ct.fast_detect_ms,
                ct.fast_join_wait_ms,
                meta.width,
                meta.height,
            ),
        );

        // UIA-дерево добирается асинхронно и не тормозит старт оверлея.
        let uia_app = app.clone();
        let fast = captured.fast;
        thread::spawn(move || {
            let t_uia = Instant::now();
            let full_targets = collect_uia_targets(fast, cx, cy);
            let uia_ms = elapsed_ms(t_uia);
            let target_count = full_targets.len();
            let should_emit = uia_app.try_state::<ScreenshotState>().is_some_and(|ss| {
                let mut slot = guard(&ss.session);
                if let Some(session) = slot.as_mut().filter(|s| s.seq == seq) {
                    session.targets = full_targets.clone();
                    true
                } else {
                    false
                }
            });
            debug::note(
                "info",
                format!("[perf:shot] seq={seq} uia_detect={uia_ms:.1}ms targets={target_count}"),
            );
            if should_emit {
                let payload = ScreenshotTargetsUpdate {
                    seq,
                    targets: full_targets,
                };
                if let Some(win) = uia_app.get_webview_window("screenshot") {
                    if win.emit("screenshot-targets", &payload).is_err() {
                        let _ = uia_app.emit("screenshot-targets", &payload);
                    }
                } else {
                    let _ = uia_app.emit("screenshot-targets", &payload);
                }
            }
        });
    });
}

fn try_acquire_overlay(_app: &AppHandle) -> bool {
    let now = crate::core::models::now_ms().max(0) as u64;
    if OVERLAY_BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        OVERLAY_STARTED_MS.store(now, Ordering::SeqCst);
        return true;
    }
    let visible = is_shot_visible_fast();
    let started = OVERLAY_STARTED_MS.load(Ordering::SeqCst);
    if !visible && now.saturating_sub(started) > 3000 {
        debug::note(
            "warn",
            format!(
                "[perf:shot] try_acquire recovered stale busy (visible={visible}, age={}ms)",
                now.saturating_sub(started)
            ),
        );
        OVERLAY_STARTED_MS.store(now, Ordering::SeqCst);
        OVERLAY_BUSY.store(true, Ordering::SeqCst);
        return true;
    }
    false
}

pub fn is_overlay_active() -> bool {
    OVERLAY_BUSY.load(Ordering::SeqCst)
}

pub fn start_from_hotkey(app: &AppHandle) {
    if !catalog::enabled(app, "capture") {
        return;
    }
    if !try_acquire_overlay(app) {
        return;
    }
    start_capture_worker(app.clone(), false, false, Instant::now(), 0.0);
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

fn fast_thumb_jpeg(width: u32, height: u32, pixels: &[u8], is_bgra: bool) -> Option<String> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))?;
    if pixels.len() < expected {
        return None;
    }

    let (tw, th) = if width > 360 {
        let th = ((height as f32) * 360.0 / width as f32)
            .round()
            .max(1.0) as u32;
        (360u32, th)
    } else {
        (width, height)
    };

    let (r_off, b_off) = if is_bgra { (2usize, 0usize) } else { (0usize, 2usize) };
    let stride = (width as usize) * 4;
    let mut rgb = Vec::with_capacity((tw as usize) * (th as usize) * 3);

    if tw == width && th == height {
        for px in pixels[..expected].chunks_exact(4) {
            rgb.push(px[r_off]);
            rgb.push(px[1]);
            rgb.push(px[b_off]);
        }
    } else {
        let step_x = ((width / tw) / 2).max(1) as usize;
        let step_y = ((height / th) / 2).max(1) as usize;
        let max_x = (width as usize) - 1;
        let max_y = (height as usize) - 1;
        let x_coords: Vec<(usize, usize)> = (0..tw as usize)
            .map(|tx| {
                let x0 = ((tx * width as usize) / tw as usize).min(max_x);
                let x1 = (x0 + step_x).min(max_x);
                (x0 * 4, x1 * 4)
            })
            .collect();

        for ty in 0..th as usize {
            let y0 = ((ty * height as usize) / th as usize).min(max_y);
            let y1 = (y0 + step_y).min(max_y);
            let row0 = &pixels[y0 * stride..(y0 + 1) * stride];
            let row1 = &pixels[y1 * stride..(y1 + 1) * stride];
            for &(o0, o1) in &x_coords {
                let r = (row0[o0 + r_off] as u16
                    + row0[o1 + r_off] as u16
                    + row1[o0 + r_off] as u16
                    + row1[o1 + r_off] as u16)
                    >> 2;
                let g = (row0[o0 + 1] as u16
                    + row0[o1 + 1] as u16
                    + row1[o0 + 1] as u16
                    + row1[o1 + 1] as u16)
                    >> 2;
                let b = (row0[o0 + b_off] as u16
                    + row0[o1 + b_off] as u16
                    + row1[o0 + b_off] as u16
                    + row1[o1 + b_off] as u16)
                    >> 2;
                rgb.push(r as u8);
                rgb.push(g as u8);
                rgb.push(b as u8);
            }
        }
    }

    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 72);
    encoder
        .encode(&rgb, tw, th, ExtendedColorType::Rgb8)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    ))
}

fn cache_thumb(ss: &ScreenshotState, path: &Path, modified_ms: i64, size: u64, data: &str) {
    if data.is_empty() {
        return;
    }
    let key = thumb_cache_key(path, modified_ms, size);
    let mut cache = guard(&ss.thumbs);
    if cache.len() >= MAX_THUMB_CACHE {
        cache.clear();
    }
    cache.insert(key, data.to_string());
}

fn build_thumb(ss: &ScreenshotState, path: &Path, modified_ms: i64, size: u64) -> Option<(u32, u32, String)> {
    let (w, h) = image::image_dimensions(path).ok()?;
    let key = thumb_cache_key(path, modified_ms, size);
    if let Some(hit) = guard(&ss.thumbs).get(&key).cloned() {
        return Some((w, h, hit));
    }
    let img = image::open(path).ok()?.to_rgba8();
    let data = fast_thumb_jpeg(img.width(), img.height(), img.as_raw(), false)?;
    cache_thumb(ss, path, modified_ms, size, &data);
    Some((w, h, data))
}

fn build_top_down_bmp(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    let pixel_len = u32::try_from(bgra.len()).map_err(|_| "Слишком большой кадр".to_string())?;
    let file_size = 54u32
        .checked_add(pixel_len)
        .ok_or_else(|| "Переполнение размера BMP".to_string())?;
    let mut bmp = Vec::with_capacity(54 + bgra.len());
    // BITMAPFILEHEADER (14 bytes)
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes, top-down 32bpp BI_RGB BGRA)
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(width as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(height as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_len.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 16]);
    bmp.extend_from_slice(bgra);
    Ok(bmp)
}

fn crop_bgra(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    region: ScreenshotRegion,
) -> Result<(Vec<u8>, u32, u32), String> {
    if src_w == 0 || src_h == 0 {
        return Err("Пустой кадр".into());
    }
    let x = region.x.min(src_w.saturating_sub(1));
    let y = region.y.min(src_h.saturating_sub(1));
    let w = region.width.max(1).min(src_w - x);
    let h = region.height.max(1).min(src_h - y);

    if x == 0 && y == 0 && w == src_w && h == src_h {
        return Ok((src.to_vec(), w, h));
    }

    let src_stride = (src_w as usize) * 4;
    let dst_stride = (w as usize) * 4;
    let byte_len = dst_stride
        .checked_mul(h as usize)
        .ok_or_else(|| "Переполнение области".to_string())?;
    let mut out = vec![0u8; byte_len];
    let x_off = (x as usize) * 4;
    for row in 0..h as usize {
        let s_start = (y as usize + row) * src_stride + x_off;
        let d_start = row * dst_stride;
        out[d_start..d_start + dst_stride]
            .copy_from_slice(&src[s_start..s_start + dst_stride]);
    }
    Ok((out, w, h))
}

fn build_cf_dib_from_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Пустое изображение".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Слишком большое изображение".to_string())?;
    if bgra.len() != expected {
        return Err("Некорректный размер пиксельного буфера".into());
    }
    let header_size = 40usize;
    let mut out = vec![0u8; header_size + expected];
    out[0..4].copy_from_slice(&40u32.to_le_bytes());
    out[4..8].copy_from_slice(&(width as i32).to_le_bytes());
    out[8..12].copy_from_slice(&(height as i32).to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&32u16.to_le_bytes());
    out[16..20].copy_from_slice(&0u32.to_le_bytes());
    out[20..24].copy_from_slice(&(expected as u32).to_le_bytes());

    let stride = (width as usize) * 4;
    for y in 0..height as usize {
        let src_row = &bgra[y * stride..(y + 1) * stride];
        let dst_y = (height as usize) - 1 - y;
        out[header_size + dst_y * stride..header_size + (dst_y + 1) * stride]
            .copy_from_slice(src_row);
    }
    Ok(out)
}

fn encode_fast_png_from_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    let rgba = bgra_to_rgba_bytes(bgra);
    let mut out = Vec::with_capacity(bgra.len() / 8);
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|e| format!("Не удалось закодировать PNG: {e}"))?;
    Ok(out)
}

fn protocol_error(status: u16, msg: &str) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("Access-Control-Allow-Origin", "*")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

pub fn serve_protocol(
    app: AppHandle,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    if request.method() == "OPTIONS" {
        let resp = tauri::http::Response::builder()
            .status(204)
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Methods", "GET, OPTIONS")
            .header("Access-Control-Allow-Headers", "*")
            .body(Vec::new())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
        responder.respond(resp);
        return;
    }

    let path = request.uri().path().trim_matches('/').to_string();
    let Ok(seq) = path.parse::<u64>() else {
        responder.respond(protocol_error(400, "Invalid seq"));
        return;
    };

    let session_data = app.try_state::<ScreenshotState>().and_then(|ss| {
        let slot = guard(&ss.session);
        let session = slot.as_ref().filter(|s| s.seq == seq)?;
        Some((
            Arc::clone(&session.bgra),
            session.width,
            session.height,
            session.started_at,
        ))
    });

    let Some((bgra, width, height, started_at)) = session_data else {
        responder.respond(protocol_error(404, "Session not found"));
        return;
    };

    tauri::async_runtime::spawn_blocking(move || {
        let t0 = Instant::now();
        match build_top_down_bmp(width, height, &bgra) {
            Ok(bmp) => {
                let len = bmp.len();
                let resp = tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", "image/bmp")
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "no-store")
                    .body(bmp)
                    .unwrap_or_else(|_| protocol_error(500, "Response build error"));
                responder.respond(resp);
                debug::note(
                    "info",
                    format!(
                        "[perf:shot] seq={seq} proto_bmp={:.1}ms at_t={:.1}ms bytes={len}",
                        elapsed_ms(t0),
                        elapsed_ms(started_at),
                    ),
                );
            }
            Err(err) => {
                responder.respond(protocol_error(500, &err));
            }
        }
    });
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
    let started_at = Instant::now();
    let handle = app.clone();
    let t_hide = Instant::now();
    let was_visible = run_on_main(&app, move || {
        let Some(win) = handle.get_webview_window("main") else {
            return false;
        };
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
        }
        visible
    })
    .await
    .unwrap_or(false);
    let hide_main_ms = elapsed_ms(t_hide);
    start_capture_worker(app, was_visible, was_visible, started_at, hide_main_ms);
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
pub async fn screenshot_frame(app: AppHandle, seq: u64) -> Result<tauri::ipc::Response, String> {
    let t0 = Instant::now();
    let (bgra, since_trigger_ms) = {
        let ss = app.state::<ScreenshotState>();
        let slot = guard(&ss.session);
        let session = slot.as_ref().ok_or("Сессия скриншота не найдена")?;
        if session.seq != seq {
            return Err("Сессия скриншота устарела".into());
        }
        (Arc::clone(&session.bgra), elapsed_ms(session.started_at))
    };
    let rgba = off_ui(move || bgra_to_rgba_bytes(&bgra)).await?;
    let len = rgba.len();
    debug::note(
        "info",
        format!(
            "[perf:shot] seq={seq} frame_cmd={:.1}ms at_t={since_trigger_ms:.1}ms bytes={len}",
            elapsed_ms(t0)
        ),
    );
    Ok(tauri::ipc::Response::new(rgba))
}

#[tauri::command]
pub async fn screenshot_reveal(app: AppHandle, seq: u64) -> Result<(), String> {
    let t_cmd = Instant::now();
    let (geom, started_at) = {
        let ss = app.state::<ScreenshotState>();
        let slot = guard(&ss.session);
        let session = slot.as_ref().ok_or("Сессия скриншота не найдена")?;
        if session.seq != seq {
            return Err("Сессия скриншота устарела".into());
        }
        (
            (
                session.origin_x,
                session.origin_y,
                session.width,
                session.height,
            ),
            session.started_at,
        )
    };
    let handle = app.clone();
    let (prep_ms, backdrop_ms, show_focus_ms) = run_on_main(&app, move || {
        let win = handle
            .get_webview_window("screenshot")
            .ok_or_else(|| "Окно скриншота не найдено".to_string())?;
        let t_prep = Instant::now();
        let _ = win.unminimize();
        prepare_overlay_window(&win, geom);
        let prep_ms = elapsed_ms(t_prep);

        let t_bd = Instant::now();
        let _ = backdrop::show_on_main(geom);
        let backdrop_ms = elapsed_ms(t_bd);

        let raw = win.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(raw.0);
        let t_show = Instant::now();
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                geom.0,
                geom.1,
                geom.2 as i32,
                geom.3 as i32,
                SWP_SHOWWINDOW,
            );
        }
        if !win.is_visible().unwrap_or(false) {
            let _ = win.show();
        }
        force_foreground_focus(hwnd);
        let _ = win.set_focus();
        let show_focus_ms = elapsed_ms(t_show);
        Ok::<_, String>((prep_ms, backdrop_ms, show_focus_ms))
    })
    .await??;
    debug::note(
        "info",
        format!(
            "[perf:shot] seq={seq} reveal={:.1}ms (prep={prep_ms:.1} backdrop={backdrop_ms:.1} show_focus={show_focus_ms:.1}) TOTAL_OPEN={:.1}ms",
            elapsed_ms(t_cmd),
            elapsed_ms(started_at),
        ),
    );
    Ok(())
}

#[tauri::command]
pub async fn screenshot_cancel(app: AppHandle) -> Result<(), String> {
    debug::note("info", "[perf:shot] screenshot_cancel");
    finish_session(&app, true);
    Ok(())
}

fn take_session_frame(
    app: &AppHandle,
    seq: u64,
) -> Result<(Arc<Vec<u8>>, u32, u32), String> {
    let ss = app.state::<ScreenshotState>();
    let slot = guard(&ss.session);
    let session = slot.as_ref().ok_or("Сессия скриншота не найдена")?;
    if session.seq != seq {
        return Err("Сессия скриншота устарела".into());
    }
    Ok((Arc::clone(&session.bgra), session.width, session.height))
}

#[tauri::command]
pub async fn screenshot_save_region(
    app: AppHandle,
    seq: u64,
    region: ScreenshotRegion,
    copy_to_clipboard: bool,
) -> Result<(), String> {
    let t_total = Instant::now();
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    let (src_bgra, sw, sh) = take_session_frame(&app, seq)?;

    let t_fin = Instant::now();
    finish_session(&app, true);
    let hide_ms = elapsed_ms(t_fin);

    let (dir, _) = current_effective_dir(&app);
    let path = unique_png_path(&dir);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("screenshot.png")
        .to_string();

    let (cropped_bgra, cw, ch, dib, crop_ms, dib_ms) = off_ui(move || {
        let t_crop = Instant::now();
        let (cropped, cw, ch) = crop_bgra(&src_bgra, sw, sh, region)?;
        let crop_ms = elapsed_ms(t_crop);
        let t_dib = Instant::now();
        let dib = if copy_to_clipboard {
            Some(build_cf_dib_from_bgra(cw, ch, &cropped)?)
        } else {
            None
        };
        let dib_ms = elapsed_ms(t_dib);
        Ok::<_, String>((cropped, cw, ch, dib, crop_ms, dib_ms))
    })
    .await??;

    let t_clip = Instant::now();
    let mut copied = false;
    if let Some(dib_bytes) = dib {
        match copy_dib_to_clipboard(&app, dib_bytes).await {
            Ok(()) => copied = true,
            Err(err) => debug::note("error", format!("буфер скриншота: {err}")),
        }
    }
    let clipboard_ms = elapsed_ms(t_clip);

    let notice = if copied {
        format!("{file_name} · скопировано")
    } else {
        file_name.clone()
    };
    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success("Скриншот сохранён", &notice)
            .with_source("Скриншот"),
    );

    let bg_app = app.clone();
    let bg_path = path.clone();
    let bg_dir = dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let t_bg = Instant::now();
        if let Err(err) = fs::create_dir_all(&bg_dir) {
            debug::note("error", format!("папка скриншотов {}: {err}", bg_dir.display()));
            return;
        }
        let t_png = Instant::now();
        let png_bytes = match encode_fast_png_from_bgra(cw, ch, &cropped_bgra) {
            Ok(bytes) => bytes,
            Err(err) => {
                debug::note("error", err);
                return;
            }
        };
        let png_ms = elapsed_ms(t_png);
        let t_write = Instant::now();
        if let Err(err) = fs::write(&bg_path, &png_bytes) {
            debug::note("error", format!("сохранение скриншота: {err}"));
            return;
        }
        let write_ms = elapsed_ms(t_write);
        let size_bytes = png_bytes.len() as u64;
        let created_at = fs::metadata(&bg_path)
            .ok()
            .map(|m| modified_ms_of(&m))
            .unwrap_or_else(crate::core::models::now_ms);
        let t_thumb = Instant::now();
        let thumb = fast_thumb_jpeg(cw, ch, &cropped_bgra, true).unwrap_or_default();
        let thumb_ms = elapsed_ms(t_thumb);
        if let Some(ss) = bg_app.try_state::<ScreenshotState>() {
            cache_thumb(&ss, &bg_path, created_at, size_bytes, &thumb);
        }
        let _ = bg_app.emit("screenshot-history-changed", ());
        debug::note(
            "info",
            format!(
                "[perf:shot] save_region_bg={:.1}ms (png={png_ms:.1} write={write_ms:.1} thumb={thumb_ms:.1}) {cw}x{ch} file_kb={:.1}",
                elapsed_ms(t_bg),
                size_bytes as f64 / 1024.0,
            ),
        );
    });

    debug::note(
        "info",
        format!(
            "[perf:shot] save_region TOTAL={:.1}ms (hide={hide_ms:.1} crop={crop_ms:.1} dib={dib_ms:.1} clipboard={clipboard_ms:.1}) {cw}x{ch}",
            elapsed_ms(t_total),
        ),
    );
    Ok(())
}

#[tauri::command]
pub async fn screenshot_copy_region(
    app: AppHandle,
    seq: u64,
    region: ScreenshotRegion,
) -> Result<(), String> {
    let t_total = Instant::now();
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    let (src_bgra, sw, sh) = take_session_frame(&app, seq)?;

    let t_fin = Instant::now();
    finish_session(&app, true);
    let hide_ms = elapsed_ms(t_fin);

    let (dims, dib, crop_ms, dib_ms) = off_ui(move || {
        let t_crop = Instant::now();
        let (cropped, cw, ch) = crop_bgra(&src_bgra, sw, sh, region)?;
        let crop_ms = elapsed_ms(t_crop);
        let t_dib = Instant::now();
        let dib = build_cf_dib_from_bgra(cw, ch, &cropped)?;
        let dib_ms = elapsed_ms(t_dib);
        Ok::<_, String>((format!("{cw}×{ch}"), dib, crop_ms, dib_ms))
    })
    .await??;

    let t_clip = Instant::now();
    copy_dib_to_clipboard(&app, dib).await?;
    let clipboard_ms = elapsed_ms(t_clip);
    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success("Скопировано", &dims)
            .with_source("Скриншот"),
    );

    debug::note(
        "info",
        format!(
            "[perf:shot] copy_region TOTAL={:.1}ms (hide={hide_ms:.1} crop={crop_ms:.1} dib={dib_ms:.1} clipboard={clipboard_ms:.1}) {dims}",
            elapsed_ms(t_total),
        ),
    );
    Ok(())
}

#[tauri::command]
pub async fn screenshot_save(
    app: AppHandle,
    png_base64: String,
    copy_to_clipboard: bool,
) -> Result<ScreenshotItem, String> {
    let t_total = Instant::now();
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    finish_session(&app, true);
    let b64_kb = png_base64.len() as f64 / 1024.0;
    let handle = app.clone();
    let (item, dib, decode_ms, write_ms, dib_ms, thumb_ms) = off_ui(move || {
        let t_dec = Instant::now();
        let (bytes, img) = decode_png_rgba(&png_base64)?;
        let decode_ms = elapsed_ms(t_dec);
        let width = img.width();
        let height = img.height();
        let (dir, _) = current_effective_dir(&handle);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", dir.display()))?;
        let path = unique_png_path(&dir);
        let t_write = Instant::now();
        fs::write(&path, &bytes).map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
        let write_ms = elapsed_ms(t_write);
        let size_bytes = bytes.len() as u64;
        let t_dib = Instant::now();
        let dib = if copy_to_clipboard {
            Some(crate::features::phone_companion::build_cf_dib(
                width,
                height,
                img.as_raw(),
            )?)
        } else {
            None
        };
        let dib_ms = elapsed_ms(t_dib);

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
        let t_thumb = Instant::now();
        let thumb = fast_thumb_jpeg(width, height, img.as_raw(), false).unwrap_or_default();
        let thumb_ms = elapsed_ms(t_thumb);
        if let Some(ss) = handle.try_state::<ScreenshotState>() {
            cache_thumb(&ss, &path, created_at, size_bytes, &thumb);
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
        Ok::<_, String>((item, dib, decode_ms, write_ms, dib_ms, thumb_ms))
    })
    .await??;

    let t_clip = Instant::now();
    let mut copied = false;
    if let Some(dib_bytes) = dib {
        match copy_dib_to_clipboard(&app, dib_bytes).await {
            Ok(()) => copied = true,
            Err(err) => debug::note("error", format!("буфер скриншота: {err}")),
        }
    }
    let clipboard_ms = elapsed_ms(t_clip);

    let _ = app.emit("screenshot-history-changed", ());
    let notice = if copied {
        format!("{} · скопировано", item.name)
    } else {
        item.name.clone()
    };
    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success("Скриншот сохранён", &notice)
            .with_source("Скриншот"),
    );
    debug::note(
        "info",
        format!(
            "[perf:shot] save TOTAL={:.1}ms (decode_png={decode_ms:.1} write={write_ms:.1} dib={dib_ms:.1} thumb={thumb_ms:.1} clipboard={clipboard_ms:.1}) {}x{} b64={b64_kb:.1}KB",
            elapsed_ms(t_total),
            item.width,
            item.height,
        ),
    );
    Ok(item)
}

#[tauri::command]
pub async fn screenshot_copy_only(app: AppHandle, png_base64: String) -> Result<(), String> {
    let t_total = Instant::now();
    {
        let state = app.state::<AppState>();
        catalog::require(&state, "capture")?;
    }
    finish_session(&app, true);
    let b64_kb = png_base64.len() as f64 / 1024.0;
    let (dims, dib, decode_ms, dib_ms) = off_ui(move || {
        let t_dec = Instant::now();
        let (_, img) = decode_png_rgba(&png_base64)?;
        let decode_ms = elapsed_ms(t_dec);
        let dims = format!("{}×{}", img.width(), img.height());
        let t_dib = Instant::now();
        let dib = crate::features::phone_companion::build_cf_dib(
            img.width(),
            img.height(),
            img.as_raw(),
        )?;
        let dib_ms = elapsed_ms(t_dib);
        Ok::<_, String>((dims, dib, decode_ms, dib_ms))
    })
    .await??;

    let t_clip = Instant::now();
    copy_dib_to_clipboard(&app, dib).await?;
    let clipboard_ms = elapsed_ms(t_clip);
    crate::shell::notify::show(
        &app,
        crate::shell::notify::NoticeRequest::success("Скопировано", &dims)
            .with_source("Скриншот"),
    );
    debug::note(
        "info",
        format!(
            "[perf:shot] copy TOTAL={:.1}ms (decode_png={decode_ms:.1} dib={dib_ms:.1} clipboard={clipboard_ms:.1}) {dims} b64={b64_kb:.1}KB",
            elapsed_ms(t_total),
        ),
    );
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

pub(crate) fn pick_folder_dialog_blocking() -> Result<Option<String>, String> {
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

#[cfg(test)]
mod tests {
    use super::{
        bgra_to_rgba_bytes, build_cf_dib_from_bgra, build_top_down_bmp, crop_bgra,
        force_opaque_alpha_inplace, ScreenshotRegion,
    };

    #[test]
    fn bgra_to_rgba_swaps_channels_and_sets_opaque_alpha() {
        let buf = vec![0x10, 0x20, 0x30, 0x00, 0xAA, 0xBB, 0xCC, 0x55];
        let rgba = bgra_to_rgba_bytes(&buf);
        assert_eq!(rgba, vec![0x30, 0x20, 0x10, 0xFF, 0xCC, 0xBB, 0xAA, 0xFF]);
    }

    #[test]
    fn force_opaque_alpha_sets_alpha_without_swapping_channels() {
        let mut buf = vec![0x10, 0x20, 0x30, 0x00, 0xAA, 0xBB, 0xCC, 0x55];
        force_opaque_alpha_inplace(&mut buf);
        assert_eq!(buf, vec![0x10, 0x20, 0x30, 0xFF, 0xAA, 0xBB, 0xCC, 0xFF]);
    }

    #[test]
    fn crop_and_dib_preserve_top_down_and_bottom_up_rows() {
        // 2x2 BGRA image: row0 = [p0, p1], row1 = [p2, p3]
        let src = vec![
            1, 2, 3, 255, 4, 5, 6, 255, // row 0
            7, 8, 9, 255, 10, 11, 12, 255, // row 1
        ];
        let (cropped, w, h) = crop_bgra(
            &src,
            2,
            2,
            ScreenshotRegion {
                x: 1,
                y: 0,
                width: 1,
                height: 2,
            },
        )
        .unwrap();
        assert_eq!((w, h), (1, 2));
        assert_eq!(cropped, vec![4, 5, 6, 255, 10, 11, 12, 255]);

        let dib = build_cf_dib_from_bgra(w, h, &cropped).unwrap();
        // Bottom-up DIB has row 1 first, then row 0.
        assert_eq!(&dib[40..44], &[10, 11, 12, 255]);
        assert_eq!(&dib[44..48], &[4, 5, 6, 255]);

        let bmp = build_top_down_bmp(w, h, &cropped).unwrap();
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(&bmp[54..], cropped.as_slice());
    }
}
