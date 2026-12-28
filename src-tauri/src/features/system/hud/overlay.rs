//! Нативный GPU-оверлей мониторинга (FPS / frametime / датчики) без WebView2.
//!
//! В обычном режиме окно сжимается точно до габаритов активных виджетов и ставится
//! в полностью прозрачный для кликов режим (`WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`).
//! В режиме редактирования (`edit_mode == true`) разворачивается на выбранный монитор
//! и позволяет перетаскивать блоки с привязкой к сетке 8px прямо на 240 Гц.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW, RegisterClassW,
    SetCursor, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    IDC_SIZEALL, MA_NOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::config::{self, HudConfig};
use super::{HudState, HudTelemetrySnapshot};
use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::features::system::hwmon::{self, HwMonSnapshot};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::Rect;

mod paint;

use paint::{active_scene, container_origin, edit_banner_rects, RenderState, GRID_STEP, PAD};

const CLASS: windows::core::PCWSTR = w!("Lumen.NativeHudOverlay");
const HISTORY_CAP: usize = 15 * 60;

static ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static HOST: RefCell<Option<HudHost>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudMonitorInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub primary: bool,
}

#[derive(Clone)]
struct MonitorRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f32,
}

struct DragState {
    widget_id: String,
    start_x: f32,
    start_y: f32,
    orig_x: f64,
    orig_y: f64,
    last_x: f64,
    last_y: f64,
}

struct HudHost {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    cfg: HudConfig,
    telemetry: HudTelemetrySnapshot,
    hwmon: HwMonSnapshot,
    last_hwmon_ts: i64,
    sensor_history: HashMap<String, Vec<f64>>,
    scale: f32,
    win_x: i32,
    win_y: i32,
    win_w_px: i32,
    win_h_px: i32,
    win_w_dip: f32,
    win_h_dip: f32,
    origin_x: f32,
    origin_y: f32,
    edit_mode: bool,
    drag: Option<DragState>,
    hover_widget: Option<String>,
    hover_done_btn: bool,
    pressing_done_btn: bool,
}

#[derive(Default)]
struct PointerOutcome {
    capture: Option<bool>,
    exit_edit: bool,
    save_move: Option<(String, f64, f64)>,
}

pub fn is_active_for_events(_app: &AppHandle) -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

pub fn list_monitors(app: &AppHandle) -> Vec<HudMonitorInfo> {
    let Some(win) = app.get_webview_window("main") else {
        return Vec::new();
    };
    let primary_pos = win
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (*m.position(), *m.size()));
    let Ok(monitors) = win.available_monitors() else {
        return Vec::new();
    };
    monitors
        .into_iter()
        .enumerate()
        .map(|(idx, m)| {
            let pos = *m.position();
            let size = *m.size();
            let primary = primary_pos
                .map(|(pp, ps)| {
                    pp.x == pos.x
                        && pp.y == pos.y
                        && ps.width == size.width
                        && ps.height == size.height
                })
                .unwrap_or(idx == 0);
            let raw_name = m
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Монитор {}", idx + 1));
            let label = format!(
                "{} ({}×{})",
                raw_name.trim_start_matches(r"\\.\"),
                size.width,
                size.height
            );
            HudMonitorInfo {
                id: format!("monitor:{idx}"),
                name: label,
                width: size.width,
                height: size.height,
                x: pos.x,
                y: pos.y,
                scale: m.scale_factor(),
                primary,
            }
        })
        .collect()
}

fn pick_monitor_rect(app: &AppHandle, monitor_pref: &str) -> MonitorRect {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(monitors) = win.available_monitors() {
            let picked = if monitor_pref == "cursor" {
                win.cursor_position().ok().and_then(|cursor| {
                    monitors
                        .iter()
                        .find(|m| {
                            let p = m.position();
                            let s = m.size();
                            cursor.x >= p.x as f64
                                && cursor.x < p.x as f64 + s.width as f64
                                && cursor.y >= p.y as f64
                                && cursor.y < p.y as f64 + s.height as f64
                        })
                        .cloned()
                })
            } else if let Some(idx_str) = monitor_pref.strip_prefix("monitor:") {
                idx_str
                    .parse::<usize>()
                    .ok()
                    .and_then(|idx| monitors.get(idx).cloned())
            } else {
                None
            };
            let mon = picked
                .or_else(|| win.primary_monitor().ok().flatten())
                .or_else(|| monitors.into_iter().next());
            if let Some(m) = mon {
                return MonitorRect {
                    x: m.position().x,
                    y: m.position().y,
                    w: m.size().width as i32,
                    h: m.size().height as i32,
                    scale: (m.scale_factor() as f32).max(0.5),
                };
            }
        }
    }
    let m = runtime::primary_monitor();
    MonitorRect {
        x: m.work.left,
        y: m.work.top,
        w: (m.work.right - m.work.left).max(1280),
        h: (m.work.bottom - m.work.top).max(720),
        scale: m.scale.max(0.5),
    }
}

