//! Нативное GPU-окно меню «Пуск» (`Lumen.NativeStartMenu`) + все боковые виджеты из `shellLayout`
//! (`Нагрузка #2`, `Телефон`, `Погода`, `Календарь`) в одном композитном DirectComposition-окне.

mod paint;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SendInput, SetActiveWindow, SetFocus, TrackMouseEvent, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, TME_LEAVE,
    TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_MENU, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, CreateWindowExW, DefWindowProcW,
    GetForegroundWindow, GetWindowThreadProcessId, LoadCursorW, RegisterClassW, SetCursor,
    SetForegroundWindow, SetWindowPos, ShowWindow, SwitchToThisWindow, ASFW_ANY, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_CHAR, WM_IME_CHAR,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SETCURSOR,
    WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::super::layout::{dock_visible, edge_from, DockEdge};
use super::super::modules::{parse_layout, resolve_standalone_rects, LogicalRect};
use super::super::native_bar::toggle_flyout_job;
use super::super::sensors_model::{self, SensorsBundle};
use super::super::start_menu_catalog::{self, StartMenuCatalogSnapshot, StartMenuPin};
use super::super::{placed_get, APPS_LABEL};
use super::{start_menu_rect, CALENDAR_SIDEBAR_GAP, CALENDAR_SIDEBAR_W, START_PAD};
use crate::core::models::{DockPrefs, StartMenuPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::features::phone_companion::{
    self, CompanionInfo, CompanionLiveStatus, CompanionMediaItem,
};
use crate::features::weather::{self, WeatherStatus};
use crate::shell::native_ui::gpu::{with_gpu, Surface};
use crate::shell::native_ui::motion::{self, Motion};
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::text_input::{TextInput, TextInputView, TextKeyOutcome};
use crate::shell::native_ui::theme::{DockPalette, Rect};

use paint::{
    filtered_apps, paint_start, AllViewAnimView, BodyAnimView, BodyKind, CtxMenu, FooterPopup,
    ModalKind, ModalView, PopupView, StartHit, StartView,
};
pub(in crate::shell::dock) use paint::{paint_editor_preview, PhoneWidgetData, SidebarCard};

const CLASS_NAME: PCWSTR = w!("Lumen.NativeStartMenu");
const WM_MOUSELEAVE: u32 = 0x02A3;
const ANIM_OPEN_SECS: f32 = 0.14;
const ANIM_CLOSE_SECS: f32 = 0.12;
const MODAL_OPEN_MS: u64 = 185;
const MODAL_CLOSE_MS: u64 = 145;
const BODY_SLIDE_MS: u64 = 190;
const BODY_SEARCH_MS: u64 = 140;
const ALL_VIEW_MS: u64 = 180;
const VIEW_MENU_OPEN_MS: u64 = 140;
const VIEW_MENU_CLOSE_MS: u64 = 110;
const FOOTER_POPUP_OPEN_MS: u64 = 150;
const FOOTER_POPUP_CLOSE_MS: u64 = 115;
const CTX_MENU_OPEN_MS: u64 = 135;
const CTX_MENU_CLOSE_MS: u64 = 100;

static CLASS_REGISTERED: OnceLock<bool> = OnceLock::new();
static TICKER_REGISTERED: OnceLock<bool> = OnceLock::new();
static START_HWND: AtomicIsize = AtomicIsize::new(0);
static LIVE_GEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static STATE: RefCell<Option<StartWindow>> = const { RefCell::new(None) };
}

enum WinAction {
    None,
    CloseMenu(AppHandle),
    RunJob(Box<dyn FnOnce() + Send + 'static>),
}

struct CompositeLayout {
    win_x: i32,
    win_y: i32,
    win_w: i32,
    win_h: i32,
    scale: f32,
    edge: DockEdge,
    main_card: Rect,
    sidebars: Vec<SidebarCard>,
}

struct AnimatedPopup<T> {
    value: T,
    closing: bool,
    motion: Option<Motion>,
    progress: f32,
}

impl<T> AnimatedPopup<T> {
    fn is_open(&self) -> bool {
        !self.closing
    }

    fn popup_view(&self) -> PopupView {
        PopupView {
            progress: self.progress,
            closing: self.closing,
        }
    }

    fn open(slot: &mut Option<Self>, value: T, millis: u64, motion_enabled: bool) {
        if motion_enabled {
            *slot = Some(Self {
                value,
                closing: false,
                motion: Some(Motion::new(0.0, 1.0, millis)),
                progress: 0.0,
            });
            runtime::request_animation();
        } else {
            *slot = Some(Self {
                value,
                closing: false,
                motion: None,
                progress: 1.0,
            });
        }
    }

    fn reopen(slot: &mut Option<Self>, value: T, millis: u64, motion_enabled: bool) {
        let from = slot
            .as_ref()
            .map(|p| p.progress.clamp(0.0, 1.0))
            .unwrap_or(0.0);
        if motion_enabled {
            *slot = Some(Self {
                value,
                closing: false,
                motion: Some(Motion::new(from, 1.0, millis)),
                progress: from,
            });
            runtime::request_animation();
        } else {
            *slot = Some(Self {
                value,
                closing: false,
                motion: None,
                progress: 1.0,
            });
        }
    }

    fn close(slot: &mut Option<Self>, millis: u64, motion_enabled: bool) -> bool {
        let Some(p) = slot.as_mut() else {
            return false;
        };
        if p.closing {
            return false;
        }
        if motion_enabled {
            let from = p.progress.clamp(0.0, 1.0);
            p.closing = true;
            p.motion = Some(Motion::new(from, 0.0, millis));
            runtime::request_animation();
        } else {
            *slot = None;
        }
        true
    }

    fn advance(slot: &mut Option<Self>, now: Instant) -> bool {
        let Some(p) = slot.as_mut() else {
            return false;
        };
        if !Motion::advance(&mut p.motion, now) {
            return false;
        }
        p.progress = p
            .motion
            .as_ref()
            .map_or(if p.closing { 0.0 } else { 1.0 }, |m| m.value(now));
        if p.motion.is_none() && p.closing {
            *slot = None;
        }
        true
    }

