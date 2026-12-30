//! Локальная голосовая диктовка Lumen на базе TinyASR.
//!
//! Поток работы:
//! - Удержание `Alt+Space` (`hotkey`) открывает микрофон (`audio_in`) строго на время удержания.
//! - Поток распознавания (`tinyasr::Session` + `engine::Transcript`) стримит слова в нативный HUD (`hud`).
//! - На отпускание финализирует текст и вставляет в сфокусированное поле (`target`),
//!   либо копирует в буфер обмена, если подходящего поля ввода нет.

mod audio_in;
mod engine;
pub mod hotkey;
mod hud;
mod target;

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tinyasr::{Event, Models, Options, Session};

use crate::core::debug;
use crate::core::extensions::read_setting;
use crate::core::state::{guard, AppState};
use crate::shell::hotkeys;
use audio_in::AudioMsg;
use hud::{HudContent, HudShowRequest};
use target::{DeliveryOutcome, TargetSnapshot};

const CACHE_SUBDIR: &str = "c2e03f2";
const ASR_FILE: &str = "en-ru-uk.tzf.gz";
const VAD_FILE: &str = "silero_vad.onnx.gz";
const ASR_SIZE: u64 = 33_400_935;
const VAD_SIZE: u64 = 1_936_861;
const TOTAL_SIZE: u64 = ASR_SIZE + VAD_SIZE;
const STOP_WORD_PARTIAL_CONFIRM: Duration = Duration::from_millis(450);
const LIVE_INSERT_INTERVAL: Duration = Duration::from_millis(120);
const MAX_LIVE_BACKSPACES: usize = 64;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
struct EffectiveSettings {
    hud_position: String,
    language: String,
    stop_word: String,
    input_device_id: String,
    copy_on_insert: bool,
    theme_name: String,
    hotkey_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheProbe {
    ready_on_disk: bool,
    downloaded_bytes: u64,
    total_bytes: u64,
    active_file: &'static str,
}

struct ActiveSession {
    gen: u64,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

struct ModelRuntime {
    state: String,
    error: Option<String>,
}

impl Default for ModelRuntime {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            error: None,
        }
    }
}

#[derive(Default)]
pub struct DictationState {
    models: Mutex<Option<Arc<Models>>>,
    model_status: Mutex<ModelRuntime>,
    active: Mutex<Option<ActiveSession>>,
    session_gen: AtomicU64,
    loading: AtomicBool,
}

#[tauri::command]
pub fn dictation_status(
    state: State<'_, AppState>,
    dict: State<'_, DictationState>,
) -> DictationStatus {
    let runtime = guard(&dict.model_status);
    let has_ram = guard(&dict.models).is_some();
    let root = state.root.clone();
    if runtime.state == "loading" {
        return DictationStatus {
            state: "loading".into(),
            error: None,
        };
    }
    if runtime.state == "error" {
        return DictationStatus {
            state: "error".into(),
            error: runtime.error.clone(),
        };
    }
    if has_ram || inspect_cache(&root).ready_on_disk {
        return DictationStatus {
            state: "ready".into(),
            error: None,
        };
    }
    DictationStatus {
        state: "idle".into(),
        error: None,
    }
}

pub fn disable(app: &AppHandle) {
    let _ = hotkey::sync(app, None);
    on_hold_cancel(app);
}

pub fn restore_on_exit() {
    hotkey::restore_on_exit();
}

pub fn shutdown(app: &AppHandle) {
    disable(app);
    hotkey::shutdown();
    hud::hide();
}

fn select_langs(pref: &str) -> (&'static [&'static str], &'static str) {
    match pref {
        "en" => (&["en"], "en"),
        "uk" => (&["uk"], "uk"),
        "auto" => (&["ru", "en"], "ru"),
        _ => (&["ru"], "ru"),
    }
}

