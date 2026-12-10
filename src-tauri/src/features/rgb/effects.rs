use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::features::rgb::model::{RgbEffectKind, RgbEffectParams, FRAME_H, FRAME_W};

pub struct EffectTelemetry {
    pub temp_c: Option<f32>,
    pub load_pct: f32,
    pub screen_frame: Option<Vec<[u8; 3]>>,
}

pub struct EffectEngine {
    prev_ambilight: Vec<[f32; 3]>,
}

impl EffectEngine {
    pub fn new() -> Self {
        Self {
            prev_ambilight: vec![[0.0; 3]; FRAME_W * FRAME_H],
        }
    }

    pub fn render(
        &mut self,
        time_secs: f32,
        _dt_secs: f32,
        params: &RgbEffectParams,
        telemetry: &EffectTelemetry,
        out: &mut [[u8; 3]],
    ) {
        if out.len() < FRAME_W * FRAME_H {
            return;
        }
        match params.kind {
            RgbEffectKind::RainbowWave => render_rainbow_wave(time_secs, params, out),
            RgbEffectKind::AuroraPlasma => render_aurora_plasma(time_secs, params, out),
            RgbEffectKind::GradientStatic => render_gradient_static(params, out),
            RgbEffectKind::MeteorRain => render_meteor_rain(time_secs, params, out),
            RgbEffectKind::ThermalPulse => render_thermal_pulse(time_secs, params, telemetry, out),
            RgbEffectKind::SolidColor => {
                for px in out.iter_mut().take(FRAME_W * FRAME_H) {
                    *px = params.primary_color;
                }
            }
            RgbEffectKind::ScreenAmbilight => {
                self.render_screen_ambilight(params, telemetry, out)
            }
        }
    }

    fn render_screen_ambilight(
        &mut self,
        params: &RgbEffectParams,
        telemetry: &EffectTelemetry,
        out: &mut [[u8; 3]],
    ) {
        let Some(src) = telemetry.screen_frame.as_ref() else {
            render_gradient_static(params, out);
            return;
        };
        if src.len() < FRAME_W * FRAME_H {
            render_gradient_static(params, out);
            return;
        }
        if self.prev_ambilight.len() != FRAME_W * FRAME_H {
            self.prev_ambilight.resize(FRAME_W * FRAME_H, [0.0; 3]);
        }
        let alpha = (1.0 - params.smoothing.clamp(0.0, 0.95)).clamp(0.05, 1.0);
        let sat_boost = params.saturation_boost.clamp(0.5, 2.5);

        for i in 0..(FRAME_W * FRAME_H) {
            let boosted = boost_saturation(src[i], sat_boost);
            let prev = &mut self.prev_ambilight[i];
            let mut rgb = [0u8; 3];
            for ch in 0..3 {
                prev[ch] = prev[ch] * (1.0 - alpha) + boosted[ch] as f32 * alpha;
                rgb[ch] = prev[ch].round().clamp(0.0, 255.0) as u8;
            }
            out[i] = rgb;
        }
    }
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round().clamp(0.0, 255.0) as u8,
    ]
}

