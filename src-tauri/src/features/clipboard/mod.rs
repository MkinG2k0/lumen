pub mod paste;
pub mod popup;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use arboard::Clipboard;
use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbaImage};
use tauri::{AppHandle, Emitter, Manager, State};
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

use crate::core::models::{fnv, new_id, now_ms, ClipDisk, ClipDto, ClipStore};
use crate::core::state::{guard, AppState, ClipboardState};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CLIPBOARD_WRITE_ATTEMPTS: usize = 10;

static WATCHER_PAUSED: AtomicUsize = AtomicUsize::new(0);
static IGNORED_SEQ: AtomicU32 = AtomicU32::new(0);
static CLIPBOARD_OP_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn clipboard_op_lock() -> &'static Mutex<()> {
    CLIPBOARD_OP_LOCK.get_or_init(|| Mutex::new(()))
}

struct WatcherPauseGuard;

impl WatcherPauseGuard {
    fn acquire() -> Self {
        WATCHER_PAUSED.fetch_add(1, Ordering::SeqCst);
        Self
    }

    fn mark_current_seq(&self) {
        let seq = unsafe { GetClipboardSequenceNumber() };
        if seq != 0 {
            IGNORED_SEQ.store(seq, Ordering::SeqCst);
        }
    }
}

impl Drop for WatcherPauseGuard {
    fn drop(&mut self) {
        WATCHER_PAUSED.fetch_sub(1, Ordering::SeqCst);
    }
}

fn should_skip_watcher_seq(seq: u32, last: u32, ignored: u32) -> bool {
    seq == 0 || seq == last || (ignored != 0 && seq == ignored)
}

fn is_png_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n"
}

fn encode_utf16_nul(text: &str) -> Vec<u8> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = Vec::with_capacity(wide.len() * 2);
    for unit in wide {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

enum ClipPayload {
    Text(String),
    Image { dib: Vec<u8>, png: Option<Vec<u8>> },
}

fn thumb_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cache_stats(store: &ClipStore) -> (usize, usize) {
    let mut entries = store.items.len();
    let mut bytes: usize = store
        .items
        .iter()
        .map(|it| it.text.as_ref().map_or(0, String::len) + it.id.len())
        .sum();
    if let Ok(cache) = thumb_cache().lock() {
        entries += cache.len();
        bytes += cache.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>();
    }
    (entries, bytes)
}

pub(crate) fn clear_thumb_cache() {
    if let Ok(mut cache) = thumb_cache().lock() {
        cache.clear();
        cache.shrink_to_fit();
    }
}

fn safe_basename(raw: &str) -> Option<String> {
    let name = Path::new(raw).file_name()?.to_str()?.trim();
    (!name.is_empty() && name != "." && name != "..").then(|| name.to_string())
}

pub fn load(root: &Path) -> ClipStore {
    let path = root.join("clipboard.json");
    let items = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<ClipDisk>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mut item| {
            item.image_file = item.image_file.as_deref().and_then(safe_basename);
            item.thumb_file = item.thumb_file.as_deref().and_then(safe_basename);
            let exists = match &item.image_file {
                Some(name) => root.join("images").join(name).exists(),
                None => item.kind != "image",
            };
            exists.then_some(item)
        })
        .collect();
    ClipStore { items }
}

fn save(root: &Path, store: &ClipStore) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(&store.items).map_err(|e| e.to_string())?;
    std::fs::write(root.join("clipboard.json"), bytes).map_err(|e| e.to_string())
}

fn thumb_data(root: &Path, item: &ClipDisk) -> Option<String> {
    let raw_name = item.thumb_file.as_ref()?;
    let name = safe_basename(raw_name)?;
    let key = format!("{}:{name}", item.id);
    if let Ok(cache) = thumb_cache().lock() {
        if let Some(hit) = cache.get(&key) {
            return Some(hit.clone());
        }
    }
    let bytes = std::fs::read(root.join("images").join(&name)).ok()?;
    let data = format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    if let Ok(mut cache) = thumb_cache().lock() {
        if cache.len() > 96 {
            cache.clear();
        }
        cache.insert(key, data.clone());
    }
    Some(data)
}

