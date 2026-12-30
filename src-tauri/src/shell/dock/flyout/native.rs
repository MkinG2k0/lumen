//! Нативное GPU-окно `Lumen.NativeDockFlyout` для всех 9 флайаутов панели задач.
//! Заменяет постоянный WebView2 `"dock-flyout"` из `tauri.conf.json`.

mod paint;

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
    LoadCursorW, RegisterClassW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MA_NOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_IME_CHAR, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::super::commands::{dock_app_menu_action, dock_app_menu_info, dock_tray_action, dock_tray_move};
use super::super::lang::{dock_lang_list, dock_lang_set, DockLangItem};
use super::super::layout::{edge_from, DockEdge};
use super::super::notifications::{
    dock_dnd_set, dock_notification_dismiss, dock_notifications_clear, dock_notifications_list,
    DockNotificationsSnapshot,
};
use super::super::quick::{
    dock_audio_outputs, dock_audio_select, dock_bt_list, dock_bt_toggle, dock_bt_toggle_device,
    dock_night_light_toggle, dock_quick_state, dock_volume_mute, dock_volume_set,
    dock_wifi_connect, dock_wifi_disconnect, dock_wifi_list, dock_wifi_toggle, DockBtDevice,
    DockQuickState, DockWifiNetwork,
};
use super::super::tray_drag::{dock_tray_drag_start, DockTrayDragEvent};
use super::super::{placed_get, DockAppMenuInfo, DockTray, APPS_LABEL, TOOLS_LABEL};
use super::{dock_open_settings, flyout_rect, flyout_rect_anchored, FLYOUT_PAD};
use crate::core::models::{MachineStats, QuickWidget};
use crate::core::state::{guard, AppState};
use crate::features::audio::AudioDevice;
use crate::features::prayer::{prayer_status, PrayerStatus};
use crate::features::system::stats::{self, StatsHistorySnapshot};
use crate::features::ups::{UpsState, UpsStatus};
use crate::features::weather::{weather_status, WeatherStatus};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::motion::{self, Motion};
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::text_input::{TextInput, TextKeyOutcome};
use crate::shell::native_ui::theme::{DockPalette, Rect};

use paint::{
    app_menu_height, calendar_height, lang_height, paint_flyout, quick_height, tray_size,
    ups_height, Hit, QuickSub, SensorFrame, SensorTab, ViewData, CAL_W, PRAYER_H, PRAYER_W, QUICK_W, SENSORS_H,
    SENSORS_W, TRAY_CELL, TRAY_COLS, TRAY_GAP, TRAY_PAD, UPS_W, WEATHER_H, WEATHER_W,
};

const CLASS_NAME: PCWSTR = w!("Lumen.NativeDockFlyout");
const WM_MOUSELEAVE: u32 = 0x02A3;
const ANIM_OPEN_SECS: f32 = 0.14;
const ANIM_CLOSE_SECS: f32 = 0.11;

static CLASS_REGISTERED: OnceLock<bool> = OnceLock::new();
static TICKER_REGISTERED: OnceLock<bool> = OnceLock::new();
static FLYOUT_HWND: AtomicIsize = AtomicIsize::new(0);
static FETCH_GEN: AtomicU64 = AtomicU64::new(0);
static LIVE_GEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static STATE: RefCell<Option<FlyoutWindow>> = const { RefCell::new(None) };
}

#[derive(Clone)]
pub(crate) struct OpenSpec {
    pub app: AppHandle,
    pub kind: String,
    pub width: f64,
    pub height: f64,
    pub align: String,
    pub anchor_label: String,
    pub anchor_point: Option<(f64, f64)>,
}

enum WinAction {
    None,
    Capture,
    Release(Option<Box<dyn FnOnce() + Send>>),
    SetFocusable(bool),
    CloseFlyout(AppHandle),
    RunAsync(Box<dyn FnOnce() + Send + 'static>),
}

struct FlyoutWindow {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    kind: String,
    align: String,
    anchor_label: String,
    anchor_point: Option<(f64, f64)>,
    edge: DockEdge,
    scale: f32,
    card_w: f32,
    card_h: f32,
    palette: DockPalette,
    visible: bool,
    opening: bool,
    closing: bool,
    anim: f32,
    motion_enabled: bool,
    last_tick: Instant,
    focusable: bool,
    hover: Option<Hit>,
    hits: Vec<(Rect, Hit)>,
    vol_track: Option<Rect>,
    volume_preview: Option<u8>,
    tray_down: Option<(String, String, f32, f32)>,
    scroll_y: f32,
    max_scroll: f32,
    tracking_leave: bool,
    // данные
    langs: Vec<DockLangItem>,
    app_menu: Option<DockAppMenuInfo>,
    tray: Vec<DockTray>,
    tray_drag_id: Option<String>,
    tray_drop_idx: Option<usize>,
    prayer: Option<PrayerStatus>,
    ups: Option<UpsStatus>,
    ups_show_temp: bool,
    weather: Option<WeatherStatus>,
    notifs: DockNotificationsSnapshot,
    cal_year: i32,
    cal_month: u32,
    cal_today: (i32, u32, u32),
    cal_selected: (i32, u32, u32),
    cal_collapsed: bool,
    quick: DockQuickState,
    quick_sub: QuickSub,
    quick_transition: Option<Motion>,
    quick_widgets: Vec<QuickWidget>,
    quick_draft: Vec<QuickWidget>,
    quick_pending: bool,
    quick_error: Option<String>,
    clipboard_enabled: bool,
    screenshot_enabled: bool,
    wifi_list: Vec<DockWifiNetwork>,
    bt_list: Vec<DockBtDevice>,
    outputs: Vec<AudioDevice>,
    quick_loading: bool,
    wifi_pw_ssid: Option<String>,
    wifi_pw_text: TextInput,
    wifi_error: Option<String>,
    sensor_tab: SensorTab,
    sensor_transition: Option<Motion>,
    sensor_from: SensorFrame,
    stats: Option<MachineStats>,
    sensor_hist: StatsHistorySnapshot,
}

pub(crate) fn hwnd_raw() -> Option<isize> {
    let raw = FLYOUT_HWND.load(Ordering::Acquire);
    (raw != 0).then_some(raw)
}

pub(crate) fn visible_rect() -> Option<(i32, i32, i32, i32)> {
    let raw = FLYOUT_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    if !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return None;
    }
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
        return None;
    }
    Some((r.left, r.top, r.right, r.bottom))
}

pub(crate) fn show(spec: OpenSpec) {
    ensure_ticker();
    runtime::post(move || show_on_ui(spec));
}

pub(crate) fn close_animated() {
    LIVE_GEN.fetch_add(1, Ordering::SeqCst);
    runtime::post(|| {
        STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return;
            };
            if let Some(st) = guard.as_mut() {
                if st.visible && !st.closing {
                    st.opening = false;
                    st.closing = true;
                    st.last_tick = Instant::now();
                    runtime::request_animation();
                }
            }
        });
    });
}

