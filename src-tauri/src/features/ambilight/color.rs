use crate::features::ambilight::model::{
    AmbilightColorConfig, AmbilightStaticConfig, AmbilightZone, MoodEffect,
};

pub struct ColorProcessor {
    smoothed: Vec<[f32; 3]>,
}

impl ColorProcessor {
    pub fn new() -> Self {
        Self {
            smoothed: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        self.smoothed.clear();
    }

    /// Обрабатывает сырые RGB-цвета зон с экрана по пайплайну RambiBox:
    /// насыщенность -> сдвиг оттенка -> порог чёрного -> сглаживание (ms) -> гамма ->
    /// мин. яркость -> общая яркость и баланс белого.
    pub fn process_ambilight(
        &mut self,
        raw_leds: &[[u8; 3]],
        zones: &[AmbilightZone],
        cfg: &AmbilightColorConfig,
        dt_ms: f32,
        out: &mut Vec<[u8; 3]>,
    ) {
        let count = raw_leds.len();
        if self.smoothed.len() != count {
            self.smoothed.resize(count, [0.0; 3]);
        }
        out.resize(count, [0, 0, 0]);

        let alpha = if cfg.smoothing_ms == 0 {
            1.0
        } else {
            let tau = (cfg.smoothing_ms as f32).max(1.0);
            (1.0 - (-dt_ms.max(1.0) / tau).exp()).clamp(0.02, 1.0)
        };

        for i in 0..count {
            if zones.get(i).is_some_and(|z| !z.enabled) {
                self.smoothed[i] = [0.0; 3];
                out[i] = [0, 0, 0];
                continue;
            }

            let [mut r, mut g, mut b] = [
                raw_leds[i][0] as f32 / 255.0,
                raw_leds[i][1] as f32 / 255.0,
                raw_leds[i][2] as f32 / 255.0,
            ];

            // 1. Saturation + Hue shift
            if (cfg.saturation - 1.0).abs() > 1e-3 || cfg.hue_shift.abs() > 1e-2 {
                let (h, s, v) = rgb_to_hsv(r, g, b);
                let h2 = (h + cfg.hue_shift / 360.0).rem_euclid(1.0);
                let s2 = (s * cfg.saturation).clamp(0.0, 1.0);
                let (nr, ng, nb) = hsv_to_rgb_f32(h2, s2, v);
                r = nr;
                g = ng;
                b = nb;
            }

            // 2. Dark threshold
            let peak = r.max(g).max(b);
            if peak < cfg.dark_threshold {
                r = 0.0;
                g = 0.0;
                b = 0.0;
            }

            // 3. Temporal smoothing
            let prev = &mut self.smoothed[i];
            prev[0] += (r - prev[0]) * alpha;
            prev[1] += (g - prev[1]) * alpha;
            prev[2] += (b - prev[2]) * alpha;

            out[i] = finalize_color(prev[0], prev[1], prev[2], cfg);
        }
    }

    pub fn render_static(
        &mut self,
        zones: &[AmbilightZone],
        static_cfg: &AmbilightStaticConfig,
        color_cfg: &AmbilightColorConfig,
        out: &mut Vec<[u8; 3]>,
    ) {
        let count = zones.len();
        out.resize(count, [0, 0, 0]);
        let [sr, sg, sb] = [
            static_cfg.color[0] as f32 / 255.0,
            static_cfg.color[1] as f32 / 255.0,
            static_cfg.color[2] as f32 / 255.0,
        ];
        let final_rgb = finalize_color(sr, sg, sb, color_cfg);
        for (i, z) in zones.iter().enumerate() {
            out[i] = if z.enabled { final_rgb } else { [0, 0, 0] };
        }
    }

    pub fn render_mood(
        &mut self,
        time_secs: f32,
        zones: &[AmbilightZone],
        static_cfg: &AmbilightStaticConfig,
        color_cfg: &AmbilightColorConfig,
        out: &mut Vec<[u8; 3]>,
    ) {
        let count = zones.len();
        out.resize(count, [0, 0, 0]);
        if count == 0 {
            return;
        }
        let speed = static_cfg.mood_speed.clamp(0.1, 5.0);
        let t = time_secs * speed;

        for (i, z) in zones.iter().enumerate() {
            if !z.enabled {
                out[i] = [0, 0, 0];
                continue;
            }
            let pos = i as f32 / count as f32;
            let (r, g, b) = match static_cfg.mood_effect {
                MoodEffect::ColorCycle => {
                    let hue = (t * 0.08).rem_euclid(1.0);
                    hsv_to_rgb_f32(hue, 0.9, 1.0)
                }
                MoodEffect::Breathing => {
                    let wave = 0.25 + 0.75 * (0.5 + 0.5 * (t * 1.4).sin());
                    let sr = static_cfg.color[0] as f32 / 255.0;
                    let sg = static_cfg.color[1] as f32 / 255.0;
                    let sb = static_cfg.color[2] as f32 / 255.0;
                    (sr * wave, sg * wave, sb * wave)
                }
                MoodEffect::RainbowWave => {
                    let hue = (pos + t * 0.12).rem_euclid(1.0);
                    hsv_to_rgb_f32(hue, 0.95, 1.0)
                }
                MoodEffect::WarmFire => {
                    let flicker = 0.72
                        + 0.18 * (t * 3.1 + pos * 11.0).sin()
                        + 0.10 * (t * 5.7 - pos * 19.0).cos();
                    let hue = (0.04 + 0.03 * (t * 1.3 + pos * 5.0).sin()).clamp(0.0, 0.12);
                    hsv_to_rgb_f32(hue, 0.95, flicker.clamp(0.2, 1.0))
                }
                MoodEffect::OceanCalm => {
                    let wave = 0.5 + 0.5 * (t * 0.65 + pos * std::f32::consts::TAU).sin();
                    let hue = 0.50 + 0.14 * wave;
                    let val = 0.65 + 0.35 * (0.5 + 0.5 * (t * 0.9 - pos * 4.0).cos());
                    hsv_to_rgb_f32(hue, 0.85, val)
                }
            };
            out[i] = finalize_color(r, g, b, color_cfg);
        }
    }
}

fn finalize_color(r: f32, g: f32, b: f32, cfg: &AmbilightColorConfig) -> [u8; 3] {
    let gamma = cfg.gamma.clamp(0.5, 3.5);
    let min_b = cfg.min_brightness.clamp(0.0, 0.5);
    let bright = cfg.brightness.clamp(0.0, 1.0);

    let apply = |v: f32, wb: f32| -> u8 {
        let clamped = v.clamp(0.0, 1.0);
        let gamma_v = if (gamma - 1.0).abs() > 1e-3 {
            clamped.powf(gamma)
        } else {
            clamped
        };
        let floored = gamma_v.max(min_b);
        let scaled = (floored * bright * wb.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        (scaled * 255.0).round() as u8
    };

    [
        apply(r, cfg.white_r),
        apply(g, cfg.white_g),
        apply(b, cfg.white_b),
    ]
}

/// Сэмплирует зоны с захваченного RGBA-кадра экрана (с опциональной обрезкой чёрных полос).
pub fn sample_zones_from_rgba(
    raw: &[u8],
    width: usize,
    height: usize,
    zones: &[AmbilightZone],
    black_bar_detection: bool,
    out: &mut Vec<[u8; 3]>,
) {
    out.resize(zones.len(), [0, 0, 0]);
    if width == 0 || height == 0 || raw.len() < width * height * 4 {
        for px in out.iter_mut() {
            *px = [0, 0, 0];
        }
        return;
    }

    let (crop_x0, crop_y0, crop_x1, crop_y1) = if black_bar_detection {
        detect_active_rect(raw, width, height)
    } else {
        (0, 0, width, height)
    };
    let cw = (crop_x1 - crop_x0).max(1) as f32;
    let ch = (crop_y1 - crop_y0).max(1) as f32;

    for (i, z) in zones.iter().enumerate() {
        if !z.enabled {
            out[i] = [0, 0, 0];
            continue;
        }
        let x0 = (crop_x0 as f32 + z.left * cw).floor().clamp(0.0, (width - 1) as f32) as usize;
        let x1 = (crop_x0 as f32 + z.right * cw).ceil().clamp((x0 + 1) as f32, width as f32) as usize;
        let y0 = (crop_y0 as f32 + z.top * ch).floor().clamp(0.0, (height - 1) as f32) as usize;
        let y1 = (crop_y0 as f32 + z.bottom * ch).ceil().clamp((y0 + 1) as f32, height as f32) as usize;

        let stride_x = ((x1 - x0) / 8).max(1);
        let stride_y = ((y1 - y0) / 8).max(1);

        let mut r_sum = 0u64;
        let mut g_sum = 0u64;
        let mut b_sum = 0u64;
        let mut count = 0u64;

        let mut y = y0;
        while y < y1 {
            let row_offset = y * width;
            let mut x = x0;
            while x < x1 {
                let idx = (row_offset + x) * 4;
                r_sum += raw[idx] as u64;
                g_sum += raw[idx + 1] as u64;
                b_sum += raw[idx + 2] as u64;
                count += 1;
                x += stride_x;
            }
            y += stride_y;
        }

        if count > 0 {
            out[i] = [
                (r_sum / count) as u8,
                (g_sum / count) as u8,
                (b_sum / count) as u8,
            ];
        } else {
            out[i] = [0, 0, 0];
        }
    }
}

/// Быстрый поиск границ активного видео (обрезка чёрных кино-полос сверху/снизу/по бокам).
fn detect_active_rect(raw: &[u8], width: usize, height: usize) -> (usize, usize, usize, usize) {
    const LUMA_THRESHOLD: u32 = 16;
    let max_crop_y = height / 4;
    let max_crop_x = width / 4;
    let step_x = (width / 24).max(1);
    let step_y = (height / 24).max(1);

    let row_is_black = |y: usize| -> bool {
        let mut x = width / 8;
        let end = width - width / 8;
        while x < end {
            let idx = (y * width + x) * 4;
            let peak = (raw[idx] as u32)
                .max(raw[idx + 1] as u32)
                .max(raw[idx + 2] as u32);
            if peak > LUMA_THRESHOLD {
                return false;
            }
            x += step_x;
        }
        true
    };

    let col_is_black = |x: usize| -> bool {
        let mut y = height / 8;
        let end = height - height / 8;
        while y < end {
            let idx = (y * width + x) * 4;
            let peak = (raw[idx] as u32)
                .max(raw[idx + 1] as u32)
                .max(raw[idx + 2] as u32);
            if peak > LUMA_THRESHOLD {
                return false;
            }
            y += step_y;
        }
        true
    };

    let mut top = 0;
    while top < max_crop_y && row_is_black(top) {
        top += 4;
    }
    let mut bottom = height;
    while bottom > height - max_crop_y && bottom > top + 8 && row_is_black(bottom - 1) {
        bottom -= 4;
    }

    let mut left = 0;
    while left < max_crop_x && col_is_black(left) {
        left += 4;
    }
    let mut right = width;
    while right > width - max_crop_x && right > left + 8 && col_is_black(right - 1) {
        right -= 4;
    }

    // Если весь экран чёрный (например, тёмная сцена), не обрезаем кадр.
    if top >= max_crop_y && bottom <= height - max_crop_y {
        return (0, 0, width, height);
    }
    if left >= max_crop_x && right <= width - max_crop_x {
        return (0, 0, width, height);
    }
    (left, top, right, bottom)
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max > 1e-5 { d / max } else { 0.0 };
    let h = if d < 1e-5 {
        0.0
    } else if (max - r).abs() < 1e-5 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, max)
}

fn hsv_to_rgb_f32(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}