fn image_fingerprint(image: &RgbaImage) -> String {
    let raw = image.as_raw();
    let pixels = raw.len() / 4;
    let step = (pixels / 192).max(1);
    let mut sample = Vec::with_capacity(192 * 4 + 16);
    sample.extend_from_slice(&image.width().to_le_bytes());
    sample.extend_from_slice(&image.height().to_le_bytes());
    for index in (0..pixels).step_by(step).take(192) {
        let offset = index * 4;
        sample.extend_from_slice(&raw[offset..offset + 4]);
    }
    format!("i:{:x}", fnv(&sample))
}

fn dto(root: &Path, item: &ClipDisk) -> ClipDto {
    ClipDto {
        id: item.id.clone(),
        kind: item.kind.clone(),
        text: item.text.clone(),
        thumb: thumb_data(root, item),
        pinned: item.pinned,
        created_at: item.created_at,
    }
}

fn sorted(root: &Path, store: &ClipStore) -> Vec<ClipDto> {
    let mut items = store.items.clone();
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.created_at.cmp(&a.created_at))
    });
    items.iter().map(|item| dto(root, item)).collect()
}

fn upsert(store: &mut ClipStore, item: ClipDisk) {
    if let Some(existing) = store
        .items
        .iter_mut()
        .find(|current| current.hash == item.hash)
    {
        existing.created_at = item.created_at;
        if existing.image_file.is_none() {
            existing.image_file = item.image_file.clone();
            existing.thumb_file = item.thumb_file.clone();
        }
        return;
    }
    store.items.insert(0, item);
    let mut extra = store.items.iter().filter(|item| !item.pinned).count();
    while extra > 60 {
        if let Some(index) = store.items.iter().rposition(|item| !item.pinned) {
            store.items.remove(index);
            extra -= 1;
        } else {
            break;
        }
    }
}

fn write_image(root: &Path, id: &str, image: &RgbaImage) -> Result<(String, String), String> {
    let dir = root.join("images");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let image_file = format!("{id}.png");
    let thumb_file = format!("{id}.jpg");
    image
        .save(dir.join(&image_file))
        .map_err(|e| e.to_string())?;

    let thumb = if image.width() > 520 {
        let height = ((image.height() as f32) * 520.0 / (image.width() as f32)).round() as u32;
        image::imageops::resize(
            image,
            520,
            height.max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        image.clone()
    };
    let rgb = image::DynamicImage::ImageRgba8(thumb).to_rgb8();
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 68);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&thumb_file), jpeg).map_err(|e| e.to_string())?;
    Ok((image_file, thumb_file))
}

fn shrink(image: RgbaImage) -> RgbaImage {
    let max_edge = image.width().max(image.height());
    if max_edge <= 1920 {
        return image;
    }
    let scale = 1920.0 / max_edge as f32;
    let width = (image.width() as f32 * scale).round().max(1.0) as u32;
    let height = (image.height() as f32 * scale).round().max(1.0) as u32;
    image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle)
}

fn remember_text(store: &mut ClipStore, text: String) {
    let hash = format!("t:{:x}", fnv(text.as_bytes()));
    upsert(
        store,
        ClipDisk {
            id: new_id(),
            kind: "text".into(),
            text: Some(text.chars().take(100_000).collect()),
            image_file: None,
            thumb_file: None,
            pinned: false,
            created_at: now_ms(),
            hash,
        },
    );
}

fn remember_image(root: &Path, store: &mut ClipStore, image: RgbaImage) -> Result<(), String> {
    let hash = image_fingerprint(&image);
    if store.items.iter().any(|item| item.hash == hash) {
        upsert(
            store,
            ClipDisk {
                id: new_id(),
                kind: "image".into(),
                text: None,
                image_file: None,
                thumb_file: None,
                pinned: false,
                created_at: now_ms(),
                hash,
            },
        );
        return Ok(());
    }
    let id = new_id();
    let (image_file, thumb_file) = write_image(root, &id, &image)?;
    upsert(
        store,
        ClipDisk {
            id,
            kind: "image".into(),
            text: None,
            image_file: Some(image_file),
            thumb_file: Some(thumb_file),
            pinned: false,
            created_at: now_ms(),
            hash,
        },
    );
    Ok(())
}