pub fn sync_window(app: &AppHandle, cfg: &HudConfig, feature_enabled: bool) {
    let want_visible = feature_enabled && cfg.visible;
    if !want_visible {
        hide_immediate(app);
        return;
    }
    ACTIVE.store(true, Ordering::SeqCst);
    let mon = pick_monitor_rect(app, &cfg.monitor);
    let cfg_owned = cfg.clone();
    let hwmon_snap = hwmon::read_snapshot(app);
    let telemetry = app
        .try_state::<HudState>()
        .map(|st| super::build_telemetry(&st))
        .unwrap_or_default();
    let handle = app.clone();
    runtime::post(move || {
        if !ACTIVE.load(Ordering::SeqCst) {
            close_on_ui();
            return;
        }
        if let Err(err) = apply_on_ui(handle, cfg_owned, mon, telemetry, hwmon_snap) {
            close_on_ui();
            ACTIVE.store(false, Ordering::SeqCst);
            debug::note("warn", format!("Native HUD overlay: {err}"));
        }
    });
}

pub fn push_data(telemetry: HudTelemetrySnapshot, hwmon_snap: HwMonSnapshot) {
    if !ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    runtime::post(move || {
        HOST.with(|slot| {
            let Ok(mut borrow) = slot.try_borrow_mut() else {
                return;
            };
            let Some(host) = borrow.as_mut() else {
                return;
            };
            host.telemetry = telemetry;
            host.record_hwmon(hwmon_snap);
            let _ = host.draw();
        });
    });
}

pub fn hide_immediate(_app: &AppHandle) {
    let was = ACTIVE.swap(false, Ordering::SeqCst);
    if was {
        debug::note("info", "hud overlay hide (native)");
    }
    runtime::post(close_on_ui);
}

pub fn destroy_immediate(app: &AppHandle) {
    hide_immediate(app);
}

fn compute_frame(cfg: &HudConfig, mon: &MonitorRect) -> (i32, i32, i32, i32, f32, f32, f32, f32) {
    let scale = mon.scale.max(0.5);
    let mon_w_dip = mon.w as f32 / scale;
    let mon_h_dip = mon.h as f32 / scale;
    let (cx, cy, sw, sh) = active_scene(cfg)
        .map(|scene| container_origin(cfg, scene, mon_w_dip, mon_h_dip))
        .unwrap_or((16.0, 16.0, 240.0, 96.0));

    if cfg.edit_mode {
        (mon.x, mon.y, mon.w, mon.h, mon_w_dip, mon_h_dip, cx, cy)
    } else {
        let win_w_dip = (sw + PAD * 2.0).max(64.0);
        let win_h_dip = (sh + PAD * 2.0).max(40.0);
        let win_x = mon.x + ((cx - PAD) * scale).round() as i32;
        let win_y = mon.y + ((cy - PAD) * scale).round() as i32;
        let win_w_px = (win_w_dip * scale).round() as i32;
        let win_h_px = (win_h_dip * scale).round() as i32;
        (win_x, win_y, win_w_px, win_h_px, win_w_dip, win_h_dip, PAD, PAD)
    }
}