pub(crate) fn close_now() {
    LIVE_GEN.fetch_add(1, Ordering::SeqCst);
    runtime::post(|| {
        let hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            let st = guard.as_mut()?;
            st.visible = false;
            st.opening = false;
            st.closing = false;
            st.anim = 0.0;
            st.volume_preview = None;
            st.focusable = false;
            let _ = with_gpu(|gpu| {
                st.surface.shrink_idle(gpu);
                gpu.trim_gpu();
                Ok(())
            });
            Some(st.hwnd)
        });
        if let Some(hwnd) = hwnd {
            set_focusable_win32(hwnd, false);
            unsafe {
                let _ = ReleaseCapture();
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            crate::core::debug::trim_working_set();
        }
    });
}

pub(crate) fn handle_tray_drag_event(ev: DockTrayDragEvent) {
    runtime::post(move || {
        let mut drop_move: Option<(AppHandle, String, usize)> = None;
        STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return;
            };
            let Some(st) = guard.as_mut() else {
                return;
            };
            if !st.visible || st.kind != "tray" {
                return;
            }
            if ev.phase == "move" {
                st.tray_drag_id = Some(ev.id.clone());
                if ev.over.as_deref() == Some("flyout") {
                    st.tray_drop_idx = Some(compute_tray_insert_index(
                        st.tray.len(),
                        ev.flyout_x as f32,
                        ev.flyout_y as f32,
                    ));
                } else {
                    st.tray_drop_idx = None;
                }
                st.render();
            } else {
                if ev.phase == "drop" && ev.over.as_deref() == Some("flyout") {
                    let raw_idx = compute_tray_insert_index(
                        st.tray.len(),
                        ev.flyout_x as f32,
                        ev.flyout_y as f32,
                    );
                    let target = if ev.source == "flyout" {
                        let from = st.tray.iter().position(|t| t.id == ev.id);
                        match from {
                            Some(f) if f < raw_idx => raw_idx.saturating_sub(1),
                            _ => raw_idx,
                        }
                    } else {
                        raw_idx
                    };
                    drop_move = Some((st.app.clone(), ev.id.clone(), target));
                }
                st.tray_drag_id = None;
                st.tray_drop_idx = None;
                st.render();
            }
        });
        if let Some((app, id, idx)) = drop_move {
            tauri::async_runtime::spawn(async move {
                let _ = dock_tray_move(app, id, true, Some(idx)).await;
                refresh_tray_after_move();
            });
        }
    });
}

fn refresh_tray_after_move() {
    runtime::post(|| {
        let app = STATE.with(|s| s.try_borrow().ok().and_then(|g| g.as_ref().map(|w| w.app.clone())));
        if let Some(app) = app {
            spawn_fetch_for(app, "tray".into(), QuickSub::Main);
        }
    });
}

fn compute_tray_insert_index(count: usize, fx: f32, fy: f32) -> usize {
    if count == 0 {
        return 0;
    }
    let cols = count.min(TRAY_COLS).max(1);
    let lx = (fx - FLYOUT_PAD as f32 - TRAY_PAD).max(0.0);
    let ly = (fy - FLYOUT_PAD as f32 - TRAY_PAD).max(0.0);
    let step = TRAY_CELL + TRAY_GAP;
    let col = (lx / step).floor() as usize;
    let row = (ly / step).floor() as usize;
    (row * cols + col.min(cols)).min(count)
}

fn ensure_ticker() {
    TICKER_REGISTERED.get_or_init(|| {
        runtime::register_ticker(tick_on_ui);
        true
    });
}

fn tick_on_ui(now: Instant) -> bool {
    let mut hide_hwnd: Option<HWND> = None;
    let keep = STATE.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(st) = guard.as_mut() else {
            return false;
        };
        if !st.visible {
            return false;
        }
        let dt = if st.motion_enabled {
            now.saturating_duration_since(st.last_tick).as_secs_f32().clamp(0.001, 0.05)
        } else {
            1.0
        };
        st.last_tick = now;
        let mut dirty = Motion::advance(&mut st.sensor_transition, now)
            | Motion::advance(&mut st.quick_transition, now);

        if st.opening {
            st.anim = (st.anim + dt / ANIM_OPEN_SECS).min(1.0);
            dirty = true;
            if st.anim >= 1.0 {
                st.opening = false;
            }
        } else if st.closing {
            st.anim = (st.anim - dt / ANIM_CLOSE_SECS).max(0.0);
            dirty = true;
            if st.anim <= 0.0 {
                st.closing = false;
                st.visible = false;
                let _ = with_gpu(|gpu| {
                    st.surface.shrink_idle(gpu);
                    gpu.trim_gpu();
                    Ok(())
                });
                hide_hwnd = Some(st.hwnd);
            }
        }

        if dirty && hide_hwnd.is_none() {
            st.render();
        }
        st.opening || st.closing || st.sensor_transition.is_some() || st.quick_transition.is_some()
    });

    if let Some(hwnd) = hide_hwnd {
        set_focusable_win32(hwnd, false);
        unsafe {
            let _ = ReleaseCapture();
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        crate::core::debug::trim_working_set();
    }
    keep
}

fn start_live_loop(app: AppHandle, kind: &str) {
    let ticket = LIVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let is_sensors = kind == "sensors" || kind.starts_with("sensors:");
    let is_prayer = kind == "prayer";
    if !is_sensors && !is_prayer {
        return;
    }
    std::thread::Builder::new()
        .name("lumen-flyout-live".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1000));
            if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                return;
            }
            if is_sensors {
                let snap = stats::snapshot(&app);
                let hist = stats::history_snapshot();
                runtime::post(move || {
                    if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    STATE.with(|slot| {
                        let Ok(mut guard) = slot.try_borrow_mut() else {
                            return;
                        };
                        let Some(st) = guard.as_mut() else {
                            return;
                        };
                        if !st.visible || st.closing {
                            return;
                        }
                        if !(st.kind == "sensors" || st.kind.starts_with("sensors:")) {
                            return;
                        }
                        if let Some(s) = snap {
                            st.stats = Some(s);
                        }
                        st.sensor_hist = hist;
                        st.render();
                    });
                });
            } else if is_prayer {
                runtime::post(move || {
                    if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    STATE.with(|slot| {
                        let Ok(mut guard) = slot.try_borrow_mut() else {
                            return;
                        };
                        let Some(st) = guard.as_mut() else {
                            return;
                        };
                        if !st.visible || st.closing || st.kind != "prayer" {
                            return;
                        }
                        if let Some(p) = st.prayer.as_mut() {
                            if p.remaining_seconds > 0 {
                                p.remaining_seconds -= 1;
                                st.render();
                            }
                        }
                    });
                });
            }
        })
        .ok();
}