fn ingest(app: &AppHandle) -> Result<(), String> {
    if !crate::core::catalog::enabled(app, "clipboard") {
        return Ok(());
    }
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    let text = clipboard
        .get_text()
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let image = clipboard.get_image().ok().and_then(|image| {
        if image.width < 8 || image.height < 8 {
            return None;
        }
        RgbaImage::from_raw(
            image.width as u32,
            image.height as u32,
            image.bytes.into_owned(),
        )
    });

    let state = app.state::<AppState>();
    let clips = app.state::<ClipboardState>();
    let root = state.root.clone();
    let mut store = guard(&clips.clips);
    if let Some(text) = text {
        remember_text(&mut store, text);
    }
    if let Some(image) = image {
        remember_image(&root, &mut store, shrink(image))?;
    }
    save(&root, &store)?;
    drop(store);
    let _ = app.emit("clipboard-updated", ());
    popup::refresh_if_open(app);
    Ok(())
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut last = unsafe { GetClipboardSequenceNumber() };
        loop {
            thread::sleep(Duration::from_millis(450));
            if WATCHER_PAUSED.load(Ordering::SeqCst) > 0 {
                continue;
            }
            let seq = unsafe { GetClipboardSequenceNumber() };
            let ignored = IGNORED_SEQ.load(Ordering::SeqCst);
            if should_skip_watcher_seq(seq, last, ignored) {
                if seq != 0 && ignored != 0 && seq == ignored {
                    last = seq;
                }
                continue;
            }
            if !crate::core::catalog::enabled(&app, "clipboard") {
                last = seq;
                continue;
            }
            let Ok(_op_guard) = clipboard_op_lock().try_lock() else {
                // Идёт запись в буфер — не конкурируем за OpenClipboard.
                continue;
            };
            if WATCHER_PAUSED.load(Ordering::SeqCst) > 0 {
                continue;
            }
            let current_seq = unsafe { GetClipboardSequenceNumber() };
            let current_ignored = IGNORED_SEQ.load(Ordering::SeqCst);
            if should_skip_watcher_seq(current_seq, last, current_ignored) {
                if current_seq != 0 {
                    last = current_seq;
                }
                continue;
            }
            last = current_seq;
            if let Err(err) = ingest(&app) {
                crate::core::debug::note("warn", format!("clipboard: {err}"));
            } else {
                crate::core::debug::event("буфер новый");
            }
        }
    });
}

