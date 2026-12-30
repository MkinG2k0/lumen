//! Нативный GPU-тулбар (`Lumen.NativeDock`): островки `dock`, `dock-tools`, `dock-sensors`.
//! Заменяет постоянные WebView2-окна панели задач из `tauri.conf.json`.

mod paint;
pub(super) use paint::{measure_bar_width, paint_bar, BarRenderState, BarRole, DockHit, ToolbarConfig};

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetWindowRect, IsWindowVisible, LoadCursorW, RegisterClassW,
    SetCursor, SetWindowPos, ShowWindow, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_SETCURSOR,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use super::commands::{
    dock_activate, dock_app_menu_open, dock_close, dock_snapshot_sync, dock_tray_action,
};
use super::layout::{
    dock_applied_rect, dock_beside, dock_ease, dock_margin_px, dock_peek_px, dock_visible,
    parse_edge, parse_place, sensors_place, DockEdge,
};
use super::preview_win::{self, PreviewWindowInput};
use super::quick::dock_mic_mute;
use super::sensors_model::{self, SensorsBundle};
use super::tray_drag::dock_tray_drag_start;
use super::{
    hwnd_labels, placed_get, placed_remove, placed_set, Bounds, DockSnapshot, Placed, APPS_LABEL,
    DOCK_HWND, REVEALED, SENSORS_LABEL, SHOWN, TOOLS_LABEL,
};
use crate::core::models::{DockPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::features::prayer::{self, PrayerStatus};
use crate::features::ups::{UpsState, UpsStatus};
use crate::features::weather::{self, WeatherStatus};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::motion::{self, Motion};
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::theme::{DockPalette, Rect};

use paint::BarPaintOut;

const CLASS_NAME: PCWSTR = w!("Lumen.NativeDock");
const WM_MOUSELEAVE: u32 = 0x02A3;

static CLASS_REGISTERED: OnceLock<bool> = OnceLock::new();
static TICKER_REGISTERED: OnceLock<bool> = OnceLock::new();
static POLL_STARTED: AtomicBool = AtomicBool::new(false);
static APPS_HWND: AtomicIsize = AtomicIsize::new(0);
static TOOLS_HWND: AtomicIsize = AtomicIsize::new(0);
static SENSORS_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static BARS: RefCell<Option<DockSystem>> = const { RefCell::new(None) };
}

struct IslandWin {
    role: BarRole,
    hwnd: HWND,
    surface: Surface,
    visible: bool,
    w_dip: f32,
    h_dip: f32,
    rest_x: i32,
    rest_y: i32,
    rest_w: i32,
    rest_h: i32,
    scale: f32,
    hits: Vec<(Rect, DockHit)>,
    hover: Option<DockHit>,
    previous_hover: Option<DockHit>,
    hover_motion: Option<Motion>,
    tracking_leave: bool,
    tray_down: Option<(String, String, f32, f32)>,
    last_shown_rect: Option<(i32, i32, i32, i32)>,
}

struct DockSystem {
    app: AppHandle,
    prefs: DockPrefs,
    cfg: ToolbarConfig,
    palette: DockPalette,
    shown: bool,
    show_sensors: bool,
    weather_enabled: bool,
    prayer_enabled: bool,
    ups_enabled: bool,
    snap: DockSnapshot,
    sensors: SensorsBundle,
    weather: Option<WeatherStatus>,
    prayer: Option<PrayerStatus>,
    ups: Option<UpsStatus>,
    time_str: String,
    date_str: String,
    // slide animation
    reveal_t: f32,
    reveal_target: f32,
    reveal_dur: f32,
    last_tick: Instant,
    motion_enabled: bool,
    // windows
    islands: HashMap<BarRole, IslandWin>,
    hwnd_to_role: HashMap<isize, BarRole>,
}

pub(crate) fn hwnd_of(label: &str) -> Option<isize> {
    let raw = match label {
        APPS_LABEL => APPS_HWND.load(Ordering::Acquire),
        TOOLS_LABEL => TOOLS_HWND.load(Ordering::Acquire),
        SENSORS_LABEL => SENSORS_HWND.load(Ordering::Acquire),
        _ => 0,
    };
    (raw != 0).then_some(raw)
}

pub(crate) fn visible_rect_of(label: &str) -> Option<(i32, i32, i32, i32)> {
    let raw = hwnd_of(label)?;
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

pub(crate) fn sync(app: &AppHandle, prefs: &WindowPrefs, show: bool) {
    ensure_ticker();
    ensure_poller(app.clone());
    let app_c = app.clone();
    let dock_prefs = prefs.dock.clone();
    let cfg = ToolbarConfig::from_prefs(&prefs.dock, prefs.shell_layout.as_ref());
    let show_sensors = show && cfg.sensors_enabled_block && prefs.features.on("sensors");
    let weather_en = prefs.features.on("weather");
    let prayer_en = prefs.features.on("prayer");
    let ups_en = prefs.features.on("ups");
    runtime::post(move || {
        sync_on_ui(app_c, dock_prefs, cfg, show, show_sensors, weather_en, prayer_en, ups_en);
    });
}

pub(crate) fn slide(open: bool, ms: u32) {
    runtime::post(move || {
        BARS.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return;
            };
            let Some(sys) = guard.as_mut() else {
                return;
            };
            sys.reveal_target = if open { 1.0 } else { 0.0 };
            sys.reveal_dur = (ms as f32 / 1000.0).clamp(0.06, 0.5);
            sys.last_tick = Instant::now();
            runtime::request_animation();
        });
    });
}