fn read_effective_settings(app: &AppHandle) -> EffectiveSettings {
    let Some(state) = app.try_state::<AppState>() else {
        return EffectiveSettings {
            hud_position: "center".into(),
            language: "ru".into(),
            stop_word: "стоп".into(),
            input_device_id: String::new(),
            copy_on_insert: false,
            theme_name: "graphite".into(),
            hotkey_label: "Alt+Space".into(),
        };
    };
    let prefs = guard(&state.prefs);
    let hud_raw = read_setting(&prefs, "dictation", "hudPosition")
        .or_else(|| read_setting(&prefs, "dictation", "position"))
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| prefs.dictation.hud_position.clone());
    let hud_position = match hud_raw.as_str() {
        "above-input" | "aboveInput" => "above-input".into(),
        _ => "center".into(),
    };
    let lang_raw = read_setting(&prefs, "dictation", "language")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| prefs.dictation.language.clone());
    let language = match lang_raw.as_str() {
        "en" | "uk" | "auto" => lang_raw,
        _ => "ru".into(),
    };
    let stop_word = read_setting(&prefs, "dictation", "stopWord")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| prefs.dictation.stop_word.clone())
        .trim()
        .to_string();
    let hk = hotkeys::resolve(&prefs, "dictation.hold");
    let hotkey_label = if hk.is_empty() {
        "Alt+Space".into()
    } else {
        hotkeys::format_hotkey(&hk)
    };
    EffectiveSettings {
        hud_position,
        language,
        stop_word,
        input_device_id: prefs.dictation.input_device_id.clone(),
        copy_on_insert: prefs.dictation.copy_on_insert,
        theme_name: prefs.theme.clone(),
        hotkey_label,
    }
}

fn word_tokens(text: &str) -> Vec<(usize, usize, String)> {
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            tokens.push((s, idx, text[s..idx].to_lowercase()));
        }
    }
    if let Some(s) = start {
        tokens.push((s, text.len(), text[s..].to_lowercase()));
    }
    tokens
}

fn match_and_strip_stop_word(text: &str, stop_word: &str) -> Option<String> {
    let stop_tokens: Vec<String> = word_tokens(stop_word)
        .into_iter()
        .map(|(_, _, word)| word)
        .collect();
    if stop_tokens.is_empty() {
        return None;
    }
    let tokens = word_tokens(text);
    if tokens.len() < stop_tokens.len() {
        return None;
    }
    let tail_start = tokens.len() - stop_tokens.len();
    let matched = tokens[tail_start..]
        .iter()
        .zip(stop_tokens.iter())
        .all(|((_, _, word), stop)| word == stop);
    if !matched {
        return None;
    }
    let cut_byte = tokens[tail_start].0;
    let prefix = text[..cut_byte]
        .trim_end()
        .trim_end_matches(|c: char| matches!(c, ',' | ';' | ':' | '-' | '—' | '–'))
        .trim_end();
    Some(prefix.to_string())
}

