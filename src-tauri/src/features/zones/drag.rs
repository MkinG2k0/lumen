use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use fontdue::{Font, FontSettings};
use tauri::{AppHandle, Manager};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GetClassNameW,
    GetCursorPos, GetMessageW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, KillTimer, PeekMessageW, PostThreadMessageW, RegisterClassExW,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND,
    EVENT_SYSTEM_MOVESIZESTART, HWND_TOPMOST, MSG, OBJID_WINDOW, PM_NOREMOVE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_QUIT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::layout::{compute_zone_rects, zone_at_point, RectI};
use super::{NewWindowCheck, PlaceNewResult, VerifyNewResult};
use crate::core::state::{guard, AppState};

const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const DWM_CLOAKED_APP: u32 = 0x0000_0001;

const TIMER_ID: usize = 1;
const NEW_WIN_TIMER_ID: usize = 2;
const TICK_MS: u32 = 16;
const NEW_WIN_TICK_MS: u32 = 40;
const NEW_WIN_INITIAL_DELAY: Duration = Duration::from_millis(80);
const NEW_WIN_FAST_DELAY: Duration = Duration::from_millis(50);
const NEW_WIN_RETRY_STEP: Duration = Duration::from_millis(80);
const NEW_WIN_WAIT_LIMIT: Duration = Duration::from_millis(2000);
const NEW_WIN_VERIFY_DELAY_1: Duration = Duration::from_millis(180);
const NEW_WIN_VERIFY_DELAY_2: Duration = Duration::from_millis(320);
const LBUTTON_TIMEOUT: Duration = Duration::from_millis(250);

static STARTED: AtomicBool = AtomicBool::new(false);
static DRAG_TID: AtomicU32 = AtomicU32::new(0);
static LIFECYCLE: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static CANCELLED_NEW: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();

fn cancelled_new_set() -> &'static Mutex<HashSet<isize>> {
    CANCELLED_NEW.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn cancel_pending_new(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    cancelled_new_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(hwnd.0 as isize);
}

#[derive(Debug, Clone)]
struct PendingNewWindow {
    hwnd: isize,
    pid: u32,
    first_seen: Instant,
    next_check: Instant,
    placed: Option<(usize, RectI, Option<RectI>)>,
    verify_left: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CandidateEvent {
    Show,
    Uncloaked,
    Foreground,
}

fn is_seen_pid(seen: &HashMap<isize, u32>, raw: isize, pid: u32) -> bool {
    pid != 0 && seen.get(&raw).copied() == Some(pid)
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RenderKey {
    work: RectI,
    zones: Vec<RectI>,
    hovered: Option<usize>,
    theme: String,
}

#[derive(Debug)]
struct DragSession {
    hwnd: isize,
    started_zoomed: bool,
    prev_w: i32,
    prev_h: i32,
    is_resize: bool,
    lbutton_up_since: Option<Instant>,
    last_render: Option<RenderKey>,
    active_target: Option<(usize, RectI)>,
    prev_hovered: Option<usize>,
    was_at_screen_edge: bool,
    overlay_shown: bool,
}

impl DragSession {
    fn new(hwnd: isize, started_zoomed: bool, w: i32, h: i32) -> Self {
        Self {
            hwnd,
            started_zoomed,
            prev_w: w,
            prev_h: h,
            is_resize: false,
            lbutton_up_since: None,
            last_render: None,
            active_target: None,
            prev_hovered: None,
            was_at_screen_edge: false,
            overlay_shown: false,
        }
    }

    fn check_resize(&mut self, cur_w: i32, cur_h: i32, cur_zoomed: bool) -> bool {
        if self.is_resize {
            return true;
        }
        if self.started_zoomed && !cur_zoomed {
            self.started_zoomed = false;
            self.prev_w = cur_w;
            self.prev_h = cur_h;
            return false;
        }
        if (cur_w - self.prev_w).abs() > 2 || (cur_h - self.prev_h).abs() > 2 {
            self.is_resize = true;
        }
        self.is_resize
    }

    fn clear_target(&mut self) {
        self.active_target = None;
        self.prev_hovered = None;
        self.was_at_screen_edge = false;
        self.last_render = None;
    }

    fn note_lbutton(&mut self, down: bool, now: Instant) -> bool {
        if down {
            self.lbutton_up_since = None;
            return false;
        }
        let since = *self.lbutton_up_since.get_or_insert(now);
        now.saturating_duration_since(since) >= LBUTTON_TIMEOUT
    }
}

struct DragEngine {
    app: AppHandle,
    overlay_hwnd: HWND,
    session: Option<DragSession>,
    pixels: Vec<u8>,
    seen_hwnds: HashMap<isize, u32>,
    pending_new: Vec<PendingNewWindow>,
    new_win_timer_on: bool,
}

thread_local! {
    static ENGINE: RefCell<Option<DragEngine>> = const { RefCell::new(None) };
}

pub fn spawn(app: AppHandle) {
    let mut slot = LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|handle| !handle.is_finished()) && STARTED.load(Ordering::SeqCst)
    {
        return;
    }
    if let Some(old) = slot.take() {
        let _ = old.join();
    }
    STARTED.store(true, Ordering::SeqCst);
    let (ready_tx, ready_rx) = mpsc::channel();
    let Ok(handle) = thread::Builder::new()
        .name("lumen-zones-drag".into())
        .spawn(move || pump(app, ready_tx))
    else {
        STARTED.store(false, Ordering::SeqCst);
        return;
    };
    *slot = Some(handle);
    match ready_rx.recv_timeout(Duration::from_secs(2)) {
        Ok(tid) if tid != 0 => DRAG_TID.store(tid, Ordering::Release),
        _ => STARTED.store(false, Ordering::SeqCst),
    }
}

pub fn shutdown() {
    let mut slot = LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
    let tid = DRAG_TID.swap(0, Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    if let Some(handle) = slot.take() {
        let _ = handle.join();
    }
    STARTED.store(false, Ordering::SeqCst);
}

pub fn sync(app: AppHandle, active: bool) {
    if active {
        spawn(app);
    } else {
        shutdown();
    }
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_overlay_window() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class_name = w!("LumenZonesOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class_name,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        )
        .ok()?;
        let _ = ShowWindow(hwnd, SW_HIDE);
        Some(hwnd)
    }
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe extern "system" fn seed_existing_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let seen = unsafe { &mut *(lparam.0 as *mut HashMap<isize, u32>) };
    if !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return BOOL(1);
    }
    let Some(pid) = window_pid(hwnd) else {
        return BOOL(1);
    };
    let cloaked = super::dwm_cloaked_flags(hwnd);
    if (cloaked & DWM_CLOAKED_APP) != 0 {
        return BOOL(1);
    }
    if cloaked != 0 && window_class_name(hwnd) == "ApplicationFrameWindow" {
        return BOOL(1);
    }
    if !unsafe { IsIconic(hwnd).as_bool() } {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w < 260 || h < 180 {
                return BOOL(1);
            }
        }
    }
    seen.insert(hwnd.0 as isize, pid);
    BOOL(1)
}