fn apply_on_ui(
    app: AppHandle,
    cfg: HudConfig,
    mon: MonitorRect,
    telemetry: HudTelemetrySnapshot,
    hwmon_snap: HwMonSnapshot,
) -> Result<(), String> {
    let scale = mon.scale.max(0.5);
    let (win_x, win_y, win_w_px, win_h_px, win_w_dip, win_h_dip, origin_x, origin_y) =
        compute_frame(&cfg, &mon);
    let edit_mode = cfg.edit_mode;

    let updated = HOST.with(|slot| -> Result<Option<(HWND, bool)>, String> {
        let mut borrow = slot.borrow_mut();
        let Some(host) = borrow.as_mut() else {
            return Ok(None);
        };
        let mode_changed = host.edit_mode != edit_mode;
        let size_changed = host.win_w_px != win_w_px
            || host.win_h_px != win_h_px
            || (host.scale - scale).abs() > 0.001;
        host.app = app.clone();
        host.cfg = cfg.clone();
        host.telemetry = telemetry.clone();
        host.record_hwmon(hwmon_snap.clone());
        host.scale = scale;
        host.win_x = win_x;
        host.win_y = win_y;
        host.win_w_px = win_w_px;
        host.win_h_px = win_h_px;
        host.win_w_dip = win_w_dip;
        host.win_h_dip = win_h_dip;
        host.origin_x = origin_x;
        host.origin_y = origin_y;
        host.edit_mode = edit_mode;
        if !edit_mode {
            host.drag = None;
            host.hover_widget = None;
            host.hover_done_btn = false;
            host.pressing_done_btn = false;
        }
        if size_changed {
            with_gpu(|gpu| host.surface.resize(gpu, win_w_px as u32, win_h_px as u32, scale))
                .map_err(|e| e.to_string())?;
        }
        host.draw().map_err(|e| e.to_string())?;
        Ok(Some((host.hwnd, mode_changed)))
    })?;

    if let Some((hwnd, mode_changed)) = updated {
        unsafe {
            if mode_changed {
                apply_clickthrough_exstyle(hwnd, edit_mode);
            }
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                win_x,
                win_y,
                win_w_px,
                win_h_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | if mode_changed { SWP_FRAMECHANGED } else { Default::default() },
            );
        }
        return Ok(());
    }

    let hwnd = create_window(win_x, win_y, win_w_px, win_h_px, edit_mode)
        .map_err(|e| e.to_string())?;
    let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, win_w_px as u32, win_h_px as u32, scale))
        .map_err(|e| e.to_string())?;

    let mut host = HudHost {
        hwnd,
        surface,
        app,
        cfg,
        telemetry,
        hwmon: HwMonSnapshot::empty(),
        last_hwmon_ts: 0,
        sensor_history: HashMap::new(),
        scale,
        win_x,
        win_y,
        win_w_px,
        win_h_px,
        win_w_dip,
        win_h_dip,
        origin_x,
        origin_y,
        edit_mode,
        drag: None,
        hover_widget: None,
        hover_done_btn: false,
        pressing_done_btn: false,
    };
    host.record_hwmon(hwmon_snap);
    host.draw().map_err(|e| e.to_string())?;
    HOST.with(|slot| *slot.borrow_mut() = Some(host));
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            win_x,
            win_y,
            win_w_px,
            win_h_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    debug::note("info", format!("hud overlay show (native) edit={edit_mode}"));
    Ok(())
}

unsafe fn apply_clickthrough_exstyle(hwnd: HWND, edit_mode: bool) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let transparent = WS_EX_TRANSPARENT.0 as isize;
    let next = if edit_mode {
        ex & !transparent
    } else {
        ex | transparent
    };
    if next != ex {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
    }
}