pub(crate) fn repaint_now() {
    runtime::post(|| {
        BARS.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(sys) = guard.as_mut() {
                    if sys.shown {
                        sys.render_all();
                    }
                }
            }
        });
    });
}

fn ensure_ticker() {
    TICKER_REGISTERED.get_or_init(|| {
        runtime::register_ticker(tick_on_ui);
        true
    });
}

fn ensure_poller(app: AppHandle) {
    if POLL_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("lumen-native-dock-poll".into())
        .spawn(move || {
            let mut tick = 0u64;
            loop {
                std::thread::sleep(Duration::from_millis(450));
                if !SHOWN.load(Ordering::SeqCst)
                    || crate::features::screenshot::is_overlay_active()
                {
                    continue;
                }
                let Some(state) = app.try_state::<AppState>() else {
                    continue;
                };
                let (
                    vis,
                    tray_order,
                    app_order,
                    custom_pins,
                    unpinned,
                    group_apps,
                    dock_prefs,
                    shell_layout,
                    sensors_en,
                    weather_en,
                    prayer_en,
                    ups_en,
                ) = {
                    let p = guard(&state.prefs);
                    if !dock_visible(crate::shell::effective_taskbar_shown(&p), p.dock.enabled) {
                        continue;
                    }
                    (
                        p.dock_tray_visibility.clone(),
                        p.dock_tray_order.clone(),
                        p.dock_app_order.clone(),
                        p.dock_pinned_extra.clone(),
                        p.dock_unpinned.clone(),
                        p.dock.group_apps,
                        p.dock.clone(),
                        p.shell_layout.clone(),
                        p.features.on("sensors"),
                        p.features.on("weather"),
                        p.features.on("prayer"),
                        p.features.on("ups"),
                    )
                };
                let cfg = ToolbarConfig::from_prefs(&dock_prefs, shell_layout.as_ref());
                let want_tray = tick % 3 == 0;
                let snap = dock_snapshot_sync(
                    vis,
                    tray_order,
                    app_order,
                    custom_pins,
                    unpinned,
                    group_apps,
                    true,
                    want_tray,
                );
                let sensors = if sensors_en && (cfg.sensors_enabled_block || tick % 2 == 0) {
                    Some(sensors_model::sample_bundle(&app))
                } else {
                    None
                };
                let weather_st = if weather_en {
                    weather::cached_status(&app)
                } else {
                    None
                };
                let prayer_st = if prayer_en {
                    prayer::cached_status(&app)
                } else {
                    None
                };
                let ups = if ups_en && dock_prefs.ups {
                    app.try_state::<UpsState>().and_then(|u| guard(&u.latest).clone())
                } else {
                    None
                };
                let (time_s, date_s) = now_clock(&cfg);
                tick = tick.wrapping_add(1);

                runtime::post(move || {
                    apply_snapshot_on_ui(snap, want_tray, sensors, weather_st, prayer_st, ups, time_s, date_s);
                });
            }
        })
        .ok();
}

pub(super) fn now_clock(cfg: &ToolbarConfig) -> (String, String) {
    let st = unsafe { GetLocalTime() };
    let time = if cfg.clock_hour24 {
        if cfg.clock_seconds {
            format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
        } else {
            format!("{:02}:{:02}", st.wHour, st.wMinute)
        }
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        let suf = if st.wHour >= 12 { "PM" } else { "AM" };
        format!("{h12}:{:02} {suf}", st.wMinute)
    };
    let date = format!("{:02}.{:02}.{:04}", st.wDay, st.wMonth, st.wYear);
    (time, date)
}