/// Подготавливает потоковый текст для мгновенного ввода в поле:
/// убирает временное многоточие паузы TinyASR и не печатает хвост, совпадающий со стоп-словом.
fn sanitize_live_text(preview: &str, stop_word: &str) -> String {
    let cleaned = preview
        .trim_start()
        .trim_end_matches("...")
        .trim_end_matches('…')
        .trim_end();
    if cleaned.is_empty() {
        return String::new();
    }
    let stop_tokens: Vec<String> = word_tokens(stop_word)
        .into_iter()
        .map(|(_, _, word)| word)
        .collect();
    if stop_tokens.is_empty() {
        return cleaned.to_string();
    }
    if let Some(stripped) = match_and_strip_stop_word(cleaned, stop_word) {
        return stripped;
    }
    let tokens = word_tokens(cleaned);
    let max_prefix = (stop_tokens.len() - 1).min(tokens.len());
    for len in (1..=max_prefix).rev() {
        let tail_start = tokens.len() - len;
        let is_prefix = tokens[tail_start..]
            .iter()
            .zip(stop_tokens.iter())
            .all(|((_, _, word), stop)| word == stop);
        if is_prefix {
            let cut_byte = tokens[tail_start].0;
            return cleaned[..cut_byte]
                .trim_end()
                .trim_end_matches(|c: char| matches!(c, ',' | ';' | ':' | '-' | '—' | '–'))
                .trim_end()
                .to_string();
        }
    }
    cleaned.to_string()
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn inspect_cache(root: &Path) -> CacheProbe {
    let dir = root.join("voice-models").join(CACHE_SUBDIR);
    let asr_path = dir.join(ASR_FILE);
    let vad_path = dir.join(VAD_FILE);
    let asr_part = asr_path.with_extension("download");
    let vad_part = vad_path.with_extension("download");

    let asr_done = file_len(&asr_path) == ASR_SIZE;
    let vad_done = file_len(&vad_path) == VAD_SIZE;
    let asr_bytes = if asr_done {
        ASR_SIZE
    } else {
        file_len(&asr_part).min(ASR_SIZE)
    };
    let vad_bytes = if vad_done {
        VAD_SIZE
    } else {
        file_len(&vad_part).min(VAD_SIZE)
    };
    let active_file = if !asr_done { ASR_FILE } else { VAD_FILE };
    CacheProbe {
        ready_on_disk: asr_done && vad_done,
        downloaded_bytes: (asr_bytes + vad_bytes).min(TOTAL_SIZE),
        total_bytes: TOTAL_SIZE,
        active_file,
    }
}

fn current_hold_binding(app: &AppHandle) -> Option<hotkey::HoldBinding> {
    let state = app.try_state::<AppState>()?;
    let prefs = guard(&state.prefs);
    if !prefs.is_active("dictation") {
        return None;
    }
    let resolved = hotkeys::resolve(&prefs, "dictation.hold");
    hotkeys::parse_hold_binding(&resolved)
}

fn set_model_status(dict: &DictationState, state: &str, error: Option<String>) {
    let mut slot = guard(&dict.model_status);
    slot.state = state.into();
    slot.error = error;
}

pub(super) fn on_hold_start(app: &AppHandle, locked: bool) {
    let Some(app_state) = app.try_state::<AppState>() else {
        return;
    };
    let Some(dict) = app.try_state::<DictationState>() else {
        return;
    };
    if !guard(&app_state.prefs).is_active("dictation") {
        return;
    }
    let root = app_state.root.clone();
    let settings = read_effective_settings(app);
    let target = target::capture_target(hud::current_hwnd());
    let hold_binding = if locked {
        None
    } else {
        current_hold_binding(app)
    };

    let gen = dict.session_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));

    // Cancel any lingering previous session.
    if let Some(prev) = guard(&dict.active).replace(ActiveSession {
        gen,
        stop: Arc::clone(&stop),
        cancel: Arc::clone(&cancel),
    }) {
        prev.cancel.store(true, Ordering::Release);
        prev.stop.store(true, Ordering::Release);
    }

    let cached_models = guard(&dict.models).clone();
    let probe = inspect_cache(&root);

    if cached_models.is_none() && !probe.ready_on_disk {
        start_download_then_record(
            app.clone(),
            root,
            gen,
            locked,
            stop,
            cancel,
            target,
            settings,
            hold_binding,
        );
        return;
    }

    if cached_models.is_none() {
        hud::show(HudShowRequest {
            content: HudContent::Loading,
            mode: settings.hud_position.clone(),
            anchor: target.anchor_rect,
            theme_name: settings.theme_name.clone(),
            auto_hide_ms: None,
        });
    } else {
        hud::show(HudShowRequest {
            content: HudContent::Listening {
                text: String::new(),
                lang: settings.language.clone(),
                target_is_input: target.eligible,
                locked,
                level: 0.0,
                elapsed_secs: 0,
                hotkey_label: settings.hotkey_label.clone(),
            },
            mode: settings.hud_position.clone(),
            anchor: target.anchor_rect,
            theme_name: settings.theme_name.clone(),
            auto_hide_ms: None,
        });
    }

    let handle = app.clone();
    thread::Builder::new()
        .name("lumen-dictation-session".into())
        .spawn(move || {
            run_session(
                handle,
                root,
                gen,
                locked,
                stop,
                cancel,
                target,
                settings,
                hold_binding,
                cached_models,
            );
        })
        .ok();
}

pub(super) fn on_hold_end(app: &AppHandle) {
    let Some(dict) = app.try_state::<DictationState>() else {
        return;
    };
    let active_guard = guard(&dict.active);
    if let Some(active) = active_guard.as_ref() {
        active.stop.store(true, Ordering::Release);
    }
}