fn create_window(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    edit_mode: bool,
) -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let registered = CLASS_REGISTERED.with(|flag| {
            let mut flag = flag.borrow_mut();
            if !*flag {
                let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
                let ok = RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    hCursor: cursor,
                    lpszClassName: CLASS,
                    ..Default::default()
                }) != 0;
                *flag = ok;
            }
            *flag
        });
        if !registered {
            return Err(windows::core::Error::from_win32());
        }
        let mut ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if !edit_mode {
            ex |= WS_EX_TRANSPARENT;
        }
        CreateWindowExW(
            ex,
            CLASS,
            w!("Lumen — Игровой оверлей"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn close_on_ui() {
    let host = HOST.with(|slot| slot.borrow_mut().take());
    if let Some(host) = host {
        unsafe {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(host.hwnd);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let id = HOST.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().map(|h| {
                            if h.hover_done_btn {
                                IDC_HAND
                            } else if h.drag.is_some() || h.hover_widget.is_some() {
                                IDC_SIZEALL
                            } else {
                                IDC_ARROW
                            }
                        })
                    })
                    .unwrap_or(IDC_ARROW)
            });
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_CLOSE => {
            let app = HOST.with(|slot| slot.try_borrow().ok().and_then(|b| b.as_ref().map(|h| h.app.clone())));
            if let Some(app) = app {
                super::hide_from_window_close(&app);
            } else {
                close_on_ui();
            }
        }
        WM_CAPTURECHANGED => {
            HOST.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(host) = borrow.as_mut() {
                        host.drag = None;
                        host.pressing_done_btn = false;
                    }
                }
            });
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let (outcome, app_opt) = HOST.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return (PointerOutcome::default(), None);
                };
                let Some(host) = borrow.as_mut() else {
                    return (PointerOutcome::default(), None);
                };
                let out = host.pointer(message, lparam);
                (out, Some(host.app.clone()))
            });
            if let Some(cap) = outcome.capture {
                if cap {
                    let _ = SetCapture(hwnd);
                } else {
                    let _ = ReleaseCapture();
                }
            }
            if let Some(app) = app_opt {
                if let Some((widget_id, nx, ny)) = outcome.save_move {
                    persist_widget_move(app.clone(), widget_id, nx, ny);
                }
                if outcome.exit_edit {
                    persist_exit_edit(app);
                }
            }
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    LRESULT(0)
}

fn persist_widget_move(app: AppHandle, widget_id: String, nx: f64, ny: f64) {
    let Some(state) = app.try_state::<HudState>() else {
        return;
    };
    let clean = {
        let mut cfg = guard(&state.config);
        let active_id = cfg.active_scene_id.clone();
        if let Some(scene) = cfg.scenes.iter_mut().find(|s| s.id == active_id) {
            if let Some(w) = scene.widgets.iter_mut().find(|w| w.id == widget_id) {
                w.x = nx;
                w.y = ny;
            }
        }
        cfg.clone()
    };
    if let Some(app_state) = app.try_state::<AppState>() {
        let root = app_state.root.clone();
        let save_cfg = clean.clone();
        std::thread::spawn(move || {
            let _ = config::save(&root, &save_cfg);
        });
    }
    let _ = app.emit_to("main", "hud-config", clean);
}

fn persist_exit_edit(app: AppHandle) {
    let Some(state) = app.try_state::<HudState>() else {
        return;
    };
    let clean = {
        let mut cfg = guard(&state.config);
        cfg.edit_mode = false;
        cfg.clone()
    };
    if let Some(app_state) = app.try_state::<AppState>() {
        let root = app_state.root.clone();
        let save_cfg = clean.clone();
        std::thread::spawn(move || {
            let _ = config::save(&root, &save_cfg);
        });
    }
    let _ = app.emit_to("main", "hud-config", clean);
    super::queue_overlay_sync(&app);
}

impl HudHost {
    fn record_hwmon(&mut self, snap: HwMonSnapshot) {
        let is_new_tick = snap.ts == 0 || snap.ts != self.last_hwmon_ts || self.sensor_history.is_empty();
        if is_new_tick {
            if snap.ts > 0 {
                self.last_hwmon_ts = snap.ts;
            }
            for hw in &snap.hardware {
                for s in &hw.sensors {
                    if let Some(v) = s.value {
                        if v.is_finite() {
                            let hist = self.sensor_history.entry(s.id.clone()).or_default();
                            if hist.len() >= HISTORY_CAP {
                                hist.remove(0);
                            }
                            hist.push(v);
                        }
                    }
                }
            }
        }
        self.hwmon = snap;
    }

    fn draw(&self) -> windows::core::Result<()> {
        let Some(scene) = active_scene(&self.cfg) else {
            return Ok(());
        };
        let drag_override = self
            .drag
            .as_ref()
            .map(|d| (d.widget_id.as_str(), d.last_x, d.last_y));
        let state = RenderState {
            cfg: &self.cfg,
            scene,
            telemetry: &self.telemetry,
            hwmon: &self.hwmon,
            sensor_history: &self.sensor_history,
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            win_w_dip: self.win_w_dip,
            win_h_dip: self.win_h_dip,
            drag_override,
            hover_widget: self.hover_widget.as_deref(),
            hover_done_btn: self.hover_done_btn,
        };
        with_gpu(|gpu| self.surface.draw(gpu, |ctx| paint::render(ctx, &state)))
    }

