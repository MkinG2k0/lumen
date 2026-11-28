use std::path::Path;

use tauri::State;

use crate::models::{new_id, now_ms, Note};
use crate::state::{guard, AppState, Vault};

pub fn load(root: &Path) -> Vec<Note> {
    std::fs::read(root.join("notes.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_notes(root: &Path, notes: &[Note]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(notes).map_err(|e| e.to_string())?;
    std::fs::write(root.join("notes.json"), bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn notes_list(state: State<'_, AppState>) -> Vec<Note> {
    guard(&state.vault).notes.clone()
}

#[tauri::command]
pub fn notes_add(state: State<'_, AppState>, text: String) -> Result<Vec<Note>, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Заметка пустая".into());
    }
    let mut vault: std::sync::MutexGuard<'_, Vault> = guard(&state.vault);
    vault.notes.insert(
        0,
        Note {
            id: new_id(),
            text,
            created_at: now_ms(),
        },
    );
    vault.notes.truncate(200);
    write_notes(&state.root, &vault.notes)?;
    Ok(vault.notes.clone())
}

#[tauri::command]
pub fn notes_update(
    state: State<'_, AppState>,
    id: String,
    text: String,
) -> Result<Vec<Note>, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Заметка пустая".into());
    }
    let mut vault = guard(&state.vault);
    let Some(note) = vault.notes.iter_mut().find(|note| note.id == id) else {
        return Err("Заметка не найдена".into());
    };
    note.text = text;
    write_notes(&state.root, &vault.notes)?;
    Ok(vault.notes.clone())
}

#[tauri::command]
pub fn notes_delete(state: State<'_, AppState>, id: String) -> Result<Vec<Note>, String> {
    let mut vault = guard(&state.vault);
    vault.notes.retain(|note| note.id != id);
    write_notes(&state.root, &vault.notes)?;
    Ok(vault.notes.clone())
}