#[allow(clippy::too_many_arguments)]
fn sync_on_ui(
    app: AppHandle,
    prefs: DockPrefs,
    cfg: ToolbarConfig,
    show: bool,
    show_sensors: bool,
    weather_enabled: bool,
    prayer_enabled: bool,
    ups_enabled: bool,
) {
    let palette = DockPalette::from_dock(&prefs);
    let (time_str, date_str) = now_clock(&cfg);

    let actions = BARS.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return Vec::new();
        };
        if guard.is_none() {
            *guard = Some(DockSystem {
                app: app.clone(),
                prefs: prefs.clone(),
                cfg: cfg.clone(),
                palette,
                shown: false,
                show_sensors,
                weather_enabled,
                prayer_enabled,
                ups_enabled,
                snap: DockSnapshot {
                    apps: Vec::new(),
                    tray: Vec::new(),
                    lang: String::new(),
                    online: true,
                    volume: 50,
                    muted: false,
                    mic_available: false,
                    mic_muted: false,
                    accent: String::new(),
                    fullscreen: false,
                },
                sensors: SensorsBundle::default(),
                weather: None,
                prayer: None,
                ups: None,
                time_str: time_str.clone(),
                date_str: date_str.clone(),
                reveal_t: if prefs.auto_hide && !REVEALED.load(Ordering::SeqCst) {
                    0.0
                } else {
                    1.0
                },
                reveal_target: if prefs.auto_hide && !REVEALED.load(Ordering::SeqCst) {
                    0.0
                } else {
                    1.0
                },
                reveal_dur: 0.16,
                last_tick: Instant::now(),
                motion_enabled: motion::enabled(),
                islands: HashMap::new(),
                hwnd_to_role: HashMap::new(),
            });
        }
        let Some(sys) = guard.as_mut() else {
            return Vec::new();
        };
        sys.app = app.clone();
        sys.prefs = prefs;
        sys.cfg = cfg;
        sys.palette = palette;
        if show && !sys.shown {
            sys.motion_enabled = motion::enabled();
        }
        sys.shown = show;
        sys.show_sensors = show_sensors;
        sys.weather_enabled = weather_enabled;
        sys.prayer_enabled = prayer_enabled;
        sys.ups_enabled = ups_enabled;
        sys.time_str = time_str;
        sys.date_str = date_str;
        if !sys.prefs.auto_hide {
            sys.reveal_t = 1.0;
            sys.reveal_target = 1.0;
        }
        sys.layout_and_render()
    });
    apply_win32_positions(actions);
}

#[allow(clippy::too_many_arguments)]
fn apply_snapshot_on_ui(
    snap: DockSnapshot,
    has_tray: bool,
    sensors: Option<SensorsBundle>,
    weather: Option<WeatherStatus>,
    prayer: Option<PrayerStatus>,
    ups: Option<UpsStatus>,
    time_str: String,
    date_str: String,
) {
    let actions = BARS.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return Vec::new();
        };
        let Some(sys) = guard.as_mut() else {
            return Vec::new();
        };
        if !sys.shown {
            return Vec::new();
        }
        let prev_tray = std::mem::take(&mut sys.snap.tray);
        sys.snap = snap;
        if !has_tray {
            sys.snap.tray = prev_tray;
        }
        if let Some(sb) = sensors {
            sys.sensors = sb;
        }
        if weather.is_some() {
            sys.weather = weather;
        }
        if prayer.is_some() {
            sys.prayer = prayer;
        }
        sys.ups = ups;
        sys.time_str = time_str;
        sys.date_str = date_str;
        sys.layout_and_render()
    });
    apply_win32_positions(actions);
}

fn tick_on_ui(now: Instant) -> bool {
    let mut actions = Vec::new();
    let keep = BARS.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(sys) = guard.as_mut() else {
            return false;
        };
        if !sys.shown {
            return false;
        }
        if (sys.reveal_t - sys.reveal_target).abs() > 0.001 {
            let dt = now.saturating_duration_since(sys.last_tick).as_secs_f32().clamp(0.001, 0.05);
            sys.last_tick = now;
            let step = dt / sys.reveal_dur.max(0.05);
            if sys.reveal_t < sys.reveal_target {
                sys.reveal_t = (sys.reveal_t + step).min(sys.reveal_target);
            } else {
                sys.reveal_t = (sys.reveal_t - step).max(sys.reveal_target);
            }
            actions = sys.compute_slide_positions();
        }
        let dirty = [BarRole::Apps, BarRole::Tools, BarRole::Sensors].into_iter()
            .filter(|role| sys.islands.get_mut(role)
                .is_some_and(|island| Motion::advance(&mut island.hover_motion, now)))
            .collect::<Vec<_>>();
        if !dirty.is_empty() {
            sys.render_roles(dirty);
        }
        (sys.reveal_t - sys.reveal_target).abs() > 0.001
            || sys.islands.values().any(|island| island.hover_motion.is_some())
    });
    apply_win32_positions(actions);
    keep
}

enum PosAction {
    Show { hwnd: HWND, x: i32, y: i32, w: i32, h: i32 },
    Hide(HWND),
}

fn apply_win32_positions(actions: Vec<PosAction>) {
    let shot_active = crate::features::screenshot::is_overlay_active();
    for act in actions {
        match act {
            PosAction::Show { hwnd, x, y, w, h } => {
                if shot_active {
                    continue;
                }
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        x,
                        y,
                        w.max(1),
                        h.max(1),
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            PosAction::Hide(hwnd) => unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            },
        }
    }
}

