use std::io::Cursor;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageFormat, RgbaImage};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, State};
use windows::core::HSTRING;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::core::models::{CaptureSession, OcrResult, RegionArgs};
use crate::core::state::{guard, AppState, CaptureState};
use crate::shell::window;

struct Geom {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
}

fn geom(monitor: &xcap::Monitor) -> Result<Geom, String> {
    Ok(Geom {
        x: monitor.x().map_err(|err| err.to_string())?,
        y: monitor.y().map_err(|err| err.to_string())?,
        width: monitor.width().map_err(|err| err.to_string())?,
        height: monitor.height().map_err(|err| err.to_string())?,
        scale: f64::from(monitor.scale_factor().map_err(|err| err.to_string())?).max(1.0),
    })
}

fn monitor_under(x: i32, y: i32) -> Result<(xcap::Monitor, Geom), String> {
    let monitors = xcap::Monitor::all().map_err(|err| err.to_string())?;
    for monitor in monitors {
        let info = geom(&monitor)?;
        let right = info.x.saturating_add(info.width as i32);
        let bottom = info.y.saturating_add(info.height as i32);
        if x >= info.x && y >= info.y && x < right && y < bottom {
            return Ok((monitor, info));
        }
    }
    Err("Монитор под курсором не найден".into())
}

pub(crate) fn recognize_png(png: &[u8]) -> Result<String, String> {
    let stream = InMemoryRandomAccessStream::new().map_err(|err| err.to_string())?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|err| err.to_string())?;
    writer.WriteBytes(png).map_err(|err| err.to_string())?;
    writer
        .StoreAsync()
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    writer.DetachStream().map_err(|err| err.to_string())?;
    stream.Seek(0).map_err(|err| err.to_string())?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let bitmap = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)
        .map_err(|err| err.to_string())?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|err| err.to_string())?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|err| err.to_string())?
        .get()
        .map_err(|err| err.to_string())?;
    let lines = result.Lines().map_err(|err| err.to_string())?;
    let mut rows = Vec::new();
    for line in lines {
        let text = line.Text().unwrap_or_else(|_| HSTRING::new());
        let row = text.to_string();
        if !row.trim().is_empty() {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        Ok(result
            .Text()
            .map(|text| text.to_string())
            .unwrap_or_default())
    } else {
        Ok(rows.join("\n"))
    }
}

pub(crate) fn jpeg_preview(image: &RgbaImage) -> Result<String, String> {
    let thumb = if image.width() > 720 {
        let height = ((image.height() as f32) * 720.0 / image.width() as f32)
            .round()
            .max(1.0) as u32;
        image::imageops::resize(image, 720, height, image::imageops::FilterType::Triangle)
    } else {
        image.clone()
    };
    let rgb = image::DynamicImage::ImageRgba8(thumb).to_rgb8();
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 72);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|err| err.to_string())?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    ))
}

fn cursor_screen_pos(window: &tauri::WebviewWindow) -> Result<(i32, i32), String> {
    if let Ok(cursor) = window.cursor_position() {
        return Ok((cursor.x.round() as i32, cursor.y.round() as i32));
    }
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point).map_err(|err| err.to_string())?;
    }
    Ok((point.x, point.y))
}

#[tauri::command]
pub fn capture_begin(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    crate::core::catalog::require(&state, "capture")?;
    open_select(&app)
}

