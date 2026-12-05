use fontdue::Font;
use image::{Rgba, RgbaImage};

use super::{georgia, image_bounds, luminance, segoe, segoe_bold, TextStyle};
use crate::features::translate::ocr::{OcrLineInfo, RectI};

fn count_source_lines(words: &[RectI], _fallback: i32) -> i32 {
    if words.is_empty() {
        return 1;
    }
    let mut centers: Vec<i32> = words.iter().map(|word| word.top() + word.h / 2).collect();
    centers.sort_unstable();
    let mut heights: Vec<i32> = words.iter().map(|word| word.h).collect();
    heights.sort_unstable();
    let tolerance = (heights[heights.len() / 2] / 2).max(4);
    let mut lines = 0;
    let mut last = i32::MIN;
    for center in centers {
        if last == i32::MIN || center - last > tolerance {
            lines += 1;
            last = center;
        }
    }
    lines.max(1)
}

pub(super) fn draw_translation(
    result: &mut RgbaImage,
    source: &RgbaImage,
    line: &OcrLineInfo,
    style: &TextStyle,
    opaque_region: RectI,
) {
    let image = image_bounds(source);
    let source_lines = count_source_lines(&line.word_bounds, line.bounds.h);
    let source_line_height = (line.bounds.h / source_lines.max(1)).max(12);
    let text_area = RectI {
        x: (line.bounds.left() - 2).max(0),
        y: (line.bounds.top() - 2).max(0),
        w: (line.bounds.w + 8).min(image.w - (line.bounds.left() - 2).max(0)),
        h: (line.bounds.h + 6)
            .max((source_line_height as f64 * source_lines as f64 * 1.15) as i32)
            .min(image.h - (line.bounds.top() - 2).max(0)),
    }
    .intersect(opaque_region.inflate(-2, -2))
    .intersect(image);
    if text_area.w < 4 || text_area.h < 4 {
        return;
    }

    let font = if source_line_height >= 27 {
        georgia()
    } else if style.bold {
        segoe_bold()
    } else {
        segoe()
    };
    let max_size = (source_line_height as f32 * 1.05).min(64.0);
    let font_size = fit_font(font, &line.translation, text_area, max_size);
    if style.complexity > 18.0 && !style.flat {
        let outline = if luminance(style.foreground) > 140.0 {
            Rgba([0, 0, 0, 155])
        } else {
            Rgba([255, 255, 255, 155])
        };
        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            blit_text(
                result,
                font,
                &line.translation,
                font_size,
                text_area.x + ox,
                text_area.y + oy,
                text_area.w,
                text_area.h,
                outline,
                opaque_region.inflate(-2, -2),
            );
        }
    }
    blit_text(
        result,
        font,
        &line.translation,
        font_size,
        text_area.x,
        text_area.y,
        text_area.w,
        text_area.h,
        style.foreground.to_rgba(255),
        opaque_region.inflate(-2, -2),
    );
}

fn measure_wrapped(font: &Font, text: &str, size: f32, max_width: f32) -> (f32, f32, Vec<String>) {
    let line_height = size * 1.2;
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut widest = 0.0f32;
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        let width = text_width(font, &candidate, size);
        if width <= max_width || current.is_empty() {
            current = candidate;
            widest = widest.max(width);
        } else {
            widest = widest.max(text_width(font, &current, size));
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
            widest = widest.max(text_width(font, &current, size));
        }
    }
    if !current.is_empty() {
        widest = widest.max(text_width(font, &current, size));
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    (widest, line_height * lines.len() as f32, lines)
}

fn text_width(font: &Font, text: &str, size: f32) -> f32 {
    let mut width = 0.0f32;
    for ch in text.chars() {
        width += font.metrics(ch, size).advance_width;
    }
    width
}

fn fit_font(font: &Font, text: &str, area: RectI, maximum: f32) -> f32 {
    let mut low = 7.0f32;
    let mut high = maximum.max(low);
    for _ in 0..9 {
        let middle = (low + high) / 2.0;
        let (w, h, _) = measure_wrapped(font, text, middle, area.w as f32);
        if w <= area.w as f32 + 1.0 && h <= area.h as f32 + 1.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    low.max(7.0)
}

fn blit_text(
    image: &mut RgbaImage,
    font: &Font,
    text: &str,
    size: f32,
    x: i32,
    y: i32,
    max_w: i32,
    max_h: i32,
    color: Rgba<u8>,
    clip: RectI,
) {
    let (_, _, lines) = measure_wrapped(font, text, size, max_w as f32);
    let line_height = size * 1.2;
    for (index, line) in lines.iter().enumerate() {
        let baseline = y as f32 + size + index as f32 * line_height;
        if baseline - size > (y + max_h) as f32 {
            break;
        }
        let mut pen_x = x as f32;
        for ch in line.chars() {
            let (metrics, bitmap) = font.rasterize(ch, size);
            let glyph_x = (pen_x + metrics.xmin as f32).round() as i32;
            let glyph_y = (baseline - metrics.ymin as f32 - metrics.height as f32).round() as i32;
            for by in 0..metrics.height {
                for bx in 0..metrics.width {
                    let px = glyph_x + bx as i32;
                    let py = glyph_y + by as i32;
                    if !clip.contains_point(px, py)
                        || px < 0
                        || py < 0
                        || px as u32 >= image.width()
                        || py as u32 >= image.height()
                    {
                        continue;
                    }
                    let cover = bitmap[by * metrics.width + bx];
                    if cover == 0 {
                        continue;
                    }
                    let alpha = ((u16::from(cover) * u16::from(color[3])) / 255) as u8;
                    if alpha == 0 {
                        continue;
                    }
                    let dst = image.get_pixel_mut(px as u32, py as u32);
                    *dst = blend(*dst, Rgba([color[0], color[1], color[2], alpha]));
                }
            }
            pen_x += metrics.advance_width;
        }
    }
}

fn blend(dst: Rgba<u8>, src: Rgba<u8>) -> Rgba<u8> {
    let sa = f32::from(src[3]) / 255.0;
    let da = f32::from(dst[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return Rgba([0, 0, 0, 0]);
    }
    let mix = |s: u8, d: u8| -> u8 {
        (((f32::from(s) * sa + f32::from(d) * da * (1.0 - sa)) / out_a).round()).clamp(0.0, 255.0)
            as u8
    };
    Rgba([
        mix(src[0], dst[0]),
        mix(src[1], dst[1]),
        mix(src[2], dst[2]),
        (out_a * 255.0).round() as u8,
    ])
}
