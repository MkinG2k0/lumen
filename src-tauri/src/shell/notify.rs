use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State};

use crate::core::models::{NotificationPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window::{
    hide_popup_window, place_overlay, show_overlay_window, webview_power, write_prefs,
};

pub const NOTICE_WINDOW_LABEL: &str = "notice";
pub const NOTICE_EVENT: &str = "notice-show";
pub const NOTICE_STACK_EVENT: &str = "notice-stack";

pub const NOTICE_W: f64 = 344.0;
pub const NOTICE_H: f64 = 84.0;
pub const NOTICE_COMPACT_W: f64 = 308.0;
pub const NOTICE_COMPACT_H: f64 = 68.0;

pub const MAX_STACK_ITEMS: usize = 5;
pub const COLLAPSED_VISIBLE: usize = 3;
const STACK_PADDING: f64 = 16.0;
const CARD_H: f64 = 68.0;
const CARD_COMPACT_H: f64 = 52.0;
const COLLAPSED_PEEK: f64 = 11.0;
const COLLAPSED_COMPACT_PEEK: f64 = 9.0;
const EXPANDED_GAP: f64 = 8.0;
const EXPANDED_COMPACT_GAP: f64 = 6.0;
const COLLAPSE_SHRINK_DELAY_MS: u64 = 240;

static NOTICE_SEQ: AtomicU64 = AtomicU64::new(0);
static NOTICE_HOVERED: AtomicBool = AtomicBool::new(false);
static TICKER_RUNNING: AtomicBool = AtomicBool::new(false);
static COLLAPSE_GEN: AtomicU64 = AtomicU64::new(0);
static NOTICE_IDLE_GEN: AtomicU64 = AtomicU64::new(0);
static NOTICE_OPEN_GEN: AtomicU64 = AtomicU64::new(0);
static NOTICE_WANT_SHOW: AtomicBool = AtomicBool::new(false);
static NOTICE_LOADED: AtomicBool = AtomicBool::new(false);

const NOTICE_IDLE_SLEEP: Duration = Duration::from_secs(5);

fn ensure_notice_window(app: &AppHandle) -> Option<(tauri::WebviewWindow, bool)> {
    if let Some(existing) = app.get_webview_window(NOTICE_WINDOW_LABEL) {
        return Some((existing, false));
    }
    NOTICE_LOADED.store(false, Ordering::SeqCst);
    let built = tauri::WebviewWindowBuilder::new(
        app,
        NOTICE_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html?notice=1".into()),
    )
    .title("Уведомление")
    .inner_size(NOTICE_W, NOTICE_H)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .visible(false)
    .shadow(false)
    .disable_drag_drop_handler()
    .build()
    .ok()?;
    let _ = built.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
    let handle = app.clone();
    built.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_immediate(&handle);
        }
        tauri::WindowEvent::Destroyed => {
            NOTICE_LOADED.store(false, Ordering::SeqCst);
            NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
        }
        _ => {}
    });
    Some((built, true))
}

fn schedule_idle_sleep(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(NOTICE_WINDOW_LABEL) {
        webview_power::set_low_memory(&win, true);
    }
    webview_power::schedule_idle_sleep(app, NOTICE_WINDOW_LABEL, &NOTICE_IDLE_GEN, NOTICE_IDLE_SLEEP);
}

pub fn on_notice_ready(app: &AppHandle) {
    NOTICE_LOADED.store(true, Ordering::SeqCst);
    reveal_notice_on_main(app, NOTICE_OPEN_GEN.load(Ordering::SeqCst));
}

fn reveal_notice_on_main(app: &AppHandle, expected_gen: u64) {
    if !NOTICE_WANT_SHOW.load(Ordering::SeqCst) || NOTICE_OPEN_GEN.load(Ordering::SeqCst) != expected_gen {
        return;
    }
    let prefs = read_prefs(app);
    let items = snapshot_payloads(&prefs);
    if items.is_empty() {
        NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
        return;
    }
    NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
    let expanded = NOTICE_HOVERED.load(Ordering::SeqCst) && items.len() > 1;
    layout_window(app, &prefs, items.len(), expanded, true);
}

