use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, KillTimer,
    LoadCursorW, RegisterClassW, SetCursor, SetTimer, SetWindowPos, SetWindowTextW, HTCLIENT,
    HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use super::super::{wasapi, with_audio};
use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime::{self, primary_monitor};
use crate::shell::native_ui::Theme;
use crate::shell::window::geometry::place_in_bounds;

mod paint;

use paint::{Layout, RenderState};

const TIMER_HOLD: usize = 1;
const HOLD: Duration = Duration::from_millis(1800);
const ENTER_SECS: f32 = 0.26;
const EXIT_SECS: f32 = 0.18;
const CLASS: windows::core::PCWSTR = w!("Lumen.NativeVolumeOsd");

static GENERATION: AtomicU64 = AtomicU64::new(0);
static AUDIO: OnceLock<mpsc::Sender<AudioRequest>> = OnceLock::new();

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static WINDOW: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum Edit {
    Level(u8),
    ToggleMute,
}

struct AudioRequest {
    app: AppHandle,
    generation: u64,
    edit_id: u64,
    mic: bool,
    edit: Edit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Entering,
    Holding,
    Exiting,
}

struct Popup {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    layout: Layout,
    theme: Theme,
    scale: f32,
    generation: u64,
    edit_id: u64,
    volume: u8,
    muted: bool,
    mic: bool,
    dragging: bool,
    pressing_mute: bool,
    hover: bool,
    hover_interactive: bool,
    tracking_leave: bool,
    phase: Phase,
    phase_start: Instant,
    phase_from: f32,
    progress: f32,
    display_fill: f32,
    last_tick: Instant,
    expires: Instant,
}

pub(super) fn present(app: &AppHandle, volume: u8, muted: bool, mic: bool) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let (style, side, theme_name) = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            (
                prefs.audio_volume_osd_style.clone(),
                prefs.audio_volume_osd_side.clone(),
                prefs.theme.clone(),
            )
        })
        .unwrap_or_else(|| ("bar".into(), "left".into(), "graphite".into()));
    let handle = app.clone();
    runtime::post(move || {
        runtime::register_ticker(tick_animation);
        if GENERATION.load(Ordering::SeqCst) == generation {
            if let Err(error) = show(
                handle,
                generation,
                volume,
                muted,
                mic,
                Layout::new(&style, &side),
                Theme::by_name(&theme_name),
            ) {
                close();
                debug::note("warn", format!("Native volume OSD: {error}"));
            }
        }
    });
}

pub(super) fn dismiss(_app: &AppHandle) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    runtime::post(move || {
        if GENERATION.load(Ordering::SeqCst) == generation {
            close();
        }
    });
}

fn show(
    app: AppHandle,
    generation: u64,
    volume: u8,
    muted: bool,
    mic: bool,
    layout: Layout,
    theme: Theme,
) -> Result<(), String> {
    let monitor = primary_monitor();
    let scale = monitor.scale.max(0.5);
    let (w, h) = layout.size();
    let width_px = (w * f64::from(scale)).round() as i32;
    let height_px = (h * f64::from(scale)).round() as i32;
    let work = monitor.work;
    let (x, y) = place_in_bounds(
        f64::from(work.left),
        f64::from(work.top),
        f64::from(work.right - work.left),
        f64::from(work.bottom - work.top),
        f64::from(width_px),
        f64::from(height_px),
        layout.anchor(),
        layout.margin() * f64::from(scale),
    );
    let win_x = x.round() as i32;
    let win_y = y.round() as i32;
    let now = Instant::now();
    let target_fill = if muted {
        0.0
    } else {
        f32::from(volume) / 100.0
    };

    let updated_existing = WINDOW.with(|slot| -> Result<bool, String> {
        let mut borrow = slot.borrow_mut();
        let Some(popup) = borrow.as_mut() else {
            return Ok(false);
        };
        let same_shape = popup.layout == layout && popup.mic == mic;
        let size_or_scale_changed =
            popup.layout.size() != layout.size() || (popup.scale - scale).abs() > 0.001;
        popup.app = app.clone();
        popup.layout = layout;
        popup.theme = theme;
        popup.scale = scale;
        popup.generation = generation;
        popup.edit_id = 0;
        popup.volume = volume;
        popup.muted = muted;
        popup.mic = mic;
        popup.expires = now + HOLD;
        popup.last_tick = now;

        if !same_shape {
            popup.dragging = false;
            popup.pressing_mute = false;
            popup.progress = 0.0;
            popup.display_fill = target_fill;
            popup.phase = Phase::Entering;
            popup.phase_start = now;
            popup.phase_from = 0.0;
        } else if popup.phase == Phase::Exiting || popup.progress < 0.999 {
            popup.phase = Phase::Entering;
            popup.phase_start = now;
            popup.phase_from = popup.progress;
        } else {
            popup.phase = Phase::Holding;
            popup.progress = 1.0;
        }

        if size_or_scale_changed {
            with_gpu(|gpu| {
                popup
                    .surface
                    .resize(gpu, width_px as u32, height_px as u32, scale)
            })
            .map_err(|e| e.to_string())?;
        }
        unsafe {
            let _ = SetWindowTextW(
                popup.hwnd,
                if mic {
                    w!("Lumen — Microphone")
                } else {
                    w!("Lumen — Volume")
                },
            );
            let _ = SetWindowPos(
                popup.hwnd,
                Some(HWND_TOPMOST),
                win_x,
                win_y,
                width_px,
                height_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        popup.arm_hold_timer();
        popup.draw().map_err(|e| e.to_string())?;
        Ok(true)
    })?;

    if !updated_existing {
        let hwnd = create_window(win_x, win_y, width_px, height_px, mic)
            .map_err(|e| e.to_string())?;
        let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, width_px as u32, height_px as u32, scale))
            .map_err(|e| e.to_string())?;
        let popup = Popup {
            hwnd,
            surface,
            app,
            layout,
            theme,
            scale,
            generation,
            edit_id: 0,
            volume,
            muted,
            mic,
            dragging: false,
            pressing_mute: false,
            hover: false,
            hover_interactive: false,
            tracking_leave: false,
            phase: Phase::Entering,
            phase_start: now,
            phase_from: 0.0,
            progress: 0.0,
            display_fill: target_fill,
            last_tick: now,
            expires: now + HOLD,
        };
        popup.draw().map_err(|e| e.to_string())?;
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                win_x,
                win_y,
                width_px,
                height_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        popup.arm_hold_timer();
        WINDOW.with(|slot| *slot.borrow_mut() = Some(popup));
    }

    runtime::request_animation();
    Ok(())
}