impl DockSystem {
    fn ensure_island(&mut self, role: BarRole, w_px: u32, h_px: u32, scale: f32) -> bool {
        if self.islands.contains_key(&role) {
            return true;
        }
        let created = with_gpu(|gpu| {
            let Some(hwnd) = create_window(0, 0, w_px as i32, h_px as i32) else {
                return Ok(None);
            };
            let surface = Surface::new(gpu, hwnd, w_px, h_px, scale)?;
            Ok(Some((hwnd, surface)))
        })
        .ok()
        .flatten();

        let Some((hwnd, surface)) = created else {
            return false;
        };
        let raw = hwnd.0 as isize;
        match role {
            BarRole::Apps => {
                APPS_HWND.store(raw, Ordering::Release);
                DOCK_HWND.store(raw, Ordering::SeqCst);
            }
            BarRole::Tools => TOOLS_HWND.store(raw, Ordering::Release),
            BarRole::Sensors => SENSORS_HWND.store(raw, Ordering::Release),
        }
        hwnd_labels()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(raw, role.label().to_string());
        self.hwnd_to_role.insert(raw, role);
        self.islands.insert(
            role,
            IslandWin {
                role,
                hwnd,
                surface,
                visible: false,
                w_dip: w_px as f32 / scale,
                h_dip: h_px as f32 / scale,
                rest_x: 0,
                rest_y: 0,
                rest_w: w_px as i32,
                rest_h: h_px as i32,
                scale,
                hits: Vec::new(),
                hover: None,
                previous_hover: None,
                hover_motion: None,
                tracking_leave: false,
                tray_down: None,
                last_shown_rect: None,
            },
        );
        true
    }