fn pump(app: AppHandle, ready_tx: mpsc::Sender<u32>) {
    let tid = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let Some(overlay_hwnd) = create_overlay_window() else {
        let _ = ready_tx.send(0);
        return;
    };

    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    let hook_movesize = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_MOVESIZESTART,
            EVENT_SYSTEM_MOVESIZEEND,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        )
    };
    let hook_fg = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        )
    };
    let hook_destroy_show = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_SHOW,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        )
    };
    let hook_uncloaked = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_UNCLOAKED,
            EVENT_OBJECT_UNCLOAKED,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        )
    };

    let mut seen_hwnds = HashMap::new();
    unsafe {
        let _ = EnumWindows(
            Some(seed_existing_window),
            LPARAM(&mut seen_hwnds as *mut HashMap<isize, u32> as isize),
        );
    }

    ENGINE.with(|cell| {
        *cell.borrow_mut() = Some(DragEngine {
            app,
            overlay_hwnd,
            session: None,
            pixels: Vec::new(),
            seen_hwnds,
            pending_new: Vec::new(),
            new_win_timer_on: false,
        });
    });

    let _ = ready_tx.send(tid);

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER && msg.hwnd == overlay_hwnd {
                if msg.wParam.0 == TIMER_ID {
                    on_timer_tick();
                    continue;
                }
                if msg.wParam.0 == NEW_WIN_TIMER_ID {
                    on_new_window_tick();
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = KillTimer(Some(overlay_hwnd), TIMER_ID);
        let _ = KillTimer(Some(overlay_hwnd), NEW_WIN_TIMER_ID);
        for hook in [hook_movesize, hook_fg, hook_destroy_show, hook_uncloaked] {
            if !hook.0.is_null() {
                let _ = UnhookWinEvent(hook);
            }
        }
        let _ = DestroyWindow(overlay_hwnd);
    }

    ENGINE.with(|cell| {
        *cell.borrow_mut() = None;
    });
    let _ = DRAG_TID.compare_exchange(tid, 0, Ordering::Release, Ordering::Relaxed);
    STARTED.store(false, Ordering::SeqCst);
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    match event {
        EVENT_SYSTEM_MOVESIZESTART => on_movesize_start(hwnd),
        EVENT_SYSTEM_MOVESIZEEND => on_movesize_end(hwnd),
        EVENT_OBJECT_DESTROY => on_object_destroy(hwnd),
        EVENT_OBJECT_SHOW => on_window_candidate(hwnd, CandidateEvent::Show),
        EVENT_OBJECT_UNCLOAKED => on_window_candidate(hwnd, CandidateEvent::Uncloaked),
        EVENT_SYSTEM_FOREGROUND => on_window_candidate(hwnd, CandidateEvent::Foreground),
        _ => {}
    }
}