fn delete_files(root: &Path, item: &ClipDisk) {
    let dir = root.join("images");
    if let Some(name) = item.image_file.as_deref().and_then(safe_basename) {
        let _ = std::fs::remove_file(dir.join(name));
    }
    if let Some(name) = item.thumb_file.as_deref().and_then(safe_basename) {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

#[tauri::command]
pub fn clipboard_list(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
) -> Result<Vec<ClipDto>, String> {
    crate::core::catalog::require(&state, "clipboard")?;
    let store = guard(&clips.clips);
    Ok(sorted(&state.root, &store))
}

fn prepare_clip_payload(
    state: &AppState,
    clips: &ClipboardState,
    id: &str,
) -> Result<ClipPayload, String> {
    let store = guard(&clips.clips);
    let item = store
        .items
        .iter()
        .find(|item| item.id == id)
        .cloned()
        .ok_or("Запись буфера не найдена")?;
    drop(store);
    if item.kind == "image" {
        let raw_name = item.image_file.ok_or("У записи нет файла")?;
        let name = safe_basename(&raw_name).ok_or("У записи нет файла")?;
        let path = state.root.join("images").join(name);
        let raw_bytes = std::fs::read(&path)
            .map_err(|e| format!("Не удалось прочитать изображение из истории: {e}"))?;
        let image = image::load_from_memory(&raw_bytes)
            .map_err(|e| format!("Не удалось декодировать изображение: {e}"))?
            .to_rgba8();
        let dib = crate::features::phone_companion::build_cf_dib(
            image.width(),
            image.height(),
            image.as_raw(),
        )?;
        let png = is_png_bytes(&raw_bytes).then_some(raw_bytes);
        Ok(ClipPayload::Image { dib, png })
    } else {
        Ok(ClipPayload::Text(item.text.unwrap_or_default()))
    }
}

unsafe fn alloc_and_set_clipboard_data(format: u32, data: &[u8]) -> Result<(), String> {
    let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, data.len())
        .map_err(|e| format!("Ошибка выделения памяти буфера: {e}"))?;
    let ptr = GlobalLock(hmem);
    if ptr.is_null() {
        let _ = GlobalFree(Some(hmem));
        return Err("Не удалось заблокировать память буфера".into());
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
    let _ = GlobalUnlock(hmem);
    if let Err(err) = SetClipboardData(format, Some(HANDLE(hmem.0))) {
        let _ = GlobalFree(Some(hmem));
        return Err(format!("SetClipboardData не удался: {err}"));
    }
    Ok(())
}

fn write_payload_to_clipboard(
    app: &AppHandle,
    payload: ClipPayload,
    ignore_in_watcher: bool,
) -> Result<(), String> {
    let pause = WatcherPauseGuard::acquire();
    let _op_guard = guard(clipboard_op_lock());
    let owner_hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| HWND(h.0));

    let text_bytes = match &payload {
        ClipPayload::Text(text) => Some(encode_utf16_nul(text)),
        ClipPayload::Image { .. } => None,
    };

    let mut last_err = String::from("Буфер обмена занят");
    for attempt in 0..CLIPBOARD_WRITE_ATTEMPTS {
        let use_owner = owner_hwnd.filter(|_| attempt + 2 < CLIPBOARD_WRITE_ATTEMPTS);
        let opened = unsafe {
            match OpenClipboard(use_owner) {
                Ok(()) => Ok(()),
                Err(err) => {
                    if use_owner.is_some() && attempt + 3 >= CLIPBOARD_WRITE_ATTEMPTS {
                        OpenClipboard(None).map_err(|e| e.to_string())
                    } else {
                        Err(err.to_string())
                    }
                }
            }
        };
        if let Err(err) = opened {
            last_err = format!("Буфер обмена занят: {err}");
            thread::sleep(Duration::from_millis((20 + attempt as u64 * 10).min(60)));
            continue;
        }

        let write_res = unsafe {
            let res = (|| -> Result<(), String> {
                EmptyClipboard().map_err(|e| format!("Не удалось очистить буфер: {e}"))?;
                match &payload {
                    ClipPayload::Image { dib, png } => {
                        alloc_and_set_clipboard_data(CF_DIB, dib)?;
                        if let Some(png_bytes) = png.as_deref() {
                            let png_fmt = RegisterClipboardFormatW(w!("PNG"));
                            if png_fmt != 0 {
                                let _ = alloc_and_set_clipboard_data(png_fmt, png_bytes);
                            }
                        }
                    }
                    ClipPayload::Text(_) => {
                        if let Some(bytes) = text_bytes.as_deref() {
                            alloc_and_set_clipboard_data(CF_UNICODETEXT, bytes)?;
                        }
                    }
                }
                Ok(())
            })();
            let _ = CloseClipboard();
            res
        };

        match write_res {
            Ok(()) => {
                if ignore_in_watcher {
                    pause.mark_current_seq();
                }
                return Ok(());
            }
            Err(err) => {
                last_err = err;
                thread::sleep(Duration::from_millis((20 + attempt as u64 * 10).min(60)));
            }
        }
    }

    Err(last_err)
}

#[tauri::command]
pub async fn clipboard_copy(app: AppHandle, id: String) -> Result<(), String> {
    let handle = app.clone();
    let payload = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let clips = handle.state::<ClipboardState>();
        crate::core::catalog::require(&state, "clipboard")?;
        prepare_clip_payload(&state, &clips, &id)
    })
    .await??;

    let main_handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        write_payload_to_clipboard(&main_handle, payload, true)
    })
    .await??;
    Ok(())
}

#[tauri::command]
pub async fn clipboard_paste(app: AppHandle, id: String) -> Result<(), String> {
    let handle = app.clone();
    let payload = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let clips = handle.state::<ClipboardState>();
        crate::core::catalog::require(&state, "clipboard")?;
        prepare_clip_payload(&state, &clips, &id)
    })
    .await??;

    let text = match &payload {
        ClipPayload::Text(value) => Some(value.clone()),
        ClipPayload::Image { .. } => None,
    };

    let main_handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        write_payload_to_clipboard(&main_handle, payload, true)
    })
    .await??;

    let handle = app.clone();
    let (hwnd, close_popup, plan) = crate::shell::off_ui(move || {
        let state = handle.state::<AppState>();
        let hwnd = *guard(&state.paste_hwnd);
        let focus = *guard(&state.paste_focus);
        let stream = std::mem::take(&mut *guard(&state.paste_stream));
        let close_popup = guard(&state.prefs).clipboard_close_on_paste;
        let plan = paste::focus_for_paste(hwnd, focus, stream, text.as_deref());
        Ok::<_, String>((hwnd, close_popup, plan))
    })
    .await??;
    let handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        if close_popup {
            crate::shell::window::hide_clipboard(&handle);
        }
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.hide();
        }
    })
    .await?;
    crate::shell::off_ui(move || plan.and_then(|plan| paste::commit_paste(hwnd, plan))).await?
}