pub fn destroy_if_idle(app: &AppHandle) {
    let empty = stack_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .is_empty();
    if !empty {
        return;
    }
    if let Some(win) = app.get_webview_window(NOTICE_WINDOW_LABEL) {
        if !win.is_visible().unwrap_or(false) {
            NOTICE_LOADED.store(false, Ordering::SeqCst);
            NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
            NOTICE_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
            NOTICE_IDLE_GEN.fetch_add(1, Ordering::SeqCst);
            let _ = win.destroy();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoticeTone {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeRequest {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub tone: NoticeTone,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u32>,
    #[serde(default)]
    pub priority: bool,
}

impl NoticeRequest {
    pub fn new(tone: NoticeTone, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            tone,
            source: None,
            duration_ms: None,
            priority: false,
        }
    }

    pub fn info(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self::new(NoticeTone::Info, title, body)
    }

    pub fn success(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self::new(NoticeTone::Success, title, body)
    }

    pub fn warn(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self::new(NoticeTone::Warning, title, body)
    }

    pub fn error(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self::new(NoticeTone::Error, title, body)
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        let trimmed = source.into().trim().to_string();
        self.source = (!trimmed.is_empty()).then_some(trimmed);
        self
    }

    #[allow(dead_code)]
    pub fn with_duration_ms(mut self, duration_ms: u32) -> Self {
        self.duration_ms = Some(duration_ms);
        self
    }

    pub fn with_priority(mut self, priority: bool) -> Self {
        self.priority = priority;
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NoticePayload {
    id: u64,
    title: String,
    body: String,
    tone: NoticeTone,
    source: Option<String>,
    priority: bool,
    duration_ms: u32,
    position: String,
    show_progress: bool,
    compact: bool,
    sound: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeStackPayload {
    items: Vec<NoticePayload>,
    expanded: bool,
    position: String,
    compact: bool,
    sound_id: Option<u64>,
}

#[derive(Debug, Clone)]
struct ActiveNotice {
    payload: NoticePayload,
    remaining_ms: u32,
}

fn stack_store() -> &'static Mutex<Vec<ActiveNotice>> {
    static STORE: OnceLock<Mutex<Vec<ActiveNotice>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn notice_dimensions(compact: bool) -> (f64, f64) {
    if compact {
        (NOTICE_COMPACT_W, NOTICE_COMPACT_H)
    } else {
        (NOTICE_W, NOTICE_H)
    }
}

pub fn stack_dimensions(count: usize, expanded: bool, compact: bool) -> (f64, f64) {
    let (width, single_h) = notice_dimensions(compact);
    if count <= 1 {
        return (width, single_h);
    }
    let card_h = if compact { CARD_COMPACT_H } else { CARD_H };
    let height = if expanded {
        let visible = count.min(MAX_STACK_ITEMS) as f64;
        let gap = if compact {
            EXPANDED_COMPACT_GAP
        } else {
            EXPANDED_GAP
        };
        visible * card_h + (visible - 1.0) * gap + STACK_PADDING
    } else {
        let visible = count.min(COLLAPSED_VISIBLE) as f64;
        let peek = if compact {
            COLLAPSED_COMPACT_PEEK
        } else {
            COLLAPSED_PEEK
        };
        card_h + (visible - 1.0) * peek + STACK_PADDING
    };
    (width, height)
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let mut out: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn effective_duration_ms(request_ms: Option<u32>, priority: bool, prefs: &NotificationPrefs) -> u32 {
    let default_ms = if priority {
        prefs.duration_ms.max(12000)
    } else {
        prefs.duration_ms
    };
    let max_ms = if priority { 30000 } else { 15000 };
    request_ms.unwrap_or(default_ms).clamp(1000, max_ms)
}

fn read_prefs(app: &AppHandle) -> NotificationPrefs {
    app.try_state::<AppState>()
        .map(|state| guard(&state.prefs).notifications.clone().clamped())
        .unwrap_or_default()
}

fn snapshot_payloads(prefs: &NotificationPrefs) -> Vec<NoticePayload> {
    let guard = stack_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    guard
        .iter()
        .map(|entry| {
            let mut item = entry.payload.clone();
            item.position = prefs.position.clone();
            item.show_progress = prefs.show_progress;
            item.compact = prefs.compact;
            item.sound = prefs.sound || item.priority;
            item
        })
        .collect()
}

fn emit_stack(app: &AppHandle, prefs: &NotificationPrefs, items: Vec<NoticePayload>, expanded: bool, sound_id: Option<u64>) {
    if let Some(front) = items.first() {
        let _ = app.emit_to(NOTICE_WINDOW_LABEL, NOTICE_EVENT, front);
    }
    let stack = NoticeStackPayload {
        items,
        expanded,
        position: prefs.position.clone(),
        compact: prefs.compact,
        sound_id,
    };
    let _ = app.emit_to(NOTICE_WINDOW_LABEL, NOTICE_STACK_EVENT, &stack);
}

fn layout_window(app: &AppHandle, prefs: &NotificationPrefs, count: usize, expanded: bool, reveal: bool) {
    let Some(window) = app.get_webview_window(NOTICE_WINDOW_LABEL) else {
        return;
    };
    let (width, height) = stack_dimensions(count, expanded, prefs.compact);
    let _ = window.set_size(LogicalSize::new(width, height));
    place_overlay(
        &window,
        width,
        height,
        &prefs.position,
        &prefs.monitor,
        prefs.margin,
    );
    if reveal {
        show_overlay_window(&window);
        place_overlay(
            &window,
            width,
            height,
            &prefs.position,
            &prefs.monitor,
            prefs.margin,
        );
    }
}

fn ensure_ticker(app: &AppHandle) {
    if TICKER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let tick = Duration::from_millis(50);
        loop {
            std::thread::sleep(tick);
            if NOTICE_HOVERED.load(Ordering::SeqCst) {
                let empty = stack_store()
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .is_empty();
                if empty {
                    break;
                }
                continue;
            }
            let (changed, remaining_count) = {
                let mut stack = stack_store()
                    .lock()
                    .unwrap_or_else(|err| err.into_inner());
                if stack.is_empty() {
                    break;
                }
                let before = stack.len();
                for item in stack.iter_mut() {
                    item.remaining_ms = item.remaining_ms.saturating_sub(50);
                }
                stack.retain(|item| item.remaining_ms > 0);
                (stack.len() != before, stack.len())
            };
            if changed {
                let target = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    sync_after_mutation(&target);
                });
            }
            if remaining_count == 0 {
                break;
            }
        }
        TICKER_RUNNING.store(false, Ordering::SeqCst);
        // Повторная проверка на случай гонки с новым уведомлением прямо перед сбросом флага.
        let non_empty = !stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .is_empty();
        if non_empty {
            ensure_ticker(&handle);
        }
    });
}

fn sync_after_mutation(app: &AppHandle) {
    let prefs = read_prefs(app);
    let items = snapshot_payloads(&prefs);
    if items.is_empty() {
        NOTICE_HOVERED.store(false, Ordering::SeqCst);
        NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
        NOTICE_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
        COLLAPSE_GEN.fetch_add(1, Ordering::SeqCst);
        emit_stack(app, &prefs, Vec::new(), false, None);
        hide_popup_window(app, NOTICE_WINDOW_LABEL);
        schedule_idle_sleep(app);
        return;
    }
    let expanded = NOTICE_HOVERED.load(Ordering::SeqCst) && items.len() > 1;
    layout_window(app, &prefs, items.len(), expanded, false);
    emit_stack(app, &prefs, items, expanded, None);
}

/// Показывает централизованное уведомление в стеке (потокобезопасно).
pub fn show(app: &AppHandle, request: NoticeRequest) {
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        present(&handle, request);
    });
}

#[allow(dead_code)]
pub fn info(app: &AppHandle, title: impl Into<String>, body: impl Into<String>) {
    show(app, NoticeRequest::info(title, body));
}

#[allow(dead_code)]
pub fn success(app: &AppHandle, title: impl Into<String>, body: impl Into<String>) {
    show(app, NoticeRequest::success(title, body));
}

#[allow(dead_code)]
pub fn warn(app: &AppHandle, title: impl Into<String>, body: impl Into<String>) {
    show(app, NoticeRequest::warn(title, body));
}

#[allow(dead_code)]
pub fn error(app: &AppHandle, title: impl Into<String>, body: impl Into<String>) {
    show(app, NoticeRequest::error(title, body));
}

#[allow(dead_code)]
pub fn dismiss(app: &AppHandle) {
    dismiss_item(app, None);
}

pub fn dismiss_item(app: &AppHandle, id: Option<u64>) {
    {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Some(target_id) = id {
            stack.retain(|entry| entry.payload.id != target_id);
        } else {
            stack.clear();
        }
    }
    let handle = app.clone();
    crate::shell::post_to_main(app, move || {
        sync_after_mutation(&handle);
    });
}

pub fn hide_immediate(app: &AppHandle) {
    {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        stack.clear();
    }
    NOTICE_HOVERED.store(false, Ordering::SeqCst);
    NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
    NOTICE_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
    COLLAPSE_GEN.fetch_add(1, Ordering::SeqCst);
    let prefs = read_prefs(app);
    emit_stack(app, &prefs, Vec::new(), false, None);
    hide_popup_window(app, NOTICE_WINDOW_LABEL);
    schedule_idle_sleep(app);
}

#[tauri::command]
pub fn notify_snapshot(app: AppHandle) -> NoticeStackPayload {
    let prefs = read_prefs(&app);
    let items = snapshot_payloads(&prefs);
    let expanded = NOTICE_HOVERED.load(Ordering::SeqCst) && items.len() > 1;
    NoticeStackPayload {
        items,
        expanded,
        position: prefs.position,
        compact: prefs.compact,
        sound_id: None,
    }
}

fn present(app: &AppHandle, request: NoticeRequest) {
    let prefs = read_prefs(app);
    if !prefs.enabled {
        return;
    }
    let title = truncate_text(&request.title, 120);
    let body = truncate_text(&request.body, 280);
    if title.is_empty() && body.is_empty() {
        return;
    }
    webview_power::cancel_idle_sleep(&NOTICE_IDLE_GEN);
    let Some((win, created)) = ensure_notice_window(app) else {
        return;
    };
    webview_power::wake(&win);
    let warm = !created && NOTICE_LOADED.load(Ordering::SeqCst);

    let id = NOTICE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let priority = request.priority;
    let duration_ms = effective_duration_ms(request.duration_ms, priority, &prefs);
    let source = request
        .source
        .map(|s| truncate_text(&s, 32))
        .filter(|s| !s.is_empty());

    let payload = NoticePayload {
        id,
        title: if title.is_empty() { body.clone() } else { title },
        body: if request.title.trim().is_empty() {
            String::new()
        } else {
            body
        },
        tone: request.tone,
        source,
        priority,
        duration_ms,
        position: prefs.position.clone(),
        show_progress: prefs.show_progress,
        compact: prefs.compact,
        sound: prefs.sound || priority,
    };

    {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let insert_idx = if priority {
            0
        } else {
            stack
                .iter()
                .position(|item| !item.payload.priority)
                .unwrap_or(stack.len())
        };
        stack.insert(
            insert_idx,
            ActiveNotice {
                payload,
                remaining_ms: duration_ms,
            },
        );
        if stack.len() > MAX_STACK_ITEMS {
            stack.truncate(MAX_STACK_ITEMS);
        }
    }

    COLLAPSE_GEN.fetch_add(1, Ordering::SeqCst);
    let items = snapshot_payloads(&prefs);
    let expanded = NOTICE_HOVERED.load(Ordering::SeqCst) && items.len() > 1;
    let sound_id = (prefs.sound || priority).then_some(id);

    if warm {
        NOTICE_WANT_SHOW.store(false, Ordering::SeqCst);
        NOTICE_OPEN_GEN.fetch_add(1, Ordering::SeqCst);
        layout_window(app, &prefs, items.len(), expanded, true);
        emit_stack(app, &prefs, items, expanded, sound_id);
    } else {
        let gen = NOTICE_OPEN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        NOTICE_WANT_SHOW.store(true, Ordering::SeqCst);
        layout_window(app, &prefs, items.len(), expanded, false);
        emit_stack(app, &prefs, items, expanded, sound_id);
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            if NOTICE_OPEN_GEN.load(Ordering::SeqCst) != gen || !NOTICE_WANT_SHOW.load(Ordering::SeqCst) {
                return;
            }
            let target = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                reveal_notice_on_main(&target, gen);
            });
        });
    }
    ensure_ticker(app);
}