fn new_windows_enabled(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    let prefs = guard(&state.prefs);
    super::is_active(&prefs) && prefs.zones.snap_new_windows
}

fn on_object_destroy(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return;
        };
        engine.seen_hwnds.remove(&raw);
        engine.pending_new.retain(|entry| entry.hwnd != raw);
        if engine.pending_new.is_empty() && engine.new_win_timer_on {
            unsafe {
                let _ = KillTimer(Some(engine.overlay_hwnd), NEW_WIN_TIMER_ID);
            }
            engine.new_win_timer_on = false;
        }
    });
}

fn on_window_candidate(hwnd: HWND, kind: CandidateEvent) {
    let Some(pid) = window_pid(hwnd) else {
        return;
    };
    if pid == std::process::id() || !super::is_candidate_new_window(hwnd) {
        return;
    }
    let raw = hwnd.0 as isize;
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return;
        };
        if is_seen_pid(&engine.seen_hwnds, raw, pid) {
            return;
        }
        if !new_windows_enabled(&engine.app) {
            if super::classify_new_window(hwnd) == NewWindowCheck::Eligible {
                engine.seen_hwnds.insert(raw, pid);
            }
            return;
        }
        let now = Instant::now();
        if let Some(existing) = engine.pending_new.iter_mut().find(|e| e.hwnd == raw) {
            if existing.pid == pid
                && existing.placed.is_none()
                && matches!(kind, CandidateEvent::Uncloaked | CandidateEvent::Foreground)
            {
                let soon = now + NEW_WIN_FAST_DELAY;
                if soon < existing.next_check {
                    existing.next_check = soon;
                }
            }
            return;
        }
        let delay = match kind {
            CandidateEvent::Show => NEW_WIN_INITIAL_DELAY,
            CandidateEvent::Uncloaked | CandidateEvent::Foreground => NEW_WIN_FAST_DELAY,
        };
        engine.pending_new.push(PendingNewWindow {
            hwnd: raw,
            pid,
            first_seen: now,
            next_check: now + delay,
            placed: None,
            verify_left: 0,
        });
        if !engine.new_win_timer_on {
            unsafe {
                let _ = SetTimer(Some(engine.overlay_hwnd), NEW_WIN_TIMER_ID, NEW_WIN_TICK_MS, None);
            }
            engine.new_win_timer_on = true;
        }
    });
}