pub(crate) fn open_select(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let capture = app.state::<CaptureState>();
    let window = app
        .get_webview_window("main")
        .ok_or("Окно Lumen не найдено")?;
    window::remember(&app);
    let (cx, cy) = cursor_screen_pos(&window)?;
    let (_, info) = monitor_under(cx, cy)?;
    *guard(&capture.session) = Some(CaptureSession {
        origin_x: info.x,
        origin_y: info.y,
        width: info.width,
        height: info.height,
        scale: info.scale,
    });
    // Не дать blur спрятать окно, пока идёт выделение.
    *guard(&state.blur_after) = Instant::now() + Duration::from_secs(120);
    *guard(&state.dismiss_on_blur) = false;
    // Прячем до слоя выделения: иначе карточка Lumen на кадр растягивается на весь монитор.
    let _ = window.hide();
    window
        .set_position(PhysicalPosition::new(info.x, info.y))
        .map_err(|err| err.to_string())?;
    window
        .set_size(LogicalSize::new(1.0, 1.0))
        .map_err(|err| err.to_string())?;
    let _ = window.set_always_on_top(true);
    let _ = window.set_ignore_cursor_events(false);
    window::fit_shape(&window, false);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

#[tauri::command]
pub fn capture_reveal(
    app: AppHandle,
    state: State<'_, AppState>,
    capture: State<'_, CaptureState>,
) -> Result<(), String> {
    crate::core::catalog::require(&state, "capture")?;
    let session = guard(&capture.session)
        .clone()
        .ok_or("Сначала выделите область")?;
    let window = app
        .get_webview_window("main")
        .ok_or("Окно Lumen не найдено")?;
    window
        .set_position(PhysicalPosition::new(session.origin_x, session.origin_y))
        .map_err(|err| err.to_string())?;
    window
        .set_size(LogicalSize::new(
            session.width as f64 / session.scale,
            session.height as f64 / session.scale,
        ))
        .map_err(|err| err.to_string())?;
    let _ = window.set_always_on_top(true);
    window::fit_shape(&window, false);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

#[tauri::command]
pub fn capture_cancel(
    app: AppHandle,
    state: State<'_, AppState>,
    capture: State<'_, CaptureState>,
) -> Result<(), String> {
    crate::core::catalog::require(&state, "capture")?;
    *guard(&capture.session) = None;
    window::open(&app, "capture");
    Ok(())
}

#[tauri::command]
pub fn capture_recognize(
    app: AppHandle,
    state: State<'_, AppState>,
    capture: State<'_, CaptureState>,
    region: RegionArgs,
) -> Result<OcrResult, String> {
    crate::core::catalog::require(&state, "capture")?;
    let session = guard(&capture.session)
        .clone()
        .ok_or("Сначала выделите область")?;
    if region.width < 8.0 || region.height < 8.0 {
        return Err("Область слишком маленькая".into());
    }
    let window = app
        .get_webview_window("main")
        .ok_or("Окно Lumen не найдено")?;
    window.hide().map_err(|err| err.to_string())?;
    thread::sleep(Duration::from_millis(200));

    let monitors = xcap::Monitor::all().map_err(|err| err.to_string())?;
    let mut monitor = None;
    for item in monitors {
        let info = geom(&item)?;
        if info.x == session.origin_x && info.y == session.origin_y {
            monitor = Some(item);
            break;
        }
    }
    let monitor = monitor.ok_or("Монитор для снимка не найден")?;
    let shot = monitor.capture_image().map_err(|err| err.to_string())?;
    let scale_x = shot.width() as f64 / session.width.max(1) as f64;
    let scale_y = shot.height() as f64 / session.height.max(1) as f64;
    let x = (region.x * session.scale * scale_x).round().max(0.0) as u32;
    let y = (region.y * session.scale * scale_y).round().max(0.0) as u32;
    let width = (region.width * session.scale * scale_x).round().max(1.0) as u32;
    let height = (region.height * session.scale * scale_y).round().max(1.0) as u32;
    let x = x.min(shot.width().saturating_sub(1));
    let y = y.min(shot.height().saturating_sub(1));
    let width = width.min(shot.width() - x);
    let height = height.min(shot.height() - y);
    let crop = image::imageops::crop_imm(&shot, x, y, width, height).to_image();
    let preview = jpeg_preview(&crop)?;
    let mut png = Cursor::new(Vec::new());
    crop.write_to(&mut png, ImageFormat::Png)
        .map_err(|err| err.to_string())?;
    let text = match recognize_png(png.get_ref()) {
        Ok(text) => text,
        Err(err) => {
            return Ok(OcrResult {
                text: String::new(),
                preview,
                error: Some(err),
            });
        }
    };
    let error = if text.trim().is_empty() {
        Some("В области не нашлось текста".into())
    } else {
        None
    };
    *guard(&capture.session) = None;
    Ok(OcrResult {
        text,
        preview,
        error,
    })
}
