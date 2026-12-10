use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

pub const DEFAULT_IGNORED_PROCESSES: &[&str] = &[
    "lumen.exe",
    "lumen-hwmon.exe",
    "explorer.exe",
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "wininit.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "taskmgr.exe",
    "systemsettings.exe",
    "sihost.exe",
    "ctfmon.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "opera.exe",
    "brave.exe",
    "vivaldi.exe",
    "arc.exe",
    "code.exe",
    "cursor.exe",
    "devenv.exe",
    "windowsterminal.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "discord.exe",
    "telegram.exe",
    "slack.exe",
    "spotify.exe",
    "steamwebhelper.exe",
    "obs64.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum GraphicsApi {
    Dxgi,
    D3d9,
    DxgKrnl,
    Unknown,
}

impl GraphicsApi {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dxgi => "DXGI",
            Self::D3d9 => "D3D9",
            Self::DxgKrnl => "DxgKrnl",
            Self::Unknown => "",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FpsMetrics {
    pub fps: f64,
    pub avg_fps: f64,
    pub min_fps: f64,
    pub max_fps: f64,
    pub low_1_fps: f64,
    pub low_01_fps: f64,
    pub frametime_ms: f64,
    pub frametime_history: Vec<f64>,
    pub frame_count: u64,
    pub session_secs: u64,
}

impl Default for FpsMetrics {
    fn default() -> Self {
        Self {
            fps: 0.0,
            avg_fps: 0.0,
            min_fps: 0.0,
            max_fps: 0.0,
            low_1_fps: 0.0,
            low_01_fps: 0.0,
            frametime_ms: 0.0,
            frametime_history: Vec::new(),
            frame_count: 0,
            session_secs: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct FrameSample {
    ts_ms: f64,
    dt_ms: f64,
}

/// Кольцевой буфер кадров для расчёта текущего FPS, Avg/Min/Max и 1% / 0.1% Low.
#[derive(Debug, Clone)]
pub struct FrameBuffer {
    /// Короткое окно (1.5 сек) для мгновенного FPS и текущего фреймтайма.
    short_window_ms: f64,
    /// Длинное окно (до `max_samples` кадров) для Avg / Min / Max / 1% / 0.1% Low.
    max_samples: usize,
    /// Сколько последних фреймтаймов отдавать в график.
    history_len: usize,
    samples: VecDeque<FrameSample>,
    last_ts_ms: Option<f64>,
    session_start_ms: Option<f64>,
    total_frames: u64,
}

impl Default for FrameBuffer {
    fn default() -> Self {
        Self::new(1500.0, 2400, 90)
    }
}

impl FrameBuffer {
    pub fn new(short_window_ms: f64, max_samples: usize, history_len: usize) -> Self {
        Self {
            short_window_ms: short_window_ms.max(250.0),
            max_samples: max_samples.max(64),
            history_len: history_len.max(16),
            samples: VecDeque::with_capacity(max_samples.min(4096)),
            last_ts_ms: None,
            session_start_ms: None,
            total_frames: 0,
        }
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.last_ts_ms = None;
        self.session_start_ms = None;
        self.total_frames = 0;
    }

    /// Регистрирует метку времени Present-события в миллисекундах (монотонные часы).
    pub fn push_timestamp_ms(&mut self, ts_ms: f64) {
        if !ts_ms.is_finite() || ts_ms < 0.0 {
            return;
        }
        if self.session_start_ms.is_none() {
            self.session_start_ms = Some(ts_ms);
        }
        if let Some(prev) = self.last_ts_ms {
            let dt = ts_ms - prev;
            // Игнорируем дубликаты (< 0.15ms, > 6600 FPS) и длинные паузы (> 2000ms)
            if dt >= 0.15 && dt <= 2000.0 {
                self.push_frametime_ms(ts_ms, dt);
            } else if dt > 2000.0 {
                // После паузы / Alt-Tab просто обновляем опорную метку
                self.last_ts_ms = Some(ts_ms);
                return;
            } else {
                return;
            }
        }
        self.last_ts_ms = Some(ts_ms);
    }

    /// Прямой ввод интервала кадра (используется и в юнит-тестах).
    pub fn push_frametime_ms(&mut self, ts_ms: f64, dt_ms: f64) {
        if !dt_ms.is_finite() || dt_ms <= 0.0 {
            return;
        }
        if self.session_start_ms.is_none() {
            self.session_start_ms = Some((ts_ms - dt_ms).max(0.0));
        }
        self.last_ts_ms = Some(ts_ms);
        self.total_frames = self.total_frames.saturating_add(1);
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(FrameSample { ts_ms, dt_ms });
    }

    pub fn is_stale(&self, now_ms: f64, stale_after_ms: f64) -> bool {
        match self.last_ts_ms {
            Some(last) => (now_ms - last) > stale_after_ms,
            None => true,
        }
    }

    pub fn last_ts_or_zero(&self) -> f64 {
        self.last_ts_ms.unwrap_or(0.0)
    }

    pub fn compute(&self, now_ms: f64) -> FpsMetrics {
        let session_secs = self
            .session_start_ms
            .map(|start| ((now_ms - start).max(0.0) / 1000.0) as u64)
            .unwrap_or(0);

        if self.samples.is_empty() {
            return FpsMetrics {
                session_secs,
                ..FpsMetrics::default()
            };
        }

        // Если кадры перестали приходить больше 2 секунд назад — текущий FPS = 0, но статистику сессии сохраняем
        let stale = self.is_stale(now_ms, 2000.0);

        let short_cutoff = now_ms - self.short_window_ms;
        let mut short_sum = 0.0;
        let mut short_count = 0usize;

        let mut all_dts: Vec<f64> = Vec::with_capacity(self.samples.len());
        let mut all_sum = 0.0;
        let mut min_dt = f64::INFINITY;
        let mut max_dt = 0.0_f64;

        for s in &self.samples {
            all_dts.push(s.dt_ms);
            all_sum += s.dt_ms;
            if s.dt_ms < min_dt {
                min_dt = s.dt_ms;
            }
            if s.dt_ms > max_dt {
                max_dt = s.dt_ms;
            }
            if s.ts_ms >= short_cutoff {
                short_sum += s.dt_ms;
                short_count += 1;
            }
        }

        let (fps, frametime_ms) = if stale || short_count == 0 {
            (0.0, 0.0)
        } else {
            let mean_short = short_sum / short_count as f64;
            let current_fps = if mean_short > 0.0 {
                1000.0 / mean_short
            } else {
                0.0
            };
            (round1(current_fps), round2(mean_short))
        };

        let avg_dt = all_sum / all_dts.len() as f64;
        let avg_fps = if avg_dt > 0.0 {
            round1(1000.0 / avg_dt)
        } else {
            0.0
        };
        let max_fps = if min_dt > 0.0 && min_dt.is_finite() {
            round1(1000.0 / min_dt)
        } else {
            0.0
        };
        let min_fps = if max_dt > 0.0 {
            round1(1000.0 / max_dt)
        } else {
            0.0
        };

        all_dts.sort_by(|a, b| a.total_cmp(b));
        let p99_ms = percentile_sorted(&all_dts, 0.99);
        let p999_ms = percentile_sorted(&all_dts, 0.999);
        let low_1_fps = if p99_ms > 0.0 {
            round1(1000.0 / p99_ms)
        } else {
            0.0
        };
        let low_01_fps = if p999_ms > 0.0 {
            round1(1000.0 / p999_ms)
        } else {
            0.0
        };

        let hist_skip = self.samples.len().saturating_sub(self.history_len);
        let frametime_history: Vec<f64> = self
            .samples
            .iter()
            .skip(hist_skip)
            .map(|s| round2(s.dt_ms))
            .collect();

        FpsMetrics {
            fps,
            avg_fps,
            min_fps,
            max_fps,
            low_1_fps,
            low_01_fps,
            frametime_ms,
            frametime_history,
            frame_count: self.total_frames,
            session_secs,
        }
    }
}

/// Вычисляет перцентиль `q` (в диапазоне 0.0..=1.0) по отсортированному по возрастанию срезу.
pub fn percentile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let q = q.clamp(0.0, 1.0);
    let idx = ((sorted.len() - 1) as f64 * q).ceil() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Нормализует имя процесса (берёт basename и приводит к нижнему регистру).
pub fn normalize_process_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    base.to_ascii_lowercase()
}

/// Проверяет, должен ли процесс игнорироваться при автодетекте игр.
pub fn is_process_ignored(name: &str, custom_ignored: &[String]) -> bool {
    let norm = normalize_process_name(name);
    if norm.is_empty() {
        return true;
    }
    if DEFAULT_IGNORED_PROCESSES.iter().any(|item| *item == norm) {
        return true;
    }
    custom_ignored
        .iter()
        .any(|item| normalize_process_name(item) == norm)
}

#[cfg(test)]
mod tests {
    use super::{is_process_ignored, normalize_process_name, percentile_sorted, FrameBuffer};

    #[test]
    fn computes_exact_fps_and_percentiles_from_ring_buffer() {
        let mut buf = FrameBuffer::new(1500.0, 1000, 32);
        // 990 стабильных кадров по 10.0 мс (100 FPS), 9 кадров по 20.0 мс (50 FPS), 1 спайк 50.0 мс (20 FPS)
        let mut ts = 0.0;
        for _ in 0..990 {
            ts += 10.0;
            buf.push_frametime_ms(ts, 10.0);
        }
        for _ in 0..9 {
            ts += 20.0;
            buf.push_frametime_ms(ts, 20.0);
        }
        ts += 50.0;
        buf.push_frametime_ms(ts, 50.0);

        let metrics = buf.compute(ts);
        assert_eq!(metrics.frame_count, 1000);
        assert_eq!(metrics.max_fps, 100.0);
        assert_eq!(metrics.min_fps, 20.0);
        // 99-й перцентиль попадает в 20.0 мс => 50 FPS
        assert_eq!(metrics.low_1_fps, 50.0);
        // 99.9-й перцентиль попадает в 50.0 мс => 20 FPS
        assert_eq!(metrics.low_01_fps, 20.0);
        assert!(metrics.avg_fps > 98.0 && metrics.avg_fps < 100.0);
        assert_eq!(metrics.frametime_history.len(), 32);
        assert_eq!(*metrics.frametime_history.last().unwrap(), 50.0);
    }

    #[test]
    fn ring_buffer_handles_timestamps_and_stale_window() {
        let mut buf = FrameBuffer::new(1000.0, 200, 16);
        let mut t = 1000.0;
        for _ in 0..61 {
            buf.push_timestamp_ms(t);
            t += 16.666_667;
        }
        let fresh = buf.compute(t);
        assert!((fresh.fps - 60.0).abs() < 0.2, "got {}", fresh.fps);
        assert!((fresh.frametime_ms - 16.67).abs() < 0.1);

        // Через 3 секунды без новых кадров текущий FPS сбрасывается в 0, но avg остаётся
        let stale = buf.compute(t + 3000.0);
        assert_eq!(stale.fps, 0.0);
        assert!((stale.avg_fps - 60.0).abs() < 0.2);

        buf.reset();
        assert_eq!(buf.compute(t + 3500.0).frame_count, 0);
    }

    #[test]
    fn filters_system_browser_and_custom_ignored_processes() {
        assert_eq!(
            normalize_process_name(r"C:\Games\Cyberpunk2077\bin\x64\Cyberpunk2077.exe"),
            "cyberpunk2077.exe"
        );
        assert!(is_process_ignored("lumen.exe", &[]));
        assert!(is_process_ignored("C:\\Windows\\explorer.exe", &[]));
        assert!(is_process_ignored("chrome.exe", &[]));
        assert!(!is_process_ignored("Cyberpunk2077.exe", &[]));
        assert!(is_process_ignored(
            "Launcher.exe",
            &["launcher.exe".to_string()]
        ));
        assert!(is_process_ignored("", &[]));
    }

    #[test]
    fn percentile_handles_edge_cases() {
        assert_eq!(percentile_sorted(&[], 0.99), 0.0);
        assert_eq!(percentile_sorted(&[16.0], 0.99), 16.0);
        assert_eq!(percentile_sorted(&[8.0, 16.0, 32.0], 0.5), 16.0);
    }
}
