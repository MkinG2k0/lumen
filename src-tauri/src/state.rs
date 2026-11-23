use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use crate::models::{CaptureSession, ClipStore, CursorStatus, MachineStats, Note, Snippet};

pub struct Vault {
    pub notes: Vec<Note>,
    pub snippets: Vec<Snippet>,
}

pub struct AppState {
    pub root: PathBuf,
    pub clips: Mutex<ClipStore>,
    pub vault: Mutex<Vault>,
    pub capture: Mutex<Option<CaptureSession>>,
    pub stats: Mutex<MachineStats>,
    pub shortcut_error: Mutex<Option<String>>,
    pub cursor_cache: Mutex<Option<(Instant, CursorStatus)>>,
    pub paste_hwnd: Mutex<isize>,
    pub dismiss_on_blur: Mutex<bool>,
    pub blur_after: Mutex<Instant>,
}

pub fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}
