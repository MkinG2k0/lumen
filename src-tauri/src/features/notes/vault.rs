use std::path::{Path, PathBuf};

use base64::Engine;
use tauri::State;

use crate::core::models::{new_id, now_ms, Note};
use crate::core::state::{guard, AppState, NotesState};

fn safe_basename(raw: &str) -> Option<String> {
    let name = Path::new(raw).file_name()?.to_str()?.trim();
    (!name.is_empty() && name != "." && name != "..").then(|| name.to_string())
}

pub fn load(root: &Path) -> Vec<Note> {
    let mut notes: Vec<Note> = std::fs::read(root.join("notes.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Note>>(&bytes).ok())
        .unwrap_or_default();
    for note in &mut notes {
        note.image_file = note.image_file.as_deref().and_then(safe_basename);
    }
    notes
}

fn note_images_dir(root: &Path) -> PathBuf {
    root.join("note-images")
}

fn image_file_name(id: &str) -> String {
    format!("{id}.jpg")
}

fn normalize_note_image(raw: &str) -> Result<String, String> {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    let data = if let Some(rest) = compact.strip_prefix("data:") {
        rest.split_once(',')
            .map(|(_, item)| item.to_string())
            .unwrap_or(compact)
    } else {
        compact
    };
    if data.len() > 2_000_000 {
        return Err("Фото слишком большое".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&data)
        .map_err(|_| "Фото не прочиталось".to_string())?;
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err("Фото не прочиталось".into());
    }
    Ok(data)
}

fn write_note_image(root: &Path, id: &str, raw: &str) -> Result<String, String> {
    let data = normalize_note_image(raw)?;
    let dir = note_images_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = image_file_name(id);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&data)
        .map_err(|_| "Фото не прочиталось".to_string())?;
    std::fs::write(dir.join(&name), bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

fn delete_note_image(root: &Path, name: &str) {
    if let Some(safe) = safe_basename(name) {
        let path = note_images_dir(root).join(safe);
        let _ = std::fs::remove_file(path);
    }
}

fn read_image_data_url(root: &Path, file: &str) -> Option<String> {
    let safe = safe_basename(file)?;
    let bytes = std::fs::read(note_images_dir(root).join(safe)).ok()?;
    if bytes.len() < 4 {
        return None;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/jpeg;base64,{b64}"))
}

pub(crate) fn enrich_note(root: &Path, note: &mut Note) {
    note.image = note
        .image_file
        .as_ref()
        .and_then(|file| read_image_data_url(root, file));
}

fn enrich_all(root: &Path, notes: &mut [Note]) {
    for note in notes {
        enrich_note(root, note);
    }
}

pub(crate) fn note_content(text: &str, has_image: bool) -> Result<String, String> {
    let text = text.trim().to_string();
    if text.is_empty() && !has_image {
        Err("Заметка пустая".into())
    } else {
        Ok(text)
    }
}

pub(crate) fn insert_note(notes: &mut Vec<Note>, text: String) -> String {
    let id = new_id();
    notes.insert(
        0,
        Note {
            id: id.clone(),
            text,
            created_at: now_ms(),
            image_file: None,
            image: None,
        },
    );
    notes.truncate(200);
    id
}

pub(crate) fn update_note(
    notes: &mut Vec<Note>,
    root: &Path,
    id: &str,
    text: String,
    image: Option<String>,
    remove_image: bool,
) -> Result<(), String> {
    let Some(note) = notes.iter_mut().find(|note| note.id == id) else {
        return Err("Заметка не найдена".into());
    };
    let will_have_image = if remove_image {
        false
    } else if image.is_some() {
        true
    } else {
        note.image_file.is_some()
    };
    note_content(&text, will_have_image)?;
    note.text = text;
    if remove_image {
        if let Some(old) = note.image_file.take() {
            delete_note_image(root, &old);
        }
    } else if let Some(raw) = image {
        write_note_image(root, &note.id, &raw)?;
        note.image_file = Some(image_file_name(&note.id));
    }
    Ok(())
}

pub(crate) fn delete_note(notes: &mut Vec<Note>, root: &Path, id: &str) {
    if let Some(index) = notes.iter().position(|note| note.id == id) {
        if let Some(file) = notes[index].image_file.take() {
            delete_note_image(root, &file);
        }
        notes.remove(index);
    }
}

fn write_notes(root: &Path, notes: &[Note]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(notes).map_err(|e| e.to_string())?;
    std::fs::write(root.join("notes.json"), bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn notes_list(
    state: State<'_, AppState>,
    notes: State<'_, NotesState>,
) -> Result<Vec<Note>, String> {
    crate::core::catalog::require(&state, "notes")?;
    let mut bag = guard(&notes.notes).clone();
    enrich_all(&state.root, &mut bag);
    Ok(bag)
}

#[tauri::command]
pub fn notes_add(
    state: State<'_, AppState>,
    notes: State<'_, NotesState>,
    text: String,
    image: Option<String>,
) -> Result<Vec<Note>, String> {
    crate::core::catalog::require(&state, "notes")?;
    let has_image = image.is_some();
    let text = note_content(&text, has_image)?;
    let mut bag = guard(&notes.notes);
    let id = insert_note(&mut bag, text);
    if let Some(raw) = image {
        write_note_image(&state.root, &id, &raw)?;
        if let Some(note) = bag.iter_mut().find(|note| note.id == id) {
            note.image_file = Some(image_file_name(&id));
        }
    }
    write_notes(&state.root, &bag)?;
    let mut out = bag.clone();
    enrich_all(&state.root, &mut out);
    Ok(out)
}

#[tauri::command]
pub fn notes_update(
    state: State<'_, AppState>,
    notes: State<'_, NotesState>,
    id: String,
    text: String,
    image: Option<String>,
    remove_image: Option<bool>,
) -> Result<Vec<Note>, String> {
    crate::core::catalog::require(&state, "notes")?;
    let remove_image = remove_image.unwrap_or(false);
    let mut bag = guard(&notes.notes);
    update_note(&mut bag, &state.root, &id, text, image, remove_image)?;
    write_notes(&state.root, &bag)?;
    let mut out = bag.clone();
    enrich_all(&state.root, &mut out);
    Ok(out)
}

#[tauri::command]
pub fn notes_delete(
    state: State<'_, AppState>,
    notes: State<'_, NotesState>,
    id: String,
) -> Result<Vec<Note>, String> {
    crate::core::catalog::require(&state, "notes")?;
    let mut bag = guard(&notes.notes);
    delete_note(&mut bag, &state.root, &id);
    write_notes(&state.root, &bag)?;
    let mut out = bag.clone();
    enrich_all(&state.root, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{delete_note, insert_note, load, note_content, update_note, write_notes};

    #[test]
    fn blank_note_is_rejected() {
        assert!(note_content("   ", false).is_err());
        assert_eq!(note_content("  hi ", false).unwrap(), "hi");
        assert_eq!(note_content("", true).unwrap(), "");
    }

    #[test]
    fn notes_roundtrip_and_edit() {
        let root = std::env::temp_dir().join(format!("lumen-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert!(load(&root).is_empty());
        let mut notes = Vec::new();
        insert_note(&mut notes, "one".into());
        insert_note(&mut notes, "two".into());
        assert_eq!(notes[0].text, "two");
        let id = notes[1].id.clone();
        update_note(&mut notes, &root, &id, "one+".into(), None, false).unwrap();
        assert!(update_note(&mut notes, &root, "missing", "x".into(), None, false).is_err());
        write_notes(&root, &notes).unwrap();
        let loaded = load(&root);
        assert_eq!(loaded.len(), 2);
        delete_note(&mut notes, &root, &id);
        assert_eq!(notes.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn note_list_caps_at_200() {
        let mut notes = Vec::new();
        for index in 0..205 {
            insert_note(&mut notes, format!("{index}"));
        }
        assert_eq!(notes.len(), 200);
        assert_eq!(notes[0].text, "204");
    }
}
