use image::{Rgba, RgbaImage};

use super::{
    clamp_color, color_distance, get_px, image_bounds, luminance, median_color, Rgb, TextStyle,
};
use crate::features::translate::ocr::RectI;

pub(super) fn plate_color(source: &RgbaImage, rect: RectI) -> (Rgb, bool) {
    let mut buckets: std::collections::HashMap<(u8, u8, u8), Vec<Rgb>> =
        std::collections::HashMap::new();
    let step_x = (rect.w / 40).max(1);
    let step_y = (rect.h / 40).max(1);
    let mut y = rect.top();
    while y < rect.bottom() {
        let mut x = rect.left();
        while x < rect.right() {
            let pixel = get_px(source, x, y);
            buckets
                .entry((pixel.r / 12, pixel.g / 12, pixel.b / 12))
                .or_default()
                .push(pixel);
            x += step_x;
        }
        y += step_y;
    }
    let Some(mode) = buckets.values().max_by_key(|items| items.len()) else {
        return (Rgb::new(255, 255, 255), false);
    };
    let total = buckets
        .values()
        .map(|items| items.len())
        .sum::<usize>()
        .max(1);
    (median_color(mode), mode.len() * 100 / total >= 55)
}

pub(super) fn fill_plate(
    source: &RgbaImage,
    image: &mut RgbaImage,
    rect: RectI,
    text: RectI,
    color: Rgb,
) {
    let pixel = color.to_rgba(255);
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            if x < 0 || y < 0 || x as u32 >= image.width() || y as u32 >= image.height() {
                continue;
            }
            image.put_pixel(x as u32, y as u32, pixel);
        }
    }
    // Сплошную рамку в отступе возвращаем экрану. Отдельные цветные пиксели — это края букв.
    restore_border_strip(source, image, rect, text, color);
}

fn restore_border_strip(
    source: &RgbaImage,
    image: &mut RgbaImage,
    rect: RectI,
    text: RectI,
    background: Rgb,
) {
    let bands = [
        (rect.left(), rect.right(), rect.top(), text.top()),
        (rect.left(), rect.right(), text.bottom(), rect.bottom()),
        (rect.left(), text.left(), text.top(), text.bottom()),
        (text.right(), rect.right(), text.top(), text.bottom()),
    ];
    for (x0, x1, y0, y1) in bands {
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        if strip_is_frame(source, x0, x1, y0, y1, background) {
            clear_rect(image, x0, x1, y0, y1);
        }
    }
}

fn clear_rect(image: &mut RgbaImage, x0: i32, x1: i32, y0: i32, y1: i32) {
    for y in y0..y1 {
        for x in x0..x1 {
            if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
                image.put_pixel(x as u32, y as u32, Rgba([0, 0, 0, 0]));
            }
        }
    }
}

fn strip_is_frame(
    source: &RgbaImage,
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    background: Rgb,
) -> bool {
    let mut saturated = 0i32;
    let mut total = 0i32;
    for y in y0..y1 {
        for x in x0..x1 {
            total += 1;
            if frame_pixel(get_px(source, x, y), background) {
                saturated += 1;
            }
        }
    }
    total > 0 && saturated * 100 / total > 35
}

fn frame_pixel(sample: Rgb, background: Rgb) -> bool {
    let max = sample.r.max(sample.g).max(sample.b);
    let min = sample.r.min(sample.g).min(sample.b);
    u16::from(max - min) > 36 && color_distance(sample, background) > 42.0
}

pub(super) fn build_mask(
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
    dilate(
        &mut mask,
        region.w,
        region.h,
        if average_complexity < 24.0 { 2 } else { 1 },
    );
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
        flat: average_complexity < 22.0,
    };
    (mask, style)
}

fn sample_border(source: &RgbaImage, rectangle: RectI, thickness: i32) -> Vec<Rgb> {
    let outer = rectangle
        .inflate(thickness, thickness)
        .intersect(image_bounds(source));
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

pub(super) fn restore_text_pixels(
    source: &RgbaImage,
    result: &mut RgbaImage,
    region: RectI,
    mask: &[bool],
) {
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

fn replacement_color(
    source: &RgbaImage,
    region: RectI,
    mask: &[bool],
    local_x: i32,
    local_y: i32,
) -> Rgb {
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