    fn is_animating(slot: &Option<Self>) -> bool {
        slot.as_ref().is_some_and(|p| p.motion.is_some())
    }
}

struct ModalData {
    kind: ModalKind,
    scroll_y: f32,
    max_scroll: f32,
}

struct BodyTransition {
    from: BodyKind,
    prev_scroll_y: f32,
    prev_search: String,
    dir_x: f32,
    motion: Option<Motion>,
    progress: f32,
}

impl BodyTransition {
    fn advance(slot: &mut Option<Self>, now: Instant) -> bool {
        let Some(tr) = slot.as_mut() else {
            return false;
        };
        if !Motion::advance(&mut tr.motion, now) {
            return false;
        }
        tr.progress = tr.motion.as_ref().map_or(1.0, |m| m.value(now));
        if tr.motion.is_none() {
            *slot = None;
        }
        true
    }
}

struct AllViewTransition {
    from: String,
    prev_scroll_y: f32,
    motion: Option<Motion>,
    progress: f32,
}

impl AllViewTransition {
    fn advance(slot: &mut Option<Self>, now: Instant) -> bool {
        let Some(tr) = slot.as_mut() else {
            return false;
        };
        if !Motion::advance(&mut tr.motion, now) {
            return false;
        }
        tr.progress = tr.motion.as_ref().map_or(1.0, |m| m.value(now));
        if tr.motion.is_none() {
            *slot = None;
        }
        true
    }
}

struct StartWindow {
    hwnd: HWND,
    surface: Surface,
    app: AppHandle,
    prefs: StartMenuPrefs,
    palette: DockPalette,
    edge: DockEdge,
    scale: f32,
    main_card: Rect,
    sidebars: Vec<SidebarCard>,
    card_rects: Vec<Rect>,
    visible: bool,
    opening: bool,
    closing: bool,
    anim: f32,
    motion_enabled: bool,
    last_tick: Instant,
    catalog: StartMenuCatalogSnapshot,
    search: TextInput,
    sub_recommended: bool,
    all_view: String,
    view_menu: Option<AnimatedPopup<()>>,
    modal: Option<AnimatedPopup<ModalData>>,
    footer_popup: Option<AnimatedPopup<FooterPopup>>,
    confirm_power: Option<&'static str>,
    ctx_menu: Option<AnimatedPopup<CtxMenu>>,
    body_anim: Option<BodyTransition>,
    all_view_anim: Option<AllViewTransition>,
    selected_idx: usize,
    scroll_y: f32,
    max_scroll: f32,
    hover: Option<StartHit>,
    hits: Vec<(Rect, StartHit)>,
    tracking_leave: bool,
    cal_year: i32,
    cal_month: u32,
    cal_today: (i32, u32, u32),
    clock_hhmm: String,
    sensors: SensorsBundle,
    weather: Option<WeatherStatus>,
    phone: PhoneWidgetData,
}

pub(crate) fn hwnd_raw() -> Option<isize> {
    let raw = START_HWND.load(Ordering::Acquire);
    (raw != 0).then_some(raw)
}

pub(crate) fn open(app: AppHandle, focus_search: bool) {
    ensure_ticker();
    let app_live = app.clone();
    runtime::post(move || open_on_ui(app, focus_search));
    spawn_live_widgets(app_live);
}

pub(crate) fn refocus() {
    runtime::post(|| {
        let hwnd = STATE.with(|s| {
            s.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().filter(|w| w.visible).map(|w| w.hwnd))
        });
        if let Some(hwnd) = hwnd {
            force_focus(hwnd);
        }
    });
}

pub(crate) fn close_animated() {
    LIVE_GEN.fetch_add(1, Ordering::SeqCst);
    runtime::post(|| {
        let hide_hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            let st = guard.as_mut()?;
            if st.visible && !st.closing {
                st.motion_enabled = motion::enabled();
                st.opening = false;
                st.last_tick = Instant::now();
                if st.motion_enabled {
                    st.closing = true;
                    runtime::request_animation();
                } else {
                    st.closing = false;
                    st.visible = false;
                    st.anim = 0.0;
                    st.clear_transient_overlays();
                    let _ = with_gpu(|gpu| {
                        gpu.trim_gpu();
                        Ok(())
                    });
                    return Some(st.hwnd);
                }
            }
            None
        });
        if let Some(hwnd) = hide_hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    });
}

pub(crate) fn hide_now() {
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
            st.clear_transient_overlays();
            let _ = with_gpu(|gpu| {
                gpu.trim_gpu();
                Ok(())
            });
            Some(st.hwnd)
        });
        if let Some(hwnd) = hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    });
}

pub(crate) fn push_catalog(snapshot: StartMenuCatalogSnapshot) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.catalog = snapshot;
                    st.ensure_modal_target_exists();
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

pub(crate) fn push_pins(pins: Vec<StartMenuPin>) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.catalog.pins = pins;
                    st.ensure_modal_target_exists();
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

pub(crate) fn push_recent(recent: Vec<super::super::start_menu_catalog::StartMenuRecent>) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.catalog.recent = recent;
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

pub(crate) fn sync_prefs_ui(app: AppHandle) {
    runtime::post(move || {
        let repos = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            let st = guard.as_mut()?;
            let full = load_window_prefs(&app);
            st.palette = resolve_palette(&full.start_menu, &full.dock);
            st.prefs = full.start_menu.clone();
            st.all_view = st.prefs.all_view.clone();
            let layout = compute_composite_layout(&full);
            st.scale = layout.scale;
            st.edge = layout.edge;
            st.main_card = layout.main_card;
            st.sidebars = layout.sidebars;
            if !st.visible {
                return None;
            }
            let _ = with_gpu(|gpu| {
                st.surface
                    .resize(gpu, layout.win_w as u32, layout.win_h as u32, layout.scale)
            });
            st.render();
            Some((st.hwnd, layout.win_x, layout.win_y, layout.win_w, layout.win_h))
        });
        if let Some((hwnd, x, y, w, h)) = repos {
            if !crate::features::screenshot::is_overlay_active() {
                unsafe {
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_SHOWWINDOW);
                }
            }
        }
    });
}

fn configured_phone_device_id(app: &AppHandle) -> Option<String> {
    let full = load_window_prefs(app);
    full.shell_layout
        .as_ref()
        .and_then(|v| v.get("blocks"))
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|b| b.get("kind").and_then(|k| k.as_str()) == Some("phone"))
        })
        .and_then(|b| b.get("settings"))
        .and_then(|s| s.get("deviceId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn spawn_live_widgets(app: AppHandle) {
    let ticket = LIVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    // 1. Погода + Телефон (единоразово при открытии, затем превью подтягиваются по мере готовности).
    let app_async = app.clone();
    tauri::async_runtime::spawn(async move {
        let (has_weather, has_phone, phone_device_id) = {
            let full = load_window_prefs(&app_async);
            (
                full.features.on("weather"),
                full.features.on("phone"),
                configured_phone_device_id(&app_async),
            )
        };
        if has_weather {
            let wt = weather::cached_status(&app_async)
                .or_else(|| None);
            if let Some(w) = wt {
                push_weather(w);
            } else if let Ok(w) = weather::weather_status(app_async.clone()).await {
                if LIVE_GEN.load(Ordering::SeqCst) == ticket {
                    push_weather(w);
                }
            }
        }
        if has_phone && LIVE_GEN.load(Ordering::SeqCst) == ticket {
            let info = phone_companion::phone_companion_info(app_async.clone()).await.ok();
            let live = phone_companion::status_for_device(app_async.clone(), phone_device_id.clone())
                .await
                .ok();
            let media =
                phone_companion::media_for_device(app_async.clone(), phone_device_id.clone(), Some(24))
                    .await
                    .unwrap_or_default();
            let ids: Vec<String> = media.iter().take(18).map(|m| m.id.clone()).collect();
            push_phone_snapshot(info, live, media);

            // Грузим только те миниатюры, которых ещё нет в кеше UI.
            for id in ids {
                if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                    break;
                }
                if let Ok(url) = phone_companion::thumb_for_device(
                    app_async.clone(),
                    phone_device_id.clone(),
                    id.clone(),
                    Some(240),
                )
                .await
                {
                    if !url.is_empty() && LIVE_GEN.load(Ordering::SeqCst) == ticket {
                        push_phone_thumb(id, url);
                    }
                }
            }
        }
    });

    // 2. Сенсоры + часы (1 Гц пока открыто меню «Пуск»).
    std::thread::Builder::new()
        .name("lumen-start-live".into())
        .spawn(move || {
            loop {
                if LIVE_GEN.load(Ordering::SeqCst) != ticket || !super::is_open() {
                    return;
                }
                let bundle = sensors_model::sample_bundle(&app);
                let (today, clock) = now_date_clock();
                let wt = weather::cached_status(&app);
                runtime::post(move || {
                    STATE.with(|slot| {
                        if let Ok(mut guard) = slot.try_borrow_mut() {
                            if let Some(st) = guard.as_mut() {
                                st.sensors = bundle;
                                st.cal_today = today;
                                st.clock_hhmm = clock;
                                if wt.is_some() {
                                    st.weather = wt;
                                }
                                if st.visible {
                                    st.render();
                                }
                            }
                        }
                    });
                });
                std::thread::sleep(Duration::from_millis(950));
            }
        })
        .ok();
}

