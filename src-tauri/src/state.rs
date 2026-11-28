use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use crate::models::{
    CaptureSession, ChatThread, ClipStore, CursorStatus, GrokUsage, MachineStats, Note,
    PanelLayout, PanelLive, WindowPrefs,
};

pub struct Vault {
    pub notes: Vec<Note>,
    pub chats: Vec<ChatThread>,
}

pub struct AppState {
    pub root: PathBuf,
    pub clips: Mutex<ClipStore>,
    pub vault: Mutex<Vault>,
    pub capture: Mutex<Option<CaptureSession>>,
    pub stats: Mutex<MachineStats>,
    pub shortcut_error: Mutex<Option<String>>,
    pub cursor_cache: Mutex<Option<(Instant, CursorStatus)>>,
    pub grok_cache: Mutex<Option<(Instant, GrokUsage)>>,
    pub panel: Mutex<PanelLayout>,
    pub panel_rev: Mutex<u64>,
    pub panel_live: Mutex<PanelLive>,
    /// Предпочтительный COM (`None` = авто-поиск CH340 с баннером LUMEN-PANEL).
    pub panel_port: Mutex<Option<String>>,
    /// Сброс COM и повторный claim платы (кнопка «ресинк»).
    pub panel_resync: AtomicBool,
    /// Хост просит плату показать страницу (PAGE n).
    pub panel_page_req: Mutex<Option<u8>>,
    pub paste_hwnd: Mutex<isize>,
    pub dismiss_on_blur: Mutex<bool>,
    pub blur_after: Mutex<Instant>,
    /// Растёт при возврате фокуса — отменяет отложенное скрытие по blur.
    pub focus_gen: Mutex<u64>,
    /// Пока true — не прятать окно по blur (долгий запрос чата и т.п.).
    pub hold_dismiss: Mutex<bool>,
    pub prefs: Mutex<WindowPrefs>,
    pub open_mode: Mutex<String>,
}

pub fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}