fn palette_from_app(app: &AppHandle) -> (DockPalette, bool) {
    app.try_state::<AppState>()
        .map(|s| {
            let prefs = guard(&s.prefs);
            (DockPalette::from_dock(&prefs.dock), prefs.ups_show_temperature)
        })
        .unwrap_or_else(|| {
            (
                DockPalette::from_dock(&crate::core::models::DockPrefs::default()),
                false,
            )
        })
}

fn today_ymd() -> (i32, u32, u32) {
    let st = unsafe { GetLocalTime() };
    (i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay))
}

fn resolve_placement(
    anchor_label: &str,
    anchor_point: Option<(f64, f64)>,
    align: &str,
    card_w: f64,
    card_h: f64,
) -> (i32, i32, i32, i32, f32, DockEdge) {
    let key = if anchor_label.is_empty() {
        TOOLS_LABEL
    } else {
        anchor_label
    };
    let slot = placed_get(key)
        .or_else(|| placed_get(TOOLS_LABEL))
        .or_else(|| placed_get(APPS_LABEL));
    let (anchor, mon, scale, edge) = if let Some(s) = slot {
        (
            (s.rest_x, s.rest_y, s.rest_w, s.rest_h),
            (s.mon_x, s.mon_y, s.mon_w, s.mon_h),
            if s.scale.is_finite() { s.scale.max(0.5) } else { 1.0 },
            edge_from(s.edge),
        )
    } else {
        let m = runtime::primary_monitor();
        (
            (m.work.left + (m.work.right - m.work.left) - 300, m.work.bottom - 56, 280, 52),
            (m.work.left, m.work.top, m.work.right - m.work.left, m.work.bottom - m.work.top),
            m.scale as f64,
            DockEdge::Bottom,
        )
    };
    let (x, y, w, h) = match anchor_point {
        Some((ax, ay)) => flyout_rect_anchored(anchor, mon, scale, edge, card_w, card_h, ax, ay),
        None => flyout_rect(anchor, mon, scale, edge, card_w, card_h, align),
    };
    (x, y, w.max(1), h.max(1), scale as f32, edge)
}

fn default_card_size(kind: &str, req_w: f64, req_h: f64, ups_show_temp: bool) -> (f32, f32) {
    match kind {
        "lang" => (308.0, lang_height(2)),
        "app-menu" => (232.0, app_menu_height(dock_app_menu_info().as_ref())),
        "tray" => tray_size(5),
        "prayer" => (PRAYER_W, PRAYER_H),
        "ups" => (UPS_W, ups_height(ups_show_temp)),
        "weather" => (WEATHER_W, WEATHER_H),
        "calendar" => (CAL_W, calendar_height(0, false)),
        "quick" => (QUICK_W, quick_height(QuickSub::Main, QuickWidget::DEFAULT.len(), false)),
        k if k == "sensors" || k.starts_with("sensors:") => {
            let w = if req_w >= 320.0 { req_w as f32 } else { SENSORS_W };
            (w, SENSORS_H)
        }
        _ => (req_w.clamp(160.0, 480.0) as f32, req_h.clamp(100.0, 640.0) as f32),
    }
}

fn show_on_ui(spec: OpenSpec) {
    let reused = STATE.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else { return false };
        let Some(st) = state.as_mut() else { return false };
        if !st.visible
            || st.closing
            || !super::is_sensors_kind(&st.kind)
            || !super::is_sensors_kind(&spec.kind)
            || st.anchor_label != spec.anchor_label
            || st.anchor_point != spec.anchor_point
            || st.align != spec.align
        {
            return false;
        }
        st.kind.clone_from(&spec.kind);
        st.set_sensor_tab(SensorTab::from_kind(&spec.kind));
        true
    });
    if reused {
        return;
    }

    let motion_enabled = motion::enabled();
    let (palette, ups_show_temp) = palette_from_app(&spec.app);
    let (card_w, card_h) = default_card_size(&spec.kind, spec.width, spec.height, ups_show_temp);
    let (x, y, w_px, h_px, scale, edge) = resolve_placement(
        &spec.anchor_label,
        spec.anchor_point,
        &spec.align,
        card_w as f64,
        card_h as f64,
    );
    let today = today_ymd();

    let hwnd_opt = with_gpu(|gpu| {
        let hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            if guard.is_none() {
                let hwnd = create_window(x, y, w_px, h_px)?;
                let surface = Surface::new(gpu, hwnd, w_px as u32, h_px as u32, scale).ok()?;
                FLYOUT_HWND.store(hwnd.0 as isize, Ordering::Release);
                *guard = Some(FlyoutWindow {
                    hwnd,
                    surface,
                    app: spec.app.clone(),
                    kind: spec.kind.clone(),
                    align: spec.align.clone(),
                    anchor_label: spec.anchor_label.clone(),
                    anchor_point: spec.anchor_point,
                    edge,
                    scale,
                    card_w,
                    card_h,
                    palette,
                    visible: false,
                    opening: false,
                    closing: false,
                    anim: 0.0,
                    motion_enabled,
                    last_tick: Instant::now(),
                    focusable: false,
                    hover: None,
                    hits: Vec::new(),
                    vol_track: None,
                    volume_preview: None,
                    tray_down: None,
                    scroll_y: 0.0,
                    max_scroll: 0.0,
                    tracking_leave: false,
                    langs: Vec::new(),
                    app_menu: None,
                    tray: Vec::new(),
                    tray_drag_id: None,
                    tray_drop_idx: None,
                    prayer: None,
                    ups: None,
                    ups_show_temp,
                    weather: None,
                    notifs: DockNotificationsSnapshot { dnd: false, items: Vec::new() },
                    cal_year: today.0,
                    cal_month: today.1,
                    cal_today: today,
                    cal_selected: today,
                    cal_collapsed: false,
                    quick: DockQuickState {
                        wifi_available: true,
                        wifi_enabled: false,
                        wifi_ssid: String::new(),
                        bt_available: true,
                        bt_enabled: false,
                        bt_label: "Выкл.".into(),
                        night_light: false,
                        volume: 50,
                        muted: false,
                        output_name: String::new(),
                        mic_available: false,
                        mic_volume: 100,
                        mic_muted: false,
                    },
                    quick_sub: QuickSub::Main,
                    quick_transition: None,
                    quick_widgets: Vec::new(),
                    quick_draft: Vec::new(),
                    quick_pending: false,
                    quick_error: None,
                    clipboard_enabled: false,
                    screenshot_enabled: false,
                    wifi_list: Vec::new(),
                    bt_list: Vec::new(),
                    outputs: Vec::new(),
                    quick_loading: false,
                    wifi_pw_ssid: None,
                    wifi_pw_text: TextInput::new_secret(96),
                    wifi_error: None,
                    sensor_tab: SensorTab::All,
                    sensor_transition: None,
                    sensor_from: SensorFrame::at(SensorTab::All),
                    stats: None,
                    sensor_hist: StatsHistorySnapshot::default(),
                });
            }
            let st = guard.as_mut()?;
            st.app = spec.app.clone();
            st.kind = spec.kind.clone();
            st.align = spec.align.clone();
            st.anchor_label = spec.anchor_label.clone();
            st.anchor_point = spec.anchor_point;
            st.edge = edge;
            st.scale = scale;
            st.palette = palette;
            st.ups_show_temp = ups_show_temp;
            st.scroll_y = 0.0;
            st.hover = None;
            st.volume_preview = None;
            st.focusable = false;
            st.quick_sub = QuickSub::Main;
            st.quick_transition = None;
            st.sensor_transition = None;
            st.quick_pending = false;
            st.quick_error = None;
            st.quick_loading = st.kind == "quick";
            if st.kind == "quick" {
                let state = st.app.state::<AppState>();
                let prefs = crate::core::state::guard(&state.prefs);
                st.quick_widgets = QuickWidget::normalize(&prefs.dock_quick_widgets);
                st.clipboard_enabled = prefs.is_active("clipboard");
                st.screenshot_enabled = prefs.is_active("capture");
            }
            st.wifi_pw_ssid = None;
            st.wifi_pw_text.clear();
            st.wifi_error = None;
            st.cal_today = today;
            st.cal_year = today.0;
            st.cal_month = today.1;
            st.cal_selected = today;
            if st.kind == "sensors" || st.kind.starts_with("sensors:") {
                st.sensor_tab = SensorTab::from_kind(&st.kind);
            }
            if st.kind == "app-menu" {
                st.app_menu = dock_app_menu_info();
            }
            if st.kind == "ups" {
                st.ups = st
                    .app
                    .try_state::<UpsState>()
                    .and_then(|u| crate::core::state::guard(&u.latest).clone());
            }
            if st.kind == "lang" {
                st.langs = dock_lang_list();
            }
            if st.kind == "calendar" {
                st.notifs = dock_notifications_list();
            }
            if st.kind == "sensors" || st.kind.starts_with("sensors:") {
                st.stats = stats::snapshot(&st.app);
                st.sensor_hist = stats::history_snapshot();
            }

            let (cw, ch) = st.desired_card_size();
            st.card_w = cw;
            st.card_h = ch;
            let (rx, ry, rw, rh, sc, ed) = resolve_placement(
                &st.anchor_label,
                st.anchor_point,
                &st.align,
                cw as f64,
                ch as f64,
            );
            st.scale = sc;
            st.edge = ed;
            let _ = st.surface.resize(gpu, rw as u32, rh as u32, sc);
            st.visible = true;
            st.motion_enabled = motion_enabled;
            st.opening = motion_enabled;
            st.closing = false;
            st.anim = if motion_enabled { 0.08 } else { 1.0 };
            st.last_tick = Instant::now();
            st.render_with(gpu);
            Some((st.hwnd, rx, ry, rw, rh))
        });
        Ok(hwnd)
    })
    .ok()
    .flatten();

    if let Some((hwnd, rx, ry, rw, rh)) = hwnd_opt {
        set_focusable_win32(hwnd, false);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                rx,
                ry,
                rw,
                rh,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        runtime::request_animation();
        start_live_loop(spec.app.clone(), &spec.kind);
        spawn_fetch_for(spec.app, spec.kind, QuickSub::Main);
    }
}

