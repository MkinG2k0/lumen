//! Нативное GPU-окно быстрого выбора аудиовыхода и микшера (Ctrl+A / Alt+A).
//!
//! Работает на выделенном потоке `shell::native_ui::runtime` (Direct2D + DirectWrite +
//! DirectComposition) без WebView2 и без захвата фокуса (`WS_EX_NOACTIVATE`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, IsWindowVisible,
    LoadCursorW, RegisterClassW, SetCursor, SetWindowPos, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use super::{wasapi, with_audio, AudioSnapshot};
use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::shell::hotkeys;
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::runtime::{self, monitor_at_cursor};
use crate::shell::native_ui::{Rect, Theme};
use crate::shell::window::geometry::{header_on_cursor, AUDIO_H, AUDIO_HEADER_OFFSET, AUDIO_W};

mod paint;

use paint::{HitTarget, Layout, RenderContext, CARD_H, CARD_W, SHADOW_PAD, WIN_H, WIN_W};

const CLASS: windows::core::PCWSTR = w!("Lumen.NativeAudioPopup");
const OPEN_SECS: f32 = 0.14;
const DISMISS_GRACE: Duration = Duration::from_millis(120);

static OPEN: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_SNAPSHOT: OnceLock<Mutex<Option<AudioSnapshot>>> = OnceLock::new();
static WORKER: OnceLock<mpsc::Sender<WorkerTask>> = OnceLock::new();

thread_local! {
    static CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

fn cached_snapshot() -> Option<AudioSnapshot> {
    LAST_SNAPSHOT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

fn store_snapshot(snapshot: &AudioSnapshot) {
    if let Ok(mut slot) = LAST_SNAPSHOT.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(snapshot.clone());
    }
}

enum WorkerTask {
    Refresh {
        app: AppHandle,
        generation: u64,
    },
    SetOutputDevice {
        app: AppHandle,
        generation: u64,
        id: String,
    },
    SetInputDevice {
        app: AppHandle,
        generation: u64,
        id: String,
    },
    SetLevel {
        app: AppHandle,
        id: String,
        level: u8,
    },
    SetMuted {
        app: AppHandle,
        id: String,
        muted: bool,
    },
}

#[derive(Default)]
struct PointerOutcome {
    capture: Option<bool>,
    move_window: Option<(i32, i32)>,
    close: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum DragMode {
    None,
    Window {
        start_cursor_x: i32,
        start_cursor_y: i32,
        start_win_x: i32,
        start_win_y: i32,
    },
    Slider {
        id: String,
        track: Rect,
    },
}

struct Popup {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    generation: u64,
    scale: f32,
    theme: Theme,
    hotkey_parts: Vec<String>,
    mic_hotkey_parts: Vec<String>,
    snapshot: AudioSnapshot,
    error: String,
    mic_list_collapsed: bool,
    scroll: f32,
    scroll_target: f32,
    mic_scroll: f32,
    mic_scroll_target: f32,
    open_start: Instant,
    open_progress: f32,
    last_tick: Instant,
    hover: Option<HitTarget>,
    pressed: Option<HitTarget>,
    drag: DragMode,
    tracking_leave: bool,
    layout: Layout,
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

pub fn open(app: &AppHandle) {
    if app
        .try_state::<AppState>()
        .is_some_and(|state| !guard(&state.prefs).features.on("audio"))
    {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    OPEN.store(true, Ordering::SeqCst);

    let (theme_name, hotkey_str, mic_hotkey_str) = app
        .try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            let audio_hk = resolve_hotkey(&prefs.hotkeys, "audio.open");
            let mic_hk = resolve_hotkey(&prefs.hotkeys, "audio.mic_mute");
            (prefs.theme.clone(), audio_hk, mic_hk)
        })
        .unwrap_or_else(|| ("graphite".into(), "alt+a".into(), String::new()));

    let hotkey_parts = format_hotkey_parts(&hotkey_str);
    let mic_hotkey_parts = format_hotkey_parts(&mic_hotkey_str);
    let initial = cached_snapshot().unwrap_or_else(empty_snapshot);
    let handle = app.clone();

    runtime::post(move || {
        runtime::register_ticker(tick_animation);
        if GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Err(err) = show_on_ui(
            handle.clone(),
            generation,
            Theme::by_name(&theme_name),
            hotkey_parts,
            mic_hotkey_parts,
            initial,
        ) {
            close_on_ui();
            debug::note("warn", format!("Native audio popup: {err}"));
            return;
        }
        // Немедленный фоновый опрос актуального WASAPI-состояния + 1s поллинг пока окно открыто.
        send_worker(WorkerTask::Refresh {
            app: handle.clone(),
            generation,
        });
        spawn_poller(handle, generation);
    });
}

pub fn hide(_app: &AppHandle) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    OPEN.store(false, Ordering::SeqCst);
    runtime::post(move || {
        if GENERATION.load(Ordering::SeqCst) == generation {
            close_on_ui();
        }
    });
}

pub fn toggle(app: &AppHandle) {
    if is_open() {
        hide(app);
    } else {
        open(app);
    }
}

/// Если попап сейчас открыт — обновить его снэпшот (вызывается при изменении звука извне).
pub fn refresh_if_open(app: &AppHandle) {
    if !is_open() {
        return;
    }
    let generation = GENERATION.load(Ordering::SeqCst);
    send_worker(WorkerTask::Refresh {
        app: app.clone(),
        generation,
    });
}

pub fn shutdown() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    OPEN.store(false, Ordering::SeqCst);
    runtime::post(close_on_ui);
}

