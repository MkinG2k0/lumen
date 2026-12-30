use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use flate2::read::GzDecoder;
use tinyasr::{Event, Files, Models, Word};

const MODEL_SOURCE: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models";
const ASR: ModelFile = ModelFile {
    name: "en-ru-uk.tzf.gz",
    compressed_size: 33_400_935,
    decoded_size: 38_257_705,
};
const VAD: ModelFile = ModelFile {
    name: "silero_vad.onnx.gz",
    compressed_size: 1_936_861,
    decoded_size: 2_204_103,
};

struct ModelFile {
    name: &'static str,
    compressed_size: u64,
    decoded_size: usize,
}

pub(super) fn load_models(root: &Path) -> Result<Models, String> {
    let cache = root.join("voice-models").join("c2e03f2");
    fs::create_dir_all(&cache)
        .map_err(|error| format!("Не удалось создать папку моделей: {error}"))?;

    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|error| format!("Не удалось подготовить загрузку модели: {error}"))?;
    let asr = load_model_file(&cache, &client, &ASR)?;
    let vad = load_model_file(&cache, &client, &VAD)?;

    let mut models = Models::load(Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|error| format!("Не удалось прочитать модель tinyasr: {error}"))?;
    let threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(4);
    models.set_threads(threads);
    Ok(models)
}

fn load_model_file(
    cache: &Path,
    client: &reqwest::blocking::Client,
    model: &ModelFile,
) -> Result<Vec<u8>, String> {
    let path = cache.join(model.name);
    if let Ok(file) = fs::File::open(&path) {
        if file
            .metadata()
            .is_ok_and(|info| info.len() == model.compressed_size)
        {
            if let Ok(decoded) = decompress(file, model.decoded_size) {
                return Ok(decoded);
            }
        }
        fs::remove_file(&path)
            .map_err(|error| format!("Не удалось удалить повреждённую модель: {error}"))?;
    }

    let url = format!("{MODEL_SOURCE}/{}", model.name);
    let response = client
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Не удалось скачать {}: {error}", model.name))?;
    let part = path.with_extension("download");
    let downloaded = (|| {
        let mut file = fs::File::create(&part)?;
        let size = io::copy(&mut response.take(model.compressed_size + 1), &mut file)?;
        if size != model.compressed_size {
            return Err(io::Error::other("неверный размер загрузки"));
        }
        drop(file);
        let decoded = decompress(fs::File::open(&part)?, model.decoded_size)?;
        fs::rename(&part, &path)?;
        Ok(decoded)
    })();

    if downloaded.is_err() {
        let _ = fs::remove_file(part);
    }
    downloaded.map_err(|error: io::Error| format!("Не удалось сохранить {}: {error}", model.name))
}

fn decompress(file: impl Read, decoded_size: usize) -> io::Result<Vec<u8>> {
    let mut decoded = Vec::with_capacity(decoded_size);
    GzDecoder::new(file)
        .take(decoded_size as u64 + 1)
        .read_to_end(&mut decoded)?;
    if decoded.len() != decoded_size {
        return Err(io::Error::other("неверный размер распакованной модели"));
    }
    Ok(decoded)
}

#[derive(Default)]
pub(super) struct Transcript {
    committed: String,
    partial: Vec<Word>,
}

impl Transcript {
    pub(super) fn update(&mut self, events: Vec<Event>) -> String {
        for event in events {
            match event {
                Event::Commit(words) => {
                    self.partial.clear();
                    append_words(&mut self.committed, &words);
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    self.partial = open;
                }
                Event::Replace(words) => {
                    self.committed.clear();
                    self.partial.clear();
                    append_words(&mut self.committed, &words);
                }
                Event::Language(_) | Event::Eou { .. } => {}
            }
        }

        let mut preview = self.committed.clone();
        append_words(&mut preview, &self.partial);
        preview
    }

    pub(super) fn committed(&self) -> String {
        self.committed.clone()
    }
}

fn append_words(text: &mut String, words: &[Word]) {
    for word in words {
        if word.text.is_empty() {
            continue;
        }
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn preview_replaces_partial_and_final_keeps_only_commits() {
        let mut transcript = Transcript::default();
        transcript.update(vec![Event::Commit(vec![word("Привет", false)])]);
        let update = |tail| Event::Partial {
            open: vec![word(",", true)],
            tail: vec![word(tail, false)],
        };
        assert_eq!(transcript.update(vec![update("море")]), "Привет, море");
        assert_eq!(transcript.update(vec![update("мир")]), "Привет, мир");
        assert_eq!(transcript.committed(), "Привет");
        transcript.update(vec![Event::Commit(vec![
            word(",", true),
            word("мир!", false),
        ])]);
        assert_eq!(transcript.committed(), "Привет, мир!");
    }

    #[test]
    fn rejects_truncated_model_and_unexpected_uncompressed_size() {
        let payload = b"model";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(payload).unwrap();
        let mut compressed = encoder.finish().unwrap();

        assert_eq!(
            decompress(compressed.as_slice(), payload.len()).unwrap(),
            payload
        );
        assert!(decompress(compressed.as_slice(), payload.len() - 1).is_err());
        compressed.pop();
        assert!(decompress(compressed.as_slice(), payload.len()).is_err());
    }
}