#[tauri::command]
pub async fn clipboard_write(app: AppHandle, text: String) -> Result<(), String> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err("Нечего копировать".into());
    }
    let main_handle = app.clone();
    crate::shell::run_on_main(&app, move || {
        write_payload_to_clipboard(&main_handle, ClipPayload::Text(trimmed), false)
    })
    .await??;
    Ok(())
}

pub(crate) fn write_text_raw(
    app: &AppHandle,
    text: String,
    ignore_in_watcher: bool,
) -> Result<(), String> {
    write_payload_to_clipboard(app, ClipPayload::Text(text), ignore_in_watcher)
}

#[tauri::command]
pub fn clipboard_pin(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    id: String,
) -> Result<Vec<ClipDto>, String> {
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    let item = store
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or("Запись буфера не найдена")?;
    item.pinned = !item.pinned;
    save(&state.root, &store)?;
    Ok(sorted(&state.root, &store))
}

#[tauri::command]
pub fn clipboard_remove(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    id: String,
) -> Result<Vec<ClipDto>, String> {
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    if let Some(index) = store.items.iter().position(|item| item.id == id) {
        let item = store.items.remove(index);
        delete_files(&state.root, &item);
    }
    save(&state.root, &store)?;
    Ok(sorted(&state.root, &store))
}

#[tauri::command]
pub fn clipboard_clear(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
) -> Result<Vec<ClipDto>, String> {
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    let (keep, drop_items): (Vec<_>, Vec<_>) =
        store.items.iter().cloned().partition(|item| item.pinned);
    for item in &drop_items {
        delete_files(&state.root, item);
    }
    store.items = keep;
    save(&state.root, &store)?;
    Ok(sorted(&state.root, &store))
}

#[tauri::command]
pub async fn clipboard_pick_dir() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(crate::features::screenshot::pick_folder_dialog_blocking)
        .await
        .map_err(|e| format!("Не удалось открыть выбор папки: {e}"))?
}

fn unique_clip_path(dir: &Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for idx in 1..10_000u32 {
        let candidate = dir.join(format!("{stem}-{idx}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.{ext}", now_ms()))
}

fn save_clip_to_dir(root: &Path, item: &ClipDisk, dir: &Path) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", dir.display()))?;
    let stem = format!("clip-{}", item.created_at.max(0));
    if item.kind == "image" {
        let image_name = item
            .image_file
            .as_deref()
            .and_then(safe_basename)
            .ok_or_else(|| "Файл изображения не найден".to_string())?;
        let src = root.join("images").join(image_name);
        let bytes = std::fs::read(&src)
            .map_err(|e| format!("Не удалось прочитать изображение из буфера: {e}"))?;
        let dst = unique_clip_path(dir, &stem, "png");
        std::fs::write(&dst, bytes)
            .map_err(|e| format!("Не удалось сохранить файл {}: {e}", dst.display()))?;
        return Ok(dst);
    }
    let text = item.text.as_deref().unwrap_or("");
    let dst = unique_clip_path(dir, &stem, "txt");
    std::fs::write(&dst, text.as_bytes())
        .map_err(|e| format!("Не удалось сохранить файл {}: {e}", dst.display()))?;
    Ok(dst)
}

pub(super) fn list_for_popup(app: &AppHandle) -> (std::path::PathBuf, Vec<ClipDisk>) {
    let Some(state) = app.try_state::<AppState>() else {
        return (std::path::PathBuf::new(), Vec::new());
    };
    let Some(clips) = app.try_state::<ClipboardState>() else {
        return (state.root.clone(), Vec::new());
    };
    let mut items = guard(&clips.clips).items.clone();
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.created_at.cmp(&a.created_at))
    });
    (state.root.clone(), items)
}

