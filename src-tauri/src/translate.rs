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

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent("Mozilla/5.0 Lumen/0.1")
        .build()
        .map_err(|e| e.to_string())
}

fn parse_google(json: &serde_json::Value) -> Option<String> {
    let segments = json.get(0)?.as_array()?;
    let mut out = String::new();
    for segment in segments {
        if let Some(piece) = segment.get(0).and_then(|item| item.as_str()) {
            out.push_str(piece);
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn translate_google(
    client: &reqwest::blocking::Client,
    text: &str,
    target: &str,
) -> Result<String, String> {
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        urlencoding::encode(target),
        urlencoding::encode(text)
    );
    let body: serde_json::Value = client
        .get(url)
        .send()
        .map_err(|e| format!("Переводчик не ответил: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Google Translate вернул ошибку: {e}"))?
        .json()
        .map_err(|e| format!("Ответ переводчика не читается: {e}"))?;
    parse_google(&body).ok_or_else(|| "Пустой ответ Google Translate".into())
}

fn translate_mymemory(
    client: &reqwest::blocking::Client,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String, String> {
    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={}|{}",
        urlencoding::encode(text),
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
    Ok(value)
}

pub fn translate_chunk(text: &str, source: &str, target: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let from = if source == "auto" {
        guess(text)
    } else {
        source
    };
    let mut to = target;
    if from == to {
        to = if from == "ru" { "en" } else { "ru" };
    }
    let client = client()?;
    match translate_google(&client, text, to) {
        Ok(value) => Ok(value),
        Err(google_err) => translate_mymemory(&client, text, from, to).map_err(|memory_err| {
            format!("{google_err}; запасной сервис: {memory_err}")
        }),
    }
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
    let mut translated = String::new();
    for piece in pieces(text) {
        if piece == "\n\n" {
            translated.push_str("\n\n");
            continue;
        }
        let value = translate_chunk(piece.trim(), &source, &target)?;
        if !translated.is_empty() && !translated.ends_with("\n\n") {
            translated.push(' ');
        }
        translated.push_str(&value);
    }
    Ok(translated.trim().to_string())
}