#[tauri::command]
pub async fn notify_show(app: AppHandle, request: NoticeRequest) -> Result<(), String> {
    show(&app, request);
    Ok(())
}

#[tauri::command]
pub async fn notify_dismiss(app: AppHandle, id: Option<u64>) -> Result<(), String> {
    dismiss_item(&app, id);
    Ok(())
}

#[tauri::command]
pub async fn notify_hover(app: AppHandle, hovered: bool) {
    NOTICE_HOVERED.store(hovered, Ordering::SeqCst);
    let gen = COLLAPSE_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    if hovered {
        let handle = app.clone();
        crate::shell::post_to_main(&app, move || {
            let prefs = read_prefs(&handle);
            let items = snapshot_payloads(&prefs);
            if items.is_empty() {
                return;
            }
            let expanded = items.len() > 1;
            if expanded {
                layout_window(&handle, &prefs, items.len(), true, false);
            }
            emit_stack(&handle, &prefs, items, expanded, None);
        });
        return;
    }

    // При уходе курсора сначала плавно сворачиваем карточки на фронтенде,
    // а затем через 240 мс сжимаем само окно, чтобы анимация не обрезалась.
    let handle_collapse = app.clone();
    crate::shell::post_to_main(&app, move || {
        let prefs = read_prefs(&handle_collapse);
        let items = snapshot_payloads(&prefs);
        if !items.is_empty() {
            emit_stack(&handle_collapse, &prefs, items, false, None);
        }
    });

    let handle_shrink = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(COLLAPSE_SHRINK_DELAY_MS));
        if COLLAPSE_GEN.load(Ordering::SeqCst) != gen || NOTICE_HOVERED.load(Ordering::SeqCst) {
            return;
        }
        let target = handle_shrink.clone();
        let _ = handle_shrink.run_on_main_thread(move || {
            if COLLAPSE_GEN.load(Ordering::SeqCst) != gen || NOTICE_HOVERED.load(Ordering::SeqCst) {
                return;
            }
            let prefs = read_prefs(&target);
            let items = snapshot_payloads(&prefs);
            if items.is_empty() {
                return;
            }
            layout_window(&target, &prefs, items.len(), false, false);
        });
    });
}

