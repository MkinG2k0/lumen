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
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, GetForegroundWindow,
    GetWindowThreadProcessId, LoadCursorW, RegisterClassW, SetCursor, SetForegroundWindow,
    SetWindowPos, ShowWindow, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, WM_CHAR, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::super::layout::{dock_visible, edge_from, DockEdge};
use super::super::modules::{parse_layout, resolve_standalone_rects, LogicalRect};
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
use crate::shell::native_ui::runtime;
use crate::shell::native_ui::theme::{DockPalette, Rect};

use paint::{
    filtered_apps, paint_start, CtxMenu, FooterPopup, PhoneWidgetData, SidebarCard, StartHit,
    StartView,
};

const CLASS_NAME: PCWSTR = w!("Lumen.NativeStartMenu");
const WM_MOUSELEAVE: u32 = 0x02A3;
const ANIM_OPEN_SECS: f32 = 0.14;
const ANIM_CLOSE_SECS: f32 = 0.12;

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
    last_tick: Instant,
    catalog: StartMenuCatalogSnapshot,
    search: String,
    sub_recommended: bool,
    all_view: String,
    view_menu_open: bool,
    open_folder: Option<String>,
    open_category: Option<String>,
    footer_popup: FooterPopup,
    confirm_power: Option<&'static str>,
    ctx_menu: Option<CtxMenu>,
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

fn spawn_live_widgets(app: AppHandle) {
    let ticket = LIVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    // 1. Погода + Телефон (единоразово при открытии, затем превью подтягиваются по мере готовности).
    let app_async = app.clone();
    tauri::async_runtime::spawn(async move {
        let (has_weather, has_phone) = {
            let full = load_window_prefs(&app_async);
            (full.features.on("weather"), full.features.on("phone"))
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
            let live = phone_companion::phone_companion_status(app_async.clone()).await.ok();
            let media = phone_companion::phone_companion_media(app_async.clone(), Some(24))
                .await
                .unwrap_or_default();
            let ids: Vec<String> = media.iter().take(18).map(|m| m.id.clone()).collect();
            push_phone_snapshot(info, live, media);

            // Грузим только те миниатюры, которых ещё нет в кеше UI.
            for id in ids {
                if LIVE_GEN.load(Ordering::SeqCst) != ticket {
                    break;
                }
                if let Ok(url) =
                    phone_companion::phone_companion_thumb(app_async.clone(), id.clone(), Some(240))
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

fn tick_on_ui(_now: Instant) -> bool {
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
        let dt = st.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        st.last_tick = Instant::now();
        let mut dirty = false;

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
                    gpu.trim_gpu();
                    Ok(())
                });
                hide_hwnd = Some(st.hwnd);
            }
        }
        if dirty && hide_hwnd.is_none() {
            st.render();
        }
        st.opening || st.closing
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

fn now_date_clock() -> ((i32, u32, u32), String) {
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
                    last_tick: Instant::now(),
                    catalog: empty_cat,
                    search: String::new(),
                    sub_recommended: false,
                    all_view: full.start_menu.all_view.clone(),
                    view_menu_open: false,
                    open_folder: None,
                    open_category: None,
                    footer_popup: FooterPopup::None,
                    confirm_power: None,
                    ctx_menu: None,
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
            st.view_menu_open = false;
            st.open_folder = None;
            st.open_category = None;
            st.footer_popup = FooterPopup::None;
            st.confirm_power = None;
            st.ctx_menu = None;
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
            st.visible = true;
            st.opening = true;
            st.closing = false;
            st.anim = 0.25;
            st.last_tick = Instant::now();
            st.render_with(gpu);
            Some(st.hwnd)
        });
        Ok(hwnd)
    })
    .ok()
    .flatten();

    if let Some(hwnd) = hwnd_opt {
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
        runtime::request_animation();
    }
}

impl StartWindow {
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
        let view = StartView {
            main_card: self.main_card,
            sidebars: &self.sidebars,
            prefs: &self.prefs,
            palette: self.palette,
            anim: eased,
            slide_dy,
            catalog: &self.catalog,
            search: &self.search,
            sub_recommended: self.sub_recommended,
            all_view: &self.all_view,
            view_menu_open: self.view_menu_open,
            open_folder: self.open_folder.as_deref(),
            open_category: self.open_category.as_deref(),
            footer_popup: self.footer_popup,
            confirm_power: self.confirm_power,
            ctx_menu: self.ctx_menu.as_ref(),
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
            let changed = self.ctx_menu.take().is_some()
                || self.footer_popup != FooterPopup::None
                || self.view_menu_open;
            self.footer_popup = FooterPopup::None;
            self.confirm_power = None;
            self.view_menu_open = false;
            if changed {
                self.render();
            }
            return WinAction::None;
        };

        if !matches!(hit, StartHit::PowerAction(_)) {
            self.confirm_power = None;
        }
        if !matches!(hit, StartHit::SetAllView(_) | StartHit::ToggleViewMenu) {
            self.view_menu_open = false;
        }