fn on_new_window_tick() {
    let cancelled: HashSet<isize> = {
        let mut set = cancelled_new_set()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *set)
    };

    let (app, is_dragging, due): (Option<AppHandle>, bool, Vec<PendingNewWindow>) =
        ENGINE.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(engine) = borrow.as_mut() else {
                return (None, false, Vec::new());
            };
            for &raw in &cancelled {
                engine.pending_new.retain(|entry| entry.hwnd != raw);
                if let Some(pid) = window_pid(HWND(raw as *mut _)) {
                    engine.seen_hwnds.insert(raw, pid);
                }
            }

            let now = Instant::now();
            let mut due = Vec::new();
            let mut keep = Vec::new();
            for entry in engine.pending_new.drain(..) {
                if entry.next_check <= now {
                    due.push(entry);
                } else {
                    keep.push(entry);
                }
            }
            engine.pending_new = keep;

            if engine.seen_hwnds.len() > 256 {
                engine
                    .seen_hwnds
                    .retain(|&raw, &mut pid| window_pid(HWND(raw as *mut _)) == Some(pid));
            }

            (
                Some(engine.app.clone()),
                engine.session.is_some(),
                due,
            )
        });

    let Some(app) = app else {
        return;
    };

    let lbutton_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
    let mut mark_seen: Vec<(isize, u32)> = Vec::new();
    let mut requeue: Vec<PendingNewWindow> = Vec::new();
    let now = Instant::now();

    for mut entry in due {
        let hwnd = HWND(entry.hwnd as *mut _);
        if window_pid(hwnd) != Some(entry.pid) {
            continue;
        }
        if let Some((target_idx, target_rect, prev_vis)) = entry.placed {
            if is_dragging || lbutton_down {
                mark_seen.push((entry.hwnd, entry.pid));
                continue;
            }
            match super::verify_placed_new_window(&app, hwnd, target_idx, target_rect, prev_vis) {
                VerifyNewResult::Aligned => {
                    if entry.verify_left > 1 {
                        entry.verify_left -= 1;
                        entry.next_check = now + NEW_WIN_VERIFY_DELAY_2;
                        requeue.push(entry);
                    } else {
                        mark_seen.push((entry.hwnd, entry.pid));
                    }
                }
                VerifyNewResult::Reapplied(new_vis) => {
                    if entry.verify_left > 1 {
                        entry.placed = Some((target_idx, target_rect, new_vis));
                        entry.verify_left -= 1;
                        entry.next_check = now + NEW_WIN_VERIFY_DELAY_2;
                        requeue.push(entry);
                    } else {
                        mark_seen.push((entry.hwnd, entry.pid));
                    }
                }
                VerifyNewResult::Abort => {
                    mark_seen.push((entry.hwnd, entry.pid));
                }
            }
            continue;
        }

        if is_dragging || lbutton_down {
            if now.saturating_duration_since(entry.first_seen) < NEW_WIN_WAIT_LIMIT {
                entry.next_check = now + NEW_WIN_RETRY_STEP;
                requeue.push(entry);
            } else if unsafe { IsWindowVisible(hwnd).as_bool() }
                && super::dwm_cloaked_flags(hwnd) == 0
            {
                mark_seen.push((entry.hwnd, entry.pid));
            }
            continue;
        }

        match super::classify_new_window(hwnd) {
            NewWindowCheck::Reject => {
                mark_seen.push((entry.hwnd, entry.pid));
            }
            NewWindowCheck::WaitRetry => {
                if now.saturating_duration_since(entry.first_seen) < NEW_WIN_WAIT_LIMIT {
                    entry.next_check = now + NEW_WIN_RETRY_STEP;
                    requeue.push(entry);
                } else if unsafe { IsWindowVisible(hwnd).as_bool() }
                    && super::dwm_cloaked_flags(hwnd) == 0
                    && !unsafe { IsIconic(hwnd).as_bool() }
                {
                    mark_seen.push((entry.hwnd, entry.pid));
                }
            }
            NewWindowCheck::Eligible => match super::place_new_window_in_zone(&app, hwnd) {
                PlaceNewResult::Placed {
                    target_idx,
                    target_rect,
                    placed_vis,
                } => {
                    entry.placed = Some((target_idx, target_rect, placed_vis));
                    entry.verify_left = 2;
                    entry.next_check = now + NEW_WIN_VERIFY_DELAY_1;
                    requeue.push(entry);
                }
                PlaceNewResult::AlreadyAligned | PlaceNewResult::Skip | PlaceNewResult::Failed => {
                    mark_seen.push((entry.hwnd, entry.pid));
                }
            },
        }
    }

    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return;
        };
        for (raw, pid) in mark_seen {
            engine.seen_hwnds.insert(raw, pid);
        }
        for entry in requeue {
            if is_seen_pid(&engine.seen_hwnds, entry.hwnd, entry.pid) {
                continue;
            }
            if !engine.pending_new.iter().any(|e| e.hwnd == entry.hwnd) {
                engine.pending_new.push(entry);
            }
        }
        if engine.pending_new.is_empty() && engine.new_win_timer_on {
            unsafe {
                let _ = KillTimer(Some(engine.overlay_hwnd), NEW_WIN_TIMER_ID);
            }
            engine.new_win_timer_on = false;
        } else if !engine.pending_new.is_empty() && !engine.new_win_timer_on {
            unsafe {
                let _ = SetTimer(Some(engine.overlay_hwnd), NEW_WIN_TIMER_ID, NEW_WIN_TICK_MS, None);
            }
            engine.new_win_timer_on = true;
        }
    });
}

fn read_drag_prefs(app: &AppHandle) -> Option<(crate::core::models::ZonesPrefs, String)> {
    let state = app.try_state::<AppState>()?;
    let prefs = guard(&state.prefs);
    if !super::is_active(&prefs) || !prefs.zones.drag_shift {
        return None;
    }
    Some((prefs.zones.clone().clamped(), prefs.theme.clone()))
}

fn on_movesize_start(hwnd: HWND) {
    let mut rect = RECT::default();
    if unsafe { !GetWindowRect(hwnd, &mut rect).is_ok() } {
        return;
    }
    let started_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);

    let should_start = ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return false;
        };
        let raw = hwnd.0 as isize;
        engine.pending_new.retain(|entry| entry.hwnd != raw);
        if let Some(pid) = window_pid(hwnd) {
            engine.seen_hwnds.insert(raw, pid);
        }
        if read_drag_prefs(&engine.app).is_none() || !super::is_eligible_window(hwnd) {
            return false;
        }
        engine.session = Some(DragSession::new(raw, started_zoomed, w, h));
        unsafe {
            let _ = SetTimer(Some(engine.overlay_hwnd), TIMER_ID, TICK_MS, None);
        }
        true
    });

    if should_start {
        on_timer_tick();
    }
}

