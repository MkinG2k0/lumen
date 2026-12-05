use std::path::Path;
use std::time::Duration;

use base64::Engine;
use serde_json::Value;
use tauri::State;

use crate::core::models::{new_id, now_ms, ChatMessage, ChatThread, ChatTurn};
use crate::core::state::{guard, AppState, ChatState};
use crate::features::ai::grok::{ensure_session_key, force_refresh_session, SESSION_HELP};

const CHAT: &str = "https://cli-chat-proxy.grok.com/v1/chat/completions";
const MODEL: &str = "grok-4.5";
const CLIENT_VERSION: &str = "1.0.92";
const MIN_CLIENT: (u32, u32, u32) = (1, 0, 13);

pub fn load(root: &Path) -> Vec<ChatThread> {
    std::fs::read(root.join("chats.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(root: &Path, chats: &[ChatThread]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(chats).map_err(|err| err.to_string())?;
    std::fs::write(root.join("chats.json"), bytes).map_err(|err| err.to_string())
}

fn blank() -> ChatThread {
    ChatThread {
        id: new_id(),
        title: "Новый".into(),
        updated_at: now_ms(),
        messages: Vec::new(),
    }
}

fn turn(chats: &[ChatThread], active_id: String) -> ChatTurn {
    ChatTurn {
        chats: chats.to_vec(),
        active_id,
    }
}

fn ensure(chats: &mut Vec<ChatThread>) {
    if chats.is_empty() {
        chats.push(blank());
    }
}

#[tauri::command]
pub fn chats_list(
    state: State<'_, AppState>,
    bag: State<'_, ChatState>,
) -> Result<Vec<ChatThread>, String> {
    crate::core::catalog::require(&state, "chat")?;
    let mut chats = guard(&bag.chats);
    ensure(&mut chats);
    Ok(chats.clone())
}

#[tauri::command]
pub fn chats_new(
    state: State<'_, AppState>,
    bag: State<'_, ChatState>,
) -> Result<ChatTurn, String> {
    crate::core::catalog::require(&state, "chat")?;
    let mut chats = guard(&bag.chats);
    if let Some(existing) = chats.iter().find(|chat| chat.messages.is_empty()) {
        return Ok(turn(&chats, existing.id.clone()));
    }
    let chat = blank();
    let id = chat.id.clone();
    chats.insert(0, chat);
    chats.truncate(24);
    write(&state.root, &chats)?;
    Ok(turn(&chats, id))
}

#[tauri::command]
pub fn chats_delete(
    state: State<'_, AppState>,
    bag: State<'_, ChatState>,
    id: String,
) -> Result<ChatTurn, String> {
    crate::core::catalog::require(&state, "chat")?;
    let mut chats = guard(&bag.chats);
    chats.retain(|chat| chat.id != id);
    if chats.is_empty() {
        chats.push(blank());
    }
    write(&state.root, &chats)?;
    let active = chats[0].id.clone();
    Ok(turn(&chats, active))
}

#[tauri::command]
pub async fn chats_send(
    state: State<'_, AppState>,
    bag: State<'_, ChatState>,
    id: String,
    text: String,
    images: Vec<String>,
) -> Result<ChatTurn, String> {
    let text = text.trim().to_string();
    crate::core::catalog::require(&state, "chat")?;
    let images = clean_images(images)?;
    if text.is_empty() && images.is_empty() {
        return Err("Напиши текст или добавь фото".into());
    }
    if text.chars().count() > 8_000 {
        return Err("Сообщение слишком длинное".into());
    }
    let user = ChatMessage {
        id: new_id(),
        role: "user".into(),
        text,
        images,
        created_at: now_ms(),
    };
    let history = {
        let chats = guard(&bag.chats);
        let chat = chats
            .iter()
            .find(|chat| chat.id == id)
            .ok_or("Чат не найден")?;
        let mut history = chat.messages.clone();
        history.push(user.clone());
        history
    };
    let root = state.root.clone();
    // Keep the long HTTP call off the sync command pool so other IPC stays responsive.
    let reply = tauri::async_runtime::spawn_blocking(move || complete(&root, &history))
        .await
        .map_err(|err| err.to_string())??;
    let assistant = ChatMessage {
        id: new_id(),
        role: "assistant".into(),
        text: reply,
        images: Vec::new(),
        created_at: now_ms(),
    };
    let mut chats = guard(&bag.chats);
    let Some(index) = chats.iter().position(|chat| chat.id == id) else {
        return Err("Чат удалён, пока шёл ответ".into());
    };
    let chat = &mut chats[index];
    if chat.title == "Новый" || chat.title.is_empty() {
        chat.title = title_from(&user.text, !user.images.is_empty());
    }
    chat.updated_at = now_ms();
    chat.messages.push(user);
    chat.messages.push(assistant);
    let overflow = chat.messages.len().saturating_sub(40);
    if overflow > 0 {
        chat.messages.drain(0..overflow);
    }
    let chat = chats.remove(index);
    chats.insert(0, chat);
    chats.truncate(24);
    if let Err(err) = write(&state.root, &chats) {
        if let Some(chat) = chats.first_mut() {
            chat.messages.pop();
            chat.messages.pop();
        }
        return Err(err);
    }
    Ok(turn(&chats, id))
}

fn clean_images(images: Vec<String>) -> Result<Vec<String>, String> {
    if images.len() > 4 {
        return Err("Можно не больше четырёх фото".into());
    }
    images.iter().map(|image| normalize_image(image)).collect()
}

fn normalize_image(raw: &str) -> Result<String, String> {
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

fn title_from(text: &str, has_images: bool) -> String {
    let raw = if text.trim().is_empty() {
        if has_images {
            "Фото"
        } else {
            "Новый"
        }
    } else {
        text.trim()
    };
    let one = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for ch in one.chars().take(42) {
        out.push(ch);
    }
    if one.chars().count() > 42 {
        out.push('…');
    }
    if out.is_empty() {
        "Новый".into()
    } else {
        out
    }
}

fn client_version() -> String {
    installed_version().unwrap_or_else(|| CLIENT_VERSION.to_string())
}

fn installed_version() -> Option<String> {
    let home = std::env::var("USERPROFILE").ok()?;
    let path = std::path::PathBuf::from(home)
        .join(".grok")
        .join("version.json");
    let bytes = std::fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let raw = value.get("version")?.as_str()?.trim();
    acceptable_version(raw).then(|| raw.to_string())
}

fn acceptable_version(raw: &str) -> bool {
    let raw = raw.trim().trim_start_matches('v');
    if raw.is_empty() || raw.contains('-') || raw.contains('+') {
        return false;
    }
    let mut parts = raw.split('.');
    let Some(major) = parts.next().and_then(|item| item.parse::<u32>().ok()) else {
        return false;
    };
    let Some(minor) = parts.next().and_then(|item| item.parse::<u32>().ok()) else {
        return false;
    };
    let Some(patch) = parts.next().and_then(|item| item.parse::<u32>().ok()) else {
        return false;
    };
    parts.next().is_none() && (major, minor, patch) >= MIN_CLIENT
}

fn complete(root: &Path, history: &[ChatMessage]) -> Result<String, String> {
    let mut key = ensure_session_key(root)?;
    for attempt in 0..2 {
        let version = client_version();
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|_| "Запрос к Grok не собрался".to_string())?;
        let response = client
            .post(CHAT)
            .header("Authorization", format!("Bearer {key}"))
            .header("X-XAI-Token-Auth", "xai-grok-cli")
            .header("x-grok-client-version", &version)
            .header("x-grok-model-override", MODEL)
            .header("User-Agent", format!("grok-cli/{version}"))
            .header("Accept", "application/json")
            .json(&serde_json::json!({
                "model": MODEL,
                "stream": false,
                "messages": outbound(history),
            }))
            .send()
            .map_err(|_| "Grok не ответил".to_string())?;
        let status = response.status();
        let body = response
            .text()
            .map_err(|_| "Ответ Grok не читается".to_string())?;
        let code = status.as_u16();
        if (code == 401 || code == 403) && attempt == 0 {
            key = force_refresh_session(root)?;
            continue;
        }
        return read_reply(status, &body);
    }
    Err(SESSION_HELP.into())
}

fn outbound(history: &[ChatMessage]) -> Vec<Value> {
    let mut messages = vec![serde_json::json!({
        "role": "system",
        "content": "Ты в узкой панели Lumen. Отвечай коротко, обычным текстом, на языке пользователя."
    })];
    let start = history.len().saturating_sub(16);
    let window = &history[start..];
    let mut keep = vec![false; window.len()];
    let mut slots = 2u8;
    for (index, message) in window.iter().enumerate().rev() {
        if message.role == "user" && !message.images.is_empty() && slots > 0 {
            keep[index] = true;
            slots -= 1;
        }
    }
    for (index, message) in window.iter().enumerate() {
        let role = if message.role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        messages.push(serde_json::json!({
            "role": role,
            "content": content_of(message, keep[index]),
        }));
    }
    messages
}

fn content_of(message: &ChatMessage, keep_images: bool) -> Value {
    let has_images = !message.images.is_empty();
    if message.role != "user" || !keep_images || !has_images {
        let mut text = message.text.trim().to_string();
        if message.role == "user" && has_images && !keep_images {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str("(раньше в этом сообщении было фото)");
        }
        if text.is_empty() {
            text = "…".into();
        }
        return Value::String(text);
    }
    let text = message.text.trim();
    let mut parts = vec![serde_json::json!({
        "type": "text",
        "text": if text.is_empty() { "Посмотри на фото." } else { text }
    })];
    for image in &message.images {
        parts.push(serde_json::json!({
            "type": "image_url",
            "image_url": { "url": format!("data:image/jpeg;base64,{image}") }
        }));
    }
    Value::Array(parts)
}

fn read_reply(status: reqwest::StatusCode, body: &str) -> Result<String, String> {
    if !status.is_success() {
        return Err(fail_text(status.as_u16(), body));
    }
    if let Some(text) = reply_from_json(body) {
        return Ok(text);
    }
    let streamed = reply_from_sse(body);
    if !streamed.is_empty() {
        return Ok(streamed);
    }
    Err("В ответе нет текста".into())
}

fn fail_text(status: u16, body: &str) -> String {
    if status == 401 || status == 403 {
        return SESSION_HELP.into();
    }
    if let Some(message) = error_message(body) {
        if status == 426 {
            return format!("Версия клиента устарела. {message}");
        }
        return format!("Grok: {message}");
    }
    format!("Grok не ответил ({status})")
}

fn error_message(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let message = value
        .pointer("/error/message")
        .and_then(|item| item.as_str())
        .or_else(|| value.get("error").and_then(|item| item.as_str()))?;
    let message = message.trim();
    (!message.is_empty()).then(|| message.to_string())
}

fn text_of(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(text) = value.as_str() {
        let text = text.trim();
        return (!text.is_empty()).then(|| text.to_string());
    }
    let parts = value.as_array()?;
    let text = parts
        .iter()
        .filter_map(|part| {
            part.get("text")
                .and_then(|item| item.as_str())
                .or_else(|| part.as_str())
        })
        .collect::<String>();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn reply_from_json(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let message = value.pointer("/choices/0/message")?;
    text_of(message.get("content")).or_else(|| text_of(message.get("reasoning_content")))
}

fn reply_from_sse(body: &str) -> String {
    let mut out = String::new();
    for line in body.lines() {
        let Some(data) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(text) = value
            .pointer("/choices/0/delta/content")
            .and_then(|item| item.as_str())
        {
            out.push_str(text);
        } else if let Some(text) = value
            .pointer("/choices/0/message/content")
            .and_then(|item| item.as_str())
        {
            out.push_str(text);
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::{
        acceptable_version, client_version, content_of, fail_text, reply_from_json, reply_from_sse,
        title_from, ChatMessage,
    };

    fn user(text: &str, images: Vec<&str>) -> ChatMessage {
        ChatMessage {
            id: "1".into(),
            role: "user".into(),
            text: text.into(),
            images: images.into_iter().map(str::to_string).collect(),
            created_at: 0,
        }
    }

    #[test]
    fn reads_plain_reply() {
        let body = r#"{"choices":[{"message":{"content":"привет"}}]}"#;
        assert_eq!(reply_from_json(body).as_deref(), Some("привет"));
    }

    #[test]
    fn reads_sse_deltas() {
        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"при\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"вет\"}}]}\n\ndata: [DONE]\n";
        assert_eq!(reply_from_sse(body), "привет");
    }

    #[test]
    fn photo_becomes_image_url() {
        let value = content_of(&user("что это", vec!["abc"]), true);
        let url = value
            .get(1)
            .and_then(|part| part.pointer("/image_url/url"))
            .and_then(|item| item.as_str())
            .unwrap_or("");
        assert_eq!(url, "data:image/jpeg;base64,abc");
    }

    #[test]
    fn old_photo_becomes_note() {
        let value = content_of(&user("смотри", vec!["abc"]), false);
        assert_eq!(
            value.as_str(),
            Some("смотри\n(раньше в этом сообщении было фото)")
        );
    }

    #[test]
    fn title_is_one_short_line() {
        assert_eq!(title_from("  первая\nстрока  ", false), "первая строка");
        assert_eq!(title_from("", true), "Фото");
    }

    #[test]
    fn auth_error_is_plain() {
        assert!(fail_text(401, "{}").contains("grok login"));
    }

    #[test]
    fn outdated_client_explains_426() {
        let body = r#"{"error":"Your Grok CLI version (0.2.101) is outdated. Please update to version 1.0.13 or later"}"#;
        let text = fail_text(426, body);
        assert!(text.contains("1.0.13"));
        assert!(text.contains("устарела"));
    }

    #[test]
    fn client_version_meets_proxy_floor() {
        assert!(acceptable_version("1.0.92"));
        assert!(acceptable_version("1.0.13"));
        assert!(!acceptable_version("0.2.101"));
        assert!(!acceptable_version("1.0.13-rc1"));
        assert!(acceptable_version(&client_version()));
    }
}
