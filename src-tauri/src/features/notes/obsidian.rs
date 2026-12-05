use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine;
use serde::Serialize;
use tauri::State;

use crate::core::models::{now_ms, ClipDisk};
use crate::core::state::{guard, AppState, ClipboardState};

const SKIP_DIRS: &[&str] = &[".obsidian", ".trash", ".git", "node_modules"];
const MAX_ASSET_BYTES: u64 = 12 * 1024 * 1024;
const NOTES_CACHE_FOR: Duration = Duration::from_secs(25);

struct NotesCache {
    root: PathBuf,
    at: Instant,
    notes: Vec<ObsidianNote>,
}

fn notes_cache() -> &'static Mutex<Option<NotesCache>> {
    static CACHE: OnceLock<Mutex<Option<NotesCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn invalidate_notes_cache() {
    if let Ok(mut guard) = notes_cache().lock() {
        *guard = None;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsidianNote {
    pub path: String,
    pub name: String,
    pub modified_at: i64,
}

fn vault_root(state: &AppState) -> Result<PathBuf, String> {
    let prefs = guard(&state.prefs);
    let raw = prefs.obsidian_path.trim();
    if raw.is_empty() {
        return Err("Укажи путь к vault Obsidian в настройках".into());
    }
    let root = PathBuf::from(raw);
    if !root.is_dir() {
        return Err(format!("Папка vault не найдена: {raw}"));
    }
    Ok(root)
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn skip_dir(name: &str) -> bool {
    SKIP_DIRS.iter().any(|skip| name.eq_ignore_ascii_case(skip))
}

fn collect_notes(root: &Path, dir: &Path, out: &mut Vec<ObsidianNote>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Не прочитать vault: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if skip_dir(&name) {
                continue;
            }
            collect_notes(root, &path, out)?;
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| "Заметка вне vault".to_string())?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let title = rel
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let modified_at = entry.metadata().ok().as_ref().map(modified_ms).unwrap_or(0);
        out.push(ObsidianNote {
            path: rel_str,
            name: title,
            modified_at,
        });
    }
    Ok(())
}

fn ensure_inside(root: &Path, full: &Path) -> Result<PathBuf, String> {
    let canon_root = root
        .canonicalize()
        .map_err(|e| format!("Vault недоступен: {e}"))?;
    let canon = full
        .canonicalize()
        .map_err(|e| format!("Файл недоступен: {e}"))?;
    if !canon.starts_with(&canon_root) {
        return Err("Файл вне vault".into());
    }
    Ok(canon)
}

fn resolve_under(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return Err("Путь пустой".into());
    }
    let candidate = PathBuf::from(&trimmed);
    if candidate.is_absolute() {
        return Err("Нужен относительный путь внутри vault".into());
    }
    for part in candidate.components() {
        match part {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if skip_dir(&s) {
                    return Err("Эта папка недоступна".into());
                }
            }
            Component::CurDir => {}
            _ => return Err("Неверный путь".into()),
        }
    }
    Ok(root.join(candidate))
}

fn resolve_note(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let full = resolve_under(root, rel)?;
    if !rel.trim().to_ascii_lowercase().ends_with(".md") {
        return Err("Только файлы .md".into());
    }
    if full.exists() {
        return ensure_inside(root, &full);
    }
    Ok(full)
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("bmp") => "image/bmp",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".webp")
        || lower.ends_with(".svg")
        || lower.ends_with(".bmp")
        || lower.ends_with(".avif")
}

fn find_by_name(
    root: &Path,
    dir: &Path,
    needle: &str,
    out: &mut Option<PathBuf>,
) -> Result<(), String> {
    if out.is_some() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("Не прочитать vault: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if skip_dir(&name) {
                continue;
            }
            find_by_name(root, &path, needle, out)?;
            continue;
        }
        if name.eq_ignore_ascii_case(needle) {
            *out = Some(path);
            return Ok(());
        }
    }
    Ok(())
}

fn resolve_asset(root: &Path, name: &str, from_note: Option<&str>) -> Result<PathBuf, String> {
    let trimmed = name.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return Err("Имя файла пустое".into());
    }
    if trimmed.contains("..") {
        return Err("Неверный путь вложения".into());
    }

    if trimmed.contains('/') {
        let full = resolve_under(root, &trimmed)?;
        if full.is_file() {
            return ensure_inside(root, &full);
        }
        return Err(format!("Файл не найден: {trimmed}"));
    }

    let file_name = Path::new(&trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed.as_str())
        .to_string();

    if let Some(note_rel) = from_note {
        if let Ok(note_path) = resolve_note(root, note_rel) {
            if let Some(parent) = note_path.parent() {
                let beside = parent.join(&file_name);
                if beside.is_file() {
                    return ensure_inside(root, &beside);
                }
            }
        }
    }

    let mut found = None;
    find_by_name(root, root, &file_name, &mut found)?;
    match found {
        Some(path) => ensure_inside(root, &path),
        None => Err(format!("Файл не найден: {file_name}")),
    }
}