fn on_movesize_end(hwnd: HWND) {
    let (app_opt, target) = ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return (None, None);
        };
        let app = engine.app.clone();
        let Some(session) = engine.session.as_ref() else {
            return (Some(app), None);
        };
        if session.hwnd != hwnd.0 as isize {
            return (Some(app), None);
        }
        unsafe {
            let _ = KillTimer(Some(engine.overlay_hwnd), TIMER_ID);
            let _ = ShowWindow(engine.overlay_hwnd, SW_HIDE);
        }
        let session = engine.session.take().expect("session checked");
        let target = (!session.is_resize).then_some(session.active_target).flatten();
        (Some(app), target)
    });

    if let (Some(app), Some((target_idx, target_rect))) = (&app_opt, target) {
        let _ = super::snap_window_to_zone(app, hwnd, target_idx, target_rect);
    } else if super::seamless::is_tracked(hwnd) {
        let keep = unsafe { IsZoomed(hwnd).as_bool() }
            || app_opt
                .as_ref()
                .is_some_and(|app| super::is_window_in_any_zone(app, hwnd));
        if !keep {
            super::seamless::restore_window(hwnd);
        }
    }
}

fn hide_overlay_for(engine: &mut DragEngine) {
    if let Some(session) = engine.session.as_mut() {
        if session.overlay_shown {
            unsafe {
                let _ = ShowWindow(engine.overlay_hwnd, SW_HIDE);
            }
            session.overlay_shown = false;
        }
        session.clear_target();
    }
}

fn cancel_session(engine: &mut DragEngine) {
    hide_overlay_for(engine);
    unsafe {
        let _ = KillTimer(Some(engine.overlay_hwnd), TIMER_ID);
    }
    engine.session = None;
}

fn on_timer_tick() {
    ENGINE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(engine) = borrow.as_mut() else {
            return;
        };
        let Some(hwnd_raw) = engine.session.as_ref().map(|s| s.hwnd) else {
            unsafe {
                let _ = KillTimer(Some(engine.overlay_hwnd), TIMER_ID);
                let _ = ShowWindow(engine.overlay_hwnd, SW_HIDE);
            }
            return;
        };
        let hwnd = HWND(hwnd_raw as *mut _);
        if unsafe { !IsWindow(Some(hwnd)).as_bool() } {
            cancel_session(engine);
            return;
        }

        let lbutton_down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } < 0;
        let timed_out = engine
            .session
            .as_mut()
            .is_some_and(|s| s.note_lbutton(lbutton_down, Instant::now()));
        if timed_out {
            cancel_session(engine);
            return;
        }

        let mut rect = RECT::default();
        if unsafe { !GetWindowRect(hwnd, &mut rect).is_ok() } {
            cancel_session(engine);
            return;
        }
        let cur_w = (rect.right - rect.left).max(1);
        let cur_h = (rect.bottom - rect.top).max(1);
        let cur_zoomed = unsafe { IsZoomed(hwnd).as_bool() };

        let is_resize = engine
            .session
            .as_mut()
            .is_some_and(|s| s.check_resize(cur_w, cur_h, cur_zoomed));
        if is_resize {
            hide_overlay_for(engine);
            return;
        }

        let shift_down = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
        if !shift_down {
            hide_overlay_for(engine);
            return;
        }

        let Some((prefs, theme)) = read_drag_prefs(&engine.app) else {
            hide_overlay_for(engine);
            return;
        };

        let mut pt = POINT::default();
        if unsafe { !GetCursorPos(&mut pt).is_ok() } {
            return;
        }
        let Some(work) = super::monitor_work_area_at(pt.x, pt.y) else {
            hide_overlay_for(engine);
            return;
        };
        let zones = compute_zone_rects(
            work,
            &prefs.layout,
            &prefs.custom_zones,
            prefs.gap,
            prefs.outer_gap,
        );
        if zones.is_empty() {
            hide_overlay_for(engine);
            return;
        }
        let hovered = zone_at_point(&zones, pt.x, pt.y, prefs.gap.max(8));
        let at_edge = pt.x <= work.x + 2
            || pt.x >= work.right() - 3
            || pt.y <= work.y + 2
            || pt.y >= work.bottom() - 3;
        let key = RenderKey {
            work,
            zones: zones.clone(),
            hovered,
            theme: theme.clone(),
        };

        let (need_redraw, was_shown, prev_work, entered_zone_or_edge) = {
            let session = engine.session.as_mut().expect("session checked");
            let prev_hovered = session.prev_hovered;
            let was_at_edge = session.was_at_screen_edge;
            session.prev_hovered = hovered;
            session.was_at_screen_edge = at_edge;
            let entered = (hovered.is_some() && hovered != prev_hovered)
                || (at_edge && !was_at_edge);

            session.active_target = hovered.map(|idx| (idx, zones[idx]));
            let prev_work = session.last_render.as_ref().map(|r| r.work);
            let same = session.last_render.as_ref() == Some(&key);
            if !same || !session.overlay_shown {
                session.last_render = Some(key);
                (true, session.overlay_shown, prev_work, entered)
            } else {
                (false, session.overlay_shown, prev_work, entered)
            }
        };

        if entered_zone_or_edge {
            crate::features::devices::mouse_runtime::trigger_screen_zone_bound_haptic();
        }

        if !need_redraw {
            return;
        }

        render_overlay(&mut engine.pixels, work, &zones, hovered, &theme);
        if present_overlay(
            engine.overlay_hwnd,
            work,
            &engine.pixels,
            was_shown,
            prev_work != Some(work),
        ) {
            if let Some(session) = engine.session.as_mut() {
                session.overlay_shown = true;
            }
        }
    });
}