fn push_weather(wt: WeatherStatus) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.weather = Some(wt);
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

fn push_phone_snapshot(
    info: Option<CompanionInfo>,
    live: Option<CompanionLiveStatus>,
    media: Vec<CompanionMediaItem>,
) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    if info.is_some() {
                        st.phone.info = info;
                    }
                    if live.is_some() {
                        st.phone.live = live;
                    }
                    if !media.is_empty() {
                        st.phone.media = media;
                    }
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

fn push_phone_thumb(id: String, url: String) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    if st.phone.thumbs.get(&id).is_some_and(|prev| prev == &url) {
                        return;
                    }
                    st.phone.thumbs.insert(id, url);
                    if st.visible {
                        st.render();
                    }
                }
            }
        });
    });
}

fn push_phone_feedback(msg: Option<String>) {
    runtime::post(move || {
        STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(st) = guard.as_mut() {
                    st.phone.feedback = msg;
                    if st.visible {
                        st.render();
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
            now.saturating_duration_since(st.last_tick)
                .as_secs_f32()
                .clamp(0.001, 0.05)
        } else {
            1.0
        };
        st.last_tick = now;
        let mut dirty = AnimatedPopup::advance(&mut st.modal, now)
            | AnimatedPopup::advance(&mut st.view_menu, now)
            | AnimatedPopup::advance(&mut st.footer_popup, now)
            | AnimatedPopup::advance(&mut st.ctx_menu, now)
            | BodyTransition::advance(&mut st.body_anim, now)
            | AllViewTransition::advance(&mut st.all_view_anim, now);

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
                st.clear_transient_overlays();
                let _ = with_gpu(|gpu| {
                    gpu.trim_gpu();
                    Ok(())
                });
                hide_hwnd = Some(st.hwnd);
            }
        }
        if dirty && hide_hwnd.is_none() {
            st.render();
        }
        st.is_any_animating()
    });

    if let Some(hwnd) = hide_hwnd {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    keep
}

fn load_window_prefs(app: &AppHandle) -> WindowPrefs {
    app.try_state::<AppState>()
        .map(|s| guard(&s.prefs).clone())
        .unwrap_or_default()
}

fn resolve_palette(sm: &StartMenuPrefs, dock: &DockPrefs) -> DockPalette {
    let mut synth = dock.clone();
    if !sm.sync_dock_theme {
        synth.theme = sm.theme.clone();
        synth.custom_theme = sm.custom_theme.clone();
    }
    synth.opacity = sm.opacity;
    DockPalette::from_dock(&synth)
}

fn compute_composite_layout(full: &WindowPrefs) -> CompositeLayout {
    let sm = &full.start_menu;
    let use_dock = dock_visible(crate::shell::effective_taskbar_shown(full), full.dock.enabled);
    let slot = if use_dock { placed_get(APPS_LABEL) } else { None };
    let (anchor, mon, scale, edge) = if let Some(s) = slot {
        (
            Some((s.rest_x, s.rest_y, s.rest_w, s.rest_h)),
            (s.mon_x, s.mon_y, s.mon_w, s.mon_h),
            if s.scale.is_finite() { s.scale.max(0.5) } else { 1.0 },
            edge_from(s.edge),
        )
    } else {
        let m = runtime::primary_monitor();
        (
            None,
            (m.work.left, m.work.top, m.work.right - m.work.left, m.work.bottom - m.work.top),
            m.scale as f64,
            DockEdge::Bottom,
        )
    };

    let (mx, my, mw, mh) = mon;
    let mon_w_dip = mw as f64 / scale;
    let mon_h_dip = mh as f64 / scale;

    let (base_wx, base_wy, base_ww, base_wh) = start_menu_rect(
        anchor,
        mon,
        scale,
        edge,
        sm.width as f64,
        0.0,
        0.0,
        sm.height as f64,
        sm.margin as f64,
        &sm.align,
    );
    let pad = START_PAD;
    let sm_x = (base_wx - mx) as f64 / scale + pad;
    let sm_y = (base_wy - my) as f64 / scale + pad;
    let sm_w = (base_ww as f64 / scale - pad * 2.0).max(480.0);
    let sm_h = (base_wh as f64 / scale - pad * 2.0).max(360.0);

    let mut sidebars_screen: Vec<(String, String, LogicalRect, serde_json::Value)> = Vec::new();
    if let Some(parsed) = parse_layout(&full.shell_layout) {
        let mut base_rects = HashMap::new();
        base_rects.insert(
            "start-menu".to_string(),
            LogicalRect {
                x: sm_x,
                y: sm_y,
                w: sm_w,
                h: sm_h,
            },
        );
        for (block, lr) in
            resolve_standalone_rects(&parsed, full, "start-menu", base_rects, mon_w_dip, mon_h_dip)
        {
            if matches!(block.kind.as_str(), "sensors" | "phone" | "weather" | "calendar") {
                sidebars_screen.push((block.id, block.kind, lr, block.settings));
            }
        }
    } else if sm.show_calendar {
        sidebars_screen.push((
            "calendar".into(),
            "calendar".into(),
            LogicalRect {
                x: sm_x + sm_w + CALENDAR_SIDEBAR_GAP,
                y: sm_y,
                w: CALENDAR_SIDEBAR_W,
                h: sm_h.min(340.0),
            },
            serde_json::json!({ "showClock": true, "showTodayButton": true }),
        ));
    }

    let mut min_x = sm_x;
    let mut min_y = sm_y;
    let mut max_x = sm_x + sm_w;
    let mut max_y = sm_y + sm_h;
    for (_, _, lr, _) in &sidebars_screen {
        min_x = min_x.min(lr.x);
        min_y = min_y.min(lr.y);
        max_x = max_x.max(lr.x + lr.w);
        max_y = max_y.max(lr.y + lr.h);
    }

    let win_x_dip = min_x - pad;
    let win_y_dip = min_y - pad;
    let win_w_dip = (max_x - min_x) + pad * 2.0;
    let win_h_dip = (max_y - min_y) + pad * 2.0;

    let main_card = Rect::new(
        (sm_x - win_x_dip) as f32,
        (sm_y - win_y_dip) as f32,
        sm_w as f32,
        sm_h as f32,
    );
    let sidebars = sidebars_screen
        .into_iter()
        .map(|(id, kind, lr, settings)| SidebarCard {
            id,
            kind,
            rect: Rect::new(
                (lr.x - win_x_dip) as f32,
                (lr.y - win_y_dip) as f32,
                lr.w as f32,
                lr.h as f32,
            ),
            settings,
        })
        .collect();

    CompositeLayout {
        win_x: mx + (win_x_dip * scale).round() as i32,
        win_y: my + (win_y_dip * scale).round() as i32,
        win_w: (win_w_dip * scale).round().max(1.0) as i32,
        win_h: (win_h_dip * scale).round().max(1.0) as i32,
        scale: scale as f32,
        edge,
        main_card,
        sidebars,
    }
}