fn spawn_fetch_for(app: AppHandle, kind: String, quick_sub: QuickSub) {
    let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        match kind.as_str() {
            "tray" => {
                let items = crate::shell::off_ui({
                    let a = app.clone();
                    move || {
                        let (vis, order) = a
                            .try_state::<AppState>()
                            .map(|s| {
                                let p = guard(&s.prefs);
                                (p.dock_tray_visibility.clone(), p.dock_tray_order.clone())
                            })
                            .unwrap_or_default();
                        let (items, targets) = super::super::tray::list_tray(&vis, &order);
                        *super::super::tray_slot()
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = targets;
                        items
                    }
                })
                .await
                .unwrap_or_default();
                let hidden: Vec<DockTray> = items.into_iter().filter(|t| t.hidden).collect();
                update_on_ui(gen, move |st| {
                    st.tray = hidden;
                    true
                });
            }
            "prayer" => {
                if let Ok(status) = prayer_status(app).await {
                    update_on_ui(gen, move |st| {
                        st.prayer = Some(status);
                        false
                    });
                }
            }
            "weather" => {
                if let Ok(status) = weather_status(app).await {
                    update_on_ui(gen, move |st| {
                        st.weather = Some(status);
                        false
                    });
                }
            }
            "quick" => match quick_sub {
                QuickSub::Main => {
                    let result = dock_quick_state().await;
                    update_on_ui(gen, move |st| {
                        match result {
                            Ok(q) => st.quick = q,
                            Err(error) => st.quick_error = Some(error),
                        }
                        st.quick_loading = false;
                        false
                    });
                }
                QuickSub::Wifi => {
                    let list = dock_wifi_list(Some(true)).await.unwrap_or_default();
                    update_on_ui(gen, move |st| {
                        st.wifi_list = list;
                        st.quick_loading = false;
                        true
                    });
                }
                QuickSub::Bt => {
                    let list = dock_bt_list().await.unwrap_or_default();
                    update_on_ui(gen, move |st| {
                        st.bt_list = list;
                        st.quick_loading = false;
                        true
                    });
                }
                QuickSub::Audio => {
                    let list = dock_audio_outputs().await.unwrap_or_default();
                    update_on_ui(gen, move |st| {
                        st.outputs = list;
                        st.quick_loading = false;
                        true
                    });
                }
                QuickSub::Edit => {}
            },
            k if k == "sensors" || k.starts_with("sensors:") => {
                // Синхронно заполняется при открытии и обновляется 1 Гц в `start_live_loop`.
            }
            _ => {}
        }
    });
}

fn update_on_ui(gen: u64, apply: impl FnOnce(&mut FlyoutWindow) -> bool + Send + 'static) {
    runtime::post(move || {
        if FETCH_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let repos = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            let st = guard.as_mut()?;
            if !st.visible {
                return None;
            }
            let maybe_resize = apply(st);
            let mut pos = None;
            if maybe_resize {
                let (cw, ch) = st.desired_card_size();
                if (cw - st.card_w).abs() >= 1.0 || (ch - st.card_h).abs() >= 1.0 {
                    st.card_w = cw;
                    st.card_h = ch;
                    let (rx, ry, rw, rh, sc, ed) = resolve_placement(
                        &st.anchor_label,
                        st.anchor_point,
                        &st.align,
                        cw as f64,
                        ch as f64,
                    );
                    st.scale = sc;
                    st.edge = ed;
                    let _ = with_gpu(|gpu| st.surface.resize(gpu, rw as u32, rh as u32, sc));
                    pos = Some((st.hwnd, rx, ry, rw, rh));
                }
            }
            st.render();
            pos
        });
        if let Some((hwnd, rx, ry, rw, rh)) = repos {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    rx,
                    ry,
                    rw,
                    rh,
                    SWP_NOACTIVATE,
                );
            }
        }
    });
}