fn present_overlay(
    overlay: HWND,
    work: RectI,
    pixels: &[u8],
    was_shown: bool,
    moved_monitor: bool,
) -> bool {
    if work.w <= 0 || work.h <= 0 || pixels.len() < (work.w * work.h * 4) as usize {
        return false;
    }
    unsafe {
        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: work.w,
                biHeight: -work.h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(hdc_mem), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(bitmap) = bitmap else {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return false;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, (work.w * work.h * 4) as usize);
        }
        let old = SelectObject(hdc_mem, bitmap.into());
        let win_size = SIZE {
            cx: work.w,
            cy: work.h,
        };
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: work.x,
            y: work.y,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let updated = UpdateLayeredWindow(
            overlay,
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
            return false;
        }
        if !was_shown {
            let _ = SetWindowPos(
                overlay,
                Some(HWND_TOPMOST),
                work.x,
                work.y,
                work.w,
                work.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else if moved_monitor {
            let _ = SetWindowPos(
                overlay,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        true
    }
}

fn theme_accent(theme: &str) -> (u8, u8, u8) {
    match theme {
        "midnight" => (168, 192, 255),
        "ember" => (232, 196, 160),
        "moss" => (134, 217, 168),
        "plum" => (196, 181, 253),
        "liquid-glass" => (125, 211, 252),
        "apple-widgets" => (48, 209, 88),
        "windows" => (96, 205, 255),
        "chalk" => (109, 138, 104),
        _ => (255, 255, 255),
    }
}

fn ui_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"))
            .ok()?;
        Font::from_bytes(bytes, FontSettings::default()).ok()
    })
    .as_ref()
}

#[inline]
fn premultiply(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let aa = u16::from(a);
    let pb = ((u16::from(b) * aa + 127) / 255) as u8;
    let pg = ((u16::from(g) * aa + 127) / 255) as u8;
    let pr = ((u16::from(r) * aa + 127) / 255) as u8;
    [pb, pg, pr, a]
}

#[inline]
fn blend_pixel(buf: &mut [u8], width: usize, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || a == 0 {
        return;
    }
    let idx = (y as usize * width + x as usize) * 4;
    if idx + 3 >= buf.len() {
        return;
    }
    let src = premultiply(r, g, b, a);
    if a == 255 || buf[idx + 3] == 0 {
        buf[idx..idx + 4].copy_from_slice(&src);
        return;
    }
    let inv = 255 - u16::from(a);
    buf[idx] = src[0].saturating_add(((u16::from(buf[idx]) * inv + 127) / 255) as u8);
    buf[idx + 1] = src[1].saturating_add(((u16::from(buf[idx + 1]) * inv + 127) / 255) as u8);
    buf[idx + 2] = src[2].saturating_add(((u16::from(buf[idx + 2]) * inv + 127) / 255) as u8);
    buf[idx + 3] = a.saturating_add(((u16::from(buf[idx + 3]) * inv + 127) / 255) as u8);
}

#[inline]
fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - (half_w - radius);
    let qy = py.abs() - (half_h - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
}