pub(in crate::shell::dock) fn editor_preview_view<'a>(
    prefs: &'a StartMenuPrefs,
    dock: &DockPrefs,
    catalog: &'a StartMenuCatalogSnapshot,
    sensors: &'a SensorsBundle,
    weather: Option<&'a WeatherStatus>,
    phone: &'a PhoneWidgetData,
    today: (i32, u32, u32),
    clock_hhmm: &'a str,
) -> StartView<'a> {
    StartView {
        main_card: Rect::default(),
        sidebars: &[],
        prefs,
        palette: resolve_palette(prefs, dock),
        anim: 1.0,
        slide_dy: 0.0,
        catalog,
        search: TextInputView::plain(""),
        sub_recommended: false,
        all_view: &prefs.all_view,
        view_menu: None,
        modal: None,
        footer_popup: None,
        confirm_power: None,
        ctx_menu: None,
        body_anim: None,
        all_view_anim: None,
        selected_idx: 0,
        scroll_y: 0.0,
        hover: None,
        cal_year: today.0,
        cal_month: today.1,
        cal_today: today,
        clock_hhmm,
        sensors,
        weather,
        phone,
    }
}

pub(in crate::shell::dock) fn now_date_clock() -> ((i32, u32, u32), String) {
    let st = unsafe { GetLocalTime() };
    (
        (i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay)),
        format!("{:02}:{:02}", st.wHour, st.wMinute),
    )
}

fn open_on_ui(app: AppHandle, focus_search: bool) {
    if crate::features::screenshot::is_overlay_active() {
        return;
    }
    let full = load_window_prefs(&app);
    let palette = resolve_palette(&full.start_menu, &full.dock);
    let layout = compute_composite_layout(&full);
    let (today, clock) = now_date_clock();
    let initial_sensors = sensors_model::sample_bundle(&app);
    let initial_weather = weather::cached_status(&app);

    let empty_cat = StartMenuCatalogSnapshot {
        apps: Vec::new(),
        pins: Vec::new(),
        recent: Vec::new(),
        user_name: start_menu_catalog::current_user_name(),
        user_avatar: start_menu_catalog::current_user_avatar(),
        user_avatar_color: start_menu_catalog::current_user_avatar_color(),
        loaded: false,
    };

    let hwnd_opt = with_gpu(|gpu| {
        let hwnd = STATE.with(|slot| {
            let Ok(mut guard) = slot.try_borrow_mut() else {
                return None;
            };
            if guard.is_none() {
                let hwnd = create_window(layout.win_x, layout.win_y, layout.win_w, layout.win_h)?;
                let surface = Surface::new(
                    gpu,
                    hwnd,
                    layout.win_w as u32,
                    layout.win_h as u32,
                    layout.scale,
                )
                .ok()?;
                START_HWND.store(hwnd.0 as isize, Ordering::Release);
                let mut phone = PhoneWidgetData::default();
                phone.filter = "all";
                *guard = Some(StartWindow {
                    hwnd,
                    surface,
                    app: app.clone(),
                    prefs: full.start_menu.clone(),
                    palette,
                    edge: layout.edge,
                    scale: layout.scale,
                    main_card: layout.main_card,
                    sidebars: layout.sidebars.clone(),
                    card_rects: Vec::new(),
                    visible: false,
                    opening: false,
                    closing: false,
                    anim: 0.0,
                    motion_enabled: motion::enabled(),
                    last_tick: Instant::now(),
                    catalog: empty_cat,
                    search: TextInput::new(64),
                    sub_recommended: false,
                    all_view: full.start_menu.all_view.clone(),
                    view_menu: None,
                    modal: None,
                    footer_popup: None,
                    confirm_power: None,
                    ctx_menu: None,
                    body_anim: None,
                    all_view_anim: None,
                    selected_idx: 0,
                    scroll_y: 0.0,
                    max_scroll: 0.0,
                    hover: None,
                    hits: Vec::new(),
                    tracking_leave: false,
                    cal_year: today.0,
                    cal_month: today.1,
                    cal_today: today,
                    clock_hhmm: clock.clone(),
                    sensors: initial_sensors.clone(),
                    weather: initial_weather.clone(),
                    phone,
                });
            }
            let st = guard.as_mut()?;
            st.app = app.clone();
            st.prefs = full.start_menu.clone();
            st.palette = palette;
            st.edge = layout.edge;
            st.scale = layout.scale;
            st.main_card = layout.main_card;
            st.sidebars = layout.sidebars;
            st.search.clear();
            st.sub_recommended = false;
            st.all_view = st.prefs.all_view.clone();
            st.clear_transient_overlays();
            st.selected_idx = 0;
            st.scroll_y = 0.0;
            st.hover = None;
            st.cal_today = today;
            st.cal_year = today.0;
            st.cal_month = today.1;
            st.clock_hhmm = clock;
            st.sensors = initial_sensors;
            if initial_weather.is_some() {
                st.weather = initial_weather;
            }
            st.phone.feedback = None;
            if focus_search {
                st.prefs.show_search = true;
            }
            let _ = st.surface.resize(
                gpu,
                layout.win_w as u32,
                layout.win_h as u32,
                layout.scale,
            );
            st.motion_enabled = motion::enabled();
            st.visible = true;
            st.closing = false;
            if st.motion_enabled {
                st.opening = true;
                st.anim = 0.25;
            } else {
                st.opening = false;
                st.anim = 1.0;
            }
            st.last_tick = Instant::now();
            st.render_with(gpu);
            Some((st.hwnd, st.opening))
        });
        Ok(hwnd)
    })
    .ok()
    .flatten();

    if let Some((hwnd, animate)) = hwnd_opt {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                layout.win_x,
                layout.win_y,
                layout.win_w,
                layout.win_h,
                SWP_SHOWWINDOW,
            );
        }
        force_focus(hwnd);
        schedule_focus_nudge(hwnd.0 as isize);
        if animate {
            runtime::request_animation();
        }
    }
}

impl StartWindow {
    fn refresh_motion(&mut self) -> bool {
        self.motion_enabled = motion::enabled();
        self.motion_enabled
    }

    fn clear_transient_overlays(&mut self) {
        self.view_menu = None;
        self.modal = None;
        self.footer_popup = None;
        self.confirm_power = None;
        self.ctx_menu = None;
        self.body_anim = None;
        self.all_view_anim = None;
    }

    fn is_any_animating(&self) -> bool {
        self.opening
            || self.closing
            || AnimatedPopup::is_animating(&self.modal)
            || AnimatedPopup::is_animating(&self.view_menu)
            || AnimatedPopup::is_animating(&self.footer_popup)
            || AnimatedPopup::is_animating(&self.ctx_menu)
            || self
                .body_anim
                .as_ref()
                .is_some_and(|b| b.motion.is_some())
            || self
                .all_view_anim
                .as_ref()
                .is_some_and(|a| a.motion.is_some())
    }