impl FlyoutWindow {
    fn desired_card_size(&self) -> (f32, f32) {
        match self.kind.as_str() {
            "lang" => (308.0, lang_height(self.langs.len().max(1))),
            "app-menu" => (232.0, app_menu_height(self.app_menu.as_ref())),
            "tray" => tray_size(self.tray.len()),
            "prayer" => (PRAYER_W, PRAYER_H),
            "ups" => (UPS_W, ups_height(self.ups_show_temp)),
            "weather" => (WEATHER_W, WEATHER_H),
            "calendar" => (CAL_W, calendar_height(self.notifs.items.len(), self.cal_collapsed)),
            "quick" => {
                let n = match self.quick_sub {
                    QuickSub::Main => self.quick_widgets.len(),
                    QuickSub::Edit => 0,
                    QuickSub::Wifi => self.wifi_list.len(),
                    QuickSub::Bt => self.bt_list.len(),
                    QuickSub::Audio => self.outputs.len(),
                };
                (QUICK_W, quick_height(self.quick_sub, n, self.wifi_pw_ssid.is_some()))
            }
            k if k == "sensors" || k.starts_with("sensors:") => (self.card_w.max(SENSORS_W), SENSORS_H),
            _ => (self.card_w, self.card_h),
        }
    }

    fn render(&mut self) {
        let _ = with_gpu(|gpu| {
            self.render_with(gpu);
            Ok(())
        });
    }

