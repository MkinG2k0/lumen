use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::imageops::FilterType;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    IsWindowVisible, PeekMessageW, RegisterClassExW, SetWindowPos, TranslateMessage, HWND_TOPMOST,
    MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, ULW_ALPHA,
    UpdateLayeredWindow, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::flyout::{open_kind, FLYOUT_PAD};
use super::win32::window_rect;
use super::{placed_get, FLYOUT_LABEL, TOOLS_LABEL};
use crate::core::state::{guard, AppState};

static DRAGGING: AtomicBool = AtomicBool::new(false);
static DRAG_GEN: AtomicU64 = AtomicU64::new(0);
static GHOST_CLASS_READY: OnceLock<Result<(), String>> = OnceLock::new();

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockTrayDragEvent {
    pub phase: String,
    pub id: String,
    pub source: String,
    pub over: Option<String>,
    pub tools_x: f64,
    pub tools_y: f64,
    pub flyout_x: f64,
    pub flyout_y: f64,
}

pub(crate) fn is_dragging() -> bool {
    DRAGGING.load(Ordering::SeqCst)
}

pub(crate) fn cancel() {
    DRAG_GEN.fetch_add(1, Ordering::SeqCst);
    DRAGGING.store(false, Ordering::SeqCst);
}

fn rect_contains(rect: (i32, i32, i32, i32), pt: (i32, i32)) -> bool {
    let (l, t, r, b) = rect;
    pt.0 >= l && pt.0 < r && pt.1 >= t && pt.1 < b
}

pub(crate) fn classify_drag_target(
    pt: (i32, i32),
    tools_rect: Option<(i32, i32, i32, i32)>,
    flyout_rect: Option<(i32, i32, i32, i32)>,
    scale: f64,
) -> Option<&'static str> {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    if let Some((l, t, r, b)) = flyout_rect {
        let pad = (FLYOUT_PAD * scale).round() as i32;
        let card = (l + pad, t + pad, r - pad, b - pad);
        if card.2 > card.0 && card.3 > card.1 && rect_contains(card, pt) {
            return Some("flyout");
        }
    }
    if let Some((l, t, r, b)) = tools_rect {
        let slack = (4.0 * scale).round() as i32;
        let expanded = (l - slack, t - slack, r + slack, b + slack);
        if rect_contains(expanded, pt) {
            return Some("tools");
        }
    }
    None
}

fn is_light_hex(hex: &str) -> bool {
    let raw = hex.trim().strip_prefix('#');
    let Some(raw) = raw else {
        return false;
    };
    if raw.len() != 6 {
        return false;
    }
    let Ok(r) = u8::from_str_radix(&raw[0..2], 16) else {
        return false;
    };
    let Ok(g) = u8::from_str_radix(&raw[2..4], 16) else {
        return false;
    };
    let Ok(b) = u8::from_str_radix(&raw[4..6], 16) else {
        return false;
    };
    let luma = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
    luma > 128.0
}

fn rounded_box_sdf(x: f64, y: f64, half: f64, radius: f64) -> f64 {
    let qx = x.abs() - (half - radius);
    let qy = y.abs() - (half - radius);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - radius
}