    fn current_body_kind(&self) -> BodyKind {
        if !self.search.as_str().trim().is_empty() {
            BodyKind::Search
        } else if self.sub_recommended {
            BodyKind::Recommended
        } else {
            BodyKind::Home
        }
    }

    fn modal_is_open(&self) -> bool {
        self.modal.as_ref().is_some_and(|m| m.is_open())
    }

    fn modal_is_closing(&self) -> bool {
        self.modal.as_ref().is_some_and(|m| m.closing)
    }

    fn open_modal(&mut self, kind: ModalKind) {
        let on = self.refresh_motion();
        let same = self.modal.as_ref().is_some_and(|m| m.value.kind == kind);
        if same && self.modal_is_open() {
            return;
        }
        self.close_view_menu();
        self.close_footer_popup();
        self.close_ctx_menu();
        self.hover = None;

        if same {
            if let Some(m) = self.modal.as_mut() {
                m.closing = false;
                if on {
                    let from = m.progress.clamp(0.0, 1.0);
                    m.motion = Some(Motion::new(from, 1.0, MODAL_OPEN_MS));
                    runtime::request_animation();
                } else {
                    m.motion = None;
                    m.progress = 1.0;
                }
            }
        } else {
            AnimatedPopup::open(
                &mut self.modal,
                ModalData {
                    kind,
                    scroll_y: 0.0,
                    max_scroll: 0.0,
                },
                MODAL_OPEN_MS,
                on,
            );
        }
    }

    fn close_modal(&mut self) -> bool {
        let on = self.refresh_motion();
        self.close_ctx_menu();
        let changed = AnimatedPopup::close(&mut self.modal, MODAL_CLOSE_MS, on);
        if changed {
            self.hover = None;
        }
        changed
    }

    fn close_view_menu(&mut self) -> bool {
        let on = self.refresh_motion();
        AnimatedPopup::close(&mut self.view_menu, VIEW_MENU_CLOSE_MS, on)
    }

    fn close_footer_popup(&mut self) -> bool {
        let on = self.refresh_motion();
        self.confirm_power = None;
        AnimatedPopup::close(&mut self.footer_popup, FOOTER_POPUP_CLOSE_MS, on)
    }

    fn close_ctx_menu(&mut self) -> bool {
        let on = self.refresh_motion();
        AnimatedPopup::close(&mut self.ctx_menu, CTX_MENU_CLOSE_MS, on)
    }

    fn start_body_transition(
        &mut self,
        from: BodyKind,
        prev_scroll_y: f32,
        prev_search: String,
        dir_x: f32,
        millis: u64,
    ) {
        if !self.refresh_motion() {
            self.body_anim = None;
            return;
        }
        self.all_view_anim = None;
        self.body_anim = Some(BodyTransition {
            from,
            prev_scroll_y,
            prev_search,
            dir_x,
            motion: Some(Motion::new(0.0, 1.0, millis)),
            progress: 0.0,
        });
        runtime::request_animation();
    }

    fn start_all_view_transition(&mut self, from: String, prev_scroll_y: f32) {
        if !self.refresh_motion() {
            self.all_view_anim = None;
            return;
        }
        self.all_view_anim = Some(AllViewTransition {
            from,
            prev_scroll_y,
            motion: Some(Motion::new(0.0, 1.0, ALL_VIEW_MS)),
            progress: 0.0,
        });
        runtime::request_animation();
    }

    fn ensure_modal_target_exists(&mut self) {
        let Some(m) = self.modal.as_ref() else {
            return;
        };
        let exists = match &m.value.kind {
            ModalKind::Folder(fid) => self.catalog.pins.iter().any(|pin| match pin {
                StartMenuPin::Folder { id, app_ids, .. } if id == fid => app_ids
                    .iter()
                    .any(|aid| self.catalog.apps.iter().any(|a| &a.id == aid)),
                _ => false,
            }),
            ModalKind::Category(cid) => self.catalog.apps.iter().any(|a| {
                let key = if a.category_id.is_empty() {
                    "other"
                } else {
                    a.category_id.as_str()
                };
                key == cid.as_str()
            }),
        };
        if !exists {
            self.modal = None;
        }
    }

    fn render(&mut self) {
        let _ = with_gpu(|gpu| {
            self.render_with(gpu);
            Ok(())
        });
    }

    fn render_with(&mut self, gpu: &crate::shell::native_ui::gpu::GpuContext) {
        let eased = 1.0 - (1.0 - self.anim.clamp(0.0, 1.0)).powi(3);
        let slide_dy = match self.edge {
            DockEdge::Top => -(1.0 - eased) * 14.0,
            _ => (1.0 - eased) * 14.0,
        };
        let modal_view = self.modal.as_ref().map(|m| ModalView {
            kind: &m.value.kind,
            scroll_y: m.value.scroll_y,
            progress: m.progress,
            closing: m.closing,
        });
        let view_menu = self.view_menu.as_ref().map(|p| p.popup_view());
        let footer_popup = self
            .footer_popup
            .as_ref()
            .map(|p| (p.value, p.popup_view()));
        let ctx_menu = self
            .ctx_menu
            .as_ref()
            .map(|p| (&p.value, p.popup_view()));
        let body_anim = self.body_anim.as_ref().map(|b| BodyAnimView {
            from: b.from,
            prev_scroll_y: b.prev_scroll_y,
            prev_search: &b.prev_search,
            progress: b.progress,
            dir_x: b.dir_x,
        });
        let all_view_anim = self.all_view_anim.as_ref().map(|a| AllViewAnimView {
            from: &a.from,
            prev_scroll_y: a.prev_scroll_y,
            progress: a.progress,
        });
        let view = StartView {
            main_card: self.main_card,
            sidebars: &self.sidebars,
            prefs: &self.prefs,
            palette: self.palette,
            anim: eased,
            slide_dy,
            catalog: &self.catalog,
            search: self.search.view(),
            sub_recommended: self.sub_recommended,
            all_view: &self.all_view,
            view_menu,
            modal: modal_view,
            footer_popup,
            confirm_power: self.confirm_power,
            ctx_menu,
            body_anim,
            all_view_anim,
            selected_idx: self.selected_idx,
            scroll_y: self.scroll_y,
            hover: self.hover.as_ref(),
            cal_year: self.cal_year,
            cal_month: self.cal_month,
            cal_today: self.cal_today,
            clock_hhmm: &self.clock_hhmm,
            sensors: &self.sensors,
            weather: self.weather.as_ref(),
            phone: &self.phone,
        };
        let mut out = None;
        let _ = self.surface.draw(gpu, |ctx| {
            out = Some(paint_start(ctx, &view));
        });
        if let Some(o) = out {
            self.hits = o.hits;
            self.max_scroll = o.max_scroll;
            self.card_rects = o.card_rects;
            if self.scroll_y > self.max_scroll {
                self.scroll_y = self.max_scroll;
            }
            if let Some(m) = self.modal.as_mut() {
                if !m.closing {
                    m.value.max_scroll = o.modal_max_scroll;
                    if m.value.scroll_y > m.value.max_scroll {
                        m.value.scroll_y = m.value.max_scroll;
                    }
                }
            }
        }
    }

    fn hit_at(&self, x_dip: f32, y_dip: f32) -> Option<StartHit> {
        for (r, h) in self.hits.iter().rev() {
            if r.contains(x_dip, y_dip) {
                return Some(h.clone());
            }
        }
        None
    }

