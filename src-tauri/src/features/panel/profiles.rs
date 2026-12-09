use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::core::models::{new_id, PanelLayout};
use crate::core::state::{guard, AppState, PanelState};
use crate::features::panel::layout::{self, showcase_layout};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Profile {
    id: String,
    name: String,
    layout: PanelLayout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileFile {
    active: String,
    items: Vec<Profile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileIndex {
    pub active: String,
    pub items: Vec<ProfileEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileBundle {
    pub active: String,
    pub items: Vec<ProfileEntry>,
    pub layout: PanelLayout,
}

fn path_of(root: &Path) -> std::path::PathBuf {
    root.join("profiles.json")
}

fn clip_name(value: &str) -> String {
    let name = value
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .take(24)
        .collect::<String>()
        .trim()
        .to_string();
    if name.is_empty() {
        "Профиль".into()
    } else {
        name
    }
}

fn index_of(file: &ProfileFile) -> ProfileIndex {
    ProfileIndex {
        active: file.active.clone(),
        items: file
            .items
            .iter()
            .map(|item| ProfileEntry {
                id: item.id.clone(),
                name: item.name.clone(),
            })
            .collect(),
    }
}

fn read(root: &Path) -> ProfileFile {
    std::fs::read(path_of(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|file: &ProfileFile| !file.items.is_empty())
        .unwrap_or_else(|| ProfileFile {
            active: "desk".into(),
            items: Vec::new(),
        })
}

fn write(root: &Path, file: &ProfileFile) {
    if let Ok(bytes) = serde_json::to_vec_pretty(file) {
        let _ = std::fs::write(path_of(root), bytes);
    }
}

pub fn ensure(root: &Path, current: &PanelLayout) {
    if path_of(root).exists() {
        return;
    }
    let file = ProfileFile {
        active: "desk".into(),
        items: vec![
            Profile {
                id: "desk".into(),
                name: "Стол".into(),
                layout: current.clone(),
            },
            Profile {
                id: "gallery".into(),
                name: "Все карточки".into(),
                layout: showcase_layout(current),
            },
        ],
    };
    write(root, &file);
}

pub fn remember(root: &Path, layout: &PanelLayout) {
    let mut file = read(root);
    if file.items.is_empty() {
        return;
    }
    if let Some(item) = file.items.iter_mut().find(|item| item.id == file.active) {
        item.layout = layout.clone();
        write(root, &file);
    }
}

fn publish(
    root: &Path,
    panel: &PanelState,
    layout: PanelLayout,
    file: ProfileFile,
) -> ProfileBundle {
    layout::store(root, &layout).ok();
    *guard(&panel.layout) = layout.clone();
    {
        let mut rev = guard(&panel.rev);
        *rev = rev.saturating_add(1);
    }
    *guard(&panel.page_req) = Some(0);
    let bundle = ProfileBundle {
        active: file.active.clone(),
        items: index_of(&file).items,
        layout,
    };
    write(root, &file);
    bundle
}

#[tauri::command]
pub fn panel_profiles(state: State<'_, AppState>, panel: State<'_, PanelState>) -> ProfileIndex {
    ensure(&state.root, &guard(&panel.layout));
    index_of(&read(&state.root))
}

#[tauri::command]
pub fn panel_profile_use(
    state: State<'_, AppState>,
    panel: State<'_, PanelState>,
    id: String,
) -> Result<PanelLayout, String> {
    let mut file = read(&state.root);
    let layout = file
        .items
        .iter()
        .find(|item| item.id == id)
        .map(|item| item.layout.clone())
        .ok_or_else(|| "Нет такого профиля".to_string())?;
    let layout = layout::normalize(layout)?;
    file.active = id;
    if let Some(item) = file.items.iter_mut().find(|item| item.id == file.active) {
        item.layout = layout.clone();
    }
    Ok(publish(&state.root, &panel, layout, file).layout)
}

#[tauri::command]
pub fn panel_profile_create(
    state: State<'_, AppState>,
    panel: State<'_, PanelState>,
    name: String,
    layout: PanelLayout,
) -> Result<ProfileBundle, String> {
    let layout = layout::normalize(layout)?;
    let mut file = read(&state.root);
    if file.items.len() >= 12 {
        return Err("Не больше 12 профилей".into());
    }
    let id = new_id();
    file.items.push(Profile {
        id: id.clone(),
        name: clip_name(&name),
        layout: layout.clone(),
    });
    file.active = id;
    Ok(publish(&state.root, &panel, layout, file))
}