pub(super) fn on_hold_cancel(app: &AppHandle) {
    hotkey::reset_state();
    let Some(dict) = app.try_state::<DictationState>() else {
        return;
    };
    if let Some(active) = guard(&dict.active).take() {
        active.cancel.store(true, Ordering::Release);
        active.stop.store(true, Ordering::Release);
    }
    hud::hide();
}

#[allow(clippy::too_many_arguments)]
fn start_download_then_record(
    app: AppHandle,
    root: std::path::PathBuf,
    gen: u64,
    locked: bool,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    target: TargetSnapshot,
    settings: EffectiveSettings,
    hold_binding: Option<hotkey::HoldBinding>,
) {
    let Some(dict) = app.try_state::<DictationState>() else {
        return;
    };
    if dict.loading.swap(true, Ordering::SeqCst) {
        let probe = inspect_cache(&root);
        show_download_hud(&settings, target.anchor_rect, &probe);
        return;
    }
    set_model_status(&dict, "loading", None);
    let initial_probe = inspect_cache(&root);
    show_download_hud(&settings, target.anchor_rect, &initial_probe);

    let poll_done = Arc::new(AtomicBool::new(false));
    let poll_flag = Arc::clone(&poll_done);
    let poll_root = root.clone();
    let poll_app = app.clone();
    let poll_settings = settings.clone();
    let poll_anchor = target.anchor_rect;
    thread::Builder::new()
        .name("lumen-dictation-dl-poll".into())
        .spawn(move || {
            while !poll_flag.load(Ordering::Acquire) {
                let is_loading = poll_app
                    .try_state::<DictationState>()
                    .is_some_and(|d| d.loading.load(Ordering::Acquire));
                if is_loading {
                    let probe = inspect_cache(&poll_root);
                    show_download_hud(&poll_settings, poll_anchor, &probe);
                }
                thread::sleep(Duration::from_millis(150));
            }
        })
        .ok();

    thread::Builder::new()
        .name("lumen-dictation-dl".into())
        .spawn(move || {
            let result = engine::load_models(&root);
            poll_done.store(true, Ordering::Release);
            let Some(dict) = app.try_state::<DictationState>() else {
                return;
            };
            dict.loading.store(false, Ordering::SeqCst);

            match result {
                Ok(loaded) => {
                    let models = Arc::new(loaded);
                    *guard(&dict.models) = Some(Arc::clone(&models));
                    set_model_status(&dict, "ready", None);

                    let still_held = dict.session_gen.load(Ordering::Acquire) == gen
                        && !stop.load(Ordering::Acquire)
                        && !cancel.load(Ordering::Acquire);
                    if still_held {
                        run_session(
                            app.clone(),
                            root,
                            gen,
                            locked,
                            stop,
                            cancel,
                            target,
                            settings,
                            hold_binding,
                            Some(models),
                        );
                    } else {
                        hotkey::reset_state();
                        clear_active_if_gen(&app, gen);
                        hud::show(HudShowRequest {
                            content: HudContent::Done {
                                text: format!(
                                    "Модель TinyASR готова — удерживайте {} для ввода",
                                    settings.hotkey_label
                                ),
                                copied: false,
                            },
                            mode: settings.hud_position,
                            anchor: target.anchor_rect,
                            theme_name: settings.theme_name,
                            auto_hide_ms: Some(1500),
                        });
                    }
                }
                Err(err) => {
                    debug::note("error", format!("dictation model load: {err}"));
                    set_model_status(&dict, "error", Some(err.clone()));
                    clear_active_if_gen(&app, gen);
                    hud::show(HudShowRequest {
                        content: HudContent::Error { message: err },
                        mode: settings.hud_position,
                        anchor: target.anchor_rect,
                        theme_name: settings.theme_name,
                        auto_hide_ms: Some(2600),
                    });
                }
            }
        })
        .ok();
}

fn show_download_hud(
    settings: &EffectiveSettings,
    anchor: Option<windows::Win32::Foundation::RECT>,
    probe: &CacheProbe,
) {
    let progress = if probe.total_bytes == 0 {
        0.0
    } else {
        probe.downloaded_bytes as f32 / probe.total_bytes as f32
    };
    hud::show(HudShowRequest {
        content: HudContent::Downloading {
            file: probe.active_file.into(),
            progress: progress.clamp(0.0, 1.0),
            downloaded_mb: probe.downloaded_bytes as f32 / (1024.0 * 1024.0),
            total_mb: probe.total_bytes as f32 / (1024.0 * 1024.0),
        },
        mode: settings.hud_position.clone(),
        anchor,
        theme_name: settings.theme_name.clone(),
        auto_hide_ms: None,
    });
}