    fn on_click(&mut self, x_px: f32, y_px: f32) -> WinAction {
        let x = x_px / self.scale;
        let y = y_px / self.scale;

        // Клик по прозрачному фону мимо всех карточек закрывает меню «Пуск».
        if !self.card_rects.iter().any(|r| r.contains(x, y)) {
            return WinAction::CloseMenu(self.app.clone());
        }

        let Some(hit) = self.hit_at(x, y) else {
            let changed = self.close_ctx_menu()
                | self.close_footer_popup()
                | self.close_view_menu();
            if changed {
                self.render();
            }
            return WinAction::None;
        };

        // Пока модалка закрывается, поглощаем любые клики по ней/подложке (без click-through).
        if self.modal_is_closing()
            && matches!(hit, StartHit::ModalBackdrop | StartHit::ModalSurface)
        {
            return WinAction::None;
        }

        if !matches!(hit, StartHit::PowerAction(_)) {
            self.confirm_power = None;
        }
        if !matches!(hit, StartHit::SetAllView(_) | StartHit::ToggleViewMenu) {
            self.close_view_menu();
        }
        if !matches!(
            hit,
            StartHit::AccountToggle | StartHit::PowerToggle | StartHit::PowerAction(_)
        ) {
            self.close_footer_popup();
        }

        match hit {
            StartHit::SearchBox => WinAction::None,
            StartHit::ModalBackdrop => {
                if self.ctx_menu.as_ref().is_some_and(|p| p.is_open()) {
                    self.close_ctx_menu();
                } else {
                    self.close_modal();
                }
                self.render();
                WinAction::None
            }
            StartHit::ModalSurface => {
                if self.ctx_menu.as_ref().is_some_and(|p| p.is_open()) {
                    self.close_ctx_menu();
                    self.render();
                }
                WinAction::None
            }
            StartHit::ClearSearch => {
                let prev_search = self.search.take();
                let prev_scroll = self.scroll_y;
                self.selected_idx = 0;
                self.scroll_y = 0.0;
                if !prev_search.trim().is_empty() {
                    self.start_body_transition(
                        BodyKind::Search,
                        prev_scroll,
                        prev_search,
                        0.0,
                        BODY_SEARCH_MS,
                    );
                }
                self.render();
                WinAction::None
            }
            StartHit::OpenRecommended => {
                if !self.sub_recommended {
                    let prev_scroll = self.scroll_y;
                    self.sub_recommended = true;
                    self.scroll_y = 0.0;
                    self.close_ctx_menu();
                    self.close_view_menu();
                    self.start_body_transition(
                        BodyKind::Home,
                        prev_scroll,
                        String::new(),
                        1.0,
                        BODY_SLIDE_MS,
                    );
                    self.render();
                }
                WinAction::None
            }
            StartHit::BackToMain => {
                if self.sub_recommended {
                    let prev_scroll = self.scroll_y;
                    self.sub_recommended = false;
                    self.scroll_y = 0.0;
                    self.start_body_transition(
                        BodyKind::Recommended,
                        prev_scroll,
                        String::new(),
                        -1.0,
                        BODY_SLIDE_MS,
                    );
                    self.render();
                }
                WinAction::None
            }
            StartHit::ToggleViewMenu => {
                let on = self.refresh_motion();
                if self.view_menu.as_ref().is_some_and(|p| p.is_open()) {
                    AnimatedPopup::close(&mut self.view_menu, VIEW_MENU_CLOSE_MS, on);
                } else {
                    self.close_footer_popup();
                    self.close_ctx_menu();
                    AnimatedPopup::reopen(&mut self.view_menu, (), VIEW_MENU_OPEN_MS, on);
                }
                self.render();
                WinAction::None
            }
            StartHit::SetAllView(mode) => {
                let prev_mode = self.all_view.clone();
                let prev_scroll = self.scroll_y;
                self.all_view = mode.to_string();
                self.close_view_menu();
                self.scroll_y = 0.0;
                if prev_mode != mode {
                    self.start_all_view_transition(prev_mode, prev_scroll);
                }
                self.render();
                let app = self.app.clone();
                let mode_s = mode.to_string();
                WinAction::RunJob(Box::new(move || {
                    std::thread::spawn(move || {
                        let Some(state) = app.try_state::<AppState>() else {
                            return;
                        };
                        let snap = {
                            let mut p = guard(&state.prefs);
                            p.start_menu.all_view = mode_s;
                            p.clone()
                        };
                        let _ = crate::shell::window::write_prefs(&state.root, &snap);
                    });
                }))
            }
            StartHit::OpenFolder(fid) => {
                self.open_modal(ModalKind::Folder(fid));
                self.render();
                WinAction::None
            }
            StartHit::CloseFolder | StartHit::CloseCategory => {
                self.close_modal();
                self.render();
                WinAction::None
            }
            StartHit::OpenCategory(cid) => {
                self.open_modal(ModalKind::Category(cid));
                self.render();
                WinAction::None
            }
            StartHit::LaunchApp(id) | StartHit::LaunchRecent(id) => {
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || super::close(&a2));
                    let root = app.state::<AppState>().root.clone();
                    std::thread::spawn(move || {
                        let _ = start_menu_catalog::launch_entry(&root, &id, false);
                        let recent = start_menu_catalog::refresh_recent_only(&root);
                        push_recent(recent);
                    });
                }))
            }
            StartHit::QuickAction(act) => {
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || super::close(&a2));
                    std::thread::spawn(move || {
                        let _ = start_menu_catalog::run_quick_action(act);
                    });
                }))
            }
            StartHit::AccountToggle => {
                let on = self.refresh_motion();
                if self
                    .footer_popup
                    .as_ref()
                    .is_some_and(|p| p.is_open() && p.value == FooterPopup::Account)
                {
                    AnimatedPopup::close(&mut self.footer_popup, FOOTER_POPUP_CLOSE_MS, on);
                } else {
                    self.close_ctx_menu();
                    self.confirm_power = None;
                    AnimatedPopup::open(
                        &mut self.footer_popup,
                        FooterPopup::Account,
                        FOOTER_POPUP_OPEN_MS,
                        on,
                    );
                }
                self.render();
                WinAction::None
            }
            StartHit::PowerToggle => {
                let on = self.refresh_motion();
                if self
                    .footer_popup
                    .as_ref()
                    .is_some_and(|p| p.is_open() && p.value == FooterPopup::Power)
                {
                    AnimatedPopup::close(&mut self.footer_popup, FOOTER_POPUP_CLOSE_MS, on);
                } else {
                    self.close_ctx_menu();
                    self.confirm_power = None;
                    AnimatedPopup::open(
                        &mut self.footer_popup,
                        FooterPopup::Power,
                        FOOTER_POPUP_OPEN_MS,
                        on,
                    );
                }
                self.render();
                WinAction::None
            }
            StartHit::PowerAction(act) => {
                let need_confirm = matches!(act, "signout" | "shutdown" | "restart");
                if need_confirm && self.confirm_power != Some(act) {
                    self.confirm_power = Some(act);
                    self.render();
                    return WinAction::None;
                }
                self.close_footer_popup();
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || super::close(&a2));
                    std::thread::spawn(move || {
                        let _ = start_menu_catalog::run_quick_action(act);
                    });
                }))
            }
            StartHit::CtxLaunchAdmin(id) => {
                self.close_ctx_menu();
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || super::close(&a2));
                    let root = app.state::<AppState>().root.clone();
                    std::thread::spawn(move || {
                        let _ = start_menu_catalog::launch_entry(&root, &id, true);
                    });
                }))
            }
            StartHit::CtxOpenLocation(id) => {
                self.close_ctx_menu();
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let a2 = app.clone();
                    crate::shell::post_to_main(&app, move || super::close(&a2));
                    std::thread::spawn(move || {
                        let _ = start_menu_catalog::open_location(&id);
                    });
                }))
            }
            StartHit::CtxTogglePin(id) => {
                self.close_ctx_menu();
                let mut next_pins = self.catalog.pins.clone();
                let was_pinned = is_pinned(&next_pins, &id);
                if was_pinned {
                    remove_pin(&mut next_pins, &id);
                } else {
                    next_pins.push(StartMenuPin::App { app_id: id });
                }
                self.catalog.pins = next_pins.clone();
                self.ensure_modal_target_exists();
                self.render();
                let app = self.app.clone();
                WinAction::RunJob(Box::new(move || {
                    let root = app.state::<AppState>().root.clone();
                    std::thread::spawn(move || {
                        if let Ok(saved) = start_menu_catalog::set_pins(&root, next_pins) {
                            push_pins(saved);
                        }
                    });
                }))
            }
            StartHit::CalPrev => {
                if self.cal_month == 1 {
                    self.cal_month = 12;
                    self.cal_year -= 1;
                } else {
                    self.cal_month -= 1;
                }
                self.render();
                WinAction::None
            }
            StartHit::CalNext => {
                if self.cal_month == 12 {
                    self.cal_month = 1;
                    self.cal_year += 1;
                } else {
                    self.cal_month += 1;
                }
                self.render();
                WinAction::None
            }
            StartHit::CalToday => {
                self.cal_year = self.cal_today.0;
                self.cal_month = self.cal_today.1;
                self.render();
                WinAction::None
            }
            StartHit::SensorRow(id) => WinAction::RunJob(toggle_flyout_job(
                self.app.clone(),
                sensors_model::metric_flyout_kind(id),
                APPS_LABEL,
                340.0,
                436.0,
                "center",
            )),
            StartHit::PhoneHeader => open_main_mode_action(&self.app, "phone"),
            StartHit::WeatherCard => open_main_mode_action(&self.app, "weather"),
            StartHit::PhoneFilter(f) => {
                self.phone.filter = f;
                self.render();
                WinAction::None
            }
            StartHit::PhoneMedia(id) => {
                let app = self.app.clone();
                let target_device_id = configured_phone_device_id(&app);
                self.phone.feedback = Some("Копирую фото…".into());
                self.render();
                WinAction::RunJob(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let msg = match phone_companion::copy_photo_for_device(
                            app,
                            target_device_id,
                            id,
                        )
                        .await
                        {
                            Ok(()) => "Скопировано в буфер",
                            Err(_) => "Не удалось скопировать",
                        };
                        push_phone_feedback(Some(msg.into()));
                        std::thread::spawn(|| {
                            std::thread::sleep(Duration::from_millis(1800));
                            push_phone_feedback(None);
                        });
                    });
                }))
            }
        }
    }

    fn on_right_click(&mut self, x_px: f32, y_px: f32) {
        let x = x_px / self.scale;
        let y = y_px / self.scale;
        if self.modal_is_closing() && self.main_card.contains(x, y) {
            return;
        }
        if let Some(StartHit::LaunchApp(id)) = self.hit_at(x, y) {
            let meta = self
                .catalog
                .apps
                .iter()
                .find(|a| a.id == id)
                .map(|app| (app.can_run_as_admin, app.can_open_location));
            if let Some((can_admin, can_location)) = meta {
                let on = self.refresh_motion();
                let pinned = is_pinned(&self.catalog.pins, &id);
                AnimatedPopup::open(
                    &mut self.ctx_menu,
                    CtxMenu {
                        x,
                        y,
                        app_id: id,
                        pinned,
                        can_admin,
                        can_location,
                    },
                    CTX_MENU_OPEN_MS,
                    on,
                );
                self.close_footer_popup();
                self.close_view_menu();
                self.render();
                return;
            }
        }
        if self.close_ctx_menu() {
            self.render();
        }
    }

    fn on_search_edited(&mut self, prev_body: BodyKind, prev_scroll: f32, prev_search: String) {
        let now_searching = !self.search.as_str().trim().is_empty();
        let was_searching = prev_body == BodyKind::Search;
        self.selected_idx = 0;
        self.scroll_y = 0.0;
        if now_searching {
            self.sub_recommended = false;
            if !was_searching {
                self.start_body_transition(
                    prev_body,
                    prev_scroll,
                    String::new(),
                    0.0,
                    BODY_SEARCH_MS,
                );
            }
            self.close_modal();
            self.close_ctx_menu();
            self.close_footer_popup();
            self.close_view_menu();
        } else if was_searching {
            self.start_body_transition(
                BodyKind::Search,
                prev_scroll,
                prev_search,
                0.0,
                BODY_SEARCH_MS,
            );
        }
        self.render();
    }

    fn on_char(&mut self, ch: char) {
        if !self.visible || self.closing || ch.is_control() {
            return;
        }
        if self.search.is_empty() && ch.is_whitespace() {
            return;
        }
        let prev_body = self.current_body_kind();
        let prev_scroll = self.scroll_y;
        let prev_search = self.search.as_str().to_string();
        if self.search.insert_char(ch) {
            self.on_search_edited(prev_body, prev_scroll, prev_search);
        }
    }

    fn on_key_down(&mut self, vk: u32) -> WinAction {
        if !self.visible || self.closing {
            return WinAction::None;
        }
        if vk == VK_ESCAPE.0 as u32 {
            if self.ctx_menu.as_ref().is_some_and(|p| p.is_open()) {
                self.close_ctx_menu();
                self.render();
                return WinAction::None;
            }
            if self.view_menu.as_ref().is_some_and(|p| p.is_open()) {
                self.close_view_menu();
                self.render();
                return WinAction::None;
            }
            if self.footer_popup.as_ref().is_some_and(|p| p.is_open()) {
                self.close_footer_popup();
                self.render();
                return WinAction::None;
            }
            if self.modal_is_open() {
                self.close_modal();
                self.render();
                return WinAction::None;
            }
            if self.modal_is_closing() {
                return WinAction::None;
            }
            if self.sub_recommended {
                let prev_scroll = self.scroll_y;
                self.sub_recommended = false;
                self.scroll_y = 0.0;
                self.start_body_transition(
                    BodyKind::Recommended,
                    prev_scroll,
                    String::new(),
                    -1.0,
                    BODY_SLIDE_MS,
                );
                self.render();
                return WinAction::None;
            }
            if !self.search.is_empty() {
                let prev_search = self.search.take();
                let prev_scroll = self.scroll_y;
                self.selected_idx = 0;
                self.scroll_y = 0.0;
                if !prev_search.trim().is_empty() {
                    self.start_body_transition(
                        BodyKind::Search,
                        prev_scroll,
                        prev_search,
                        0.0,
                        BODY_SEARCH_MS,
                    );
                }
                self.render();
                return WinAction::None;
            }
            return WinAction::CloseMenu(self.app.clone());
        }
        if !self.search.as_str().trim().is_empty() && !self.modal_is_open() {
            let list = filtered_apps(&self.catalog.apps, self.search.as_str());
            if !list.is_empty() {
                if vk == VK_DOWN.0 as u32 {
                    self.selected_idx = (self.selected_idx + 1).min(list.len() - 1);
                    self.render();
                    return WinAction::None;
                }
                if vk == VK_UP.0 as u32 {
                    self.selected_idx = self.selected_idx.saturating_sub(1);
                    self.render();
                    return WinAction::None;
                }
                if vk == VK_RETURN.0 as u32 {
                    let id = list[self.selected_idx.min(list.len() - 1)].id.clone();
                    let app = self.app.clone();
                    return WinAction::RunJob(Box::new(move || {
                        let a2 = app.clone();
                        crate::shell::post_to_main(&app, move || super::close(&a2));
                        let root = app.state::<AppState>().root.clone();
                        std::thread::spawn(move || {
                            let _ = start_menu_catalog::launch_entry(&root, &id, false);
                            let recent = start_menu_catalog::refresh_recent_only(&root);
                            push_recent(recent);
                        });
                    }));
                }
            }
        }
        let prev_body = self.current_body_kind();
        let prev_scroll = self.scroll_y;
        let prev_search = self.search.as_str().to_string();
        match self.search.handle_key_down(vk) {
            TextKeyOutcome::TextChanged => {
                self.on_search_edited(prev_body, prev_scroll, prev_search);
            }
            TextKeyOutcome::SelectionChanged => {
                self.render();
            }
            TextKeyOutcome::Ignored => {}
        }
        WinAction::None
    }
}

