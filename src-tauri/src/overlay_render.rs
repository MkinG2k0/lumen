use fontdue::{Font, FontSettings};
use image::{Rgba, RgbaImage};
use std::sync::OnceLock;

use crate::screen_ocr::{OcrLineInfo, RectI};

#[derive(Clone, Copy)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    fn from_pixel(px: Rgba<u8>) -> Self {
        Self {
            r: px[0],
            g: px[1],
            b: px[2],
        }
    }

    fn to_rgba(self, a: u8) -> Rgba<u8> {
        Rgba([self.r, self.g, self.b, a])
    }
}

struct TextStyle {
    foreground: Rgb,
    complexity: f64,
    bold: bool,
}

fn segoe() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        load_font(r"C:\Windows\Fonts\segoeui.ttf")
            .or_else(|| load_font(r"C:\Windows\Fonts\arial.ttf"))
            .expect("system sans font")
    })
}

fn segoe_bold() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        load_font(r"C:\Windows\Fonts\segoeuib.ttf")
            .or_else(|| load_font(r"C:\Windows\Fonts\segoeui.ttf"))
            .or_else(|| load_font(r"C:\Windows\Fonts\arialbd.ttf"))
            .expect("system bold font")
    })
}

fn georgia() -> &'static Font {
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

fn luminance(c: Rgb) -> f64 {
    f64::from(c.r) * 0.299 + f64::from(c.g) * 0.587 + f64::from(c.b) * 0.114
}

fn color_distance(a: Rgb, b: Rgb) -> f64 {
    let dr = i32::from(a.r) - i32::from(b.r);
    let dg = i32::from(a.g) - i32::from(b.g);
    let db = i32::from(a.b) - i32::from(b.b);
    f64::from(dr * dr + dg * dg + db * db).sqrt()
}