    fn layout_and_render(&mut self) -> Vec<PosAction> {
        let mut actions = Vec::new();
        if !self.shown {
            for island in self.islands.values_mut() {
                island.visible = false;
                island.last_shown_rect = None;
                actions.push(PosAction::Hide(island.hwnd));
            }
            return actions;
        }

        let mon = runtime::primary_monitor();
        let scale = mon.scale.max(0.5);
        let mon_x = mon.work.left;
        let mon_y = mon.work.top;
        let mon_w = (mon.work.right - mon.work.left).max(320);
        let mon_h = (mon.work.bottom - mon.work.top).max(240);
        let edge = parse_edge(&self.prefs.apps_edge);
        let h_dip = (self.prefs.height as f32).clamp(36.0, 68.0);
        let h_px = (h_dip * scale).round().max(1.0) as i32;
        let margin_px = dock_margin_px(
            self.prefs.margin,
            scale as f64,
            edge,
            mon_w as u32,
            mon_h as u32,
            400,
            h_px,
        );
        let peek_px = dock_peek_px(self.prefs.peek, scale as f64);

        // 1. Размеры островков.
        let apps_w_dip = measure_bar_width(
            BarRole::Apps,
            &self.prefs,
            &self.cfg,
            &self.snap,
            &self.sensors,
            self.weather.as_ref(),
            self.prayer.as_ref(),
            self.ups.as_ref(),
            self.weather_enabled,
            self.prayer_enabled,
            self.ups_enabled,
        );
        let tools_w_dip = measure_bar_width(
            BarRole::Tools,
            &self.prefs,
            &self.cfg,
            &self.snap,
            &self.sensors,
            self.weather.as_ref(),
            self.prayer.as_ref(),
            self.ups.as_ref(),
            self.weather_enabled,
            self.prayer_enabled,
            self.ups_enabled,
        );
        let sensors_w_dip = measure_bar_width(
            BarRole::Sensors,
            &self.prefs,
            &self.cfg,
            &self.snap,
            &self.sensors,
            self.weather.as_ref(),
            self.prayer.as_ref(),
            self.ups.as_ref(),
            self.weather_enabled,
            self.prayer_enabled,
            self.ups_enabled,
        );

        let apps_w_px = (apps_w_dip * scale).round().max(1.0) as i32;
        let tools_w_px = (tools_w_dip * scale).round().max(1.0) as i32;
        let sensors_w_px = (sensors_w_dip * scale).round().max(1.0) as i32;
        let tools_gap_px = (self.cfg.tools_gap * scale).round().max(4.0) as i32;
        let sensors_gap_px = (self.cfg.sensors_gap * scale).round().max(4.0) as i32;

        // 2. Позиция Apps по центру нижнего/верхнего края.
        let apps_x = mon_x + (mon_w - apps_w_px) / 2;
        let apps_y = match edge {
            DockEdge::Top => mon_y + margin_px,
            _ => mon_y + mon_h - h_px - margin_px,
        };
        let apps_rect = (apps_x, apps_y, apps_w_px, h_px);

        // 3. Tools рядом с Apps.
        let (mut tools_x, tools_y) = dock_beside(
            apps_rect,
            (tools_w_px, h_px),
            parse_place(&self.prefs.tools_place),
            tools_gap_px,
        );
        tools_x = tools_x.clamp(mon_x + 8, (mon_x + mon_w - tools_w_px - 8).max(mon_x + 8));

        // 4. Sensors с другой стороны от Apps.
        let (mut sens_x, sens_y) = dock_beside(
            apps_rect,
            (sensors_w_px, h_px),
            sensors_place(edge, parse_place(&self.prefs.tools_place)),
            sensors_gap_px,
        );
        sens_x = sens_x.clamp(mon_x + 8, (mon_x + mon_w - sensors_w_px - 8).max(mon_x + 8));

        let specs = [
            (BarRole::Apps, true, apps_w_dip, h_dip, apps_x, apps_y, apps_w_px, h_px),
            (BarRole::Tools, true, tools_w_dip, h_dip, tools_x, tools_y, tools_w_px, h_px),
            (BarRole::Sensors, self.show_sensors, sensors_w_dip, h_dip, sens_x, sens_y, sensors_w_px, h_px),
        ];

        let zone_px = (self.prefs.reveal_zone as f64 * scale as f64).round().max(2.0) as i32;
        let t = dock_ease(self.reveal_t as f64) as f32;

        for (role, active, wd, hd, rx, ry, rw, rh) in specs {
            if !active {
                placed_remove(role.label());
                if let Some(isl) = self.islands.get_mut(&role) {
                    isl.visible = false;
                    actions.push(PosAction::Hide(isl.hwnd));
                }
                continue;
            }
            if !self.ensure_island(role, rw as u32, rh as u32, scale) {
                continue;
            }
            let (hx, hy, hw, hh) = dock_applied_rect(
                rx,
                ry,
                rw,
                rh,
                edge,
                margin_px,
                peek_px,
                self.prefs.auto_hide,
                false,
            );
            let cur_x = (hx as f32 + (rx - hx) as f32 * t).round() as i32;
            let cur_y = (hy as f32 + (ry - hy) as f32 * t).round() as i32;

            placed_set(
                role.label(),
                Placed {
                    scale: scale as f64,
                    logical_w: wd as f64,
                    logical_h: hd as f64,
                    rest_x: rx,
                    rest_y: ry,
                    rest_w: rw,
                    rest_h: rh,
                    margin_px,
                    peek_px,
                    mon_x,
                    mon_y,
                    mon_w,
                    mon_h,
                    zone_px,
                    zone_width_pct: self.prefs.reveal_width,
                    edge: edge as u8,
                    bounds: Bounds {
                        x: cur_x,
                        y: cur_y,
                        w: hw.max(1),
                        h: hh.max(1),
                    },
                },
            );

            if let Some(isl) = self.islands.get_mut(&role) {
                isl.w_dip = wd;
                isl.h_dip = hd;
                isl.rest_x = rx;
                isl.rest_y = ry;
                isl.rest_w = rw;
                isl.rest_h = rh;
                isl.scale = scale;
                let _ = with_gpu(|gpu| isl.surface.resize(gpu, rw as u32, rh as u32, scale));
                let hidden_park = self.prefs.auto_hide && self.reveal_t <= 0.001 && peek_px == 0;
                isl.visible = !hidden_park;
                if hidden_park {
                    if isl.last_shown_rect.take().is_some() {
                        actions.push(PosAction::Hide(isl.hwnd));
                    }
                } else {
                    let target_rect = (cur_x, cur_y, rw, rh);
                    if isl.last_shown_rect != Some(target_rect) {
                        isl.last_shown_rect = Some(target_rect);
                        actions.push(PosAction::Show {
                            hwnd: isl.hwnd,
                            x: cur_x,
                            y: cur_y,
                            w: rw,
                            h: rh,
                        });
                    }
                }
            }
        }

        self.render_all();
        actions
    }

    fn compute_slide_positions(&mut self) -> Vec<PosAction> {
        let mut actions = Vec::new();
        let edge = parse_edge(&self.prefs.apps_edge);
        let t = dock_ease(self.reveal_t as f64) as f32;
        for isl in self.islands.values_mut() {
            let Some(mut placed) = placed_get(isl.role.label()) else {
                continue;
            };
            let (hx, hy, _, _) = dock_applied_rect(
                isl.rest_x,
                isl.rest_y,
                isl.rest_w,
                isl.rest_h,
                edge,
                placed.margin_px,
                placed.peek_px,
                self.prefs.auto_hide,
                false,
            );
            let cur_x = (hx as f32 + (isl.rest_x - hx) as f32 * t).round() as i32;
            let cur_y = (hy as f32 + (isl.rest_y - hy) as f32 * t).round() as i32;
            placed.bounds = Bounds {
                x: cur_x,
                y: cur_y,
                w: isl.rest_w.max(1),
                h: isl.rest_h.max(1),
            };
            placed_set(isl.role.label(), placed);
            let hidden_park = self.prefs.auto_hide && self.reveal_t <= 0.001 && placed.peek_px == 0;
            isl.visible = !hidden_park;
            if hidden_park {
                isl.last_shown_rect = None;
                actions.push(PosAction::Hide(isl.hwnd));
            } else {
                isl.last_shown_rect = Some((cur_x, cur_y, isl.rest_w, isl.rest_h));
                actions.push(PosAction::Show {
                    hwnd: isl.hwnd,
                    x: cur_x,
                    y: cur_y,
                    w: isl.rest_w,
                    h: isl.rest_h,
                });
            }
        }
        actions
    }

