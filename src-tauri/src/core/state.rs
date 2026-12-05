use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use crate::core::models::{
    CaptureSession, ChatThread, ClipStore, CursorStatus, GrokUsage, MachineStats, Note,
    PanelLayout, PanelLive, WindowPrefs,
};

/// Окно, prefs и хоткеи. Данные фич здесь не лежат.
pub struct AppState {
    pub root: PathBuf,
    pub shortcut_error: Mutex<Option<String>>,
    pub paste_hwnd: Mutex<isize>,
    /// Дочернее окно с кареткой в момент Alt+V (виджет страницы, не только рамка).
    pub paste_focus: Mutex<isize>,
    /// Сырой IStream с элементом UI Automation. 0 — не запоминали.
    pub paste_stream: Mutex<isize>,
    pub dismiss_on_blur: Mutex<bool>,
    pub blur_after: Mutex<Instant>,
    /// Растёт при возврате фокуса — отменяет отложенное скрытие по blur.
    pub focus_gen: Mutex<u64>,
    /// Пока true — не прятать окно по blur (долгий запрос чата и т.п.).
    pub hold_dismiss: Mutex<bool>,
    pub prefs: Mutex<WindowPrefs>,
    pub open_mode: Mutex<String>,
}

pub struct ClipboardState {
    pub clips: Mutex<ClipStore>,
}

pub struct NotesState {
    pub notes: Mutex<Vec<Note>>,
}

pub struct ChatState {
    pub chats: Mutex<Vec<ChatThread>>,
}

pub struct CaptureState {
    pub session: Mutex<Option<CaptureSession>>,
}

pub struct StatsState {
    pub stats: Mutex<MachineStats>,
}

pub struct CursorState {
    pub cache: Mutex<Option<(Instant, CursorStatus)>>,
}

pub struct GrokState {
    pub cache: Mutex<Option<(Instant, GrokUsage)>>,
}

pub struct PanelState {
    pub layout: Mutex<PanelLayout>,
    pub rev: Mutex<u64>,
    pub live: Mutex<PanelLive>,
    pub port: Mutex<Option<String>>,
    pub resync: AtomicBool,
    pub page_req: Mutex<Option<u8>>,
}

pub fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}