pub(super) fn toggle_pin_by_id(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let clips = app.state::<ClipboardState>();
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    let item = store
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or("Запись буфера не найдена")?;
    item.pinned = !item.pinned;
    save(&state.root, &store)?;
    drop(store);
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

pub(super) fn remove_by_id(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let clips = app.state::<ClipboardState>();
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    if let Some(index) = store.items.iter().position(|item| item.id == id) {
        let item = store.items.remove(index);
        delete_files(&state.root, &item);
    }
    save(&state.root, &store)?;
    drop(store);
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

pub(super) fn clear_unpinned(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let clips = app.state::<ClipboardState>();
    crate::core::catalog::require(&state, "clipboard")?;
    let mut store = guard(&clips.clips);
    let (keep, drop_items): (Vec<_>, Vec<_>) =
        store.items.iter().cloned().partition(|item| item.pinned);
    for item in &drop_items {
        delete_files(&state.root, item);
    }
    store.items = keep;
    save(&state.root, &store)?;
    drop(store);
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

pub(super) fn save_item_by_id(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let clips = app.state::<ClipboardState>();
    if crate::core::catalog::require(&state, "clipboard").is_err() {
        return;
    }
    let item = {
        let store = guard(&clips.clips);
        store.items.iter().find(|item| item.id == id).cloned()
    };
    let Some(item) = item else {
        return;
    };
    let remembered = guard(&state.prefs).clipboard_save_dir.trim().to_string();
    let dir = if !remembered.is_empty() {
        remembered
    } else {
        match crate::features::screenshot::pick_folder_dialog_blocking() {
            Ok(Some(picked)) if !picked.trim().is_empty() => picked,
            _ => return,
        }
    };
    match save_clip_to_dir(&state.root, &item, Path::new(&dir)) {
        Ok(path) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            crate::shell::notify::show(
                app,
                crate::shell::notify::NoticeRequest::success("Сохранено", name)
                    .with_source("Буфер"),
            );
        }
        Err(err) => {
            crate::shell::notify::show(
                app,
                crate::shell::notify::NoticeRequest::error("Не удалось сохранить", err)
                    .with_source("Буфер"),
            );
        }
    }
}

pub(super) fn paste_by_id(app: &AppHandle, id: String) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = clipboard_paste(handle, id).await;
    });
}