fn create_window(x: i32, y: i32, w: i32, h: i32, mic: bool) -> windows::core::Result<HWND> {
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
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            if mic {
                w!("Lumen — Microphone")
            } else {
                w!("Lumen — Volume")
            },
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

fn close() {
    let popup = WINDOW.with(|slot| slot.borrow_mut().take());
    if let Some(popup) = popup {
        unsafe {
            let _ = KillTimer(Some(popup.hwnd), TIMER_HOLD);
            let _ = DestroyWindow(popup.hwnd);
        }
    }
}

fn tick_animation(now: Instant) -> bool {
    let mut should_close = false;
    let active = WINDOW.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(popup) = borrow.as_mut() else {
            return false;
        };
        let (keep_animating, done) = popup.step(now);
        should_close = done;
        keep_animating
    });
    if should_close {
        close();
        return false;
    }
    active
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let hit = WINDOW.with(|slot| {
                let Ok(borrow) = slot.try_borrow() else {
                    return HTTRANSPARENT;
                };
                let Some(popup) = borrow.as_ref() else {
                    return HTTRANSPARENT;
                };
                let sx = lparam.0 as i16 as i32;
                let sy = (lparam.0 >> 16) as i16 as i32;
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_err() {
                    return HTTRANSPARENT;
                }
                let local = (
                    (sx - rect.left) as f32 / popup.scale,
                    (sy - rect.top) as f32 / popup.scale,
                );
                if popup.layout.hit_body(local, popup.progress) {
                    HTCLIENT as i32
                } else {
                    HTTRANSPARENT
                }
            });
            return LRESULT(hit as isize);
        }
        WM_SETCURSOR => {
            let hand = WINDOW.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().map(|p| p.hover_interactive || p.dragging))
                    .unwrap_or(false)
            });
            let id = if hand { IDC_HAND } else { IDC_ARROW };
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_CLOSE => close(),
        WM_CAPTURECHANGED => {
            WINDOW.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.dragging = false;
                        popup.pressing_mute = false;
                    }
                }
            });
        }
        WM_MOUSELEAVE => {
            WINDOW.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.tracking_leave = false;
                        if !popup.dragging {
                            popup.hover = false;
                            popup.hover_interactive = false;
                            popup.expires = Instant::now() + HOLD;
                            popup.arm_hold_timer();
                            let _ = popup.draw();
                        }
                    }
                }
            });
        }
        WM_TIMER if wparam.0 == TIMER_HOLD => {
            WINDOW.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.on_hold_timer();
                    }
                }
            });
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
            let capture = WINDOW.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return None;
                };
                borrow
                    .as_mut()
                    .and_then(|popup| popup.pointer(message, wparam, lparam))
            });
            if let Some(capture) = capture {
                if capture {
                    let _ = SetCapture(hwnd);
                } else {
                    let _ = ReleaseCapture();
                }
            }
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    LRESULT(0)
}