fn empty_snapshot() -> AudioSnapshot {
    AudioSnapshot {
        devices: Vec::new(),
        sessions: Vec::new(),
        master: 0,
        master_muted: false,
        input_devices: Vec::new(),
        mic_level: 0,
        mic_muted: false,
        follow_plug: true,
    }
}

fn resolve_hotkey(map: &std::collections::HashMap<String, String>, action: &str) -> String {
    if let Some(val) = map.get(action) {
        return val.clone();
    }
    hotkeys::default_hotkey(action).to_string()
}

fn format_hotkey_parts(raw: &str) -> Vec<String> {
    let norm = hotkeys::normalize(raw);
    if norm.is_empty() {
        return Vec::new();
    }
    norm.split('+')
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "ctrl" => "Ctrl".into(),
            "alt" => "Alt".into(),
            "shift" => "Shift".into(),
            "super" => "Win".into(),
            "printscreen" => "PrtSc".into(),
            "space" => "Space".into(),
            "escape" => "Esc".into(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect()
}

fn show_on_ui(
    app: AppHandle,
    generation: u64,
    theme: Theme,
    hotkey_parts: Vec<String>,
    mic_hotkey_parts: Vec<String>,
    snapshot: AudioSnapshot,
) -> Result<(), String> {
    close_on_ui();

    let (cursor, monitor) = monitor_at_cursor();
    let scale = monitor.scale.max(0.5);
    let card_w_px = AUDIO_W * f64::from(scale);
    let card_h_px = AUDIO_H * f64::from(scale);
    let work = monitor.work;
    let (card_x, card_y) = header_on_cursor(
        f64::from(work.left),
        f64::from(work.top),
        f64::from(work.right),
        f64::from(work.bottom),
        f64::from(cursor.x),
        f64::from(cursor.y),
        card_w_px,
        card_h_px,
        AUDIO_HEADER_OFFSET * f64::from(scale),
    );
    let pad_px = (SHADOW_PAD * scale).round() as i32;
    let win_x = card_x.round() as i32 - pad_px;
    let win_y = card_y.round() as i32 - pad_px;
    let win_w_px = (WIN_W * scale).round() as i32;
    let win_h_px = (WIN_H * scale).round() as i32;

    let hwnd = create_window(win_x, win_y, win_w_px, win_h_px).map_err(|e| e.to_string())?;
    let surface = with_gpu(|gpu| Surface::new(gpu, hwnd, win_w_px as u32, win_h_px as u32, scale))
        .map_err(|e| e.to_string())?;

    let now = Instant::now();
    let mut popup = Popup {
        hwnd,
        surface,
        app: app.clone(),
        generation,
        scale,
        theme,
        hotkey_parts,
        mic_hotkey_parts,
        snapshot,
        error: String::new(),
        mic_list_collapsed: false,
        scroll: 0.0,
        scroll_target: 0.0,
        mic_scroll: 0.0,
        mic_scroll_target: 0.0,
        open_start: now,
        open_progress: 0.0,
        last_tick: now,
        hover: None,
        pressed: None,
        drag: DragMode::None,
        tracking_leave: false,
        layout: Layout::default(),
    };
    popup.rebuild_layout();
    popup.draw().map_err(|e| e.to_string())?;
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

    let hwnd_raw = hwnd.0 as isize;
    POPUP.with(|slot| *slot.borrow_mut() = Some(popup));
    runtime::request_animation();
    spawn_dismiss_watcher(app, hwnd_raw, scale, generation);
    Ok(())
}

fn create_window(x: i32, y: i32, w: i32, h: i32) -> windows::core::Result<HWND> {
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
            w!("Lumen — Аудиовыход"),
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
    let popup = POPUP.with(|slot| slot.borrow_mut().take());
    if let Some(popup) = popup {
        unsafe {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(popup.hwnd);
        }
    }
}

fn spawn_dismiss_watcher(app: AppHandle, hwnd_raw: isize, scale: f32, generation: u64) {
    let opened_at = Instant::now();
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let mut was_l = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let mut was_r = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
        let mut was_esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
        while GENERATION.load(Ordering::SeqCst) == generation && OPEN.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(25));
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return;
            }
            let esc = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
            if opened_at.elapsed() >= DISMISS_GRACE
                && esc
                && !was_esc
                && !crate::shell::start_guard::is_suppressing_escape()
            {
                hide(&app);
                return;
            }
            was_esc = esc;

            let l_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
            let r_down = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON.0)) } < 0;
            let clicked = (l_down && !was_l) || (r_down && !was_r);
            was_l = l_down;
            was_r = r_down;

            if opened_at.elapsed() >= DISMISS_GRACE && clicked && !cursor_inside_card(hwnd, scale) {
                hide(&app);
                return;
            }
        }
    });
}

