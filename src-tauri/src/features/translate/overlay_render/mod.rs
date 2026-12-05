mod inpaint;
mod typography;

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use image::{Rgba, RgbaImage};

use crate::features::translate::ocr::{OcrLineInfo, RectI};

#[derive(Clone, Copy)]
pub(super) struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_pixel(px: Rgba<u8>) -> Self {
        Self {
            r: px[0],
            g: px[1],
            b: px[2],
        }
    }

    pub fn to_rgba(self, a: u8) -> Rgba<u8> {
        Rgba([self.r, self.g, self.b, a])
    }
}

pub(super) struct TextStyle {
    pub foreground: Rgb,
    pub complexity: f64,
    pub bold: bool,
    pub flat: bool,
}

pub(super) fn segoe() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        load_font(r"C:\Windows\Fonts\segoeui.ttf")
            .or_else(|| load_font(r"C:\Windows\Fonts\arial.ttf"))
            .expect("system sans font")
    })
}

pub(super) fn segoe_bold() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        load_font(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|| load_font(r"C:\Windows\Fonts\segoeui.ttf"))
            .or_else(|| load_font(r"C:\Windows\Fonts\arialbd.ttf"))
            .expect("system bold font")
    })
}

pub(super) fn georgia() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        load_font(r"C:\Windows\Fonts\georgia.ttf")
            .or_else(|| load_font(r"C:\Windows\Fonts\segoeui.ttf"))
            .expect("system serif font")
    })
}

fn load_font(path: &str) -> Option<Font> {
    let bytes = std::fs::read(path).ok()?;
    Font::from_bytes(bytes, FontSettings::default()).ok()
}

pub(super) fn luminance(c: Rgb) -> f64 {
    f64::from(c.r) * 0.299 + f64::from(c.g) * 0.587 + f64::from(c.b) * 0.114
}

pub(super) fn color_distance(a: Rgb, b: Rgb) -> f64 {
    let dr = i32::from(a.r) - i32::from(b.r);
    let dg = i32::from(a.g) - i32::from(b.g);
    let db = i32::from(a.b) - i32::from(b.b);
    f64::from(dr * dr + dg * dg + db * db).sqrt()
}

