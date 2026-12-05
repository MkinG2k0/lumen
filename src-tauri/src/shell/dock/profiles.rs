//! У браузера на иконку садится знак профиля.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use fontdue::{Font, FontSettings};
use image::{ImageEncoder, Rgba, RgbaImage};

use super::pins::profile_token;

#[derive(Clone)]
struct ProfileHit {
    names: Vec<String>,
    picture: Option<PathBuf>,
}

fn profile_index() -> Vec<ProfileHit> {
    let slot = profile_slot();
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    let fresh = guard
        .1
        .is_some_and(|at| at.elapsed() < Duration::from_secs(120));
    if !fresh {
        guard.0 = load_profiles();
        guard.1 = Some(Instant::now());
    }
    guard.0.clone()
}

fn profile_slot() -> &'static Mutex<(Vec<ProfileHit>, Option<Instant>)> {
    static SLOT: OnceLock<Mutex<(Vec<ProfileHit>, Option<Instant>)>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new((Vec::new(), None)))
}

fn load_profiles() -> Vec<ProfileHit> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let local = PathBuf::from(local);
    let roots = [
        local.join(r"Yandex\YandexBrowser\User Data"),
        local.join(r"Google\Chrome\User Data"),
        local.join(r"Microsoft\Edge\User Data"),
    ];
    let mut hits = Vec::new();
    for root in roots {
        let Ok(text) = std::fs::read_to_string(root.join("Local State")) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(cache) = value
            .get("profile")
            .and_then(|item| item.get("info_cache"))
            .and_then(|item| item.as_object())
        else {
            continue;
        };
        for (folder, info) in cache {
            let mut names = Vec::new();
            for key in ["name", "shortcut_name", "gaia_given_name", "gaia_name"] {
                if let Some(name) = info.get(key).and_then(|item| item.as_str()) {
                    let name = name.trim().to_lowercase();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            if names.is_empty() {
                continue;
            }
            let named = info
                .get("gaia_picture_file_name")
                .and_then(|item| item.as_str())
                .unwrap_or("")
                .trim();
            let mut picture = None;
            let folder_path = root.join(folder);
            if !named.is_empty() {
                let path = folder_path.join(named);
                if path.is_file() {
                    picture = Some(path);
                }
            }
            if picture.is_none() {
                for file in ["Yandex Profile Picture.png", "Google Profile Picture.png"] {
                    let path = folder_path.join(file);
                    if path.is_file() {
                        picture = Some(path);
                        break;
                    }
                }
            }
            hits.push(ProfileHit { names, picture });
        }
    }
    hits
}

fn badge_cache() -> &'static Mutex<std::collections::HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

pub fn with_profile_badge(icon: &str, title: &str) -> String {
    let Some(token) = profile_token(title) else {
        return icon.to_string();
    };
    let token_key = token.to_lowercase();
    let Some(profile) = profile_index()
        .into_iter()
        .find(|item| item.names.iter().any(|name| name == &token_key))
    else {
        return icon.to_string();
    };
    let key = format!("{token_key}:{}", icon.len());
    {
        let cache = badge_cache().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let stamped =
        draw_badge(icon, &token, profile.picture.as_deref()).unwrap_or_else(|| icon.to_string());
    let mut cache = badge_cache().lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() > 48 {
        cache.clear();
    }
    cache.insert(key, stamped.clone());
    stamped
}

fn draw_badge(icon: &str, token: &str, picture: Option<&Path>) -> Option<String> {
    let mut canvas = decode_png_url(icon)?;
    let size = canvas.width().min(canvas.height());
    if size < 16 {
        return None;
    }
    let badge = (size * 36 / 100).clamp(12, size / 2);
    let margin = (size / 28).max(1);
    let left = size - badge - margin;
    let top = size - badge - margin;
    let photo = picture.and_then(|path| {
        let bytes = std::fs::read(path).ok()?;
        image::load_from_memory(&bytes)
            .ok()
            .map(|image| image.to_rgba8())
    });
    paint_badge(&mut canvas, left, top, badge, photo.as_ref(), token);
    encode_png(&canvas)
}

fn paint_badge(
    canvas: &mut RgbaImage,
    left: u32,
    top: u32,
    badge: u32,
    photo: Option<&RgbaImage>,
    token: &str,
) {
    let radius = badge as f32 / 2.0;
    let center = radius - 0.5;
    let color = badge_color(token);
    let letter = token.chars().next().unwrap_or('•');
    let glyph = raster_letter(letter, (badge as f32 * 0.62).max(8.0));
    for y in 0..badge {
        for x in 0..badge {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > radius {
                continue;
            }
            let px = left + x;
            let py = top + y;
            if px >= canvas.width() || py >= canvas.height() {
                continue;
            }
            let pixel = if dist > radius - 1.6 {
                Rgba([255, 255, 255, 230])
            } else if let Some(photo) = photo {
                sample_circle(photo, x, y, badge)
            } else if let Some((gw, gh, _xmin, ymin, bitmap)) = glyph.as_ref() {
                let lx = x as i32 - (badge as i32 - *gw as i32) / 2;
                let ly = y as i32 - (badge as i32 - *gh as i32) / 2 - *ymin / 2;
                let cover = if lx >= 0 && ly >= 0 && (lx as u32) < *gw && (ly as u32) < *gh {
                    bitmap[(ly as u32 * *gw + lx as u32) as usize]
                } else {
                    0
                };
                if cover > 40 {
                    Rgba([255, 255, 255, 255])
                } else {
                    Rgba([color[0], color[1], color[2], 255])
                }
            } else {
                Rgba([color[0], color[1], color[2], 255])
            };
            canvas.put_pixel(px, py, pixel);
        }
    }
}

fn sample_circle(photo: &RgbaImage, x: u32, y: u32, badge: u32) -> Rgba<u8> {
    let sx =
        (x as u64 * photo.width() as u64 / badge as u64).min(photo.width().saturating_sub(1) as u64);
    let sy = (y as u64 * photo.height() as u64 / badge as u64)
        .min(photo.height().saturating_sub(1) as u64);
    *photo.get_pixel(sx as u32, sy as u32)
}

fn badge_color(token: &str) -> [u8; 3] {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in token.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    [
        70 + (hash as u8 % 140),
        70 + ((hash >> 8) as u8 % 140),
        70 + ((hash >> 16) as u8 % 140),
    ]
}

fn raster_letter(letter: char, px: f32) -> Option<(u32, u32, i32, i32, Vec<u8>)> {
    let font = ui_font()?;
    let (metrics, bitmap) = font.rasterize(letter, px);
    if metrics.width == 0 || bitmap.is_empty() {
        return None;
    }
    Some((
        metrics.width as u32,
        metrics.height as u32,
        metrics.xmin,
        metrics.ymin,
        bitmap,
    ))
}

fn ui_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"))
            .ok()?;
        Font::from_bytes(bytes, FontSettings::default()).ok()
    })
    .as_ref()
}

fn decode_png_url(url: &str) -> Option<RgbaImage> {
    let (_, data) = url.split_once(',')?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    image::load_from_memory(&bytes)
        .ok()
        .map(|image| image.to_rgba8())
}

fn encode_png(image: &RgbaImage) -> Option<String> {
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    ))
}