fn cursor_inside_card(hwnd: HWND, scale: f32) -> bool {
    let mut rect = RECT::default();
    let mut pt = POINT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() || GetCursorPos(&mut pt).is_err() {
            return true;
        }
    }
    let pad = (SHADOW_PAD * scale).round() as i32;
    pt.x >= rect.left + pad
        && pt.x < rect.right - pad
        && pt.y >= rect.top + pad
        && pt.y < rect.bottom - pad
}

fn spawn_poller(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        while GENERATION.load(Ordering::SeqCst) == generation && OPEN.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
            if GENERATION.load(Ordering::SeqCst) != generation || !OPEN.load(Ordering::SeqCst) {
                return;
            }
            send_worker(WorkerTask::Refresh {
                app: app.clone(),
                generation,
            });
        }
    });
}

fn send_worker(task: WorkerTask) {
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WorkerTask>();
        std::thread::Builder::new()
            .name("lumen-audio-popup-worker".into())
            .spawn(move || {
                while let Ok(task) = rx.recv() {
                    handle_worker_task(task);
                }
            })
            .expect("spawn audio popup worker");
        tx
    });
    let _ = tx.send(task);
}

fn handle_worker_task(task: WorkerTask) {
    match task {
        WorkerTask::Refresh { app, generation } => {
            if GENERATION.load(Ordering::SeqCst) != generation || !OPEN.load(Ordering::SeqCst) {
                return;
            }
            let follow = app
                .try_state::<AppState>()
                .is_some_and(|state| guard(&state.prefs).audio_follow_plug);
            let res = with_audio(|| wasapi::read_snapshot(follow));
            match res {
                Ok(snap) => {
                    store_snapshot(&snap);
                    runtime::post(move || {
                        POPUP.with(|slot| {
                            if let Some(popup) = slot
                                .borrow_mut()
                                .as_mut()
                                .filter(|p| p.generation == generation)
                            {
                                popup.merge_snapshot(snap);
                            }
                        });
                    });
                }
                Err(err) => {
                    runtime::post(move || {
                        POPUP.with(|slot| {
                            if let Some(popup) = slot
                                .borrow_mut()
                                .as_mut()
                                .filter(|p| p.generation == generation)
                            {
                                popup.error = err;
                                popup.rebuild_layout();
                                let _ = popup.draw();
                            }
                        });
                    });
                }
            }
        }
        WorkerTask::SetOutputDevice {
            app,
            generation,
            id,
        }
        | WorkerTask::SetInputDevice {
            app,
            generation,
            id,
        } => {
            let res = with_audio(|| wasapi::set_default(&id));
            if let Err(err) = res {
                post_error(generation, err);
                return;
            }
            let _ = app.emit("audio-changed", ());
            handle_worker_task(WorkerTask::Refresh { app, generation });
        }
        WorkerTask::SetLevel { app, id, level } => {
            let res = with_audio(|| {
                if id == "mic" {
                    wasapi::write_mic_level(None, level.min(100))
                } else {
                    wasapi::write_level(&id, level.min(100))
                }
            });
            if res.is_ok() && id == "mic" {
                let _ = app.emit("audio-changed", ());
            } else if let Err(err) = res {
                debug::note("warn", format!("Audio popup set level: {err}"));
            }
        }
        WorkerTask::SetMuted { app, id, muted } => {
            let res = with_audio(|| {
                if id == "mic" {
                    wasapi::write_mic_muted(None, muted)
                } else {
                    wasapi::write_muted(&id, muted)
                }
            });
            if res.is_ok() {
                let _ = app.emit("audio-changed", ());
            } else if let Err(err) = res {
                debug::note("warn", format!("Audio popup set muted: {err}"));
            }
        }
    }
}