#[allow(clippy::too_many_arguments)]
fn draw_zone_card(
    buf: &mut [u8],
    buf_w: i32,
    buf_h: i32,
    rect: RectI,
    fill: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
    border_px: f32,
) {
    let inset = if rect.w > 24 && rect.h > 24 { 4 } else { 0 };
    let x0 = (rect.x + inset).clamp(0, buf_w);
    let y0 = (rect.y + inset).clamp(0, buf_h);
    let x1 = (rect.x + rect.w - inset).clamp(0, buf_w);
    let y1 = (rect.y + rect.h - inset).clamp(0, buf_h);
    let cw = x1 - x0;
    let ch = y1 - y0;
    if cw <= 2 || ch <= 2 {
        return;
    }

    let radius = 12.0f32.min((cw.min(ch) as f32) * 0.25);
    let half_w = cw as f32 * 0.5;
    let half_h = ch as f32 * 0.5;
    let cx = x0 as f32 + half_w;
    let cy = y0 as f32 + half_h;

    let corner_rows = (radius.ceil() as i32 + 2).min(ch / 2);
    let b_int = (border_px.ceil() as i32).min(cw / 2);
    let fill_px = premultiply(fill.0, fill.1, fill.2, fill.3);
    let border_px_color = premultiply(border.0, border.1, border.2, border.3);
    let stride = buf_w as usize;

    for y in y0..y1 {
        let in_middle = y >= y0 + corner_rows && y < y1 - corner_rows;
        if in_middle {
            let row_start = (y as usize * stride + x0 as usize) * 4;
            for dx in 0..b_int {
                let off = row_start + (dx as usize) * 4;
                buf[off..off + 4].copy_from_slice(&border_px_color);
            }
            for dx in b_int..(cw - b_int) {
                let off = row_start + (dx as usize) * 4;
                buf[off..off + 4].copy_from_slice(&fill_px);
            }
            for dx in (cw - b_int)..cw {
                let off = row_start + (dx as usize) * 4;
                buf[off..off + 4].copy_from_slice(&border_px_color);
            }
            continue;
        }

        let py = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let px = x as f32 + 0.5 - cx;
            let d = rounded_box_sdf(px, py, half_w, half_h, radius);
            if d > 0.5 {
                continue;
            }
            let edge_cov = (0.5 - d).clamp(0.0, 1.0);
            let inner_t = ((d + border_px + 0.5).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let r = lerp_u8(fill.0, border.0, inner_t);
            let g = lerp_u8(fill.1, border.1, inner_t);
            let b = lerp_u8(fill.2, border.2, inner_t);
            let a = (f32::from(lerp_u8(fill.3, border.3, inner_t)) * edge_cov).round() as u8;
            blend_pixel(buf, stride, x, y, r, g, b, a);
        }
    }
}

fn draw_zone_badge(
    buf: &mut [u8],
    buf_w: i32,
    buf_h: i32,
    rect: RectI,
    index: usize,
    active: bool,
    accent: (u8, u8, u8),
) {
    let badge_r = if rect.w >= 110 && rect.h >= 90 {
        22.0f32
    } else if rect.w >= 64 && rect.h >= 64 {
        16.0f32
    } else {
        return;
    };
    let cx = rect.x + rect.w / 2;
    let cy = rect.y + rect.h / 2;
    let rad_i = badge_r.ceil() as i32 + 1;
    let x0 = (cx - rad_i).max(0);
    let y0 = (cy - rad_i).max(0);
    let x1 = (cx + rad_i).min(buf_w - 1);
    let y1 = (cy + rad_i).min(buf_h - 1);
    let stride = buf_w as usize;

    let (bg_r, bg_g, bg_b, bg_a) = if active {
        (accent.0, accent.1, accent.2, 238)
    } else {
        (14, 16, 22, 188)
    };
    let (bd_r, bd_g, bd_b, bd_a) = if active {
        (255, 255, 255, 195)
    } else {
        (255, 255, 255, 62)
    };

    for y in y0..=y1 {
        let dy = y as f32 - cy as f32;
        for x in x0..=x1 {
            let dx = x as f32 - cx as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            let d = dist - badge_r;
            if d > 0.5 {
                continue;
            }
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let border_t = (d + 1.5).clamp(0.0, 1.0);
            let r = lerp_u8(bg_r, bd_r, border_t);
            let g = lerp_u8(bg_g, bd_g, border_t);
            let b = lerp_u8(bg_b, bd_b, border_t);
            let a = (f32::from(lerp_u8(bg_a, bd_a, border_t)) * cov).round() as u8;
            blend_pixel(buf, stride, x, y, r, g, b, a);
        }
    }

    let label = (index + 1).to_string();
    let Some(font) = ui_font() else {
        return;
    };
    let font_px = if badge_r >= 20.0 { 20.0 } else { 15.0 };
    let glyphs: Vec<_> = label
        .chars()
        .map(|ch| font.rasterize(ch, font_px))
        .collect();
    let total_w: i32 = glyphs
        .iter()
        .map(|(m, _)| m.advance_width.round() as i32)
        .sum();
    let max_h = glyphs
        .iter()
        .map(|(m, _)| m.height as i32)
        .max()
        .unwrap_or(0);
    let mut pen_x = cx - total_w / 2;
    let base_y = cy + max_h / 2;
    let (fg_r, fg_g, fg_b) = if active {
        (16, 18, 24)
    } else {
        (242, 245, 250)
    };

    for (metrics, cov) in glyphs {
        let gx0 = pen_x + metrics.xmin;
        let gy0 = base_y - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            let py = gy0 + row as i32;
            if py < 0 || py >= buf_h {
                continue;
            }
            for col in 0..metrics.width {
                let px = gx0 + col as i32;
                if px < 0 || px >= buf_w {
                    continue;
                }
                let a = cov[row * metrics.width + col];
                if a > 0 {
                    blend_pixel(buf, stride, px, py, fg_r, fg_g, fg_b, a);
                }
            }
        }
        pen_x += metrics.advance_width.round() as i32;
    }
}

