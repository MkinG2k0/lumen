//! Централизованный стек уведомлений Lumen на базе нативного GPU-окна (`Lumen.NativeNotice`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::core::models::{NotificationPrefs, WindowPrefs};
use crate::core::state::{guard, AppState};
use crate::shell::window::write_prefs;

mod chime;
mod native;

use native::NoticeItem;

pub const MAX_STACK_ITEMS: usize = 5;
pub const COLLAPSED_VISIBLE: usize = 3;

#[cfg(test)]
const NOTICE_W: f64 = 344.0;
#[cfg(test)]
const NOTICE_H: f64 = 84.0;
#[cfg(test)]
const NOTICE_COMPACT_W: f64 = 308.0;
#[cfg(test)]
const NOTICE_COMPACT_H: f64 = 68.0;
#[cfg(test)]
const STACK_PADDING: f64 = 16.0;
#[cfg(test)]
const CARD_H: f64 = 68.0;
#[cfg(test)]
const CARD_COMPACT_H: f64 = 52.0;
#[cfg(test)]
const COLLAPSED_PEEK: f64 = 11.0;
#[cfg(test)]
const COLLAPSED_COMPACT_PEEK: f64 = 9.0;
#[cfg(test)]
const EXPANDED_GAP: f64 = 8.0;
#[cfg(test)]
const EXPANDED_COMPACT_GAP: f64 = 6.0;

static NOTICE_SEQ: AtomicU64 = AtomicU64::new(0);
static NOTICE_HOVERED: AtomicBool = AtomicBool::new(false);
static TICKER_RUNNING: AtomicBool = AtomicBool::new(false);
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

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

#[derive(Debug, Clone)]
struct ActiveNotice {
    item: NoticeItem,
    remaining_ms: u32,
}

fn stack_store() -> &'static Mutex<Vec<ActiveNotice>> {
    static STORE: OnceLock<Mutex<Vec<ActiveNotice>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Vec::new()))
}

#[cfg(test)]
pub fn notice_dimensions(compact: bool) -> (f64, f64) {
    if compact {
        (NOTICE_COMPACT_W, NOTICE_COMPACT_H)
    } else {
        (NOTICE_W, NOTICE_H)
    }
}

#[cfg(test)]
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

fn read_prefs_and_theme(app: &AppHandle) -> (NotificationPrefs, String) {
    app.try_state::<AppState>()
        .map(|state| {
            let prefs = guard(&state.prefs);
            (prefs.notifications.clone().clamped(), prefs.theme.clone())
        })
        .unwrap_or_else(|| (NotificationPrefs::default(), "graphite".into()))
}

fn snapshot_items() -> Vec<NoticeItem> {
    stack_store()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .iter()
        .map(|entry| entry.item.clone())
        .collect()
}

fn push_native_state(app: &AppHandle) {
    let (prefs, theme) = read_prefs_and_theme(app);
    let items = snapshot_items();
    if items.is_empty() {
        NOTICE_HOVERED.store(false, Ordering::SeqCst);
        native::close();
        return;
    }
    native::sync(items, prefs, theme);
}

pub(super) fn on_native_hover(hovered: bool) {
    NOTICE_HOVERED.store(hovered, Ordering::SeqCst);
}

pub(super) fn on_native_dismiss(id: Option<u64>) {
    {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if let Some(target_id) = id {
            stack.retain(|entry| entry.item.id != target_id);
        } else {
            stack.clear();
        }
    }
    if let Some(app) = APP_HANDLE.get() {
        push_native_state(app);
    } else {
        native::close();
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
                for entry in stack.iter_mut() {
                    entry.remaining_ms = entry.remaining_ms.saturating_sub(50);
                }
                stack.retain(|entry| entry.remaining_ms > 0);
                (stack.len() != before, stack.len())
            };
            if changed {
                push_native_state(&handle);
            }
            if remaining_count == 0 {
                break;
            }
        }
        TICKER_RUNNING.store(false, Ordering::SeqCst);
        let non_empty = !stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .is_empty();
        if non_empty {
            ensure_ticker(&handle);
        }
    });
}

/// Показывает централизованное уведомление в стеке (потокобезопасно).
pub fn show(app: &AppHandle, request: NoticeRequest) {
    let _ = APP_HANDLE.set(app.clone());
    let (prefs, theme) = read_prefs_and_theme(app);
    if !prefs.enabled {
        return;
    }
    let title = truncate_text(&request.title, 120);
    let body = truncate_text(&request.body, 280);
    if title.is_empty() && body.is_empty() {
        return;
    }

    let id = NOTICE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let priority = request.priority;
    let duration_ms = effective_duration_ms(request.duration_ms, priority, &prefs);
    let source = request
        .source
        .map(|s| truncate_text(&s, 32))
        .filter(|s| !s.is_empty());

    let item = NoticeItem {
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
    };

    let want_phone = prefs.target == "phone" || prefs.target == "both";
    let mut sent_to_phone = false;
    if want_phone {
        let tone_str = match item.tone {
            NoticeTone::Info => "info",
            NoticeTone::Success => "success",
            NoticeTone::Warning => "warning",
            NoticeTone::Error => "error",
        }
        .to_string();
        let companion_dispatched = crate::features::phone_companion::dispatch_notice_to_phones(
            app,
            prefs.phone_device_id.as_deref(),
            item.title.clone(),
            item.body.clone(),
            item.source.clone(),
            tone_str.clone(),
            item.priority,
        );
        let panel_dispatched = crate::features::phone_panel::push_notice_to_panels(
            app,
            item.title.clone(),
            item.body.clone(),
            item.source.clone(),
            tone_str,
        );
        sent_to_phone = companion_dispatched || panel_dispatched;
    }

    if prefs.target == "phone" && sent_to_phone {
        return;
    }

    let items = {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let insert_idx = if priority {
            0
        } else {
            stack
                .iter()
                .position(|entry| !entry.item.priority)
                .unwrap_or(stack.len())
        };
        stack.insert(
            insert_idx,
            ActiveNotice {
                item,
                remaining_ms: duration_ms,
            },
        );
        if stack.len() > MAX_STACK_ITEMS {
            stack.truncate(MAX_STACK_ITEMS);
        }
        stack.iter().map(|entry| entry.item.clone()).collect()
    };

    let play_sound = prefs.sound || priority;
    native::sync(items, prefs, theme);
    if play_sound {
        chime::play(request.tone);
    }
    ensure_ticker(app);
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
    let _ = APP_HANDLE.set(app.clone());
    on_native_dismiss(id);
}

pub fn hide_immediate(_app: &AppHandle) {
    {
        let mut stack = stack_store()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        stack.clear();
    }
    NOTICE_HOVERED.store(false, Ordering::SeqCst);
    native::close();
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
    if !normalized.enabled {
        hide_immediate(&app);
    } else {
        push_native_state(&app);
    }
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