fn palette3(a: [u8; 3], b: [u8; 3], c: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        lerp_rgb(a, b, t * 2.0)
    } else {
        lerp_rgb(b, c, (t - 0.5) * 2.0)
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn boost_saturation(rgb: [u8; 3], boost: f32) -> [u8; 3] {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < 1e-4 {
        return rgb;
    }
    let h = if (max - r).abs() < 1e-4 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() < 1e-4 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = ((d / max) * boost).clamp(0.0, 1.0);
    hsv_to_rgb(h, s, max)
}

fn render_rainbow_wave(time_secs: f32, params: &RgbEffectParams, out: &mut [[u8; 3]]) {
    let angle = params.angle_deg.to_radians();
    let (sin_a, cos_a) = angle.sin_cos();
    let scale = params.scale.clamp(0.2, 4.0);
    let phase = time_secs * params.speed.clamp(0.1, 5.0) * 0.25;

    for y in 0..FRAME_H {
        let ny = y as f32 / (FRAME_H - 1) as f32;
        let dy = ny - 0.5;
        for x in 0..FRAME_W {
            let nx = x as f32 / (FRAME_W - 1) as f32;
            let dx = nx - 0.5;
            let proj = (dx * cos_a + dy * sin_a) * scale;
            let swirl = (dx * dx + dy * dy).sqrt() * 0.65 * scale;
            let hue = (proj + swirl - phase).rem_euclid(1.0);
            out[y * FRAME_W + x] = hsv_to_rgb(hue, 0.95, 1.0);
        }
    }
}

fn render_aurora_plasma(time_secs: f32, params: &RgbEffectParams, out: &mut [[u8; 3]]) {
    let t = time_secs * params.speed.clamp(0.1, 5.0) * 1.4;
    let scale = params.scale.clamp(0.2, 4.0);

    for y in 0..FRAME_H {
        let ny = y as f32 / (FRAME_H - 1) as f32;
        for x in 0..FRAME_W {
            let nx = x as f32 / (FRAME_W - 1) as f32;
            let v1 = (nx * scale * 4.2 + t).sin();
            let v2 = (ny * scale * 3.4 - t * 0.72).sin();
            let v3 = ((nx + ny) * scale * 3.8 + t * 0.55).sin();
            let v4 = (((nx - 0.5).powi(2) + (ny - 0.5).powi(2)).sqrt() * scale * 7.5 - t * 0.9).sin();
            let norm = ((v1 + v2 + v3 + v4) * 0.25 + 1.0) * 0.5;
            out[y * FRAME_W + x] =
                palette3(params.primary_color, params.secondary_color, params.accent_color, norm);
        }
    }
}

fn render_gradient_static(params: &RgbEffectParams, out: &mut [[u8; 3]]) {
    let angle = params.angle_deg.to_radians();
    let (sin_a, cos_a) = angle.sin_cos();

    for y in 0..FRAME_H {
        let dy = y as f32 / (FRAME_H - 1) as f32 - 0.5;
        for x in 0..FRAME_W {
            let dx = x as f32 / (FRAME_W - 1) as f32 - 0.5;
            let t = (dx * cos_a + dy * sin_a + 0.5).clamp(0.0, 1.0);
            out[y * FRAME_W + x] = lerp_rgb(params.primary_color, params.secondary_color, t);
        }
    }
}

fn render_meteor_rain(time_secs: f32, params: &RgbEffectParams, out: &mut [[u8; 3]]) {
    let speed = params.speed.clamp(0.1, 5.0);
    let tail_len = (0.35 / params.scale.clamp(0.2, 4.0)).clamp(0.12, 0.75);
    let bg = [
        (params.accent_color[0] as f32 * 0.08) as u8,
        (params.accent_color[1] as f32 * 0.08) as u8,
        (params.accent_color[2] as f32 * 0.08) as u8,
    ];
    for px in out.iter_mut().take(FRAME_W * FRAME_H) {
        *px = bg;
    }

    const LANES: usize = 14;
    for lane in 0..LANES {
        let seed = lane as f32 * 1.732_05 + 0.37;
        let lane_x = (((lane as f32 + 0.5) / LANES as f32) + (seed.sin() * 0.02)).clamp(0.02, 0.98);
        let lane_speed = (0.42 + ((lane * 7) % 5) as f32 * 0.14) * speed;
        let head_y = (time_secs * lane_speed + seed.fract()).rem_euclid(1.45) - 0.15;
        let color = if lane % 2 == 0 {
            params.primary_color
        } else {
            params.secondary_color
        };

        let cx = (lane_x * (FRAME_W - 1) as f32).round() as i32;
        for y in 0..FRAME_H {
            let ny = y as f32 / (FRAME_H - 1) as f32;
            let dy = head_y - ny;
            if !(0.0..=tail_len).contains(&dy) {
                continue;
            }
            let intensity = (1.0 - dy / tail_len).powf(2.1);
            for dx in -2..=2 {
                let x = cx + dx;
                if x < 0 || x >= FRAME_W as i32 {
                    continue;
                }
                let radial = 1.0 - (dx.abs() as f32 / 2.6);
                let gain = (intensity * radial).clamp(0.0, 1.0);
                let px = &mut out[y * FRAME_W + x as usize];
                for ch in 0..3 {
                    let added = px[ch] as f32 + color[ch] as f32 * gain;
                    px[ch] = added.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn render_thermal_pulse(
    time_secs: f32,
    params: &RgbEffectParams,
    telemetry: &EffectTelemetry,
    out: &mut [[u8; 3]],
) {
    let temp = telemetry
        .temp_c
        .filter(|v| v.is_finite())
        .unwrap_or(38.0)
        .clamp(20.0, 105.0);
    let load = if telemetry.load_pct.is_finite() {
        telemetry.load_pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let heat = ((temp - 35.0) / 50.0).clamp(0.0, 1.0);

    let cool = [0, 190, 255];
    let warm = [255, 175, 25];
    let hot = [255, 32, 32];
    let base = palette3(cool, warm, hot, heat);
    let secondary = palette3([20, 95, 255], [255, 110, 20], [180, 10, 40], heat);

    let pulse_freq = (0.85 + load / 35.0) * params.speed.clamp(0.1, 5.0);
    let scale = params.scale.clamp(0.2, 4.0);

    for y in 0..FRAME_H {
        let dy = y as f32 / (FRAME_H - 1) as f32 - 0.5;
        for x in 0..FRAME_W {
            let dx = x as f32 / (FRAME_W - 1) as f32 - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let wave = ((dist * 8.0 * scale - time_secs * pulse_freq * 2.5).sin() + 1.0) * 0.5;
            let col = lerp_rgb(secondary, base, wave);
            let boost = 0.72 + 0.28 * wave;
            out[y * FRAME_W + x] = [
                (col[0] as f32 * boost).round().clamp(0.0, 255.0) as u8,
                (col[1] as f32 * boost).round().clamp(0.0, 255.0) as u8,
                (col[2] as f32 * boost).round().clamp(0.0, 255.0) as u8,
            ];
        }
    }
}

pub struct ScreenSampler {
    active_gate: Arc<(Mutex<bool>, Condvar)>,
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<Vec<[u8; 3]>>>>,
}

impl ScreenSampler {
    pub fn new() -> Self {
        let active_gate = Arc::new((Mutex::new(false), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));

        let gate_bg = active_gate.clone();
        let stop_bg = stop.clone();
        let latest_bg = latest.clone();
        thread::Builder::new()
            .name("lumen-rgb-screen".into())
            .spawn(move || {
                let mut consecutive_failures = 0u32;
                while !stop_bg.load(Ordering::Relaxed) {
                    {
                        let (lock, cvar) = &*gate_bg;
                        let mut active = match lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        while !*active && !stop_bg.load(Ordering::Relaxed) {
                            active = match cvar.wait(active) {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        if stop_bg.load(Ordering::Relaxed) {
                            break;
                        }
                    }
                    if let Some(frame) = capture_primary_downsampled() {
                        consecutive_failures = 0;
                        if let Ok(mut guard) = latest_bg.lock() {
                            *guard = Some(frame);
                        }
                    } else {
                        consecutive_failures = consecutive_failures.saturating_add(1);
                        if consecutive_failures >= 5 {
                            if let Ok(mut guard) = latest_bg.lock() {
                                *guard = None;
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(66));
                }
            })
            .ok();

        Self {
            active_gate,
            stop,
            latest,
        }
    }

    pub fn set_active(&self, active: bool) {
        let (lock, cvar) = &*self.active_gate;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if *guard != active {
            *guard = active;
            if active {
                cvar.notify_all();
            } else if let Ok(mut latest) = self.latest.lock() {
                *latest = None;
            }
        }
    }

    pub fn latest_frame(&self) -> Option<Vec<[u8; 3]>> {
        self.latest.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let (lock, cvar) = &*self.active_gate;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        *guard = false;
        cvar.notify_all();
    }
}

fn capture_primary_downsampled() -> Option<Vec<[u8; 3]>> {
    let monitors = xcap::Monitor::all().ok()?;
    let mon = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())?;
    let img = mon.capture_image().ok()?;
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let raw = img.as_raw();
    let mut out = vec![[0u8; 3]; FRAME_W * FRAME_H];
    let step_x = (w / FRAME_W).max(1);
    let step_y = (h / FRAME_H).max(1);

    for fy in 0..FRAME_H {
        let sy0 = (fy * h) / FRAME_H;
        let sy1 = ((fy + 1) * h / FRAME_H).max(sy0 + 1).min(h);
        for fx in 0..FRAME_W {
            let sx0 = (fx * w) / FRAME_W;
            let sx1 = ((fx + 1) * w / FRAME_W).max(sx0 + 1).min(w);
            let mut r_sum = 0u64;
            let mut g_sum = 0u64;
            let mut b_sum = 0u64;
            let mut count = 0u64;
            let stride_y = (step_y / 3).max(1);
            let stride_x = (step_x / 3).max(1);
            let mut y = sy0;
            while y < sy1 {
                let mut x = sx0;
                while x < sx1 {
                    let idx = (y * w + x) * 4;
                    if idx + 2 < raw.len() {
                        r_sum += raw[idx] as u64;
                        g_sum += raw[idx + 1] as u64;
                        b_sum += raw[idx + 2] as u64;
                        count += 1;
                    }
                    x += stride_x;
                }
                y += stride_y;
            }
            if count > 0 {
                out[fy * FRAME_W + fx] = [
                    (r_sum / count) as u8,
                    (g_sum / count) as u8,
                    (b_sum / count) as u8,
                ];
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::rgb::model::{RgbEffectKind, RgbEffectParams, FRAME_H, FRAME_W};

    #[test]
    fn procedural_effects_produce_non_black_varied_frames() {
        let mut engine = EffectEngine::new();
        let mut buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let tele = EffectTelemetry {
            temp_c: None,
            load_pct: 0.0,
            screen_frame: None,
        };

        for kind in [
            RgbEffectKind::RainbowWave,
            RgbEffectKind::AuroraPlasma,
            RgbEffectKind::GradientStatic,
            RgbEffectKind::SolidColor,
            RgbEffectKind::MeteorRain,
        ] {
            let mut params = RgbEffectParams::default();
            params.kind = kind;
            engine.render(1.25, 0.033, &params, &tele, &mut buf);
            let non_black = buf.iter().filter(|p| **p != [0, 0, 0]).count();
            assert!(non_black > 50, "{kind:?} rendered mostly black");
        }
    }

    #[test]
    fn thermal_pulse_shifts_from_cool_to_hot_and_handles_missing_temp() {
        let mut engine = EffectEngine::new();
        let mut cold_buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut hot_buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut params = RgbEffectParams::default();
        params.kind = RgbEffectKind::ThermalPulse;

        engine.render(
            0.5,
            0.033,
            &params,
            &EffectTelemetry {
                temp_c: None,
                load_pct: 10.0,
                screen_frame: None,
            },
            &mut cold_buf,
        );
        engine.render(
            0.5,
            0.033,
            &params,
            &EffectTelemetry {
                temp_c: Some(88.0),
                load_pct: 95.0,
                screen_frame: None,
            },
            &mut hot_buf,
        );

        let avg_b_cold: u64 = cold_buf.iter().map(|p| p[2] as u64).sum();
        let avg_r_cold: u64 = cold_buf.iter().map(|p| p[0] as u64).sum();
        let avg_r_hot: u64 = hot_buf.iter().map(|p| p[0] as u64).sum();
        let avg_b_hot: u64 = hot_buf.iter().map(|p| p[2] as u64).sum();

        assert!(avg_b_cold > avg_r_cold);
        assert!(avg_r_hot > avg_b_hot);
    }

    #[test]
    fn screen_ambilight_smooths_and_boosts_screen_or_falls_back() {
        let mut engine = EffectEngine::new();
        let mut buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut params = RgbEffectParams::default();
        params.kind = RgbEffectKind::ScreenAmbilight;
        params.smoothing = 0.5;
        params.saturation_boost = 1.4;

        engine.render(
            1.0,
            0.033,
            &params,
            &EffectTelemetry {
                temp_c: None,
                load_pct: 0.0,
                screen_frame: None,
            },
            &mut buf,
        );
        assert!(buf.iter().any(|p| *p != [0, 0, 0]));

        let src = vec![[200, 40, 40]; FRAME_W * FRAME_H];
        engine.render(
            1.033,
            0.033,
            &params,
            &EffectTelemetry {
                temp_c: None,
                load_pct: 0.0,
                screen_frame: Some(src),
            },
            &mut buf,
        );
        assert!(buf[0][0] > buf[0][1]);
    }

    #[test]
    fn thermal_pulse_handles_nan_telemetry_without_black_frame() {
        let mut engine = EffectEngine::new();
        let mut buf = vec![[0u8; 3]; FRAME_W * FRAME_H];
        let mut params = RgbEffectParams::default();
        params.kind = RgbEffectKind::ThermalPulse;
        engine.render(
            0.5,
            0.033,
            &params,
            &EffectTelemetry {
                temp_c: Some(f32::NAN),
                load_pct: f32::NAN,
                screen_frame: None,
            },
            &mut buf,
        );
        assert!(buf.iter().any(|p| *p != [0, 0, 0]));
    }
}