fn is_reserved_windows_name(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem).trim();
    let upper = base.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_stem(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let muted: String = line
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = muted.trim_matches(|ch| ch == '.' || ch == ' ');
    let cut: String = trimmed.chars().take(72).collect();
    if cut.is_empty() {
        format!("clip-{}", now_ms())
    } else if is_reserved_windows_name(&cut) {
        format!("note-{cut}")
    } else {
        cut
    }
}

fn unique_path(root: &Path, stem: &str) -> PathBuf {
    let base = root.join(format!("{stem}.md"));
    if !base.exists() {
        return base;
    }
    for i in 2..1000 {
        let next = root.join(format!("{stem}-{i}.md"));
        if !next.exists() {
            return next;
        }
    }
    root.join(format!("{stem}-{}.md", now_ms()))
}

fn unique_file(root: &Path, stem: &str, ext: &str) -> PathBuf {
    let base = root.join(format!("{stem}.{ext}"));
    if !base.exists() {
        return base;
    }
    for i in 2..1000 {
        let next = root.join(format!("{stem}-{i}.{ext}"));
        if !next.exists() {
            return next;
        }
    }
    root.join(format!("{stem}-{}.{ext}", now_ms()))
}

fn rel_inside(root: &Path, full: &Path) -> Result<String, String> {
    if let Ok(rel) = full.strip_prefix(root) {
        return Ok(rel.to_string_lossy().replace('\\', "/"));
    }
    let canon_root = root
        .canonicalize()
        .map_err(|e| format!("Vault недоступен: {e}"))?;
    let canon_full = full
        .canonicalize()
        .map_err(|e| format!("Файл недоступен: {e}"))?;
    canon_full
        .strip_prefix(&canon_root)
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .map_err(|_| "Заметка вне vault".to_string())
}

fn note_from_file(root: &Path, full: &Path) -> Result<ObsidianNote, String> {
    let rel = rel_inside(root, full)?;
    let name = Path::new(&rel)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel.clone());
    let modified_at = fs::metadata(full)
        .ok()
        .as_ref()
        .map(modified_ms)
        .unwrap_or_else(now_ms);
    Ok(ObsidianNote {
        path: rel,
        name,
        modified_at,
    })
}

fn last_note_file(root: &Path) -> Result<PathBuf, String> {
    let mut notes = Vec::new();
    collect_notes(root, root, &mut notes)?;
    notes.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| a.path.cmp(&b.path))
    });
    let first = notes
        .first()
        .ok_or_else(|| "В vault ещё нет заметок".to_string())?;
    let full = resolve_under(root, &first.path)?;
    if !full.is_file() {
        return Err("Последняя заметка не найдена".into());
    }
    let _ = ensure_inside(root, &full)?;
    Ok(full)
}

fn append_block(full: &Path, block: &str) -> Result<(), String> {
    let mut body = fs::read_to_string(full).map_err(|e| format!("Не прочитать заметку: {e}"))?;
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    if !body.is_empty() {
        body.push('\n');
    }
    body.push_str(block.trim_end());
    body.push('\n');
    fs::write(full, body).map_err(|e| format!("Не записать заметку: {e}"))
}

fn copy_clip_image(app_root: &Path, vault: &Path, clip: &ClipDisk) -> Result<String, String> {
    let raw_name = clip
        .image_file
        .as_deref()
        .ok_or_else(|| "У записи нет файла изображения".to_string())?;
    let name = Path::new(raw_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or_else(|| "Неверное имя файла изображения".to_string())?;
    let src = app_root.join("images").join(name);
    if !src.is_file() {
        return Err("Файл изображения не найден".into());
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let dest = unique_file(vault, &format!("lumen-{}", now_ms()), &ext);
    fs::copy(&src, &dest).map_err(|e| format!("Не скопировать изображение: {e}"))?;
    dest.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| "Неверное имя файла".to_string())
}

#[tauri::command]
pub fn obsidian_list(state: State<'_, AppState>) -> Result<Vec<ObsidianNote>, String> {
    crate::core::catalog::require(&state, "obsidian")?;
    let root = vault_root(&state)?;
    if let Ok(guard) = notes_cache().lock() {
        if let Some(cache) = guard.as_ref() {
            if cache.root == root && cache.at.elapsed() < NOTES_CACHE_FOR {
                return Ok(cache.notes.clone());
            }
        }
    }
    let mut notes = Vec::new();
    collect_notes(&root, &root, &mut notes)?;
    notes.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| a.path.cmp(&b.path))
    });
    if let Ok(mut guard) = notes_cache().lock() {
        *guard = Some(NotesCache {
            root,
            at: Instant::now(),
            notes: notes.clone(),
        });
    }
    Ok(notes)
}

