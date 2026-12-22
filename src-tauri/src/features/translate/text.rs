use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::core::state::AppState;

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

fn resolve_langs(text: &str, source: &str, target: &str) -> (String, String) {
    let from = if source == "auto" {
        guess(text).to_string()
    } else {
        source.to_string()
    };
    let to = if from == target {
        if from == "ru" { "en" } else { "ru" }.to_string()
    } else {
        target.to_string()
    };
    (from, to)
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
    parse_mymemory(&body)
}

fn parse_mymemory(body: &serde_json::Value) -> Result<String, String> {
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
    let (from, to) = resolve_langs(text, source, target);
    let client = client()?;
    match translate_google(&client, text, &to) {
        Ok(value) => Ok(value),
        Err(google_err) => translate_mymemory(&client, text, &from, &to)
            .map_err(|memory_err| format!("{google_err}; запасной сервис: {memory_err}")),
    }
}

fn compose<F>(text: &str, source: &str, target: &str, mut chunk: F) -> Result<String, String>
where
    F: FnMut(&str, &str, &str) -> Result<String, String>,
{
    let text = text.trim();
    if text.is_empty() {
        return Err("Вставьте текст".into());
    }
    if text.chars().count() > 8000 {
        return Err("Текст длиннее 8000 знаков".into());
    }
    if !allowed(source) || !allowed(target) || target == "auto" {
        return Err("Неизвестная пара языков".into());
    }
    let mut translated = String::new();
    for piece in pieces(text) {
        if piece == "\n\n" {
            translated.push_str("\n\n");
            continue;
        }
        let value = chunk(piece.trim(), source, target)?;
        if !translated.is_empty() && !translated.ends_with("\n\n") {
            translated.push(' ');
        }
        translated.push_str(&value);
    }
    Ok(translated.trim().to_string())
}

#[tauri::command]
pub async fn translate_text(
    app: AppHandle,
    text: String,
    source: String,
    target: String,
) -> Result<String, String> {
    {
        let state = app.state::<AppState>();
        crate::core::catalog::require(&state, "translate")?;
    }
    crate::shell::off_ui(move || compose(&text, &source, &target, translate_chunk)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(text: &str, source: &str, target: &str) -> Result<String, String> {
        Ok(format!("{source}>{target}:{text}"))
    }

    #[test]
    fn guesses_cyrillic_as_russian() {
        assert_eq!(guess("Привет, мир"), "ru");
        assert_eq!(guess("Hello, world"), "en");
        assert_eq!(guess("ok да"), "ru");
        assert_eq!(guess("hello я"), "en");
        assert_eq!(guess("12345"), "en");
    }

    #[test]
    fn flips_pair_when_source_matches_target() {
        assert_eq!(
            resolve_langs("Привет", "auto", "ru"),
            ("ru".into(), "en".into())
        );
        assert_eq!(
            resolve_langs("Hello", "auto", "ru"),
            ("en".into(), "ru".into())
        );
        assert_eq!(
            resolve_langs("Hello", "en", "en"),
            ("en".into(), "ru".into())
        );
        assert_eq!(
            resolve_langs("Hallo", "de", "ru"),
            ("de".into(), "ru".into())
        );
    }

    #[test]
    fn splits_long_text_and_keeps_paragraphs() {
        let text = format!("{}\n\n{}", "word ".repeat(200), "tail");
        let parts = pieces(&text);
        assert_eq!(
            parts.iter().filter(|part| part.as_str() == "\n\n").count(),
            1
        );
        let chunks: Vec<_> = parts.into_iter().filter(|part| part != "\n\n").collect();
        assert!(chunks.len() >= 3);
        assert!(chunks.iter().all(|part| part.chars().count() <= 420));
        assert_eq!(chunks.last().map(String::as_str), Some("tail"));
    }

    #[test]
    fn rejects_empty_unknown_and_oversized_text() {
        let err = |text: &str, source: &str, target: &str| {
            compose(text, source, target, echo).unwrap_err()
        };
        assert_eq!(err("   ", "auto", "ru"), "Вставьте текст");
        assert_eq!(err("hi", "nope", "ru"), "Неизвестная пара языков");
        assert_eq!(err("hi", "en", "auto"), "Неизвестная пара языков");
        let huge = "я".repeat(8001);
        assert_eq!(err(&huge, "ru", "en"), "Текст длиннее 8000 знаков");
    }

    #[test]
    fn joins_paragraphs_and_stops_on_chunk_error() {
        let text = compose("Hello\n\nworld", "en", "ru", echo).unwrap();
        assert_eq!(text, "en>ru:Hello\n\nen>ru:world");
        let err = compose("Hello", "en", "ru", |_, _, _| Err("сеть".into())).unwrap_err();
        assert_eq!(err, "сеть");
    }

    #[test]
    fn reads_google_segments() {
        let body = serde_json::json!([[["Раз ", "One"], ["два", "two"]]]);
        assert_eq!(parse_google(&body).as_deref(), Some("Раз два"));
        assert!(parse_google(&serde_json::json!([])).is_none());
        assert!(parse_google(&serde_json::json!([[["   "]]])).is_none());
    }

    #[test]
    fn reads_mymemory_and_rejects_the_quota_warning() {
        let ok = serde_json::json!({"responseData": {"translatedText": " Привет "}});
        assert_eq!(parse_mymemory(&ok).unwrap(), "Привет");
        let warning = serde_json::json!({
            "responseData": {"translatedText": "MYMEMORY WARNING: YOU USED ALL"}
        });
        assert!(parse_mymemory(&warning).is_err());
        assert!(parse_mymemory(&serde_json::json!({})).is_err());
    }

    #[test]
    fn blank_chunk_does_not_call_the_network() {
        assert_eq!(translate_chunk("   ", "en", "ru").unwrap(), "");
    }
}