    fn render_with(&mut self, gpu: &crate::shell::native_ui::gpu::GpuContext) {
        let now = Instant::now();
        let ease = 1.0 - (1.0 - self.anim).powi(3);
        let slide = (1.0 - ease) * match self.edge {
            DockEdge::Bottom => 10.0,
            DockEdge::Top => -10.0,
            DockEdge::Left | DockEdge::Right => 6.0,
        };
        let data = ViewData {
            kind: &self.kind,
            card_w: self.card_w,
            card_h: self.card_h,
            palette: self.palette,
            anim: ease,
            slide_dy: slide,
            hover: self.hover.as_ref(),
            scroll_y: self.scroll_y,
            langs: &self.langs,
            app_menu: self.app_menu.as_ref(),
            tray: &self.tray,
            tray_drag_id: self.tray_drag_id.as_deref(),
            tray_drop_idx: self.tray_drop_idx,
            prayer: self.prayer.as_ref(),
            ups: self.ups.as_ref(),
            ups_show_temp: self.ups_show_temp,
            weather: self.weather.as_ref(),
            notifs: &self.notifs,
            cal_year: self.cal_year,
            cal_month: self.cal_month,
            cal_today: self.cal_today,
            cal_selected: self.cal_selected,
            cal_collapsed: self.cal_collapsed,
            quick: &self.quick,
            volume_preview: self.volume_preview,
            quick_sub: self.quick_sub,
            quick_transition: self.quick_transition.as_ref().map_or(1.0, |m| m.value(now)),
            quick_widgets: if self.quick_sub == QuickSub::Edit {
                &self.quick_draft
            } else {
                &self.quick_widgets
            },
            quick_pending: self.quick_pending || (self.quick_loading && self.quick_sub == QuickSub::Main),
            quick_error: self.quick_error.as_deref(),
            clipboard_enabled: self.clipboard_enabled,
            screenshot_enabled: self.screenshot_enabled,
            wifi_list: &self.wifi_list,
            bt_list: &self.bt_list,
            outputs: &self.outputs,
            quick_loading: self.quick_loading,
            wifi_pw_ssid: self.wifi_pw_ssid.as_deref(),
            wifi_pw_text: self.wifi_pw_text.view(),
            wifi_error: self.wifi_error.as_deref(),
            sensor_tab: self.sensor_tab,
            sensor_frame: self.sensor_frame(now),
            stats: self.stats.as_ref(),
            sensor_hist: &self.sensor_hist,
        };
        let mut out_opt = None;
        let _ = self.surface.draw(gpu, |ctx| {
            out_opt = Some(paint_flyout(ctx, &data));
        });
        if let Some(out) = out_opt {
            self.hits = out.hits;
            self.vol_track = out.vol_track;
            self.max_scroll = out.max_scroll;
            self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);
        }
    }

    fn hit_at(&self, x_dip: f32, y_dip: f32) -> Option<Hit> {
        for (r, h) in self.hits.iter().rev() {
            if r.contains(x_dip, y_dip) {
                return Some(h.clone());
            }
        }
        None
    }

    fn set_sensor_tab(&mut self, tab: SensorTab) {
        if tab == self.sensor_tab {
            return;
        }
        self.sensor_from = self.sensor_frame(Instant::now());
        self.sensor_tab = tab;
        self.sensor_transition = self.motion_enabled.then(|| Motion::new(0.0, 1.0, 170));
        self.hover = None;
        self.render();
        runtime::request_animation();
    }

    fn sensor_frame(&self, now: Instant) -> SensorFrame {
        if let Some(motion) = &self.sensor_transition {
            self.sensor_from.toward(self.sensor_tab, motion.value(now))
        } else {
            SensorFrame::at(self.sensor_tab)
        }
    }

    fn set_quick_sub(&mut self, sub: QuickSub) {
        if self.quick_sub != sub {
            self.quick_sub = sub;
            self.hover = None;
            self.quick_transition = self.motion_enabled.then(|| Motion::new(0.0, 1.0, 150));
            runtime::request_animation();
        }
    }

    fn preview_volume_at(&mut self, x_dip: f32) {
        let Some(track) = self.vol_track else { return };
        let frac = ((x_dip - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
        let volume = (frac * 100.0).round() as u8;
        if self.volume_preview != Some(volume) {
            self.volume_preview = Some(volume);
            self.render();
        }
    }

    fn resize_and_render(&mut self) -> Option<(HWND, i32, i32, i32, i32)> {
        let (cw, ch) = self.desired_card_size();
        self.card_w = cw;
        self.card_h = ch;
        let (rx, ry, rw, rh, sc, ed) = resolve_placement(
            &self.anchor_label,
            self.anchor_point,
            &self.align,
            cw as f64,
            ch as f64,
        );
        self.scale = sc;
        self.edge = ed;
        let _ = with_gpu(|gpu| self.surface.resize(gpu, rw as u32, rh as u32, sc));
        self.render();
        Some((self.hwnd, rx, ry, rw, rh))
    }

    fn on_mouse_down(&mut self, x_px: f32, y_px: f32) -> (WinAction, Option<(HWND, i32, i32, i32, i32)>) {
        let x = x_px / self.scale;
        let y = y_px / self.scale;
        let Some(hit) = self.hit_at(x, y) else {
            return (WinAction::None, None);
        };
        match hit {
            Hit::QuickVolSlider => {
                if self.quick_pending || self.quick_loading {
                    return (WinAction::None, None);
                }
                self.preview_volume_at(x);
                (WinAction::Capture, None)
            }
            Hit::TrayCell(id) => {
                let icon = self.tray.iter().find(|t| t.id == id).map(|t| t.icon.clone()).unwrap_or_default();
                self.tray_down = Some((id, icon, x, y));
                (WinAction::None, None)
            }
            other => self.activate_hit(other),
        }
    }

    fn run_quick_change(
        &mut self,
        work: impl std::future::Future<Output = Result<DockQuickState, String>> + Send + 'static,
    ) -> WinAction {
        if self.quick_pending || self.quick_loading {
            return WinAction::None;
        }
        self.quick_pending = true;
        self.quick_error = None;
        self.render();
        let ticket = LIVE_GEN.load(Ordering::SeqCst);
        WinAction::RunAsync(Box::new(move || {
            tauri::async_runtime::spawn(async move {
                let result = work.await;
                runtime::post(move || {
                    if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                        return;
                    }
                    STATE.with(|slot| {
                        if let Some(st) = slot.borrow_mut().as_mut() {
                            st.quick_pending = false;
                            match result {
                                Ok(quick) => st.quick = quick,
                                Err(error) => st.quick_error = Some(error),
                            }
                            st.render();
                        }
                    });
                });
            });
        }))
    }

    fn activate_hit(&mut self, hit: Hit) -> (WinAction, Option<(HWND, i32, i32, i32, i32)>) {
        let app = self.app.clone();
        if self.kind == "quick" && self.quick_pending {
            return (WinAction::None, None);
        }
        match hit {
            Hit::LangItem(hkl) => (
                WinAction::RunAsync(Box::new(move || {
                    let _ = dock_lang_set(app, hkl);
                })),
                None,
            ),
            Hit::OpenSettings(uri) => (
                WinAction::RunAsync(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let _ = dock_open_settings(app, uri.to_string()).await;
                    });
                })),
                None,
            ),
            Hit::OpenMainTab(tab) => (
                WinAction::RunAsync(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || {
                        super::close(&a2);
                        crate::shell::window::open(&a2, tab);
                    });
                })),
                None,
            ),
            Hit::AppMenuAction(act) => {
                let key = self.app_menu.as_ref().map(|i| i.order_key.clone()).unwrap_or_default();
                (
                    WinAction::RunAsync(Box::new(move || {
                        tauri::async_runtime::spawn(async move {
                            let _ = dock_app_menu_action(app, key, act.to_string()).await;
                        });
                    })),
                    None,
                )
            }
            Hit::TrayCell(id) => (
                WinAction::RunAsync(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let _ = dock_tray_action(app, id, "left".into()).await;
                    });
                })),
                None,
            ),
            Hit::NotifClear => {
                self.notifs = dock_notifications_clear();
                let pos = self.resize_and_render();
                (WinAction::None, pos)
            }
            Hit::NotifDnd => {
                self.notifs = dock_dnd_set(!self.notifs.dnd);
                self.render();
                (WinAction::None, None)
            }
            Hit::NotifDismiss(id) => {
                self.notifs = dock_notification_dismiss(id);
                let pos = self.resize_and_render();
                (WinAction::None, pos)
            }
            Hit::CalCollapse => {
                self.cal_collapsed = !self.cal_collapsed;
                let pos = self.resize_and_render();
                (WinAction::None, pos)
            }
            Hit::CalToday => {
                self.cal_year = self.cal_today.0;
                self.cal_month = self.cal_today.1;
                self.cal_selected = self.cal_today;
                self.render();
                (WinAction::None, None)
            }
            Hit::CalPrevMonth => {
                let (ny, nm) = shift_cal(self.cal_year, self.cal_month, -1);
                self.cal_year = ny;
                self.cal_month = nm;
                self.render();
                (WinAction::None, None)
            }
            Hit::CalNextMonth => {
                let (ny, nm) = shift_cal(self.cal_year, self.cal_month, 1);
                self.cal_year = ny;
                self.cal_month = nm;
                self.render();
                (WinAction::None, None)
            }
            Hit::CalDay(y, m, d) => {
                self.cal_selected = (y, m, d);
                self.cal_year = y;
                self.cal_month = m;
                self.render();
                (WinAction::None, None)
            }
            Hit::QuickWifiToggle => {
                let next = !self.quick.wifi_enabled;
                (self.run_quick_change(dock_wifi_toggle(next)), None)
            }
            Hit::QuickWifiOpen => {
                self.set_quick_sub(QuickSub::Wifi);
                self.quick_loading = true;
                self.quick_error = None;
                self.scroll_y = 0.0;
                self.wifi_pw_ssid = None;
                self.wifi_error = None;
                let pos = self.resize_and_render();
                spawn_fetch_for(app, "quick".into(), QuickSub::Wifi);
                (WinAction::None, pos)
            }
            Hit::QuickBtToggle => {
                let next = !self.quick.bt_enabled;
                (self.run_quick_change(dock_bt_toggle(next)), None)
            }
            Hit::QuickBtOpen => {
                self.set_quick_sub(QuickSub::Bt);
                self.quick_loading = true;
                self.quick_error = None;
                self.scroll_y = 0.0;
                let pos = self.resize_and_render();
                spawn_fetch_for(app, "quick".into(), QuickSub::Bt);
                (WinAction::None, pos)
            }
            Hit::QuickNightToggle => {
                let next = !self.quick.night_light;
                let action = self.run_quick_change(async move {
                    match dock_night_light_toggle(next).await {
                        Err(error) if error == "NEEDS_SETTINGS" => {
                            dock_open_settings(app, "ms-settings:nightlight".into()).await?;
                            dock_quick_state().await
                        }
                        result => result,
                    }
                });
                (action, None)
            }
            Hit::QuickMute => {
                let next = !self.quick.muted;
                let action = self.run_quick_change(async move {
                    dock_volume_mute(app, next).await?;
                    dock_quick_state().await
                });
                (action, None)
            }
            Hit::QuickAudioOpen => {
                self.set_quick_sub(QuickSub::Audio);
                self.quick_loading = true;
                self.quick_error = None;
                self.scroll_y = 0.0;
                let pos = self.resize_and_render();
                spawn_fetch_for(app, "quick".into(), QuickSub::Audio);
                (WinAction::None, pos)
            }
            Hit::QuickScreenshot => (
                WinAction::RunAsync(Box::new(move || {
                    let handle = app.clone();
                    crate::shell::post_to_main(&handle, move || {
                        super::close_immediate(&app);
                        crate::features::screenshot::start_from_hotkey(&app);
                    });
                })),
                None,
            ),
            Hit::QuickEdit => {
                self.quick_draft.clone_from(&self.quick_widgets);
                self.set_quick_sub(QuickSub::Edit);
                self.quick_error = None;
                self.hover = None;
                self.focusable = true;
                (WinAction::SetFocusable(true), self.resize_and_render())
            }
            Hit::QuickEditToggle(widget) => {
                if let Some(i) = self.quick_draft.iter().position(|&w| w == widget) {
                    self.quick_draft.remove(i);
                } else {
                    self.quick_draft.push(widget);
                }
                self.quick_error = None;
                self.hover = None;
                self.render();
                (WinAction::None, None)
            }
            Hit::QuickEditMove(from, to) => {
                self.quick_draft.swap(from, to);
                self.hover = None;
                self.render();
                (WinAction::None, None)
            }
            Hit::QuickEditReset => {
                self.quick_draft = QuickWidget::DEFAULT.to_vec();
                self.quick_error = None;
                self.render();
                (WinAction::None, None)
            }
            Hit::QuickEditSave => {
                let state = app.state::<AppState>();
                let mut prefs = guard(&state.prefs);
                let mut updated = prefs.clone();
                updated.dock_quick_widgets.clone_from(&self.quick_draft);
                if crate::shell::window::write_prefs(&state.root, &updated).is_err() {
                    self.quick_error = Some("Не удалось сохранить виджеты".into());
                    drop(prefs);
                    self.render();
                    return (WinAction::None, None);
                }
                *prefs = updated;
                drop(prefs);
                self.quick_widgets.clone_from(&self.quick_draft);
                self.activate_hit(Hit::QuickBack)
            }
            Hit::QuickBack => {
                self.set_quick_sub(QuickSub::Main);
                self.quick_draft.clear();
                self.quick_error = None;
                self.quick_loading = true;
                self.hover = None;
                self.scroll_y = 0.0;
                self.wifi_pw_ssid = None;
                self.wifi_pw_text.clear();
                self.wifi_error = None;
                self.focusable = false;
                let pos = self.resize_and_render();
                spawn_fetch_for(app, "quick".into(), QuickSub::Main);
                (WinAction::SetFocusable(false), pos)
            }
            Hit::QuickRefresh => {
                self.quick_error = None;
                self.wifi_error = None;
                self.quick_loading = true;
                self.render();
                spawn_fetch_for(app, "quick".into(), self.quick_sub);
                (WinAction::None, None)
            }
            Hit::WifiDisconnect => (
                WinAction::RunAsync(Box::new(move || {
                    let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                    tauri::async_runtime::spawn(async move {
                        let error = dock_wifi_disconnect().await.err();
                        let list = dock_wifi_list(Some(false)).await.unwrap_or_default();
                        update_on_ui(gen, move |st| {
                            st.wifi_list = list;
                            st.wifi_error = error;
                            true
                        });
                    });
                })),
                None,
            ),
            Hit::WifiConnect(ssid) => {
                let s_clone = ssid.clone();
                (
                    WinAction::RunAsync(Box::new(move || {
                        let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                        tauri::async_runtime::spawn(async move {
                            match dock_wifi_connect(s_clone.clone(), None, Some(true)).await {
                                Ok(q) => {
                                    let list = dock_wifi_list(Some(false)).await.unwrap_or_default();
                                    update_on_ui(gen, move |st| {
                                        st.quick = q;
                                        st.wifi_list = list;
                                        st.wifi_pw_ssid = None;
                                        st.wifi_error = None;
                                        true
                                    });
                                }
                                Err(err) if err.contains("NEEDS_PASSWORD") => {
                                    update_on_ui(gen, move |st| {
                                        st.wifi_pw_ssid = Some(s_clone);
                                        st.wifi_pw_text.clear();
                                        st.wifi_error = None;
                                        st.focusable = true;
                                        set_focusable_win32(st.hwnd, true);
                                        true
                                    });
                                }
                                Err(err) => {
                                    update_on_ui(gen, move |st| {
                                        st.wifi_error = Some(err);
                                        false
                                    });
                                }
                            }
                        });
                    })),
                    None,
                )
            }
            Hit::WifiPasswordInput => {
                self.focusable = true;
                (WinAction::SetFocusable(true), None)
            }
            Hit::WifiPasswordSubmit => {
                let Some(ssid) = self.wifi_pw_ssid.clone() else {
                    return (WinAction::None, None);
                };
                let pw = self.wifi_pw_text.as_str().to_string();
                (
                    WinAction::RunAsync(Box::new(move || {
                        let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                        tauri::async_runtime::spawn(async move {
                            match dock_wifi_connect(ssid, Some(pw), Some(true)).await {
                                Ok(q) => {
                                    let list = dock_wifi_list(Some(false)).await.unwrap_or_default();
                                    update_on_ui(gen, move |st| {
                                        st.quick = q;
                                        st.wifi_list = list;
                                        st.wifi_pw_ssid = None;
                                        st.wifi_pw_text.clear();
                                        st.wifi_error = None;
                                        st.focusable = false;
                                        set_focusable_win32(st.hwnd, false);
                                        true
                                    });
                                }
                                Err(err) => {
                                    update_on_ui(gen, move |st| {
                                        st.wifi_error = Some(err);
                                        false
                                    });
                                }
                            }
                        });
                    })),
                    None,
                )
            }
            Hit::BtToggleDevice(addr, connect) => (
                WinAction::RunAsync(Box::new(move || {
                    let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) = dock_bt_toggle_device(addr, connect).await {
                            if error == "NEEDS_SETTINGS" {
                                let _ = dock_open_settings(app, "ms-settings:bluetooth".into()).await;
                                return;
                            }
                            update_on_ui(gen, move |st| {
                                st.quick_error = Some(error);
                                false
                            });
                            return;
                        }
                        let list = dock_bt_list().await.unwrap_or_default();
                        update_on_ui(gen, move |st| {
                            st.bt_list = list;
                            false
                        });
                    });
                })),
                None,
            ),
            Hit::AudioSelect(id) => (
                WinAction::RunAsync(Box::new(move || {
                    let gen = FETCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                    tauri::async_runtime::spawn(async move {
                        let result = dock_audio_select(app, id).await;
                        let list = dock_audio_outputs().await.unwrap_or_default();
                        update_on_ui(gen, move |st| {
                            st.outputs = list;
                            st.quick_error = result.err();
                            false
                        });
                    });
                })),
                None,
            ),
            Hit::SensorTabSelect(tab) => {
                if self.sensor_tab != tab {
                    let next = tab.kind();
                    super::select_sensor_kind(&app, &self.kind, next);
                    self.kind = next.into();
                    self.set_sensor_tab(tab);
                }
                (WinAction::None, None)
            }
            Hit::KillProgram(name) => (
                WinAction::RunAsync(Box::new(move || {
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = crate::features::system::dispatcher::kill_program(
                            app.state::<AppState>(),
                            name,
                        );
                    });
                })),
                None,
            ),
            Hit::QuickVolSlider => (WinAction::None, None),
        }
    }
}