#[tauri::command]
pub fn obsidian_read(state: State<'_, AppState>, path: String) -> Result<String, String> {
    crate::core::catalog::require(&state, "obsidian")?;
    let root = vault_root(&state)?;
    let full = resolve_note(&root, &path)?;
    fs::read_to_string(&full).map_err(|e| format!("Не прочитать заметку: {e}"))
}

#[tauri::command]
pub fn obsidian_write(
    state: State<'_, AppState>,
    path: String,
    text: String,
) -> Result<(), String> {
    crate::core::catalog::require(&state, "obsidian")?;
    if text.trim().is_empty() {
        return Err("Заметка пустая".into());
    }
    let root = vault_root(&state)?;
    let full = resolve_note(&root, &path)?;
    if !full.is_file() {
        return Err("Заметка не найдена".into());
    }
    fs::write(&full, &text).map_err(|e| format!("Не записать заметку: {e}"))?;
    invalidate_notes_cache();
    Ok(())
}

#[tauri::command]
pub fn obsidian_asset(
    state: State<'_, AppState>,
    name: String,
    from_note: Option<String>,
) -> Result<String, String> {
    crate::core::catalog::require(&state, "obsidian")?;
    let root = vault_root(&state)?;
    let full = resolve_asset(&root, &name, from_note.as_deref())?;
    if !is_image_name(
        &full
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    ) {
        return Err("Поддерживаются только изображения".into());
    }
    let meta = fs::metadata(&full).map_err(|e| format!("Не прочитать файл: {e}"))?;
    if meta.len() > MAX_ASSET_BYTES {
        return Err("Файл слишком большой для предпросмотра".into());
    }
    let bytes = fs::read(&full).map_err(|e| format!("Не прочитать файл: {e}"))?;
    let mime = mime_for(&full);
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[tauri::command]
pub fn obsidian_create_from_text(
    state: State<'_, AppState>,
    text: String,
    title: Option<String>,
) -> Result<ObsidianNote, String> {
    crate::core::catalog::require(&state, "obsidian")?;
    let body = text.trim_end().to_string();
    if body.trim().is_empty() {
        return Err("Текст пустой".into());
    }
    let root = vault_root(&state)?;
    let stem = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_stem)
        .unwrap_or_else(|| sanitize_stem(&body));
    let full = unique_path(&root, &stem);
    fs::write(&full, format!("{body}\n")).map_err(|e| format!("Не записать заметку: {e}"))?;
    invalidate_notes_cache();
    note_from_file(&root, &full)
}

#[tauri::command]
pub fn obsidian_from_clip(
    state: State<'_, AppState>,
    clips: State<'_, ClipboardState>,
    id: String,
    to_last: bool,
) -> Result<ObsidianNote, String> {
    crate::core::catalog::require(&state, "obsidian")?;
    crate::core::catalog::require(&state, "clipboard")?;
    let clip = {
        let store = guard(&clips.clips);
        store
            .items
            .iter()
            .find(|item| item.id == id)
            .cloned()
            .ok_or_else(|| "Запись буфера не найдена".to_string())?
    };
    let root = vault_root(&state)?;

    let block = if clip.kind == "image" {
        let file_name = copy_clip_image(&state.root, &root, &clip)?;
        format!("![[{file_name}]]")
    } else {
        let text = clip
            .text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Текст пустой".to_string())?;
        text.to_string()
    };

    if to_last {
        let full = last_note_file(&root)?;
        append_block(&full, &block)?;
        invalidate_notes_cache();
        return note_from_file(&root, &full);
    }

    let stem = if clip.kind == "image" {
        format!("clip-{}", now_ms())
    } else {
        sanitize_stem(&block)
    };
    let full = unique_path(&root, &stem);
    fs::write(&full, format!("{block}\n")).map_err(|e| format!("Не записать заметку: {e}"))?;
    invalidate_notes_cache();
    note_from_file(&root, &full)
}

#[cfg(test)]
mod tests {
    use super::sanitize_stem;

    #[test]
    fn reserved_device_names_are_prefixed() {
        assert_eq!(sanitize_stem("CON"), "note-CON");
        assert_eq!(sanitize_stem("nul.txt"), "note-nul.txt");
        assert_eq!(sanitize_stem("COM1"), "note-COM1");
        assert_eq!(sanitize_stem("lpt9"), "note-lpt9");
        assert_eq!(sanitize_stem("normal title"), "normal title");
    }
}