impl Popup {
    fn target_fill(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            f32::from(self.volume) / 100.0
        }
    }

    fn arm_hold_timer(&self) {
        let now = Instant::now();
        let ms = self
            .expires
            .saturating_duration_since(now)
            .as_millis()
            .clamp(50, 5000) as u32;
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_HOLD, ms, None);
        }
    }

    fn on_hold_timer(&mut self) {
        let hovered = self.cursor_inside();
        if hovered || self.dragging || self.pressing_mute {
            self.expires = Instant::now() + HOLD;
            self.arm_hold_timer();
            return;
        }
        if Instant::now() < self.expires {
            self.arm_hold_timer();
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HOLD);
        }
        if self.phase != Phase::Exiting {
            self.phase = Phase::Exiting;
            self.phase_start = Instant::now();
            self.phase_from = self.progress;
            self.last_tick = self.phase_start;
            runtime::request_animation();
        }
    }

    fn cursor_inside(&self) -> bool {
        let mut pt = POINT::default();
        let mut rect = RECT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_err() || GetWindowRect(self.hwnd, &mut rect).is_err() {
                return false;
            }
        }
        let local = (
            (pt.x - rect.left) as f32 / self.scale,
            (pt.y - rect.top) as f32 / self.scale,
        );
        self.layout.hit_body(local, self.progress)
    }

    fn draw(&self) -> windows::core::Result<()> {
        let state = RenderState {
            layout: self.layout,
            theme: self.theme,
            volume: self.volume,
            muted: self.muted,
            mic: self.mic,
            progress: self.progress,
            fill: self.display_fill,
            hover: self.hover || self.dragging,
            dragging: self.dragging,
        };
        with_gpu(|gpu| self.surface.draw(gpu, |ctx| paint::render(ctx, &state)))
    }

    /// Выполняет один VSync-шаг анимации. Возвращает `(нужен_ли_ещё_кадр, закрыть_ли_окно)`.
    fn step(&mut self, now: Instant) -> (bool, bool) {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;

        let mut changed = false;
        let mut keep_animating = false;

        match self.phase {
            Phase::Entering => {
                let raw = (now.saturating_duration_since(self.phase_start).as_secs_f32()
                    / ENTER_SECS)
                    .clamp(0.0, 1.0);
                // Точный ease-out из оригинального volume-osd.tsx: 1 - (1 - t)^3.4
                let eased = 1.0 - (1.0 - raw).powf(3.4);
                let next = self.phase_from + (1.0 - self.phase_from) * eased;
                if (next - self.progress).abs() > 0.0005 {
                    self.progress = next;
                    changed = true;
                }
                if raw >= 1.0 {
                    self.progress = 1.0;
                    self.phase = Phase::Holding;
                    self.arm_hold_timer();
                    changed = true;
                } else {
                    keep_animating = true;
                }
            }
            Phase::Holding => {
                if (self.progress - 1.0).abs() > 0.0005 {
                    self.progress = 1.0;
                    changed = true;
                }
            }
            Phase::Exiting => {
                let raw = (now.saturating_duration_since(self.phase_start).as_secs_f32()
                    / EXIT_SECS)
                    .clamp(0.0, 1.0);
                let eased = raw * raw;
                let next = (self.phase_from * (1.0 - eased)).max(0.0);
                if (next - self.progress).abs() > 0.0005 {
                    self.progress = next;
                    changed = true;
                }
                if raw >= 1.0 || self.progress <= 0.001 {
                    return (false, true);
                }
                keep_animating = true;
            }
        }

        // Плавная интерполяция заполнения полосы громкости (мгновенно при драге мышью).
        let target = self.target_fill();
        if self.dragging {
            if (self.display_fill - target).abs() > 0.0005 {
                self.display_fill = target;
                changed = true;
            }
        } else {
            let diff = target - self.display_fill;
            if diff.abs() > 0.0015 {
                let factor = 1.0 - (-24.0 * dt).exp();
                self.display_fill += diff * factor;
                changed = true;
                keep_animating = true;
            } else if self.display_fill != target {
                self.display_fill = target;
                changed = true;
            }
        }

        if changed {
            let _ = self.draw();
        }
        (keep_animating, false)
    }

    fn pointer(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<bool> {
        let local = if message == WM_MOUSEWHEEL {
            let sx = lparam.0 as i16 as i32;
            let sy = (lparam.0 >> 16) as i16 as i32;
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_err() {
                return None;
            }
            (
                (sx - rect.left) as f32 / self.scale,
                (sy - rect.top) as f32 / self.scale,
            )
        } else {
            let x = lparam.0 as i16 as i32;
            let y = (lparam.0 >> 16) as i16 as i32;
            (x as f32 / self.scale, y as f32 / self.scale)
        };

        let (track, mute) = self.layout.controls(self.progress);
        let interactive = track.contains(local.0, local.1) || mute.contains(local.0, local.1);

        match message {
            WM_MOUSEMOVE => {
                if !self.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                        self.tracking_leave = true;
                    }
                }
                let prev_hover = self.hover;
                self.hover = true;
                self.hover_interactive = interactive;
                self.expires = Instant::now() + HOLD;
                if self.phase == Phase::Exiting {
                    self.phase = Phase::Entering;
                    self.phase_start = Instant::now();
                    self.phase_from = self.progress;
                    runtime::request_animation();
                }
                if self.dragging {
                    self.set_level(self.layout.level(local, self.progress));
                } else if !prev_hover {
                    let _ = self.draw();
                }
            }
            WM_LBUTTONDOWN => {
                self.pressing_mute = mute.contains(local.0, local.1);
                self.dragging = !self.pressing_mute && track.contains(local.0, local.1);
                if self.dragging {
                    self.set_level(self.layout.level(local, self.progress));
                }
                if self.dragging || self.pressing_mute {
                    return Some(true);
                }
            }
            WM_LBUTTONUP => {
                if self.pressing_mute && mute.contains(local.0, local.1) {
                    self.apply(Edit::ToggleMute);
                }
                let was_dragging = self.dragging;
                self.dragging = false;
                self.pressing_mute = false;
                if was_dragging {
                    let _ = self.draw();
                }
                return Some(false);
            }
            WM_MOUSEWHEEL => {
                let delta_raw = (wparam.0 >> 16) as i16;
                if delta_raw != 0 {
                    let delta = if delta_raw > 0 { 2 } else { -2 };
                    self.set_level((i16::from(self.volume) + delta).clamp(0, 100) as u8);
                }
            }
            _ => {}
        }
        None
    }

    fn set_level(&mut self, level: u8) {
        if level != self.volume || (self.muted && level > 0) {
            self.apply(Edit::Level(level));
        }
    }

    fn apply(&mut self, edit: Edit) {
        self.edit_id += 1;
        let request = AudioRequest {
            app: self.app.clone(),
            generation: self.generation,
            edit_id: self.edit_id,
            mic: self.mic,
            edit,
        };
        if audio_worker().send(request).is_err() {
            return;
        }
        match edit {
            Edit::ToggleMute => self.muted = !self.muted,
            Edit::Level(level) => {
                self.volume = level;
                self.muted &= level == 0;
            }
        }
        if self.dragging {
            self.display_fill = self.target_fill();
        }
        self.expires = Instant::now() + HOLD;
        self.arm_hold_timer();
        let _ = self.draw();
        if !self.dragging {
            runtime::request_animation();
        }
    }
}

