use std::time::Duration;

const LANGS: &[&str] = &["ru", "en", "de", "fr", "es", "uk", "zh-CN", "ja"];

fn allowed(code: &str) -> bool {
    code == "auto" || LANGS.contains(&code)
}

fn guess(text: &str) -> &'static str {
    let cyrillic = text
        .chars()
        .filter(|ch| ('\u{0400}'..='\u{04FF}').contains(ch))
        .count();
    let letters = text.chars().filter(|ch| ch.is_alphabetic()).count().max(1);
    if cyrillic * 4 > letters {
        "ru"
    } else {
        "en"
    }
}

fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split("\n\n") {
        let mut buf = String::new();
        for word in paragraph.split_inclusive(char::is_whitespace) {
            if buf.chars().count() + word.chars().count() > 420 && !buf.is_empty() {
                out.push(std::mem::take(&mut buf));
            }
            buf.push_str(word);
        }
        if !buf.trim().is_empty() {
            out.push(buf);
        }
        out.push("\n\n".into());
    }
    if out.last().is_some_and(|item| item == "\n\n") {
        out.pop();
    }
    out
}

#[tauri::command]
pub fn translate_text(text: String, source: String, target: String) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Вставьте текст".into());
    }
    if text.chars().count() > 8000 {
        return Err("Текст длиннее 8000 знаков".into());
    }
    if !allowed(&source) || !allowed(&target) || target == "auto" {
        return Err("Неизвестная пара языков".into());
    }
    let from = if source == "auto" { guess(text) } else { source.as_str() };
    let mut to = target.as_str();
    if from == to {
        to = if from == "ru" { "en" } else { "ru" };
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let mut translated = String::new();
    for piece in pieces(text) {
        if piece == "\n\n" {
            translated.push_str("\n\n");
            continue;
        }
        let url = format!(
            "https://api.mymemory.translated.net/get?q={}&langpair={}|{}",
            urlencoding::encode(piece.trim()),
            from,
            to
        );
        let body: serde_json::Value = client
            .get(url)
            .send()
            .map_err(|e| format!("Переводчик не ответил: {e}"))?
            .json()
            .map_err(|e| format!("Ответ переводчика не читается: {e}"))?;
        let value = body
            .pointer("/responseData/translatedText")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if value.contains("MYMEMORY WARNING") || value.is_empty() {
            return Err("Лимит бесплатного перевода на сегодня закончился".into());
        }
        if !translated.is_empty() && !translated.ends_with("\n\n") {
            translated.push(' ');
        }
        translated.push_str(&value);
    }
    Ok(translated.trim().to_string())
}