fn shift_cal(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32)
}

fn set_focusable_win32(hwnd: HWND, allow: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let next = if allow {
            (ex & !WS_EX_NOACTIVATE.0) | WS_EX_TOOLWINDOW.0 | WS_EX_NOREDIRECTIONBITMAP.0
        } else {
            ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOREDIRECTIONBITMAP.0
        };
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
        }
        let flags = if allow {
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED
        } else {
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED
        };
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
        if allow {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn run_win_action(hwnd: HWND, action: WinAction, repos: Option<(HWND, i32, i32, i32, i32)>) {
    if let Some((rhwnd, rx, ry, rw, rh)) = repos {
        unsafe {
            let _ = SetWindowPos(rhwnd, Some(HWND_TOPMOST), rx, ry, rw, rh, SWP_NOACTIVATE);
        }
    }
    match action {
        WinAction::None => {}
        WinAction::Capture => unsafe {
            let _ = SetCapture(hwnd);
        },
        WinAction::Release(after) => {
            unsafe { let _ = ReleaseCapture(); }
            if let Some(after) = after {
                after();
            }
        }
        WinAction::SetFocusable(allow) => set_focusable_win32(hwnd, allow),
        WinAction::CloseFlyout(app) => {
            let a2 = app.clone();
            crate::shell::post_to_main(&app, move || super::close(&a2));
        }
        WinAction::RunAsync(job) => job(),
    }
}

fn create_window(x: i32, y: i32, w: i32, h: i32) -> Option<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None).ok()? };
    CLASS_REGISTERED.get_or_init(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) != 0 }
    });
    unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("Lumen Dock Flyout"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()
    }
}