fn open_main_mode_action(app: &AppHandle, mode: &'static str) -> WinAction {
    let app_c = app.clone();
    WinAction::RunJob(Box::new(move || {
        let a2 = app_c.clone();
        crate::shell::post_to_main(&app_c, move || {
            super::close(&a2);
            crate::shell::window::open(&a2, mode);
        });
    }))
}

fn is_pinned(pins: &[StartMenuPin], app_id: &str) -> bool {
    pins.iter().any(|p| match p {
        StartMenuPin::App { app_id: id } => id == app_id,
        StartMenuPin::Folder { app_ids, .. } => app_ids.iter().any(|id| id == app_id),
    })
}

fn remove_pin(pins: &mut Vec<StartMenuPin>, app_id: &str) {
    pins.retain_mut(|p| match p {
        StartMenuPin::App { app_id: id } => id != app_id,
        StartMenuPin::Folder { app_ids, .. } => {
            app_ids.retain(|id| id != app_id);
            !app_ids.is_empty()
        }
    });
}

fn run_action(action: WinAction) {
    match action {
        WinAction::None => {}
        WinAction::CloseMenu(app) => {
            let a2 = app.clone();
            crate::shell::post_to_main(&app, move || super::close(&a2));
        }
        WinAction::RunJob(job) => job(),
    }
}