#[tauri::command]
pub fn clipboard_save_to_disk(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    id: String,
    dir: String,
) -> Result<String, String> {
    crate::core::catalog::require(&state, "clipboard")?;
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Err("Не выбрана папка для сохранения".into());
    }
    let item = {
        let store = guard(&clips.clips);
        store
            .items
            .iter()
            .find(|item| item.id == id)
            .cloned()
            .ok_or("Запись буфера не найдена")?
    };
    let saved = save_clip_to_dir(&state.root, &item, Path::new(trimmed))?;
    Ok(saved.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::{load, remember_text, save, save_clip_to_dir, sorted, upsert};
    use crate::core::models::{ClipDisk, ClipStore};

    fn text_item(id: &str, text: &str, pinned: bool, at: i64) -> ClipDisk {
        ClipDisk {
            id: id.into(),
            kind: "text".into(),
            text: Some(text.into()),
            image_file: None,
            thumb_file: None,
            pinned,
            created_at: at,
            hash: format!("t:{text}"),
        }
    }

    #[test]
    fn same_text_refreshes_one_row() {
        let mut store = ClipStore { items: Vec::new() };
        remember_text(&mut store, "alpha".into());
        remember_text(&mut store, "alpha".into());
        assert_eq!(store.items.len(), 1);
        assert_eq!(store.items[0].text.as_deref(), Some("alpha"));
    }

    #[test]
    fn pinned_rows_survive_the_unpinned_cap() {
        let mut store = ClipStore {
            items: vec![text_item("pin", "keep", true, 1)],
        };
        for index in 0..70 {
            upsert(
                &mut store,
                text_item(&format!("u{index}"), &format!("row {index}"), false, index),
            );
        }
        assert!(store.items.iter().any(|item| item.id == "pin"));
        assert!(store.items.iter().filter(|item| !item.pinned).count() <= 60);
    }

    #[test]
    fn pinned_sorts_ahead_of_newer_text() {
        let root = std::env::temp_dir().join(format!("lumen-clip-sort-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = ClipStore {
            items: vec![
                text_item("new", "new", false, 50),
                text_item("old", "old", true, 1),
            ],
        };
        let rows = sorted(&root, &store);
        assert_eq!(rows[0].id, "old");
        assert_eq!(rows[1].id, "new");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_image_file_is_dropped_on_load() {
        let root = std::env::temp_dir().join(format!("lumen-clip-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("images")).unwrap();
        let store = ClipStore {
            items: vec![
                text_item("ok", "hello", false, 2),
                ClipDisk {
                    id: "gone".into(),
                    kind: "image".into(),
                    text: None,
                    image_file: Some("missing.png".into()),
                    thumb_file: None,
                    pinned: false,
                    created_at: 1,
                    hash: "i:1".into(),
                },
            ],
        };
        save(&root, &store).unwrap();
        let loaded = load(&root);
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].id, "ok");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn traversal_image_basename_is_sanitized_on_load() {
        let root = std::env::temp_dir().join(format!("lumen-clip-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("images")).unwrap();
        std::fs::write(root.join("images").join("ok.png"), b"png").unwrap();
        let store = ClipStore {
            items: vec![ClipDisk {
                id: "img".into(),
                kind: "image".into(),
                text: None,
                image_file: Some("../../ok.png".into()),
                thumb_file: Some("../ok.jpg".into()),
                pinned: false,
                created_at: 1,
                hash: "i:2".into(),
            }],
        };
        save(&root, &store).unwrap();
        let loaded = load(&root);
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].image_file.as_deref(), Some("ok.png"));
        assert_eq!(loaded.items[0].thumb_file.as_deref(), Some("ok.jpg"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_clip_to_dir_writes_unique_text_and_image_files() {
        let root = std::env::temp_dir().join(format!("lumen-clip-save-{}", std::process::id()));
        let out = root.join("out");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("images")).unwrap();
        std::fs::write(root.join("images").join("img.png"), b"png-bytes").unwrap();

        let txt = text_item("t1", "hello disk", false, 12345);
        let first_txt = save_clip_to_dir(&root, &txt, &out).unwrap();
        let second_txt = save_clip_to_dir(&root, &txt, &out).unwrap();
        assert_ne!(first_txt, second_txt);
        assert_eq!(std::fs::read_to_string(&first_txt).unwrap(), "hello disk");

        let img = ClipDisk {
            id: "i1".into(),
            kind: "image".into(),
            text: None,
            image_file: Some("img.png".into()),
            thumb_file: None,
            pinned: false,
            created_at: 67890,
            hash: "i:1".into(),
        };
        let saved_img = save_clip_to_dir(&root, &img, &out).unwrap();
        assert_eq!(saved_img.extension().and_then(|s| s.to_str()), Some("png"));
        assert_eq!(std::fs::read(&saved_img).unwrap(), b"png-bytes");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn watcher_seq_skip_ignores_zero_last_and_self_written_seq() {
        assert!(super::should_skip_watcher_seq(0, 10, 0));
        assert!(super::should_skip_watcher_seq(10, 10, 0));
        assert!(super::should_skip_watcher_seq(11, 10, 11));
        assert!(!super::should_skip_watcher_seq(12, 10, 11));
    }

    #[test]
    fn png_signature_and_utf16_encoding_are_valid() {
        assert!(super::is_png_bytes(b"\x89PNG\r\n\x1a\nrest"));
        assert!(!super::is_png_bytes(b"not-png"));
        assert!(!super::is_png_bytes(b"\x89PNG"));

        let encoded = super::encode_utf16_nul("Привет");
        let units: Vec<u16> = encoded
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(units.last(), Some(&0));
        assert_eq!(String::from_utf16(&units[..units.len() - 1]).unwrap(), "Привет");
    }

    #[test]
    fn watcher_pause_guard_tracks_nested_acquisitions() {
        use std::sync::atomic::Ordering;
        let before = super::WATCHER_PAUSED.load(Ordering::SeqCst);
        {
            let _g1 = super::WatcherPauseGuard::acquire();
            assert_eq!(super::WATCHER_PAUSED.load(Ordering::SeqCst), before + 1);
            {
                let _g2 = super::WatcherPauseGuard::acquire();
                assert_eq!(super::WATCHER_PAUSED.load(Ordering::SeqCst), before + 2);
            }
            assert_eq!(super::WATCHER_PAUSED.load(Ordering::SeqCst), before + 1);
        }
        assert_eq!(super::WATCHER_PAUSED.load(Ordering::SeqCst), before);
    }
}