fn lparam_xy(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => {
            let focusable = STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|w| w.focusable))
                    .unwrap_or(false)
            });
            if !focusable {
                return LRESULT(MA_NOACTIVATE as isize);
            }
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let hand = STATE.with(|slot| {
                    slot.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|st| st.hover.is_some()))
                        .unwrap_or(false)
                });
                let id = if hand { IDC_HAND } else { IDC_ARROW };
                if let Ok(cur) = LoadCursorW(None, id) {
                    SetCursor(Some(cur));
                }
                return LRESULT(1);
            }
        }
        WM_MOUSEMOVE => {
            let (x_px, y_px) = lparam_xy(lparam);
            let mut drag_start: Option<(AppHandle, String, String)> = None;
            let need_track = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = guard.as_mut() else {
                    return false;
                };
                let x = x_px / st.scale;
                let y = y_px / st.scale;
                if st.volume_preview.is_some() {
                    st.preview_volume_at(x);
                    return false;
                }
                if let Some((id, icon, sx, sy)) = st.tray_down.clone() {
                    if (x - sx).hypot(y - sy) >= 6.0 {
                        st.tray_down = None;
                        drag_start = Some((st.app.clone(), id, icon));
                        return false;
                    }
                }
                let next_hover = st.hit_at(x, y);
                if next_hover != st.hover {
                    st.hover = next_hover;
                    st.render();
                }
                let track = !st.tracking_leave;
                st.tracking_leave = true;
                track
            });
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            if let Some((app, id, icon)) = drag_start {
                let _ = dock_tray_drag_start(app, id, "flyout".into(), Some(icon));
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.tracking_leave = false;
                        if st.hover.is_some() {
                            st.hover = None;
                            st.render();
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            let (action, repos) = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return (WinAction::None, None);
                };
                guard
                    .as_mut()
                    .map_or((WinAction::None, None), |st| st.on_mouse_down(x_px, y_px))
            });
            run_win_action(hwnd, action, repos);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let action = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return WinAction::None;
                };
                let Some(st) = guard.as_mut() else {
                    return WinAction::None;
                };
                if st.volume_preview.is_some() {
                    st.preview_volume_at(lparam_xy(lparam).0 / st.scale);
                    let volume = st.volume_preview.take().unwrap_or(st.quick.volume);
                    let app = st.app.clone();
                    let action = st.run_quick_change(async move {
                        dock_volume_set(app, volume).await?;
                        dock_quick_state().await
                    });
                    return WinAction::Release(match action {
                        WinAction::RunAsync(work) => Some(work),
                        _ => None,
                    });
                }
                if let Some((id, _, _, _)) = st.tray_down.take() {
                    let app = st.app.clone();
                    return WinAction::RunAsync(Box::new(move || {
                        tauri::async_runtime::spawn(async move {
                            let _ = dock_tray_action(app, id, "left".into()).await;
                        });
                    }));
                }
                WinAction::None
            });
            run_win_action(hwnd, action, None);
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            let action = STATE.with(|slot| {
                let Ok(guard) = slot.try_borrow() else {
                    return WinAction::None;
                };
                let Some(st) = guard.as_ref() else {
                    return WinAction::None;
                };
                let x = x_px / st.scale;
                let y = y_px / st.scale;
                if let Some(Hit::TrayCell(id)) = st.hit_at(x, y) {
                    let app = st.app.clone();
                    return WinAction::RunAsync(Box::new(move || {
                        tauri::async_runtime::spawn(async move {
                            let _ = dock_tray_action(app, id, "right".into()).await;
                        });
                    }));
                }
                WinAction::None
            });
            run_win_action(hwnd, action, None);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        if st.volume_preview.take().is_some() {
                            st.render();
                        }
                        st.tray_down = None;
                    }
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        if st.max_scroll > 0.0 {
                            let next = (st.scroll_y - delta * 0.4).clamp(0.0, st.max_scroll);
                            if (next - st.scroll_y).abs() >= 0.5 {
                                st.scroll_y = next;
                                st.render();
                            }
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let (action, repos) = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return (WinAction::None, None);
                };
                let Some(st) = guard.as_mut() else {
                    return (WinAction::None, None);
                };
                if vk == VK_ESCAPE.0 as u32 {
                    if st.kind == "quick" && st.quick_sub != QuickSub::Main {
                        return st.activate_hit(Hit::QuickBack);
                    }
                    return (WinAction::CloseFlyout(st.app.clone()), None);
                }
                if st.wifi_pw_ssid.is_some() {
                    if vk == VK_RETURN.0 as u32 {
                        return st.activate_hit(Hit::WifiPasswordSubmit);
                    }
                    if st.wifi_pw_text.handle_key_down(vk) != TextKeyOutcome::Ignored {
                        st.render();
                    }
                }
                (WinAction::None, None)
            });
            run_win_action(hwnd, action, repos);
            return LRESULT(0);
        }
        WM_CHAR | WM_IME_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                STATE.with(|slot| {
                    if let Ok(mut guard) = slot.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            if st.wifi_pw_ssid.is_some() && st.wifi_pw_text.insert_char(ch) {
                                st.render();
                            }
                        }
                    }
                });
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