fn try_focus_attached(hwnd: HWND) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg = GetForegroundWindow();
        if fg == hwnd {
            let _ = SetActiveWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            return true;
        }
        let current_thread = GetCurrentThreadId();
        let fg_thread = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached = fg_thread != 0
            && fg_thread != current_thread
            && AttachThreadInput(current_thread, fg_thread, true).as_bool();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if attached {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }
        GetForegroundWindow() == hwnd
    }
}

fn send_alt_keyup_unlock() {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_MENU,
                wScan: 0,
                dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: crate::shell::winkey::SELF_TAG,
            },
        },
    };
    unsafe {
        let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

fn force_focus(hwnd: HWND) {
    if try_focus_attached(hwnd) {
        return;
    }
    // При SPI_GETFOREGROUNDLOCKTIMEOUT > 0 (или 0x7FFFFFFF) Windows блокирует SetForegroundWindow
    // для фонового процесса, открытого из WH_KEYBOARD_LL или по клику на WS_EX_NOACTIVATE док.
    // Безобидный KEYEVENTF_KEYUP для VK_MENU (без keydown, не открывает меню-бары) снимает lock.
    send_alt_keyup_unlock();
    if try_focus_attached(hwnd) {
        return;
    }
    unsafe {
        SwitchToThisWindow(hwnd, true);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if GetForegroundWindow() != hwnd {
            crate::core::debug::note("debug", "start-menu force_focus: foreground not acquired");
        }
    }
}

fn schedule_focus_nudge(hwnd_raw: isize) {
    std::thread::spawn(move || {
        for delay in [30u64, 80] {
            std::thread::sleep(Duration::from_millis(delay));
            if !super::is_open() {
                return;
            }
            let target = HWND(hwnd_raw as *mut std::ffi::c_void);
            if unsafe { GetForegroundWindow() } == target {
                return;
            }
            refocus();
        }
    });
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
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Lumen Start Menu"),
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

fn is_pointer_hit(hit: &StartHit) -> bool {
    !matches!(hit, StartHit::ModalBackdrop | StartHit::ModalSurface)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let hand = STATE.with(|slot| {
                    slot.try_borrow()
                        .ok()
                        .and_then(|g| {
                            g.as_ref().map(|st| {
                                st.hover.as_ref().is_some_and(is_pointer_hit)
                            })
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
            let need_track = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = guard.as_mut() else {
                    return false;
                };
                let next = st.hit_at(x_px / st.scale, y_px / st.scale);
                if next != st.hover {
                    st.hover = next;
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
            let act = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return WinAction::None;
                };
                guard.as_mut().map_or(WinAction::None, |st| st.on_click(x_px, y_px))
            });
            if !matches!(act, WinAction::CloseMenu(_)) && GetFocus() != hwnd {
                let _ = SetFocus(Some(hwnd));
            }
            run_action(act);
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            let (x_px, y_px) = lparam_xy(lparam);
            STATE.with(|slot| {
                if let Ok(mut guard) = slot.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.on_right_click(x_px, y_px);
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
                        let modal_scrolled = if let Some(m) = st.modal.as_mut() {
                            let scrolled = if !m.closing && m.value.max_scroll > 0.0 {
                                let next = (m.value.scroll_y - delta * 0.45)
                                    .clamp(0.0, m.value.max_scroll);
                                if (next - m.value.scroll_y).abs() >= 0.5 {
                                    m.value.scroll_y = next;
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            Some(scrolled)
                        } else {
                            None
                        };
                        if let Some(scrolled) = modal_scrolled {
                            if scrolled {
                                st.close_ctx_menu();
                                st.render();
                            }
                            return;
                        }
                        if st.max_scroll > 0.0 {
                            let next = (st.scroll_y - delta * 0.45).clamp(0.0, st.max_scroll);
                            if (next - st.scroll_y).abs() >= 0.5 {
                                st.scroll_y = next;
                                st.close_ctx_menu();
                                st.render();
                            }
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let act = STATE.with(|slot| {
                let Ok(mut guard) = slot.try_borrow_mut() else {
                    return WinAction::None;
                };
                guard
                    .as_mut()
                    .map_or(WinAction::None, |st| st.on_key_down(wparam.0 as u32))
            });
            run_action(act);
            return LRESULT(0);
        }
        WM_CHAR | WM_IME_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                STATE.with(|slot| {
                    if let Ok(mut guard) = slot.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            st.on_char(ch);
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
