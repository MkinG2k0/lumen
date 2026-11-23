use std::path::Path;

use tauri::State;

use crate::models::{new_id, now_ms, Note, Snippet};
use crate::state::{guard, AppState, Vault};

pub fn load(root: &Path) -> (Vec<Note>, Vec<Snippet>) {
    let notes = std::fs::read(root.join("notes.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let snippets = std::fs::read(root.join("snippets.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    (notes, snippets)
}

fn write_notes(root: &Path, notes: &[Note]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(notes).map_err(|e| e.to_string())?;
    std::fs::write(root.join("notes.json"), bytes).map_err(|e| e.to_string())
}

fn write_snippets(root: &Path, snippets: &[Snippet]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(snippets).map_err(|e| e.to_string())?;
    std::fs::write(root.join("snippets.json"), bytes).map_err(|e| e.to_string())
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
pub fn notes_delete(state: State<'_, AppState>, id: String) -> Result<Vec<Note>, String> {
    let mut vault = guard(&state.vault);
    vault.notes.retain(|note| note.id != id);
    write_notes(&state.root, &vault.notes)?;
    Ok(vault.notes.clone())
}

#[tauri::command]
pub fn snippets_list(state: State<'_, AppState>) -> Vec<Snippet> {
    guard(&state.vault).snippets.clone()
}

#[tauri::command]
pub fn snippets_add(
    state: State<'_, AppState>,
    title: String,
    body: String,
) -> Result<Vec<Snippet>, String> {
    let title = title.trim().to_string();
    let body = body.trim().to_string();
    if title.is_empty() || body.is_empty() {
        return Err("Нужны название и текст".into());
    }
    let mut vault = guard(&state.vault);
    vault.snippets.insert(
        0,
        Snippet {
            id: new_id(),
            title,
            body,
            created_at: now_ms(),
        },
    );
    vault.snippets.truncate(200);
    write_snippets(&state.root, &vault.snippets)?;
    Ok(vault.snippets.clone())
}

#[tauri::command]
pub fn snippets_delete(state: State<'_, AppState>, id: String) -> Result<Vec<Snippet>, String> {
    let mut vault = guard(&state.vault);
    vault.snippets.retain(|snippet| snippet.id != id);
    write_snippets(&state.root, &vault.snippets)?;
    Ok(vault.snippets.clone())
}