pub fn render_overlay(
    pixels: &mut Vec<u8>,
    work: RectI,
    zones: &[RectI],
    hovered: Option<usize>,
    theme: &str,
) {
    if work.w <= 0 || work.h <= 0 {
        pixels.clear();
        return;
    }
    let byte_len = (work.w as usize) * (work.h as usize) * 4;
    pixels.resize(byte_len, 0);
    pixels.fill(0);

    let accent = theme_accent(theme);
    for (idx, zone) in zones.iter().enumerate() {
        let local = RectI {
            x: zone.x - work.x,
            y: zone.y - work.y,
            w: zone.w,
            h: zone.h,
        };
        let is_active = hovered == Some(idx);
        if is_active {
            let fill = (
                lerp_u8(20, accent.0, 0.34),
                lerp_u8(24, accent.1, 0.34),
                lerp_u8(32, accent.2, 0.34),
                156,
            );
            let border = (accent.0, accent.1, accent.2, 238);
            draw_zone_card(pixels, work.w, work.h, local, fill, border, 3.0);
        } else {
            let fill = (16, 18, 24, 118);
            let border = (255, 255, 255, 76);
            draw_zone_card(pixels, work.w, work.h, local, fill, border, 2.0);
        }
        draw_zone_badge(pixels, work.w, work.h, local, idx, is_active, accent);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use super::{is_seen_pid, render_overlay, DragSession};
    use crate::features::zones::layout::{compute_zone_rects, RectI};

    #[test]
    fn seen_pid_detects_recycled_hwnd_for_different_process() {
        let mut seen = HashMap::new();
        seen.insert(0x1234, 500);
        assert!(is_seen_pid(&seen, 0x1234, 500));
        assert!(!is_seen_pid(&seen, 0x1234, 999));
        assert!(!is_seen_pid(&seen, 0x1234, 0));
    }

    #[test]
    fn drag_session_distinguishes_move_from_resize_and_restores_from_maximized() {
        let mut move_session = DragSession::new(100, false, 800, 600);
        assert!(!move_session.check_resize(800, 600, false));
        assert!(!move_session.check_resize(802, 599, false));
        assert!(move_session.check_resize(840, 600, false));

        // Maximized window un-maximizing on drag start is a move, not a resize.
        let mut zoomed = DragSession::new(200, true, 1920, 1040);
        assert!(!zoomed.check_resize(1100, 720, false));
        assert!(!zoomed.check_resize(1100, 720, false));
        assert!(zoomed.check_resize(1150, 720, false));
    }

    #[test]
    fn drag_session_times_out_when_lbutton_released_without_movesizeend() {
        let mut s = DragSession::new(1, false, 500, 400);
        let t0 = Instant::now();
        assert!(!s.note_lbutton(true, t0));
        assert!(!s.note_lbutton(false, t0));
        assert!(!s.note_lbutton(false, t0 + Duration::from_millis(100)));
        assert!(s.note_lbutton(false, t0 + Duration::from_millis(260)));
        assert!(!s.note_lbutton(true, t0 + Duration::from_millis(270)));
    }

    #[test]
    fn render_overlay_paints_premultiplied_zone_cards_and_keeps_outer_margin_clear() {
        let work = RectI {
            x: 100,
            y: 50,
            w: 400,
            h: 240,
        };
        let zones = compute_zone_rects(work, "columns-2", &[], 8, 20);
        let mut pixels = Vec::new();
        render_overlay(&mut pixels, work, &zones, Some(1), "midnight");
        assert_eq!(pixels.len(), (work.w * work.h * 4) as usize);

        // Top-left corner inside 20px outer margin must stay completely transparent.
        assert_eq!(pixels[3], 0);

        // Center of zone 0 (inactive) has translucent alpha.
        let z0_x = (zones[0].x - work.x + zones[0].w / 4) as usize;
        let z0_y = (zones[0].y - work.y + zones[0].h / 4) as usize;
        let off0 = (z0_y * work.w as usize + z0_x) * 4;
        assert!(pixels[off0 + 3] > 80);

        // Center of zone 1 (active/hovered) is brighter and accent-tinted.
        let z1_x = (zones[1].x - work.x + zones[1].w / 4) as usize;
        let z1_y = (zones[1].y - work.y + zones[1].h / 4) as usize;
        let off1 = (z1_y * work.w as usize + z1_x) * 4;
        assert!(pixels[off1 + 3] > pixels[off0 + 3]);
    }
}