fn post_error(generation: u64, err: String) {
    runtime::post(move || {
        POPUP.with(|slot| {
            if let Some(popup) = slot
                .borrow_mut()
                .as_mut()
                .filter(|p| p.generation == generation)
            {
                popup.error = err;
                popup.rebuild_layout();
                let _ = popup.draw();
            }
        });
    });
}

fn tick_animation(now: Instant) -> bool {
    POPUP.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(popup) = borrow.as_mut() else {
            return false;
        };
        popup.step(now)
    })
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
            let hit = POPUP.with(|slot| {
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
                let lx = (sx - rect.left) as f32 / popup.scale;
                let ly = (sy - rect.top) as f32 / popup.scale;
                if Rect::new(SHADOW_PAD, SHADOW_PAD, CARD_W, CARD_H).contains(lx, ly) {
                    HTCLIENT as i32
                } else {
                    HTTRANSPARENT
                }
            });
            return LRESULT(hit as isize);
        }
        WM_SETCURSOR => {
            let hand = POPUP.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().map(|p| {
                            matches!(p.drag, DragMode::Slider { .. })
                                || matches!(
                                    p.hover,
                                    Some(
                                        HitTarget::Reload
                                            | HitTarget::Hide
                                            | HitTarget::OutputDevice(_)
                                            | HitTarget::InputDevice(_)
                                            | HitTarget::Mute(_)
                                            | HitTarget::Slider(_)
                                            | HitTarget::MicListToggle
                                            | HitTarget::MicSelectedToggle
                                            | HitTarget::MicMutePill
                                    )
                                )
                        })
                    })
                    .unwrap_or(false)
            });
            let id = if hand { IDC_HAND } else { IDC_ARROW };
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_CLOSE => {
            OPEN.store(false, Ordering::SeqCst);
            GENERATION.fetch_add(1, Ordering::SeqCst);
            close_on_ui();
        }
        WM_CAPTURECHANGED => {
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.drag = DragMode::None;
                        popup.pressed = None;
                    }
                }
            });
        }
        WM_MOUSELEAVE => {
            POPUP.with(|slot| {
                if let Ok(mut borrow) = slot.try_borrow_mut() {
                    if let Some(popup) = borrow.as_mut() {
                        popup.tracking_leave = false;
                        if popup.drag == DragMode::None && popup.hover.is_some() {
                            popup.hover = None;
                            let _ = popup.draw();
                        }
                    }
                }
            });
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
            let outcome = POPUP.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return PointerOutcome::default();
                };
                borrow
                    .as_mut()
                    .map(|popup| popup.pointer(message, wparam, lparam))
                    .unwrap_or_default()
            });
            if let Some(capture) = outcome.capture {
                if capture {
                    let _ = SetCapture(hwnd);
                } else {
                    let _ = ReleaseCapture();
                }
            }
            if let Some((nx, ny)) = outcome.move_window {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if outcome.close {
                OPEN.store(false, Ordering::SeqCst);
                GENERATION.fetch_add(1, Ordering::SeqCst);
                close_on_ui();
            }
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    LRESULT(0)
}