    fn render_all(&mut self) {
        self.render_roles([BarRole::Apps, BarRole::Tools, BarRole::Sensors]);
    }

    fn render_roles(&mut self, roles: impl IntoIterator<Item = BarRole>) {
        let start_open = super::start_menu::is_open();
        let active_flyout = super::flyout::open_kind();
        let now = Instant::now();
        for role in roles {
            let Some(isl) = self.islands.get_mut(&role) else {
                continue;
            };
            if !isl.visible {
                continue;
            }
            let rs = BarRenderState {
                role,
                w_dip: isl.w_dip,
                h_dip: isl.h_dip,
                prefs: &self.prefs,
                cfg: &self.cfg,
                palette: self.palette,
                snap: &self.snap,
                sensors: &self.sensors,
                weather: self.weather.as_ref(),
                prayer: self.prayer.as_ref(),
                ups: self.ups.as_ref(),
                weather_enabled: self.weather_enabled,
                prayer_enabled: self.prayer_enabled,
                ups_enabled: self.ups_enabled,
                start_open,
                active_flyout: active_flyout.as_deref(),
                hover: isl.hover.as_ref(),
                previous_hover: isl.previous_hover.as_ref(),
                hover_progress: isl.hover_motion.as_ref().map_or(1.0, |motion| motion.value(now)),
                time_str: &self.time_str,
                date_str: &self.date_str,
            };
            let mut out: Option<BarPaintOut> = None;
            let _ = with_gpu(|gpu| {
                isl.surface.draw(gpu, |ctx| {
                    out = Some(paint_bar(ctx, &rs));
                })
            });
            if let Some(o) = out {
                isl.hits = o.hits;
            }
        }
    }

    fn set_hover(&mut self, role: BarRole, next: Option<DockHit>) {
        let Some(island) = self.islands.get_mut(&role) else { return };
        if island.hover == next {
            return;
        }
        island.previous_hover = std::mem::replace(&mut island.hover, next);
        island.hover_motion = self.motion_enabled.then(|| Motion::new(0.0, 1.0, 100));
        if island.hover_motion.is_some() {
            runtime::request_animation();
        }
        self.render_roles([role]);
    }