pub(crate) fn build_ghost_bgra(
    icon_data_url: Option<&str>,
    scale: f64,
    is_light: bool,
) -> (i32, Vec<u8>) {
    let scale = if scale.is_finite() {
        scale.max(0.5)
    } else {
        1.0
    };
    let size = (36.0 * scale).round().clamp(28.0, 72.0) as i32;
    let mut bgra = vec![0u8; (size * size * 4) as usize];

    let center = (f64::from(size) - 1.0) / 2.0;
    let half = f64::from(size) / 2.0 - 1.0;
    let radius = (8.0 * scale).min(half);

    let (fill_rgb, border_rgb): ([f64; 3], [f64; 3]) = if is_light {
        ([244.0, 244.0, 246.0], [180.0, 180.0, 188.0])
    } else {
        ([34.0, 34.0, 38.0], [88.0, 88.0, 96.0])
    };
    let fill_alpha = 232.0 / 255.0;
    let border_alpha = 220.0 / 255.0;

    for py in 0..size {
        for px in 0..size {
            let d = rounded_box_sdf(f64::from(px) - center, f64::from(py) - center, half, radius);
            let outer_cov = (0.5 - d).clamp(0.0, 1.0);
            if outer_cov <= 0.0 {
                continue;
            }
            let inner_cov = (0.5 - (d + 1.0)).clamp(0.0, 1.0);
            let border_cov = (outer_cov - inner_cov).max(0.0);

            let a_fill = fill_alpha * inner_cov;
            let a_border = border_alpha * border_cov;
            let a = (a_fill + a_border).clamp(0.0, 1.0);
            let r = fill_rgb[0] * a_fill + border_rgb[0] * a_border;
            let g = fill_rgb[1] * a_fill + border_rgb[1] * a_border;
            let b = fill_rgb[2] * a_fill + border_rgb[2] * a_border;

            let idx = ((py * size + px) * 4) as usize;
            bgra[idx] = b.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 2] = r.round().clamp(0.0, 255.0) as u8;
            bgra[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    let icon_px = (18.0 * scale).round().max(12.0) as u32;
    let decoded = icon_data_url
        .and_then(|url| url.strip_prefix("data:image/png;base64,"))
        .and_then(|b64| BASE64.decode(b64).ok())
        .and_then(|bytes| image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok());

    if let Some(img) = decoded {
        let rgba = img.resize_exact(icon_px, icon_px, FilterType::Lanczos3).to_rgba8();
        let ox = (size - icon_px as i32) / 2;
        let oy = (size - icon_px as i32) / 2;
        for (iy, py) in (0..icon_px).enumerate() {
            let dy = oy + iy as i32;
            if dy < 0 || dy >= size {
                continue;
            }
            for (ix, px) in (0..icon_px).enumerate() {
                let dx = ox + ix as i32;
                if dx < 0 || dx >= size {
                    continue;
                }
                let p = rgba.get_pixel(px, py);
                let sa = f64::from(p[3]) / 255.0;
                if sa <= 0.0 {
                    continue;
                }
                let idx = ((dy * size + dx) * 4) as usize;
                let inv = 1.0 - sa;
                let dst_b = f64::from(bgra[idx]);
                let dst_g = f64::from(bgra[idx + 1]);
                let dst_r = f64::from(bgra[idx + 2]);
                let dst_a = f64::from(bgra[idx + 3]) / 255.0;

                let out_b = f64::from(p[2]) * sa + dst_b * inv;
                let out_g = f64::from(p[1]) * sa + dst_g * inv;
                let out_r = f64::from(p[0]) * sa + dst_r * inv;
                let out_a = sa + dst_a * inv;

                bgra[idx] = out_b.round().clamp(0.0, 255.0) as u8;
                bgra[idx + 1] = out_g.round().clamp(0.0, 255.0) as u8;
                bgra[idx + 2] = out_r.round().clamp(0.0, 255.0) as u8;
                bgra[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    } else {
        // Fallback small centered dot matching `.dock-dot`.
        let r_dot = (4.0 * scale).max(3.0);
        let dot_rgb = if is_light { [40.0, 40.0, 46.0] } else { [240.0, 240.0, 245.0] };
        for py in 0..size {
            for px in 0..size {
                let dist = ((f64::from(px) - center).powi(2) + (f64::from(py) - center).powi(2)).sqrt();
                let sa = (0.5 - (dist - r_dot)).clamp(0.0, 1.0);
                if sa <= 0.0 {
                    continue;
                }
                let idx = ((py * size + px) * 4) as usize;
                let inv = 1.0 - sa;
                bgra[idx] = (dot_rgb[2] * sa + f64::from(bgra[idx]) * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                bgra[idx + 1] = (dot_rgb[1] * sa + f64::from(bgra[idx + 1]) * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                bgra[idx + 2] = (dot_rgb[0] * sa + f64::from(bgra[idx + 2]) * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let dst_a = f64::from(bgra[idx + 3]) / 255.0;
                bgra[idx + 3] = ((sa + dst_a * inv) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }

    (size, bgra)
}

unsafe extern "system" fn ghost_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn ensure_ghost_class() -> Result<(), String> {
    GHOST_CLASS_READY
        .get_or_init(|| unsafe {
            let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(ghost_wnd_proc),
                hInstance: instance.into(),
                lpszClassName: w!("LumenTrayDragGhost"),
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err("RegisterClassExW failed".into());
            }
            Ok(())
        })
        .clone()
}

unsafe fn create_ghost_window(x: i32, y: i32, size: i32, bgra: &[u8]) -> Option<HWND> {
    if ensure_ghost_class().is_err() || bgra.len() != (size * size * 4) as usize {
        return None;
    }
    let instance = GetModuleHandleW(None).ok()?;
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
        w!("LumenTrayDragGhost"),
        PCWSTR::null(),
        WS_POPUP,
        x,
        y,
        size,
        size,
        None,
        None,
        Some(HINSTANCE(instance.0)),
        None,
    )
    .ok()?;

    let hdc_screen = GetDC(None);
    let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let bitmap = CreateDIBSection(Some(hdc_mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
    let Some(bitmap) = bitmap else {
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);
        let _ = DestroyWindow(hwnd);
        return None;
    };
    if !bits.is_null() {
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
    }
    let old = SelectObject(hdc_mem, bitmap.into());
    let win_size = SIZE { cx: size, cy: size };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT { x, y };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let updated = UpdateLayeredWindow(
        hwnd,
        Some(hdc_screen),
        Some(&dst),
        Some(&win_size),
        Some(hdc_mem),
        Some(&src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
    let _ = SelectObject(hdc_mem, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(hdc_mem);
    let _ = ReleaseDC(None, hdc_screen);
    if updated.is_err() {
        let _ = DestroyWindow(hwnd);
        return None;
    }
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOPMOST),
        x,
        y,
        size,
        size,
        SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    Some(hwnd)
}

unsafe fn move_ghost_window(hwnd: HWND, x: i32, y: i32) {
    let _ = SetWindowPos(
        hwnd,
        None,
        x,
        y,
        0,
        0,
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

fn visible_window_rect(app: &AppHandle, label: &str) -> Option<(i32, i32, i32, i32)> {
    let win = app.get_webview_window(label)?;
    let foreign = win.hwnd().ok()?;
    let hwnd = HWND(foreign.0);
    if !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return None;
    }
    let mut rect = RECT::default();
    if window_rect(hwnd, &mut rect).is_err() {
        return None;
    }
    Some((rect.left, rect.top, rect.right, rect.bottom))
}

fn emit_drag_event(app: &AppHandle, payload: &DockTrayDragEvent) {
    for label in [TOOLS_LABEL, FLYOUT_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.emit("dock-tray-drag", payload);
        }
    }
}

#[tauri::command]
pub fn dock_tray_drag_start(
    app: AppHandle,
    id: String,
    source: String,
    icon: Option<String>,
) -> Result<(), String> {
    if source != "flyout" && source != "bar" {
        return Err("Неизвестный источник перетаскивания".into());
    }
    let scale = placed_get(TOOLS_LABEL)
        .map(|slot| slot.scale.max(0.5))
        .unwrap_or(1.0);
    let is_light = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            if let Some(custom) = &prefs.dock.custom_theme {
                is_light_hex(&custom.bg)
            } else {
                prefs.dock.theme == "windows-light"
            }
        })
        .unwrap_or(false);

    let my_gen = DRAG_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    DRAGGING.store(true, Ordering::SeqCst);

    let thread_app = app.clone();
    std::thread::Builder::new()
        .name("lumen-tray-drag".into())
        .spawn(move || {
            let (ghost_size, bgra) = build_ghost_bgra(icon.as_deref(), scale, is_light);
            let half = ghost_size / 2;
            let mut pt = POINT::default();
            let _ = unsafe { GetCursorPos(&mut pt) };
            let ghost_hwnd =
                unsafe { create_ghost_window(pt.x - half, pt.y - half, ghost_size, &bgra) };

            let mut last_pt = (pt.x, pt.y);
            let mut last_over: Option<&'static str> = None;
            let mut first_tick = true;
            let mut was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;

            loop {
                if DRAG_GEN.load(Ordering::SeqCst) != my_gen {
                    break;
                }
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                let _ = unsafe { GetCursorPos(&mut pt) };
                let esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
                if esc && !was_esc {
                    emit_drag_event(
                        &thread_app,
                        &DockTrayDragEvent {
                            phase: "cancel".into(),
                            id: id.clone(),
                            source: source.clone(),
                            over: None,
                            tools_x: 0.0,
                            tools_y: 0.0,
                            flyout_x: 0.0,
                            flyout_y: 0.0,
                        },
                    );
                    break;
                }
                was_esc = esc;

                let tools_rect = visible_window_rect(&thread_app, TOOLS_LABEL);
                let flyout_rect = if open_kind().as_deref() == Some("tray") {
                    visible_window_rect(&thread_app, FLYOUT_LABEL)
                } else {
                    None
                };

                if let Some(hwnd) = ghost_hwnd {
                    if (pt.x, pt.y) != last_pt {
                        unsafe { move_ghost_window(hwnd, pt.x - half, pt.y - half) };
                    }
                }

                let over = classify_drag_target((pt.x, pt.y), tools_rect, flyout_rect, scale);
                let (tools_x, tools_y) = tools_rect
                    .map(|(l, t, _, _)| (f64::from(pt.x - l) / scale, f64::from(pt.y - t) / scale))
                    .unwrap_or((0.0, 0.0));
                let (flyout_x, flyout_y) = flyout_rect
                    .map(|(l, t, _, _)| (f64::from(pt.x - l) / scale, f64::from(pt.y - t) / scale))
                    .unwrap_or((0.0, 0.0));

                let left_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
                if !left_down {
                    emit_drag_event(
                        &thread_app,
                        &DockTrayDragEvent {
                            phase: "drop".into(),
                            id: id.clone(),
                            source: source.clone(),
                            over: over.map(str::to_string),
                            tools_x,
                            tools_y,
                            flyout_x,
                            flyout_y,
                        },
                    );
                    break;
                }

                if first_tick || (pt.x, pt.y) != last_pt || over != last_over {
                    first_tick = false;
                    last_pt = (pt.x, pt.y);
                    last_over = over;
                    emit_drag_event(
                        &thread_app,
                        &DockTrayDragEvent {
                            phase: "move".into(),
                            id: id.clone(),
                            source: source.clone(),
                            over: over.map(str::to_string),
                            tools_x,
                            tools_y,
                            flyout_x,
                            flyout_y,
                        },
                    );
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            if let Some(hwnd) = ghost_hwnd {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            if DRAG_GEN.load(Ordering::SeqCst) == my_gen {
                DRAGGING.store(false, Ordering::SeqCst);
            }
        })
        .map_err(|err| err.to_string())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{build_ghost_bgra, classify_drag_target};

    #[test]
    fn classify_drag_target_excludes_flyout_shadow_padding_and_prefers_card() {
        let tools = Some((100, 200, 300, 252));
        // Flyout sits above tools with 12px shadow padding, so bottom 4px overlaps tools top
        let flyout = Some((120, 80, 340, 204));

        // Inside flyout card (after 12px pad: 132..328, 92..192)
        assert_eq!(
            classify_drag_target((180, 140), tools, flyout, 1.0),
            Some("flyout")
        );

        // Inside tools top edge where flyout shadow overlaps (y=201 is inside flyout window 80..204,
        // but outside flyout card 92..192 and inside tools 200..252)
        assert_eq!(
            classify_drag_target((180, 201), tools, flyout, 1.0),
            Some("tools")
        );

        // Inside 4px gap slack above tools (y=197)
        assert_eq!(
            classify_drag_target((180, 197), tools, flyout, 1.0),
            Some("tools")
        );

        // Outside both
        assert_eq!(classify_drag_target((50, 50), tools, flyout, 1.0), None);
    }

    #[test]
    fn build_ghost_bgra_creates_valid_buffer_with_fallback_dot() {
        let (size, bgra) = build_ghost_bgra(None, 1.0, false);
        assert_eq!(size, 36);
        assert_eq!(bgra.len(), (size * size * 4) as usize);
        assert!(bgra.iter().any(|&b| b != 0));
    }
}