    fn hit_widget(&self, lx: f32, ly: f32) -> Option<(String, f64, f64)> {
        let scene = active_scene(&self.cfg)?;
        let scale = (scene.style.scale as f32).clamp(0.5, 3.0);
        for w in scene.widgets.iter().rev() {
            let r = Rect::new(
                self.origin_x + w.x as f32 * scale,
                self.origin_y + w.y as f32 * scale,
                w.w as f32 * scale,
                w.h as f32 * scale,
            );
            if r.contains(lx, ly) {
                return Some((w.id.clone(), w.x, w.y));
            }
        }
        None
    }

    fn pointer(&mut self, message: u32, lparam: LPARAM) -> PointerOutcome {
        let mut out = PointerOutcome::default();
        if !self.edit_mode {
            return out;
        }
        let lx = (lparam.0 as i16 as i32) as f32 / self.scale;
        let ly = ((lparam.0 >> 16) as i16 as i32) as f32 / self.scale;
        let (_, done_btn) = edit_banner_rects(self.win_w_dip);

        match message {
            WM_MOUSEMOVE => {
                if let Some(ref mut drag) = self.drag {
                    let scene_scale = active_scene(&self.cfg)
                        .map(|s| s.style.scale.clamp(0.5, 3.0))
                        .unwrap_or(1.0);
                    let dx = f64::from(lx - drag.start_x) / scene_scale;
                    let dy = f64::from(ly - drag.start_y) / scene_scale;
                    let nx = ((drag.orig_x + dx) / GRID_STEP).round().max(0.0) * GRID_STEP;
                    let ny = ((drag.orig_y + dy) / GRID_STEP).round().max(0.0) * GRID_STEP;
                    if (nx - drag.last_x).abs() > 0.1 || (ny - drag.last_y).abs() > 0.1 {
                        drag.last_x = nx;
                        drag.last_y = ny;
                        let _ = self.draw();
                    }
                    return out;
                }
                let next_done = done_btn.contains(lx, ly);
                let next_w = if next_done {
                    None
                } else {
                    self.hit_widget(lx, ly).map(|(id, _, _)| id)
                };
                if next_done != self.hover_done_btn || next_w != self.hover_widget {
                    self.hover_done_btn = next_done;
                    self.hover_widget = next_w;
                    let _ = self.draw();
                }
            }
            WM_LBUTTONDOWN => {
                if done_btn.contains(lx, ly) {
                    self.pressing_done_btn = true;
                    out.capture = Some(true);
                } else if let Some((id, orig_x, orig_y)) = self.hit_widget(lx, ly) {
                    self.drag = Some(DragState {
                        widget_id: id,
                        start_x: lx,
                        start_y: ly,
                        orig_x,
                        orig_y,
                        last_x: orig_x,
                        last_y: orig_y,
                    });
                    out.capture = Some(true);
                    let _ = self.draw();
                }
            }
            WM_LBUTTONUP => {
                out.capture = Some(false);
                if self.pressing_done_btn {
                    self.pressing_done_btn = false;
                    if done_btn.contains(lx, ly) {
                        out.exit_edit = true;
                    }
                    return out;
                }
                if let Some(drag) = self.drag.take() {
                    if (drag.last_x - drag.orig_x).abs() > 0.1
                        || (drag.last_y - drag.orig_y).abs() > 0.1
                    {
                        let active_id = self.cfg.active_scene_id.clone();
                        if let Some(scene) = self.cfg.scenes.iter_mut().find(|s| s.id == active_id) {
                            if let Some(w) = scene.widgets.iter_mut().find(|w| w.id == drag.widget_id) {
                                w.x = drag.last_x;
                                w.y = drag.last_y;
                            }
                        }
                        out.save_move = Some((drag.widget_id, drag.last_x, drag.last_y));
                    }
                    let _ = self.draw();
                }
            }
            _ => {}
        }
        out
    }
}