impl Popup {
    fn rebuild_layout(&mut self) {
        let _ = with_gpu(|gpu| {
            self.layout = paint::compute_layout(
                gpu,
                &self.snapshot,
                &self.hotkey_parts,
                &self.mic_hotkey_parts,
                self.mic_list_collapsed,
                &self.error,
                self.scroll,
                self.mic_scroll,
            );
            Ok(())
        });
        let max_scroll = self.layout.max_scroll();
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        self.scroll_target = self.scroll_target.clamp(0.0, max_scroll);
        let max_mic_scroll = self.layout.max_mic_scroll();
        self.mic_scroll = self.mic_scroll.clamp(0.0, max_mic_scroll);
        self.mic_scroll_target = self.mic_scroll_target.clamp(0.0, max_mic_scroll);
    }

    fn merge_snapshot(&mut self, mut next: AudioSnapshot) {
        // Не перезаписываем ползунок, который пользователь прямо сейчас тянет мышью.
        if let DragMode::Slider { ref id, .. } = self.drag {
            if id == "master" {
                next.master = self.snapshot.master;
                next.master_muted = self.snapshot.master_muted;
            } else if id == "mic" {
                next.mic_level = self.snapshot.mic_level;
                next.mic_muted = self.snapshot.mic_muted;
            } else if let Some(prev) = self.snapshot.sessions.iter().find(|s| &s.id == id) {
                if let Some(row) = next.sessions.iter_mut().find(|s| &s.id == id) {
                    row.volume = prev.volume;
                    row.muted = prev.muted;
                }
            }
        }
        if next.input_devices.len() <= 1 {
            self.mic_list_collapsed = false;
            self.mic_scroll = 0.0;
            self.mic_scroll_target = 0.0;
        }
        self.snapshot = next;
        self.error.clear();
        self.rebuild_layout();
        let _ = self.draw();
    }

    fn draw(&self) -> windows::core::Result<()> {
        let dragging_slider = match &self.drag {
            DragMode::Slider { id, .. } => Some(id.as_str()),
            _ => None,
        };
        let rctx = RenderContext {
            theme: self.theme,
            snapshot: &self.snapshot,
            hotkey_parts: &self.hotkey_parts,
            mic_hotkey_parts: &self.mic_hotkey_parts,
            mic_list_collapsed: self.mic_list_collapsed,
            error: &self.error,
            layout: &self.layout,
            hover: self.hover.as_ref(),
            dragging_slider,
            open_progress: self.open_progress,
        };
        with_gpu(|gpu| self.surface.draw(gpu, |ctx| paint::render(ctx, &rctx)))
    }

    fn step(&mut self, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;

        let mut changed = false;
        let mut active = false;

        if self.open_progress < 1.0 {
            let raw = (now.saturating_duration_since(self.open_start).as_secs_f32() / OPEN_SECS)
                .clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw).powi(3);
            if (eased - self.open_progress).abs() > 0.0005 {
                self.open_progress = eased;
                changed = true;
            }
            if raw < 1.0 {
                active = true;
            } else {
                self.open_progress = 1.0;
                changed = true;
            }
        }

        let mut layout_dirty = false;
        let scroll_diff = self.scroll_target - self.scroll;
        if scroll_diff.abs() > 0.25 {
            let factor = 1.0 - (-22.0 * dt).exp();
            self.scroll += scroll_diff * factor;
            layout_dirty = true;
            changed = true;
            active = true;
        } else if (self.scroll - self.scroll_target).abs() > 0.001 {
            self.scroll = self.scroll_target;
            layout_dirty = true;
            changed = true;
        }