#[tauri::command]
pub async fn set_notifications_prefs(
    app: AppHandle,
    state: State<'_, AppState>,
    value: NotificationPrefs,
) -> Result<WindowPrefs, String> {
    let normalized = value.clamped();
    let (root, snapshot) = {
        let mut prefs = guard(&state.prefs);
        prefs.notifications = normalized.clone();
        (state.root.clone(), prefs.clone())
    };
    let handle = app.clone();
    let notif = normalized.clone();
    crate::shell::run_on_main(&app, move || {
        if let Some(window) = handle.get_webview_window(NOTICE_WINDOW_LABEL) {
            if !notif.enabled {
                hide_immediate(&handle);
            } else if window.is_visible().unwrap_or(false) {
                let items = snapshot_payloads(&notif);
                if !items.is_empty() {
                    let expanded = NOTICE_HOVERED.load(Ordering::SeqCst) && items.len() > 1;
                    layout_window(&handle, &notif, items.len(), expanded, false);
                    emit_stack(&handle, &notif, items, expanded, None);
                }
            }
        }
    })
    .await?;
    let snap_for_disk = snapshot.clone();
    crate::shell::off_ui(move || write_prefs(&root, &snap_for_disk)).await??;
    crate::shell::system_notify::sync(&app, normalized.enabled && normalized.replace_system);
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::{
        effective_duration_ms, notice_dimensions, stack_dimensions, truncate_text, NoticeRequest,
        NoticeTone,
    };
    use crate::core::models::NotificationPrefs;

    #[test]
    fn dimensions_shrink_in_compact_mode() {
        let (nw, nh) = notice_dimensions(false);
        let (cw, ch) = notice_dimensions(true);
        assert!(cw < nw);
        assert!(ch < nh);
    }

    #[test]
    fn stack_dimensions_grow_for_collapsed_peeks_and_expanded_cards() {
        let (_, h1) = stack_dimensions(1, false, false);
        let (_, h2_collapsed) = stack_dimensions(2, false, false);
        let (_, h3_collapsed) = stack_dimensions(3, false, false);
        let (_, h5_collapsed) = stack_dimensions(5, false, false);
        let (_, h3_expanded) = stack_dimensions(3, true, false);
        let (_, h5_expanded) = stack_dimensions(5, true, false);

        assert_eq!(h1, 84.0);
        assert!(h2_collapsed > h1);
        assert!(h3_collapsed > h2_collapsed);
        // В свёрнутом виде показываем максимум 3 «корешка»
        assert_eq!(h5_collapsed, h3_collapsed);
        // При наведении раскрывается полный стек
        assert!(h3_expanded > h3_collapsed);
        assert!(h5_expanded > h3_expanded);
    }

    #[test]
    fn truncate_text_trims_and_adds_ellipsis() {
        assert_eq!(truncate_text("  привет  ", 10), "привет");
        assert_eq!(truncate_text("abcdef", 4), "abcd…");
    }

    #[test]
    fn effective_duration_uses_override_and_clamps() {
        let prefs = NotificationPrefs::default();
        assert_eq!(effective_duration_ms(None, false, &prefs), 3200);
        assert_eq!(effective_duration_ms(None, true, &prefs), 12000);
        assert_eq!(effective_duration_ms(Some(200), false, &prefs), 1000);
        assert_eq!(effective_duration_ms(Some(99_000), false, &prefs), 15000);
        assert_eq!(effective_duration_ms(Some(99_000), true, &prefs), 30000);
        assert_eq!(effective_duration_ms(Some(4500), false, &prefs), 4500);
    }

    #[test]
    fn request_builders_set_tone_and_clean_source() {
        let req = NoticeRequest::success("Готово", "Файл сохранён").with_source("  Скриншот  ");
        assert_eq!(req.tone, NoticeTone::Success);
        assert_eq!(req.source.as_deref(), Some("Скриншот"));
        let empty_src = NoticeRequest::error("Ошибка", "Нет доступа").with_source("   ");
        assert_eq!(empty_src.tone, NoticeTone::Error);
        assert!(empty_src.source.is_none());
    }
}