    fn hit_in(&self, role: BarRole, x_dip: f32, y_dip: f32) -> Option<(Rect, DockHit)> {
        let isl = self.islands.get(&role)?;
        for (r, h) in isl.hits.iter().rev() {
            if r.contains(x_dip, y_dip) {
                return Some((*r, h.clone()));
            }
        }
        None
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
            w!("Lumen Dock"),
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
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let hand = BARS.with(|slot| {
                    slot.try_borrow()
                        .ok()
                        .and_then(|g| {
                            let sys = g.as_ref()?;
                            let role = sys.hwnd_to_role.get(&(hwnd.0 as isize))?;
                            Some(sys.islands.get(role)?.hover.is_some())
                        })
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
            let mut need_track = false;
            let mut preview_job: Option<Box<dyn FnOnce() + Send>> = None;
            let mut drag_start: Option<(AppHandle, String, String)> = None;
            BARS.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return;
                };
                let Some(sys) = guard.as_mut() else {
                    return;
                };
                let Some(&role) = sys.hwnd_to_role.get(&(hwnd.0 as isize)) else {
                    return;
                };
                let scale = sys.islands.get(&role).map(|i| i.scale).unwrap_or(1.0);
                let x = x_px / scale;
                let y = y_px / scale;

                if let Some(isl) = sys.islands.get_mut(&role) {
                    if let Some((id, icon, sx, sy)) = isl.tray_down.clone() {
                        if (x - sx).hypot(y - sy) >= 6.0 {
                            isl.tray_down = None;
                            drag_start = Some((sys.app.clone(), id, icon));
                            return;
                        }
                    }
                    need_track = !isl.tracking_leave;
                    isl.tracking_leave = true;
                }

                let found = sys.hit_in(role, x, y);
                let next_hit = found.as_ref().map(|(_, h)| h.clone());
                let changed = sys.islands.get(&role).is_some_and(|i| i.hover != next_hit);
                if changed {
                    sys.set_hover(role, next_hit);

                    if role == BarRole::Apps {
                        if let Some((rect, DockHit::App(idx))) = found {
                            if let Some(app_item) = sys.snap.apps.get(idx).cloned() {
                                if !app_item.hwnd.is_empty()
                                    && !app_item.hwnd.starts_with("pin:")
                                    && sys.prefs.preview
                                {
                                    let a = sys.app.clone();
                                    let ax = (rect.x + rect.w * 0.5) as f64;
                                    let ay = (rect.y + rect.h * 0.5) as f64;
                                    let wins: Vec<PreviewWindowInput> = app_item
                                        .windows
                                        .iter()
                                        .map(|w| PreviewWindowInput {
                                            hwnd: w.hwnd.clone(),
                                            title: w.title.clone(),
                                            active: w.active,
                                        })
                                        .collect();
                                    preview_job = Some(Box::new(move || {
                                        tauri::async_runtime::spawn(async move {
                                            let _ = preview_win::dock_preview_show(
                                                a,
                                                app_item.hwnd,
                                                app_item.title,
                                                ax,
                                                ay,
                                                if wins.is_empty() { None } else { Some(wins) },
                                                None,
                                                None,
                                            )
                                            .await;
                                        });
                                    }));
                                } else {
                                    preview_win::schedule_hide(120);
                                }
                            }
                        } else {
                            preview_win::schedule_hide(120);
                        }
                    }
                }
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
            if let Some(job) = preview_job {
                job();
            }
            if let Some((app, id, icon)) = drag_start {
                let _ = dock_tray_drag_start(app, id, "bar".into(), Some(icon));
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            BARS.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(sys) = guard.as_mut() {
                        if let Some(&role) = sys.hwnd_to_role.get(&(hwnd.0 as isize)) {
                            if let Some(isl) = sys.islands.get_mut(&role) {
                                isl.tracking_leave = false;
                            }
                            if role == BarRole::Apps {
                                preview_win::schedule_hide(140);
                            }
                            sys.set_hover(role, None);
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            let job: Option<Box<dyn FnOnce() + Send>> = BARS.with(|slot| -> Option<Box<dyn FnOnce() + Send>> {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return None;
                };
                let sys = guard.as_mut()?;
                let role = *sys.hwnd_to_role.get(&(hwnd.0 as isize))?;
                let scale = sys.islands.get(&role)?.scale;
                let x = x_px / scale;
                let y = y_px / scale;
                let (rect, hit) = sys.hit_in(role, x, y)?;
                let app = sys.app.clone();
                match hit {
                    DockHit::Start => Some(Box::new(move || {
                        let a2 = app.clone();
                        crate::shell::post_to_main(&app, move || {
                            let _ = super::start_menu::toggle(&a2);
                            repaint_now();
                        });
                    }) as Box<dyn FnOnce() + Send>),
                    DockHit::Search => Some(Box::new(move || {
                        let a2 = app.clone();
                        crate::shell::post_to_main(&app, move || {
                            let _ = super::start_menu::open_search(&a2);
                            repaint_now();
                        });
                    }) as Box<dyn FnOnce() + Send>),
                    DockHit::App(idx) => {
                        let item = sys.snap.apps.get(idx)?.clone();
                        let min_active = sys.prefs.minimize_active;
                        if !item.hwnd.is_empty() && !item.hwnd.starts_with("pin:") {
                            if item.windows.len() > 1 {
                                let ax = (rect.x + rect.w * 0.5) as f64;
                                let ay = (rect.y + rect.h * 0.5) as f64;
                                let wins: Vec<PreviewWindowInput> = item
                                    .windows
                                    .iter()
                                    .map(|w| PreviewWindowInput {
                                        hwnd: w.hwnd.clone(),
                                        title: w.title.clone(),
                                        active: w.active,
                                    })
                                    .collect();
                                Some(Box::new(move || {
                                    tauri::async_runtime::spawn(async move {
                                        let _ = preview_win::dock_preview_show(
                                            app,
                                            item.hwnd,
                                            item.title,
                                            ax,
                                            ay,
                                            Some(wins),
                                            Some(true),
                                            Some(true),
                                        )
                                        .await;
                                    });
                                }) as Box<dyn FnOnce() + Send>)
                            } else {
                                Some(Box::new(move || {
                                    preview_win::hide_now();
                                    tauri::async_runtime::spawn(async move {
                                        let _ = dock_activate(app, item.hwnd, min_active).await;
                                    });
                                }) as Box<dyn FnOnce() + Send>)
                            }
                        } else if !item.launch.is_empty() {
                            let path = item.launch;
                            Some(Box::new(move || {
                                tauri::async_runtime::spawn_blocking(move || {
                                    let _ = super::commands::launch_pinned_path(&app, &path);
                                });
                            }) as Box<dyn FnOnce() + Send>)
                        } else {
                            None
                        }
                    }
                    DockHit::TrayIcon(id) => {
                        let icon = sys.snap.tray.iter().find(|t| t.id == id).map(|t| t.icon.clone()).unwrap_or_default();
                        if let Some(isl) = sys.islands.get_mut(&role) {
                            isl.tray_down = Some((id, icon, x, y));
                        }
                        None
                    }
                    DockHit::TrayChevron => Some(toggle_flyout_job(app, "tray", TOOLS_LABEL, 220.0, 120.0, "left")),
                    DockHit::Mic => Some(Box::new(move || {
                        tauri::async_runtime::spawn(async move {
                            let _ = dock_mic_mute(app).await;
                        });
                    }) as Box<dyn FnOnce() + Send>),
                    DockHit::Weather => Some(toggle_flyout_job(app, "weather", TOOLS_LABEL, 304.0, 308.0, "right")),
                    DockHit::Prayer => Some(toggle_flyout_job(app, "prayer", TOOLS_LABEL, 272.0, 278.0, "right")),
                    DockHit::Ups => Some(toggle_flyout_job(app, "ups", TOOLS_LABEL, 280.0, 260.0, "right")),
                    DockHit::Quick => Some(toggle_flyout_job(app, "quick", TOOLS_LABEL, 356.0, 232.0, "right")),
                    DockHit::Lang => Some(toggle_flyout_job(app, "lang", TOOLS_LABEL, 308.0, 160.0, "right")),
                    DockHit::Clock => Some(toggle_flyout_job(app, "calendar", TOOLS_LABEL, 336.0, 420.0, "right")),
                    DockHit::Sensor(kind) => Some(toggle_flyout_job(app, kind, SENSORS_LABEL, 340.0, 436.0, "left")),
                }
            });
            if let Some(j) = job {
                j();
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let job: Option<Box<dyn FnOnce() + Send>> = BARS.with(|slot| -> Option<Box<dyn FnOnce() + Send>> {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return None;
                };
                let sys = guard.as_mut()?;
                let role = *sys.hwnd_to_role.get(&(hwnd.0 as isize))?;
                let (id, _, _, _) = sys.islands.get_mut(&role)?.tray_down.take()?;
                let app = sys.app.clone();
                Some(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let _ = dock_tray_action(app, id, "left".into()).await;
                    });
                }) as Box<dyn FnOnce() + Send>)
            });
            if let Some(j) = job {
                j();
            }
            return LRESULT(0);
        }
        WM_MBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            let job: Option<Box<dyn FnOnce() + Send>> = BARS.with(|slot| -> Option<Box<dyn FnOnce() + Send>> {
                let Ok(guard) = slot.try_borrow() else {
                    return None;
                };
                let sys = guard.as_ref()?;
                let role = *sys.hwnd_to_role.get(&(hwnd.0 as isize))?;
                let scale = sys.islands.get(&role)?.scale;
                let (_, DockHit::App(idx)) = sys.hit_in(role, x_px / scale, y_px / scale)? else {
                    return None;
                };
                let hwnd_str = sys.snap.apps.get(idx)?.hwnd.clone();
                if hwnd_str.is_empty() || hwnd_str.starts_with("pin:") {
                    return None;
                }
                Some(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let _ = dock_close(hwnd_str).await;
                    });
                }) as Box<dyn FnOnce() + Send>)
            });
            if let Some(j) = job {
                j();
            }
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            let job: Option<Box<dyn FnOnce() + Send>> = BARS.with(|slot| -> Option<Box<dyn FnOnce() + Send>> {
                let Ok(guard) = slot.try_borrow() else {
                    return None;
                };
                let sys = guard.as_ref()?;
                let role = *sys.hwnd_to_role.get(&(hwnd.0 as isize))?;
                let scale = sys.islands.get(&role)?.scale;
                let x = x_px / scale;
                let y = y_px / scale;
                let (rect, hit) = sys.hit_in(role, x, y)?;
                let app = sys.app.clone();
                match hit {
                    DockHit::App(idx) => {
                        let key = sys.snap.apps.get(idx)?.order_key.clone();
                        let ax = (rect.x + rect.w * 0.5) as f64;
                        let ay = (rect.y + rect.h * 0.5) as f64;
                        Some(Box::new(move || {
                            preview_win::hide_now();
                            tauri::async_runtime::spawn(async move {
                                let _ = dock_app_menu_open(app, key, ax, ay).await;
                            });
                        }) as Box<dyn FnOnce() + Send>)
                    }
                    DockHit::TrayIcon(id) => Some(Box::new(move || {
                        tauri::async_runtime::spawn(async move {
                            let _ = dock_tray_action(app, id, "right".into()).await;
                        });
                    }) as Box<dyn FnOnce() + Send>),
                    _ => None,
                }
            });
            if let Some(j) = job {
                j();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(super) fn toggle_flyout_job(
    app: AppHandle,
    kind: &'static str,
    anchor_label: &'static str,
    w: f64,
    h: f64,
    align: &'static str,
) -> Box<dyn FnOnce() + Send> {
    Box::new(move || {
        let a2 = app.clone();
        crate::shell::post_to_main(&app, move || {
            super::flyout::toggle_from_native(&a2, kind, w, h, align, anchor_label);
            repaint_now();
        });
    })
}