pub(super) fn clamp_color(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

pub(super) fn median_color(colors: &[Rgb]) -> Rgb {
    if colors.is_empty() {
        return Rgb::new(245, 245, 245);
    }
    let mut reds: Vec<u8> = colors.iter().map(|c| c.r).collect();
    let mut greens: Vec<u8> = colors.iter().map(|c| c.g).collect();
    let mut blues: Vec<u8> = colors.iter().map(|c| c.b).collect();
    reds.sort_unstable();
    greens.sort_unstable();
    blues.sort_unstable();
    let mid = colors.len() / 2;
    Rgb::new(reds[mid], greens[mid], blues[mid])
}

pub(super) fn get_px(image: &RgbaImage, x: i32, y: i32) -> Rgb {
    if x < 0 || y < 0 || x as u32 >= image.width() || y as u32 >= image.height() {
        return Rgb::new(0, 0, 0);
    }
    Rgb::from_pixel(*image.get_pixel(x as u32, y as u32))
}

pub(super) fn image_bounds(image: &RgbaImage) -> RectI {
    RectI {
        x: 0,
        y: 0,
        w: image.width() as i32,
        h: image.height() as i32,
    }
}

pub fn render(source: &RgbaImage, lines: &[OcrLineInfo]) -> RgbaImage {
    let mut result = RgbaImage::from_pixel(source.width(), source.height(), Rgba([0, 0, 0, 0]));
    for line in lines {
        if line.translation.trim().is_empty() {
            continue;
        }
        render_block(source, &mut result, line);
    }
    result
}

fn render_block(source: &RgbaImage, result: &mut RgbaImage, line: &OcrLineInfo) {
    let bounds = image_bounds(source);
    // Маленький отступ, чтобы закрыть ореол букв и не задеть рамку карточки.
    let region = line.bounds.inflate(4, 3).intersect(bounds);
    if region.w < 2 || region.h < 2 {
        return;
    }

    let (background, flat) = inpaint::plate_color(source, line.bounds.intersect(bounds));
    let words = if line.word_bounds.is_empty() {
        vec![line.bounds]
    } else {
        line.word_bounds.clone()
    };
    let (mask, mut style) = inpaint::build_mask(source, region, &words, &line.line_bounds);
    style.flat = flat || style.complexity < 22.0;
    if style.flat {
        inpaint::fill_plate(source, result, region, line.bounds, background);
        style.foreground = if luminance(background) > 140.0 {
            Rgb::new(22, 24, 28)
        } else {
            Rgb::new(248, 248, 248)
        };
    } else {
        for y in region.top()..region.bottom() {
            for x in region.left()..region.right() {
                let px = source.get_pixel(x as u32, y as u32);
                result.put_pixel(x as u32, y as u32, Rgba([px[0], px[1], px[2], 255]));
            }
        }
        inpaint::restore_text_pixels(source, result, region, &mask);
    }
    typography::draw_translation(result, source, line, &style, region);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(translation: &str) -> (RgbaImage, OcrLineInfo) {
        let mut source = RgbaImage::from_pixel(220, 80, Rgba([245, 245, 245, 255]));
        for y in 20..48 {
            for x in 16..180 {
                if (x / 4) % 2 == 0 {
                    source.put_pixel(x, y, Rgba([12, 12, 12, 255]));
                }
            }
        }
        let bounds = RectI {
            x: 12,
            y: 16,
            w: 176,
            h: 40,
        };
        let line = OcrLineInfo {
            text: "Hello".into(),
            translation: translation.into(),
            bounds,
            word_bounds: vec![bounds],
            line_bounds: vec![bounds],
        };
        (source, line)
    }

    #[test]
    fn paints_translation_over_the_source_block() {
        let (source, line) = sample("Привет");
        let out = render(&source, &[line]);
        assert_eq!(out.dimensions(), source.dimensions());
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(40, 30)[3], 255);
        let mut changed = 0;
        for (px, src) in out.pixels().zip(source.pixels()) {
            if px[3] > 0 && (px[0] != src[0] || px[1] != src[1] || px[2] != src[2]) {
                changed += 1;
            }
        }
        assert!(changed > 10, "glyphs were not drawn");
    }

    #[test]
    fn skips_a_block_without_translation() {
        let (source, line) = sample("   ");
        let out = render(&source, &[line]);
        assert!(out.pixels().all(|px| px[3] == 0));
    }

    fn is_orange(px: &Rgba<u8>) -> bool {
        px[0] > 180 && px[1] > 70 && px[1] < 210 && px[2] < 90 && px[0] > px[1] + 30
    }

    #[test]
    fn flat_card_keeps_the_frame_and_drops_old_ink() {
        let mut source = RgbaImage::from_pixel(240, 160, Rgba([24, 24, 28, 255]));
        for y in 18..142 {
            for x in 16..224 {
                source.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        for y in 12..148 {
            for x in 10..230 {
                let edge = x < 16 || x >= 224 || y < 18 || y >= 142;
                if edge {
                    source.put_pixel(x, y, Rgba([255, 140, 40, 255]));
                }
            }
        }
        for y in 40..52 {
            for x in 36..190 {
                if (x / 3) % 2 == 0 {
                    source.put_pixel(x, y, Rgba([20, 20, 20, 255]));
                }
            }
        }
        let bounds = RectI {
            x: 28,
            y: 32,
            w: 180,
            h: 96,
        };
        let line = OcrLineInfo {
            text: "Hello! My name is Max.".into(),
            translation: "Привет! Меня зовут Макс. У меня большая семья.".into(),
            bounds,
            word_bounds: vec![bounds],
            line_bounds: vec![bounds],
        };
        let out = render(&source, &[line]);
        let mut orange_inside = 0;
        let mut dark = 0;
        for y in 36..120 {
            for x in 36..200 {
                let px = out.get_pixel(x, y);
                if is_orange(px) {
                    orange_inside += 1;
                }
                if px[3] == 255 && px[0] < 40 && px[1] < 40 && px[2] < 40 {
                    dark += 1;
                }
            }
        }
        assert_eq!(orange_inside, 0, "orange frame leaked into the text");
        assert!(dark > 30, "translation glyphs are missing");
        assert_eq!(
            out.get_pixel(12, 20)[3],
            0,
            "frame must stay outside the overlay"
        );
        let paper = out.get_pixel(40, 90);
        assert!(paper[0] > 230 && paper[1] > 230 && paper[2] > 230);
    }

    #[test]
    fn screenshot_card_renders_without_smears() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/overlay-card.png");
        if !path.exists() {
            return;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            return;
        };
        let source = decoded.to_rgba8();
        let card = white_card(&source);
        let lines = ink_lines(&source, card);
        assert!(lines.len() >= 3, "text lines not found");
        let text = lines
            .iter()
            .copied()
            .fold(lines[0], |acc, item| acc.union(item));
        let line = OcrLineInfo {
            text: "My Family".into(),
            translation: "Моя семья. Привет! Меня зовут Макс. У меня большая семья. Я живу с мамой, папой, сестрой и братом. Сестре пять лет.".into(),
            bounds: text,
            word_bounds: lines.clone(),
            line_bounds: lines,
        };
        let overlay = render(&source, &[line]);
        let mut orange = 0;
        let mut gray = 0;
        let mut seen = 0;
        for y in text.top()..text.bottom() {
            for x in text.left()..text.right() {
                let px = overlay.get_pixel(x as u32, y as u32);
                if px[3] == 0 {
                    continue;
                }
                seen += 1;
                if is_orange(px) {
                    orange += 1;
                }
                let spread = px[0].abs_diff(px[1]).max(px[0].abs_diff(px[2]));
                let mid = px[0] > 70 && px[0] < 210 && spread < 18;
                if mid {
                    gray += 1;
                }
            }
        }
        assert!(seen > 100, "plate was not painted");
        assert_eq!(orange, 0, "orange smears inside the card");
        assert!(gray * 100 / seen.max(1) < 8, "gray smudges {gray}/{seen}");
    }

    fn ink_lines(image: &RgbaImage, card: RectI) -> Vec<RectI> {
        let inner = card.inflate(-8, -8);
        if inner.w < 8 || inner.h < 8 {
            return Vec::new();
        }
        let mut rows = vec![0i32; inner.h as usize];
        for y in 0..inner.h {
            for x in 0..inner.w {
                let px = image.get_pixel((inner.x + x) as u32, (inner.y + y) as u32);
                if !nearly_white(px) {
                    rows[y as usize] += 1;
                }
            }
        }
        let mut lines = Vec::new();
        let mut start: Option<i32> = None;
        for (index, count) in rows.iter().copied().enumerate() {
            let on = count > inner.w / 12;
            if on && start.is_none() {
                start = Some(index as i32);
            }
            if !on {
                if let Some(from) = start.take() {
                    push_ink_line(image, inner, from, index as i32, &mut lines);
                }
            }
        }
        if let Some(from) = start {
            push_ink_line(image, inner, from, inner.h, &mut lines);
        }
        lines
    }

    fn push_ink_line(image: &RgbaImage, inner: RectI, from: i32, to: i32, lines: &mut Vec<RectI>) {
        if to - from < 6 {
            return;
        }
        let mut left = inner.right();
        let mut right = inner.left();
        for y in from..to {
            for x in 0..inner.w {
                let px = image.get_pixel((inner.x + x) as u32, (inner.y + y) as u32);
                if nearly_white(px) {
                    continue;
                }
                left = left.min(inner.x + x);
                right = right.max(inner.x + x + 1);
            }
        }
        if right - left < 8 {
            return;
        }
        lines.push(RectI {
            x: left,
            y: inner.y + from,
            w: right - left,
            h: to - from,
        });
    }

    fn white_card(image: &RgbaImage) -> RectI {
        let mut best = RectI {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        };
        let step = 4;
        let mut y = 0i32;
        while y < image.height() as i32 {
            let mut x = 0i32;
            while x < image.width() as i32 {
                if !nearly_white(image.get_pixel(x as u32, y as u32)) {
                    x += step;
                    continue;
                }
                let mut right = x;
                while right < image.width() as i32
                    && nearly_white(image.get_pixel(right as u32, y as u32))
                {
                    right += step;
                }
                let width = right - x;
                if width > best.w {
                    let mut top = y;
                    while top >= step
                        && nearly_white(image.get_pixel(x as u32, (top - step) as u32))
                    {
                        top -= step;
                    }
                    let mut bottom = y;
                    while bottom < image.height() as i32
                        && nearly_white(image.get_pixel(x as u32, bottom as u32))
                    {
                        bottom += step;
                    }
                    best = RectI {
                        x,
                        y: top,
                        w: width,
                        h: bottom - top,
                    };
                }
                x = right + step;
            }
            y += step;
        }
        best
    }

    fn nearly_white(px: &Rgba<u8>) -> bool {
        px[0] > 248 && px[1] > 248 && px[2] > 248
    }
}