fn audio_worker() -> &'static mpsc::Sender<AudioRequest> {
    AUDIO.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<AudioRequest>();
        std::thread::spawn(move || {
            while let Ok(request) = rx.recv() {
                let AudioRequest {
                    app,
                    generation,
                    edit_id,
                    mic,
                    edit,
                } = request;
                let state = with_audio(|| {
                    let result = match (edit, mic) {
                        (Edit::Level(level), true) => wasapi::write_mic_level(None, level),
                        (Edit::Level(level), false) => wasapi::write_level("master", level),
                        (Edit::ToggleMute, true) => return wasapi::toggle_default_mic_mute(),
                        (Edit::ToggleMute, false) => return wasapi::toggle_master_mute(),
                    };
                    if let Err(error) = result {
                        debug::note("warn", format!("Volume OSD input: {error}"));
                    }
                    if mic {
                        wasapi::read_mic_state(None).map(|(_, volume, muted)| (volume, muted))
                    } else {
                        wasapi::default_render().map(|device| wasapi::master_level(&device))
                    }
                });
                match state {
                    Ok((volume, muted)) => {
                        let _ = app.emit("audio-changed", ());
                        runtime::post(move || {
                            WINDOW.with(|slot| {
                                if let Some(popup) = slot.borrow_mut().as_mut().filter(|popup| {
                                    popup.generation == generation && popup.edit_id == edit_id
                                }) {
                                    if (popup.volume, popup.muted) != (volume, muted) {
                                        (popup.volume, popup.muted) = (volume, muted);
                                        let _ = popup.draw();
                                        runtime::request_animation();
                                    }
                                }
                            });
                        });
                    }
                    Err(error) => debug::note("warn", format!("Volume OSD input: {error}")),
                }
            }
        });
        tx
    })
}