        match hit {
            StartHit::SearchBox => WinAction::None,
            StartHit::ClearSearch => {
                self.search.clear();
                self.selected_idx = 0;
                self.scroll_y = 0.0;
                self.render();
                WinAction::None
            }
            StartHit::OpenRecommended => {
                self.sub_recommended = true;
                self.scroll_y = 0.0;
                self.ctx_menu = None;
                self.render();
                WinAction::None
            }
            StartHit::BackToMain => {
                self.sub_recommended = false;
                self.scroll_y = 0.0;
                self.render();
                WinAction::None
            }
            StartHit::ToggleViewMenu => {
                self.view_menu_open = !self.view_menu_open;
                self.render();
                WinAction::None
            }
            StartHit::SetAllView(mode) => {
                self.all_view = mode.to_string();
                self.view_menu_open = false;
                self.scroll_y = 0.0;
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
                self.open_folder = Some(fid);
                self.open_category = None;
                self.ctx_menu = None;
                self.render();
                WinAction::None
            }
            StartHit::CloseFolder => {
                self.open_folder = None;
                self.render();
                WinAction::None
            }
            StartHit::OpenCategory(cid) => {
                self.open_category = Some(cid);
                self.open_folder = None;
                self.ctx_menu = None;
                self.render();
                WinAction::None
            }
            StartHit::CloseCategory => {
                self.open_category = None;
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
                self.footer_popup = if self.footer_popup == FooterPopup::Account {
                    FooterPopup::None
                } else {
                    FooterPopup::Account
                };
                self.ctx_menu = None;
                self.render();
                WinAction::None
            }
            StartHit::PowerToggle => {
                self.footer_popup = if self.footer_popup == FooterPopup::Power {
                    FooterPopup::None
                } else {
                    FooterPopup::Power
                };
                self.ctx_menu = None;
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
                self.footer_popup = FooterPopup::None;
                self.confirm_power = None;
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
                self.ctx_menu = None;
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
                self.ctx_menu = None;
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
                self.ctx_menu = None;
                let mut next_pins = self.catalog.pins.clone();
                let was_pinned = is_pinned(&next_pins, &id);
                if was_pinned {
                    remove_pin(&mut next_pins, &id);
                } else {
                    next_pins.push(StartMenuPin::App { app_id: id });
                }
                self.catalog.pins = next_pins.clone();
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
            StartHit::SensorRow(_) => open_main_mode_action(&self.app, "sensors"),
            StartHit::PhoneHeader => open_main_mode_action(&self.app, "phone"),
            StartHit::WeatherCard => open_main_mode_action(&self.app, "weather"),
            StartHit::PhoneFilter(f) => {
                self.phone.filter = f;
                self.render();
                WinAction::None
            }
            StartHit::PhoneMedia(id) => {
                let app = self.app.clone();
                self.phone.feedback = Some("Копирую фото…".into());
                self.render();
                WinAction::RunJob(Box::new(move || {
                    tauri::async_runtime::spawn(async move {
                        let msg = match phone_companion::phone_companion_copy_photo(app, id).await {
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
        if let Some(StartHit::LaunchApp(id)) = self.hit_at(x, y) {
            if let Some(app) = self.catalog.apps.iter().find(|a| a.id == id) {
                self.ctx_menu = Some(CtxMenu {
                    x,
                    y,
                    app_id: id.clone(),
                    pinned: is_pinned(&self.catalog.pins, &id),
                    can_admin: app.can_run_as_admin,
                    can_location: app.can_open_location,
                });
                self.footer_popup = FooterPopup::None;
                self.view_menu_open = false;
                self.render();
                return;
            }
        }
        if self.ctx_menu.take().is_some() {
            self.render();
        }
    }

    fn on_key_down(&mut self, vk: u32) -> WinAction {
        if vk == VK_ESCAPE.0 as u32 {
            if self.ctx_menu.take().is_some()
                || self.open_folder.take().is_some()
                || self.open_category.take().is_some()
                || self.footer_popup != FooterPopup::None
                || self.view_menu_open
            {
                self.footer_popup = FooterPopup::None;
                self.confirm_power = None;
                self.view_menu_open = false;
                self.render();
                return WinAction::None;
            }
            if self.sub_recommended {
                self.sub_recommended = false;
                self.scroll_y = 0.0;
                self.render();
                return WinAction::None;
            }
            if !self.search.is_empty() {
                self.search.clear();
                self.selected_idx = 0;
                self.scroll_y = 0.0;
                self.render();
                return WinAction::None;
            }
            return WinAction::CloseMenu(self.app.clone());
        }
        if vk == VK_BACK.0 as u32 {
            if !self.search.is_empty() {
                self.search.pop();
                self.selected_idx = 0;
                self.scroll_y = 0.0;
                self.render();
            }
            return WinAction::None;
        }
        if !self.search.trim().is_empty() {
            let list = filtered_apps(&self.catalog.apps, &self.search);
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

fn force_focus(hwnd: HWND) {
    unsafe {
        let current_thread = GetCurrentThreadId();
        let fg = GetForegroundWindow();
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
        if attached {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }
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
                        if st.max_scroll > 0.0 {
                            let next = (st.scroll_y - delta * 0.45).clamp(0.0, st.max_scroll);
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
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if !ch.is_control() {
                    STATE.with(|slot| {
                        if let Ok(mut guard) = slot.try_borrow_mut() {
                            if let Some(st) = guard.as_mut() {
                                if st.search.len() < 64 {
                                    st.search.push(ch);
                                    st.selected_idx = 0;
                                    st.scroll_y = 0.0;
                                    st.open_folder = None;
                                    st.open_category = None;
                                    st.ctx_menu = None;
                                    st.footer_popup = FooterPopup::None;
                                    st.view_menu_open = false;
                                    st.render();
                                }
                            }
                        }
                    });
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