fn clamp_color(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn median_color(colors: &[Rgb]) -> Rgb {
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

fn get_px(image: &RgbaImage, x: i32, y: i32) -> Rgb {
    if x < 0 || y < 0 || x as u32 >= image.width() || y as u32 >= image.height() {
        return Rgb::new(0, 0, 0);
    }
    Rgb::from_pixel(*image.get_pixel(x as u32, y as u32))
}

fn image_bounds(image: &RgbaImage) -> RectI {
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
    let max_line_height = line
        .line_bounds
        .iter()
        .map(|item| item.h)
        .max()
        .unwrap_or(line.bounds.h.max(8));
    let region = line
        .bounds
        .inflate(max_line_height.max(7), (max_line_height / 3).max(5))
        .intersect(bounds);
    if region.w < 2 || region.h < 2 {
        return;
    }

    for y in region.top()..region.bottom() {
        for x in region.left()..region.right() {
            let px = source.get_pixel(x as u32, y as u32);
            result.put_pixel(x as u32, y as u32, Rgba([px[0], px[1], px[2], 255]));
        }
    }

    let words = if line.word_bounds.is_empty() {
        vec![line.bounds]
    } else {
        line.word_bounds.clone()
    };
    let (mask, style) = build_mask(source, region, &words, &line.line_bounds);
    restore_text_pixels(source, result, region, &mask);
    draw_translation(result, source, line, &style, region);
}

fn build_mask(
    source: &RgbaImage,
    region: RectI,
    words: &[RectI],
    line_bounds: &[RectI],
) -> (Vec<bool>, TextStyle) {
    let mut mask = vec![false; (region.w * region.h) as usize];
    let mut foreground_samples = Vec::new();
    let mut background_samples = Vec::new();
    let mut candidate_count = 0i32;
    let mut word_area = 0i32;
    let mut complexity_sum = 0.0;

    for raw_word in words {
        let word = raw_word.inflate(1, 1).intersect(image_bounds(source));
        if word.w < 2 || word.h < 2 {
            continue;
        }
        let border = sample_border(source, word, 3);
        let background = median_color(&border);
        background_samples.extend_from_slice(&border);
        let background_luminance = luminance(background);
        let variation = if border.is_empty() {
            0.0
        } else {
            border
                .iter()
                .map(|c| (luminance(*c) - background_luminance).abs())
                .sum::<f64>()
                / border.len() as f64
        };
        complexity_sum += variation;
        let threshold = (24.0 + variation * 1.6).clamp(24.0, 76.0);
        word_area += word.area();

        for y in word.top()..word.bottom() {
            for x in word.left()..word.right() {
                let pixel = get_px(source, x, y);
                let luminance_difference = (luminance(pixel) - background_luminance).abs();
                let distance = color_distance(pixel, background);
                if luminance_difference >= threshold || distance >= threshold * 1.55 {
                    let local_x = x - region.left();
                    let local_y = y - region.top();
                    if local_x >= 0 && local_y >= 0 && local_x < region.w && local_y < region.h {
                        mask[(local_y * region.w + local_x) as usize] = true;
                        foreground_samples.push(pixel);
                        candidate_count += 1;
                    }
                }
            }
        }
    }

    let average_complexity = if words.is_empty() {
        0.0
    } else {
        complexity_sum / words.len() as f64
    };
    if average_complexity < 24.0 && !line_bounds.is_empty() {
        expand_smooth_line_mask(
            source,
            region,
            line_bounds,
            &mut mask,
            &mut foreground_samples,
            &mut background_samples,
        );
    }
    dilate(&mut mask, region.w, region.h, if average_complexity < 24.0 { 2 } else { 1 });
    let average_background = median_color(&background_samples);
    let mut foreground = if foreground_samples.is_empty() {
        if luminance(average_background) > 140.0 {
            Rgb::new(28, 30, 34)
        } else {
            Rgb::new(255, 255, 255)
        }
    } else {
        median_color(&foreground_samples)
    };
    if (luminance(foreground) - luminance(average_background)).abs() < 70.0 {
        foreground = if luminance(average_background) > 140.0 {
            Rgb::new(25, 27, 31)
        } else {
            Rgb::new(255, 255, 255)
        };
    }

    let style = TextStyle {
        foreground,
        complexity: average_complexity,
        bold: word_area > 0 && (candidate_count as f64 / word_area as f64) > 0.19,
    };
    (mask, style)
}

fn sample_border(source: &RgbaImage, rectangle: RectI, thickness: i32) -> Vec<Rgb> {
    let outer = rectangle.inflate(thickness, thickness).intersect(image_bounds(source));
    let mut colors = Vec::new();
    let step = ((outer.w.min(outer.h) / 24).max(1)) as i32;
    let mut x = outer.left();
    while x < outer.right() {
        for offset in 0..thickness {
            let top = (outer.top() + offset).min(outer.bottom() - 1);
            let bottom = (outer.bottom() - 1 - offset).max(outer.top());
            colors.push(get_px(source, x, top));
            colors.push(get_px(source, x, bottom));
        }
        x += step;
    }
    let mut y = outer.top();
    while y < outer.bottom() {
        for offset in 0..thickness {
            let left = (outer.left() + offset).min(outer.right() - 1);
            let right = (outer.right() - 1 - offset).max(outer.left());
            colors.push(get_px(source, left, y));
            colors.push(get_px(source, right, y));
        }
        y += step;
    }
    colors
}

fn expand_smooth_line_mask(
    source: &RgbaImage,
    region: RectI,
    line_bounds: &[RectI],
    mask: &mut [bool],
    foreground_samples: &mut Vec<Rgb>,
    background_samples: &mut Vec<Rgb>,
) {
    let image = image_bounds(source);
    for raw_line in line_bounds {
        let horizontal = raw_line.h.max(6);
        let vertical = (raw_line.h / 4).max(3);
        let scan = raw_line
            .inflate(horizontal, vertical)
            .intersect(image)
            .intersect(region);
        if scan.w < 2 || scan.h < 2 {
            continue;
        }
        let border = sample_border(source, scan, 3);
        let background = median_color(&border);
        let background_luminance = luminance(background);
        let variation = if border.is_empty() {
            0.0
        } else {
            border
                .iter()
                .map(|c| (luminance(*c) - background_luminance).abs())
                .sum::<f64>()
                / border.len() as f64
        };
        if variation > 28.0 {
            continue;
        }
        background_samples.extend_from_slice(&border);
        let threshold = (20.0 + variation * 1.8).clamp(19.0, 62.0);
        for y in scan.top()..scan.bottom() {
            for x in scan.left()..scan.right() {
                let pixel = get_px(source, x, y);
                let luminance_difference = (luminance(pixel) - background_luminance).abs();
                let distance = color_distance(pixel, background);
                if luminance_difference >= threshold || distance >= threshold * 1.45 {
                    let local_x = x - region.left();
                    let local_y = y - region.top();
                    if local_x >= 0 && local_y >= 0 && local_x < region.w && local_y < region.h {
                        mask[(local_y * region.w + local_x) as usize] = true;
                        foreground_samples.push(pixel);
                    }
                }
            }
        }
    }
}

fn dilate(mask: &mut [bool], width: i32, height: i32, radius: i32) {
    let original = mask.to_vec();
    for y in 0..height {
        for x in 0..width {
            if !original[(y * width + x) as usize] {
                continue;
            }
            for oy in -radius..=radius {
                for ox in -radius..=radius {
                    let tx = x + ox;
                    let ty = y + oy;
                    if tx >= 0 && ty >= 0 && tx < width && ty < height {
                        mask[(ty * width + tx) as usize] = true;
                    }
                }
            }
        }
    }
}

fn restore_text_pixels(source: &RgbaImage, result: &mut RgbaImage, region: RectI, mask: &[bool]) {
    for y in 0..region.h {
        for x in 0..region.w {
            if !mask[(y * region.w + x) as usize] {
                continue;
            }
            let color = replacement_color(source, region, mask, x, y);
            result.put_pixel(
                (region.left() + x) as u32,
                (region.top() + y) as u32,
                color.to_rgba(255),
            );
        }
    }
}

fn replacement_color(source: &RgbaImage, region: RectI, mask: &[bool], local_x: i32, local_y: i32) -> Rgb {
    const DIRS: [(i32, i32); 8] = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];
    let mut red = 0.0;
    let mut green = 0.0;
    let mut blue = 0.0;
    let mut weight_sum = 0.0;
    for (dx, dy) in DIRS {
        for distance in 1..=18 {
            let x = local_x + dx * distance;
            let y = local_y + dy * distance;
            if x < 0 || y < 0 || x >= region.w || y >= region.h {
                break;
            }
            if mask[(y * region.w + x) as usize] {
                continue;
            }
            let sample = get_px(source, region.left() + x, region.top() + y);
            let weight = 1.0 / f64::from(distance);
            red += f64::from(sample.r) * weight;
            green += f64::from(sample.g) * weight;
            blue += f64::from(sample.b) * weight;
            weight_sum += weight;
            break;
        }
    }
    if weight_sum <= 0.0 {
        return get_px(source, region.left() + local_x, region.top() + local_y);
    }
    Rgb::new(
        clamp_color(red / weight_sum),
        clamp_color(green / weight_sum),
        clamp_color(blue / weight_sum),
    )
}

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

fn draw_translation(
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
    if style.complexity > 18.0 {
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
        (((f32::from(s) * sa + f32::from(d) * da * (1.0 - sa)) / out_a).round()).clamp(0.0, 255.0) as u8
    };
    Rgba([mix(src[0], dst[0]), mix(src[1], dst[1]), mix(src[2], dst[2]), (out_a * 255.0).round() as u8])
}