fn is_current_gen(app: &AppHandle, gen: u64) -> bool {
    app.try_state::<DictationState>()
        .is_some_and(|dict| dict.session_gen.load(Ordering::Acquire) == gen)
}

fn clear_active_if_gen(app: &AppHandle, gen: u64) {
    if let Some(dict) = app.try_state::<DictationState>() {
        let mut slot = guard(&dict.active);
        if slot.as_ref().is_some_and(|a| a.gen == gen) {
            *slot = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_session(
    app: AppHandle,
    root: std::path::PathBuf,
    gen: u64,
    locked: bool,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    target: TargetSnapshot,
    settings: EffectiveSettings,
    hold_binding: Option<hotkey::HoldBinding>,
    preloaded: Option<Arc<Models>>,
) {
    let models = match preloaded {
        Some(m) => m,
        None => {
            if let Some(dict) = app.try_state::<DictationState>() {
                dict.loading.store(true, Ordering::SeqCst);
                set_model_status(&dict, "loading", None);
            }
            let loaded = engine::load_models(&root);
            if let Some(dict) = app.try_state::<DictationState>() {
                dict.loading.store(false, Ordering::SeqCst);
                match loaded {
                    Ok(m) => {
                        let arc = Arc::new(m);
                        *guard(&dict.models) = Some(Arc::clone(&arc));
                        set_model_status(&dict, "ready", None);
                        arc
                    }
                    Err(err) => {
                        debug::note("error", format!("dictation model load: {err}"));
                        set_model_status(&dict, "error", Some(err.clone()));
                        clear_active_if_gen(&app, gen);
                        hud::show(HudShowRequest {
                            content: HudContent::Error { message: err },
                            mode: settings.hud_position,
                            anchor: target.anchor_rect,
                            theme_name: settings.theme_name,
                            auto_hide_ms: Some(2600),
                        });
                        return;
                    }
                }
            } else {
                return;
            }
        }
    };

    // Never open the microphone if the user already released or cancelled while loading.
    if stop.load(Ordering::Acquire) || cancel.load(Ordering::Acquire) || !is_current_gen(&app, gen)
    {
        clear_active_if_gen(&app, gen);
        if is_current_gen(&app, gen) {
            hotkey::reset_state();
            hud::hide();
        }
        return;
    }

    let (langs, start_lang) = select_langs(&settings.language);
    let mut active_lang = start_lang.to_string();
    let mut session = Session::new(
        &models,
        langs,
        Options {
            start_lang: start_lang.into(),
            ..Options::default()
        },
    );
    let mut transcript = engine::Transcript::default();
    let mut preview = String::new();

    let level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
    let (tx, rx) = mpsc::channel::<AudioMsg>();
    let stop_for_wd = Arc::clone(&stop);
    let mut capture = audio_in::start_capture(
        settings.input_device_id.clone(),
        Arc::clone(&level_bits),
        tx,
        hold_binding,
        Box::new(move || {
            hotkey::reset_state();
            stop_for_wd.store(true, Ordering::Release);
        }),
    );

    let started = Instant::now();
    let mut last_hud_push = Instant::now() - Duration::from_secs(1);
    let mut last_live_push = Instant::now() - Duration::from_secs(1);
    let mut capture_error: Option<String> = None;
    let mut stopped_capture = false;
    let mut partial_stop_since: Option<Instant> = None;
    let mut stop_word_triggered = false;
    let mut live_enabled = target.eligible && target.hwnd != 0;
    let mut live_inserted = String::new();

    loop {
        if (stop.load(Ordering::Acquire) || cancel.load(Ordering::Acquire)) && !stopped_capture {
            stopped_capture = true;
            // Signal mic thread to exit immediately; dropping `capture` joins after draining.
            capture.stop();
        }
        match rx.recv_timeout(Duration::from_millis(60)) {
            Ok(AudioMsg::Samples(samples)) => {
                if cancel.load(Ordering::Acquire) {
                    continue;
                }
                let events = session.push(&samples);
                for ev in &events {
                    if let Event::Language(code) = ev {
                        active_lang = code.clone();
                    }
                }
                preview = transcript.update(events);
                if !stopped_capture && !settings.stop_word.is_empty() {
                    let committed_now = transcript.committed();
                    if match_and_strip_stop_word(&committed_now, &settings.stop_word).is_some() {
                        stop_word_triggered = true;
                        hotkey::reset_state();
                        stop.store(true, Ordering::Release);
                    } else if match_and_strip_stop_word(&preview, &settings.stop_word).is_some() {
                        let since = *partial_stop_since.get_or_insert_with(Instant::now);
                        if since.elapsed() >= STOP_WORD_PARTIAL_CONFIRM {
                            stop_word_triggered = true;
                            hotkey::reset_state();
                            stop.store(true, Ordering::Release);
                        }
                    } else {
                        partial_stop_since = None;
                    }
                }
                let shown_preview = sanitize_live_text(&preview, &settings.stop_word);
                if live_enabled
                    && !stopped_capture
                    && is_current_gen(&app, gen)
                    && shown_preview != live_inserted
                    && last_live_push.elapsed() >= LIVE_INSERT_INTERVAL
                {
                    let (backspaces, insert) =
                        target::compute_live_diff(&live_inserted, &shown_preview);
                    if backspaces <= MAX_LIVE_BACKSPACES {
                        match target::send_live_diff(target.hwnd, backspaces, insert) {
                            Ok(()) => {
                                live_inserted = shown_preview.clone();
                                last_live_push = Instant::now();
                            }
                            Err(_) => {
                                live_enabled = false;
                            }
                        }
                    }
                }
                if last_hud_push.elapsed() >= Duration::from_millis(60)
                    && is_current_gen(&app, gen)
                {
                    last_hud_push = Instant::now();
                    hud::show(HudShowRequest {
                        content: HudContent::Listening {
                            text: shown_preview,
                            lang: active_lang.clone(),
                            target_is_input: target.eligible,
                            locked,
                            level: f32::from_bits(level_bits.load(Ordering::Acquire)),
                            elapsed_secs: started.elapsed().as_secs() as u32,
                            hotkey_label: settings.hotkey_label.clone(),
                        },
                        mode: settings.hud_position.clone(),
                        anchor: target.anchor_rect,
                        theme_name: settings.theme_name.clone(),
                        auto_hide_ms: None,
                    });
                }
            }
            Ok(AudioMsg::Error(err)) => {
                capture_error = Some(err);
            }
            Ok(AudioMsg::End) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !stopped_capture
                    && !settings.stop_word.is_empty()
                    && partial_stop_since.is_some_and(|s| s.elapsed() >= STOP_WORD_PARTIAL_CONFIRM)
                {
                    stop_word_triggered = true;
                    hotkey::reset_state();
                    stop.store(true, Ordering::Release);
                }
                if live_enabled && !stopped_capture && is_current_gen(&app, gen) {
                    let shown_preview = sanitize_live_text(&preview, &settings.stop_word);
                    if shown_preview != live_inserted
                        && last_live_push.elapsed() >= LIVE_INSERT_INTERVAL
                    {
                        let (backspaces, insert) =
                            target::compute_live_diff(&live_inserted, &shown_preview);
                        if backspaces <= MAX_LIVE_BACKSPACES {
                            match target::send_live_diff(target.hwnd, backspaces, insert) {
                                Ok(()) => {
                                    live_inserted = shown_preview;
                                    last_live_push = Instant::now();
                                }
                                Err(_) => {
                                    live_enabled = false;
                                }
                            }
                        }
                    }
                }
                if !stopped_capture
                    && last_hud_push.elapsed() >= Duration::from_millis(100)
                    && is_current_gen(&app, gen)
                {
                    last_hud_push = Instant::now();
                    let shown_preview = sanitize_live_text(&preview, &settings.stop_word);
                    hud::show(HudShowRequest {
                        content: HudContent::Listening {
                            text: shown_preview,
                            lang: active_lang.clone(),
                            target_is_input: target.eligible,
                            locked,
                            level: f32::from_bits(level_bits.load(Ordering::Acquire)),
                            elapsed_secs: started.elapsed().as_secs() as u32,
                            hotkey_label: settings.hotkey_label.clone(),
                        },
                        mode: settings.hud_position.clone(),
                        anchor: target.anchor_rect,
                        theme_name: settings.theme_name.clone(),
                        auto_hide_ms: None,
                    });
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(capture);

    if cancel.load(Ordering::Acquire) || !is_current_gen(&app, gen) {
        clear_active_if_gen(&app, gen);
        if is_current_gen(&app, gen) {
            hotkey::reset_state();
            hud::hide();
        }
        return;
    }

    if let Some(err) = capture_error {
        debug::note("error", format!("dictation mic: {err}"));
        clear_active_if_gen(&app, gen);
        hotkey::reset_state();
        hud::show(HudShowRequest {
            content: HudContent::Error { message: err },
            mode: settings.hud_position,
            anchor: target.anchor_rect,
            theme_name: settings.theme_name,
            auto_hide_ms: Some(2400),
        });
        return;
    }

    hud::show(HudShowRequest {
        content: HudContent::Finalizing {
            text: preview.clone(),
            lang: active_lang.clone(),
            target_is_input: target.eligible,
        },
        mode: settings.hud_position.clone(),
        anchor: target.anchor_rect,
        theme_name: settings.theme_name.clone(),
        auto_hide_ms: None,
    });

    let final_events = session.finish();
    let updated_preview = transcript.update(final_events);
    let committed = transcript.committed();
    let raw_final_text = if !committed.trim().is_empty() {
        committed.trim().to_string()
    } else {
        updated_preview.trim().to_string()
    };
    let final_text = if !settings.stop_word.is_empty() {
        match_and_strip_stop_word(&raw_final_text, &settings.stop_word).unwrap_or(raw_final_text)
    } else {
        raw_final_text
    };

    clear_active_if_gen(&app, gen);

    if cancel.load(Ordering::Acquire) || !is_current_gen(&app, gen) {
        return;
    }

    if !live_inserted.is_empty() {
        let (backspaces, insert) = target::compute_live_diff(&live_inserted, &final_text);
        if live_enabled && backspaces <= MAX_LIVE_BACKSPACES + 16 {
            let _ = target::send_live_diff(target.hwnd, backspaces, insert);
        }
        if settings.copy_on_insert && !final_text.is_empty() {
            let _ = crate::features::clipboard::write_text_raw(&app, final_text.clone(), false);
        }
        if final_text.is_empty() {
            hud::hide();
        } else {
            hud::show(HudShowRequest {
                content: HudContent::Done {
                    text: final_text,
                    copied: false,
                },
                mode: settings.hud_position,
                anchor: target.anchor_rect,
                theme_name: settings.theme_name,
                auto_hide_ms: Some(750),
            });
        }
        return;
    }

    if final_text.is_empty() {
        if stop_word_triggered {
            hud::hide();
        } else {
            hud::show(HudShowRequest {
                content: HudContent::Empty,
                mode: settings.hud_position,
                anchor: target.anchor_rect,
                theme_name: settings.theme_name,
                auto_hide_ms: Some(550),
            });
        }
        return;
    }

    let delivery_target = if locked {
        let fresh = target::capture_target(hud::current_hwnd());
        if fresh.hwnd != 0 {
            fresh
        } else {
            target
        }
    } else {
        target
    };

    match target::deliver_text(
        &app,
        &delivery_target,
        hud::current_hwnd(),
        &final_text,
        settings.copy_on_insert,
    ) {
        DeliveryOutcome::Inserted => {
            hud::show(HudShowRequest {
                content: HudContent::Done {
                    text: final_text,
                    copied: false,
                },
                mode: settings.hud_position,
                anchor: delivery_target.anchor_rect,
                theme_name: settings.theme_name,
                auto_hide_ms: Some(900),
            });
        }
        DeliveryOutcome::CopiedToClipboard => {
            hud::show(HudShowRequest {
                content: HudContent::Done {
                    text: final_text,
                    copied: true,
                },
                mode: settings.hud_position,
                anchor: delivery_target.anchor_rect,
                theme_name: settings.theme_name,
                auto_hide_ms: Some(1450),
            });
        }
        DeliveryOutcome::Failed(err) => {
            debug::note("warn", format!("dictation deliver: {err}"));
            hud::show(HudShowRequest {
                content: HudContent::Error { message: err },
                mode: settings.hud_position,
                anchor: delivery_target.anchor_rect,
                theme_name: settings.theme_name,
                auto_hide_ms: Some(2400),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_word_matches_whole_word_case_insensitively_and_strips_cleanly() {
        assert_eq!(
            match_and_strip_stop_word("Привет, давай созвонимся, стоп.", "стоп"),
            Some("Привет, давай созвонимся".into())
        );
        assert_eq!(
            match_and_strip_stop_word("Привет мир. Стоп!", "стоп"),
            Some("Привет мир.".into())
        );
        assert_eq!(
            match_and_strip_stop_word("Стоп!", "стоп"),
            Some(String::new())
        );
        assert_eq!(
            match_and_strip_stop_word("Запиши задачу стоп запись!", "стоп запись"),
            Some("Запиши задачу".into())
        );
        // Must NOT trigger inside longer words or when disabled.
        assert_eq!(match_and_strip_stop_word("Налей стопку", "стоп"), None);
        assert_eq!(match_and_strip_stop_word("Это автостоп", "стоп"), None);
        assert_eq!(match_and_strip_stop_word("Стопроцентный", "стоп"), None);
        assert_eq!(match_and_strip_stop_word("Привет стоп", ""), None);
    }

    #[test]
    fn sanitize_live_text_strips_pause_ellipsis_and_stop_prefixes() {
        assert_eq!(sanitize_live_text("Привет...", "стоп"), "Привет");
        assert_eq!(sanitize_live_text("Привет…", "стоп"), "Привет");
        assert_eq!(sanitize_live_text("Привет, стоп", "стоп"), "Привет");
        assert_eq!(
            sanitize_live_text("Запиши задачу стоп", "стоп запись"),
            "Запиши задачу"
        );
        assert_eq!(
            sanitize_live_text("Запиши задачу стоп машина", "стоп запись"),
            "Запиши задачу стоп машина"
        );
    }

    #[test]
    fn select_langs_supports_ru_en_uk_and_auto() {
        assert_eq!(select_langs("ru"), (&["ru"][..], "ru"));
        assert_eq!(select_langs("en"), (&["en"][..], "en"));
        assert_eq!(select_langs("uk"), (&["uk"][..], "uk"));
        assert_eq!(select_langs("auto"), (&["ru", "en"][..], "ru"));
        assert_eq!(select_langs("unknown"), (&["ru"][..], "ru"));
    }

    #[test]
    fn status_serialization_omits_absent_error() {
        let ready = serde_json::to_value(DictationStatus {
            state: "ready".into(),
            error: None,
        })
        .unwrap();
        assert_eq!(ready, serde_json::json!({ "state": "ready" }));

        let failed = serde_json::to_value(DictationStatus {
            state: "error".into(),
            error: Some("boom".into()),
        })
        .unwrap();
        assert_eq!(
            failed,
            serde_json::json!({ "state": "error", "error": "boom" })
        );
    }

    #[test]
    fn inspect_cache_reports_progress_and_ready_state() {
        let root = std::env::temp_dir().join(format!(
            "lumen-dictation-cache-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = root.join("voice-models").join(CACHE_SUBDIR);
        std::fs::create_dir_all(&dir).unwrap();

        let empty = inspect_cache(&root);
        assert!(!empty.ready_on_disk);
        assert_eq!(empty.downloaded_bytes, 0);
        assert_eq!(empty.active_file, ASR_FILE);

        std::fs::write(dir.join(ASR_FILE).with_extension("download"), vec![0u8; 1024]).unwrap();
        let partial = inspect_cache(&root);
        assert!(!partial.ready_on_disk);
        assert_eq!(partial.downloaded_bytes, 1024);
        assert_eq!(partial.active_file, ASR_FILE);

        let _ = std::fs::remove_dir_all(&root);
    }
}