        let mic_scroll_diff = self.mic_scroll_target - self.mic_scroll;
        if mic_scroll_diff.abs() > 0.25 {
            let factor = 1.0 - (-22.0 * dt).exp();
            self.mic_scroll += mic_scroll_diff * factor;
            layout_dirty = true;
            changed = true;
            active = true;
        } else if (self.mic_scroll - self.mic_scroll_target).abs() > 0.001 {
            self.mic_scroll = self.mic_scroll_target;
            layout_dirty = true;
            changed = true;
        }

        if layout_dirty {
            self.rebuild_layout();
        }

        if changed {
            let _ = self.draw();
        }
        active
    }

    fn pointer(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> PointerOutcome {
        let mut outcome = PointerOutcome::default();
        let (lx, ly) = if message == WM_MOUSEWHEEL {
            let sx = lparam.0 as i16 as i32;
            let sy = (lparam.0 >> 16) as i16 as i32;
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_err() {
                return outcome;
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
                match self.drag.clone() {
                    DragMode::Window {
                        start_cursor_x,
                        start_cursor_y,
                        start_win_x,
                        start_win_y,
                    } => {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                            outcome.move_window = Some((
                                start_win_x + (pt.x - start_cursor_x),
                                start_win_y + (pt.y - start_cursor_y),
                            ));
                        }
                    }
                    DragMode::Slider { id, track } => {
                        let level = slider_level_at(track, lx);
                        self.apply_level(&id, level);
                    }
                    DragMode::None => {
                        let next_hover = self.layout.hit_test(lx, ly);
                        if next_hover != self.hover {
                            self.hover = next_hover;
                            let _ = self.draw();
                        }
                    }
                }
            }
            WM_LBUTTONDOWN => {
                let hit = self.layout.hit_test(lx, ly);
                self.pressed = hit.clone();
                match hit {
                    Some(HitTarget::Slider(ref id)) => {
                        if let Some(track) = self.layout.slider_track(id) {
                            self.drag = DragMode::Slider {
                                id: id.clone(),
                                track,
                            };
                            outcome.capture = Some(true);
                            let level = slider_level_at(track, lx);
                            self.apply_level(id, level);
                        }
                    }
                    Some(HitTarget::HeaderDrag) => {
                        let mut pt = POINT::default();
                        let mut rect = RECT::default();
                        if unsafe {
                            GetCursorPos(&mut pt).is_ok()
                                && GetWindowRect(self.hwnd, &mut rect).is_ok()
                        } {
                            self.drag = DragMode::Window {
                                start_cursor_x: pt.x,
                                start_cursor_y: pt.y,
                                start_win_x: rect.left,
                                start_win_y: rect.top,
                            };
                            outcome.capture = Some(true);
                        }
                    }
                    Some(_) => {
                        outcome.capture = Some(true);
                    }
                    None => {}
                }
            }
            WM_LBUTTONUP => {
                let was_drag = !matches!(self.drag, DragMode::None);
                self.drag = DragMode::None;
                outcome.capture = Some(false);
                let pressed = self.pressed.take();
                if was_drag {
                    let _ = self.draw();
                    return outcome;
                }
                let hit = self.layout.hit_test(lx, ly);
                if pressed.is_some() && pressed == hit {
                    if let Some(target) = hit {
                        outcome.close = self.activate(target);
                    }
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (wparam.0 >> 16) as i16;
                if delta != 0 {
                    if self.layout.mic_viewport.is_some_and(|vp| vp.contains(lx, ly)) {
                        let max_scroll = self.layout.max_mic_scroll();
                        if max_scroll > 0.0 {
                            let step = -(f32::from(delta) / 120.0) * 44.0;
                            self.mic_scroll_target =
                                (self.mic_scroll_target + step).clamp(0.0, max_scroll);
                            runtime::request_animation();
                        }
                    } else if self.layout.mixer_viewport.contains(lx, ly) {
                        let max_scroll = self.layout.max_scroll();
                        if max_scroll > 0.0 {
                            let step = -(f32::from(delta) / 120.0) * 44.0;
                            self.scroll_target =
                                (self.scroll_target + step).clamp(0.0, max_scroll);
                            runtime::request_animation();
                        }
                    }
                }
            }
            _ => {}
        }
        outcome
    }

    fn activate(&mut self, target: HitTarget) -> bool {
        match target {
            HitTarget::Hide => return true,
            HitTarget::Reload => {
                send_worker(WorkerTask::Refresh {
                    app: self.app.clone(),
                    generation: self.generation,
                });
            }
            HitTarget::OutputDevice(id) => {
                let already = self
                    .snapshot
                    .devices
                    .iter()
                    .any(|d| d.id == id && d.selected);
                if !already {
                    for d in &mut self.snapshot.devices {
                        d.selected = d.id == id;
                    }
                    self.rebuild_layout();
                    let _ = self.draw();
                    send_worker(WorkerTask::SetOutputDevice {
                        app: self.app.clone(),
                        generation: self.generation,
                        id,
                    });
                }
            }
            HitTarget::InputDevice(id) => {
                let already = self
                    .snapshot
                    .input_devices
                    .iter()
                    .any(|d| d.id == id && d.selected);
                if !already {
                    for d in &mut self.snapshot.input_devices {
                        d.selected = d.id == id;
                    }
                    self.rebuild_layout();
                    let _ = self.draw();
                    send_worker(WorkerTask::SetInputDevice {
                        app: self.app.clone(),
                        generation: self.generation,
                        id,
                    });
                }
            }
            HitTarget::Mute(id) => {
                let next_muted = if id == "master" {
                    self.snapshot.master_muted = !self.snapshot.master_muted;
                    self.snapshot.master_muted
                } else if id == "mic" {
                    self.snapshot.mic_muted = !self.snapshot.mic_muted;
                    self.snapshot.mic_muted
                } else if let Some(row) = self.snapshot.sessions.iter_mut().find(|s| s.id == id) {
                    row.muted = !row.muted;
                    row.muted
                } else {
                    return false;
                };
                let _ = self.draw();
                send_worker(WorkerTask::SetMuted {
                    app: self.app.clone(),
                    id,
                    muted: next_muted,
                });
            }
            HitTarget::MicMutePill => {
                self.snapshot.mic_muted = !self.snapshot.mic_muted;
                let muted = self.snapshot.mic_muted;
                let _ = self.draw();
                send_worker(WorkerTask::SetMuted {
                    app: self.app.clone(),
                    id: "mic".into(),
                    muted,
                });
            }
            HitTarget::MicListToggle | HitTarget::MicSelectedToggle => {
                self.mic_list_collapsed = !self.mic_list_collapsed;
                if self.mic_list_collapsed {
                    self.mic_scroll = 0.0;
                    self.mic_scroll_target = 0.0;
                }
                self.rebuild_layout();
                let _ = self.draw();
            }
            HitTarget::Slider(_) | HitTarget::HeaderDrag => {}
        }
        false
    }

    fn apply_level(&mut self, id: &str, level: u8) {
        let changed = if id == "master" {
            let prev = (self.snapshot.master, self.snapshot.master_muted);
            self.snapshot.master = level;
            if level > 0 {
                self.snapshot.master_muted = false;
            }
            prev != (self.snapshot.master, self.snapshot.master_muted)
        } else if id == "mic" {
            let prev = (self.snapshot.mic_level, self.snapshot.mic_muted);
            self.snapshot.mic_level = level;
            if level > 0 {
                self.snapshot.mic_muted = false;
            }
            prev != (self.snapshot.mic_level, self.snapshot.mic_muted)
        } else if let Some(row) = self.snapshot.sessions.iter_mut().find(|s| s.id == id) {
            let prev = (row.volume, row.muted);
            row.volume = level;
            if level > 0 {
                row.muted = false;
            }
            prev != (row.volume, row.muted)
        } else {
            false
        };
        if !changed {
            return;
        }
        let _ = self.draw();
        send_worker(WorkerTask::SetLevel {
            app: self.app.clone(),
            id: id.to_string(),
            level,
        });
    }
}

fn slider_level_at(track: Rect, x: f32) -> u8 {
    let thumb_margin = 7.0;
    let usable = (track.w - thumb_margin * 2.0).max(1.0);
    let ratio = ((x - (track.x + thumb_margin)) / usable).clamp(0.0, 1.0);
    (ratio * 100.0).round() as u8
}
