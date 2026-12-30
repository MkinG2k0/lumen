//! Локальный захват микрофона через WASAPI строго на время удержания клавиши.
//!
//! Аудио держится только в оперативной памяти, не пишется на диск и никуда не отправляется.
//! При освобождении `CaptureHandle` аудиоклиент и COM-ресурсы немедленно закрываются.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{GUID, PCWSTR};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

use super::hotkey::{self, HoldBinding};

const TARGET_SAMPLE_RATE: u32 = 16_000;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const POLL_INTERVAL: Duration = Duration::from_millis(15);
const MAX_HOLD_DURATION: Duration = Duration::from_secs(120);
const MAX_LOCKED_DURATION: Duration = Duration::from_secs(300);
const WATCHDOG_MISS_LIMIT: u32 = 10; // ~150 ms

pub(super) enum AudioMsg {
    Samples(Vec<f32>),
    Error(String),
    End,
}

pub(super) struct CaptureHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureHandle {
    pub(super) fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn start_capture(
    device_id: String,
    level_bits: Arc<AtomicU32>,
    tx: mpsc::Sender<AudioMsg>,
    hold_binding: Option<HoldBinding>,
    on_watchdog_release: Box<dyn FnOnce() + Send + 'static>,
) -> CaptureHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let thread = thread::Builder::new()
        .name("lumen-dictation-mic".into())
        .spawn(move || {
            let res = capture_loop(
                &device_id,
                &stop_flag,
                &level_bits,
                &tx,
                hold_binding,
                on_watchdog_release,
            );
            if let Err(err) = res {
                let _ = tx.send(AudioMsg::Error(err));
            }
            level_bits.store(0.0f32.to_bits(), Ordering::Release);
            let _ = tx.send(AudioMsg::End);
        })
        .ok();
    CaptureHandle { stop, thread }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleKind {
    Float32,
    Pcm16,
    Pcm24,
    Pcm32,
}

#[derive(Clone, Copy, Debug)]
struct CaptureFormat {
    sample_rate: u32,
    channels: usize,
    bits_per_sample: u16,
    block_align: usize,
    kind: SampleKind,
}

struct MixFormatGuard(*mut WAVEFORMATEX);

impl Drop for MixFormatGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0 as *const _));
            }
        }
    }
}

fn parse_wave_format(fmt: &WAVEFORMATEX) -> Result<CaptureFormat, String> {
    let channels = usize::from(fmt.nChannels).max(1);
    let block_align = usize::from(fmt.nBlockAlign);
    let sample_rate = fmt.nSamplesPerSec.max(1);
    let bits = fmt.wBitsPerSample;
    let tag = fmt.wFormatTag;

    let kind = if tag == WAVE_FORMAT_IEEE_FLOAT_TAG && bits == 32 {
        SampleKind::Float32
    } else if tag == WAVE_FORMAT_PCM as u16 {
        match bits {
            16 => SampleKind::Pcm16,
            24 => SampleKind::Pcm24,
            32 => SampleKind::Pcm32,
            other => return Err(format!("Неподдерживаемая разрядность PCM: {other} бит")),
        }
    } else if tag == WAVE_FORMAT_EXTENSIBLE_TAG
        && usize::from(fmt.cbSize) >= 22
    {
        let ext = unsafe { &*(fmt as *const WAVEFORMATEX as *const WAVEFORMATEXTENSIBLE) };
        let sub = ext.SubFormat;
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleKind::Float32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
            match bits {
                16 => SampleKind::Pcm16,
                24 => SampleKind::Pcm24,
                32 => SampleKind::Pcm32,
                other => return Err(format!("Неподдерживаемая разрядность PCM: {other} бит")),
            }
        } else {
            return Err("Неподдерживаемый формат аудиоустройства (extensible)".into());
        }
    } else {
        return Err(format!(
            "Неподдерживаемый формат аудиоустройства: tag={tag}, bits={bits}"
        ));
    };

    if block_align < channels * usize::from(bits / 8) {
        return Err("Некорректный размер фрейма аудиоустройства".into());
    }

    Ok(CaptureFormat {
        sample_rate,
        channels,
        bits_per_sample: bits,
        block_align,
        kind,
    })
}

fn select_capture_device(
    enumerator: &IMMDeviceEnumerator,
    device_id: &str,
) -> Result<IMMDevice, String> {
    let trimmed = device_id.trim();
    if !trimmed.is_empty() {
        let mut wide: Vec<u16> = trimmed.encode_utf16().collect();
        wide.push(0);
        if let Ok(dev) = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) } {
            return Ok(dev);
        }
    }
    unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }
        .or_else(|_| unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) })
        .map_err(|_| "Микрофон не найден. Подключите устройство записи.".to_string())
}

fn capture_loop(
    device_id: &str,
    stop: &AtomicBool,
    level_bits: &AtomicU32,
    tx: &mpsc::Sender<AudioMsg>,
    hold_binding: Option<HoldBinding>,
    on_watchdog_release: Box<dyn FnOnce() + Send + 'static>,
) -> Result<(), String> {
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let res = capture_inner(
        device_id,
        stop,
        level_bits,
        tx,
        hold_binding,
        on_watchdog_release,
    );
    if com_hr.is_ok() {
        unsafe {
            CoUninitialize();
        }
    }
    res
}

fn capture_inner(
    device_id: &str,
    stop: &AtomicBool,
    level_bits: &AtomicU32,
    tx: &mpsc::Sender<AudioMsg>,
    hold_binding: Option<HoldBinding>,
    on_watchdog_release: Box<dyn FnOnce() + Send + 'static>,
) -> Result<(), String> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| format!("Не удалось открыть аудиоподсистему Windows: {e}"))?;
    let device = select_capture_device(&enumerator, device_id)?;
    let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Не удалось получить доступ к микрофону: {e}"))?;

    let target_fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT_TAG,
        nChannels: 1,
        nSamplesPerSec: TARGET_SAMPLE_RATE,
        nAvgBytesPerSec: TARGET_SAMPLE_RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };

    let auto_convert_flags =
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    let init_direct = unsafe {
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            auto_convert_flags,
            1_000_000, // 100 ms buffer
            0,
            &target_fmt,
            None,
        )
    };

    let format = if init_direct.is_ok() {
        CaptureFormat {
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 1,
            bits_per_sample: 32,
            block_align: 4,
            kind: SampleKind::Float32,
        }
    } else {
        let mix_ptr = unsafe { audio_client.GetMixFormat() }
            .map_err(|e| format!("Не удалось прочитать формат микрофона: {e}"))?;
        let _guard = MixFormatGuard(mix_ptr);
        if mix_ptr.is_null() {
            return Err("Аудиоустройство вернуло пустой формат".into());
        }
        let parsed = parse_wave_format(unsafe { &*mix_ptr })?;
        unsafe {
            audio_client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, mix_ptr, None)
                .map_err(|e| format!("Не удалось инициализировать запись микрофона: {e}"))?;
        }
        parsed
    };

    let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }
        .map_err(|e| format!("Не удалось создать поток записи: {e}"))?;
    unsafe { audio_client.Start() }
        .map_err(|e| format!("Не удалось запустить запись с микрофона: {e}"))?;

    let mut resampler = LinearResampler::new(format.sample_rate, TARGET_SAMPLE_RATE);
    let mut smoothed_level = 0.0f32;
    let mut missed_hold_polls = 0u32;
    let mut watchdog_cb = Some(on_watchdog_release);
    let started_at = Instant::now();

    let max_duration = if hold_binding.is_some() {
        MAX_HOLD_DURATION
    } else {
        MAX_LOCKED_DURATION
    };
    while !stop.load(Ordering::Acquire) {
        if started_at.elapsed() >= max_duration {
            if let Some(cb) = watchdog_cb.take() {
                cb();
            }
            break;
        }
        if let Some(binding) = hold_binding {
            if !hotkey::is_hold_still_active(binding) {
                missed_hold_polls = missed_hold_polls.saturating_add(1);
                if missed_hold_polls >= WATCHDOG_MISS_LIMIT {
                    if let Some(cb) = watchdog_cb.take() {
                        cb();
                    }
                    break;
                }
            } else {
                missed_hold_polls = 0;
            }
        }

        loop {
            let packet_frames = match unsafe { capture_client.GetNextPacketSize() } {
                Ok(n) => n,
                Err(_) => break,
            };
            if packet_frames == 0 {
                break;
            }
            let mut data_ptr = std::ptr::null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            if unsafe {
                capture_client.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
            }
            .is_err()
            {
                break;
            }
            let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null();
            let mono = if silent {
                vec![0.0f32; num_frames as usize]
            } else {
                let byte_len = num_frames as usize * format.block_align;
                let raw = unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                decode_to_mono_f32(raw, num_frames as usize, format)
            };
            let _ = unsafe { capture_client.ReleaseBuffer(num_frames) };

            let out = resampler.push(&mono);
            if !out.is_empty() {
                let rms = rms_level(&out);
                let normalized = (rms * 5.0).clamp(0.0, 1.0);
                smoothed_level = smoothed_level * 0.55 + normalized * 0.45;
                level_bits.store(smoothed_level.to_bits(), Ordering::Release);
                if tx.send(AudioMsg::Samples(out)).is_err() {
                    stop.store(true, Ordering::Release);
                    break;
                }
            }
        }

        if stop.load(Ordering::Acquire) {
            break;
        }
        thread::sleep(POLL_INTERVAL);
    }

    unsafe {
        let _ = audio_client.Stop();
    }
    Ok(())
}

fn rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

fn decode_to_mono_f32(raw: &[u8], frames: usize, fmt: CaptureFormat) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames);
    let sample_bytes = usize::from(fmt.bits_per_sample / 8);
    let inv_ch = 1.0 / fmt.channels.max(1) as f32;
    for frame_idx in 0..frames {
        let base = frame_idx * fmt.block_align;
        let mut acc = 0.0f32;
        for ch in 0..fmt.channels {
            let off = base + ch * sample_bytes;
            let sample = match fmt.kind {
                SampleKind::Float32 => {
                    if off + 4 <= raw.len() {
                        f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
                    } else {
                        0.0
                    }
                }
                SampleKind::Pcm16 => {
                    if off + 2 <= raw.len() {
                        i16::from_le_bytes([raw[off], raw[off + 1]]) as f32 / 32768.0
                    } else {
                        0.0
                    }
                }
                SampleKind::Pcm24 => {
                    if off + 3 <= raw.len() {
                        let b0 = raw[off] as i32;
                        let b1 = (raw[off + 1] as i32) << 8;
                        let b2 = (raw[off + 2] as i32) << 16;
                        let val = ((b0 | b1 | b2) << 8) >> 8;
                        val as f32 / 8_388_608.0
                    } else {
                        0.0
                    }
                }
                SampleKind::Pcm32 => {
                    if off + 4 <= raw.len() {
                        i32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
                            as f32
                            / 2_147_483_648.0
                    } else {
                        0.0
                    }
                }
            };
            acc += if sample.is_finite() { sample } else { 0.0 };
        }
        out.push((acc * inv_ch).clamp(-1.0, 1.0));
    }
    out
}

struct LinearResampler {
    ratio: f64,
    pos: f64,
    prev: f32,
    has_prev: bool,
}

impl LinearResampler {
    fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            ratio: f64::from(in_rate.max(1)) / f64::from(out_rate.max(1)),
            pos: 0.0,
            prev: 0.0,
            has_prev: false,
        }
    }

    fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }
        if (self.ratio - 1.0).abs() < 1e-9 {
            return input.to_vec();
        }
        let est = ((input.len() as f64) / self.ratio).ceil() as usize + 2;
        let mut out = Vec::with_capacity(est);
        let len = input.len() as f64;
        while self.pos < len {
            let idx = self.pos.floor() as isize;
            let frac = (self.pos - idx as f64) as f32;
            let s0 = if idx < 0 {
                if self.has_prev {
                    self.prev
                } else {
                    input[0]
                }
            } else {
                input[idx as usize]
            };
            let s1 = if idx + 1 >= input.len() as isize {
                break;
            } else if idx + 1 < 0 {
                self.prev
            } else {
                input[(idx + 1) as usize]
            };
            out.push(s0 + (s1 - s0) * frac);
            self.pos += self.ratio;
        }
        self.pos -= len;
        self.prev = *input.last().unwrap_or(&0.0);
        self.has_prev = true;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_handles_f32_pcm16_pcm24_pcm32_and_stereo_downmix() {
        // Stereo float32: (0.5, -0.5) -> 0.0, (1.0, 0.5) -> 0.75
        let mut bytes = Vec::new();
        for s in [0.5f32, -0.5, 1.0, 0.5] {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        let fmt_f32 = CaptureFormat {
            sample_rate: 48_000,
            channels: 2,
            bits_per_sample: 32,
            block_align: 8,
            kind: SampleKind::Float32,
        };
        let out = decode_to_mono_f32(&bytes, 2, fmt_f32);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[1] - 0.75).abs() < 1e-6);

        // Mono PCM16
        let mut b16 = Vec::new();
        for s in [16384i16, -16384] {
            b16.extend_from_slice(&s.to_le_bytes());
        }
        let fmt_16 = CaptureFormat {
            sample_rate: 16_000,
            channels: 1,
            bits_per_sample: 16,
            block_align: 2,
            kind: SampleKind::Pcm16,
        };
        let out16 = decode_to_mono_f32(&b16, 2, fmt_16);
        assert!((out16[0] - 0.5).abs() < 1e-4);
        assert!((out16[1] + 0.5).abs() < 1e-4);

        // Mono PCM24: +0.5 and -0.5
        let b24 = [0x00, 0x00, 0x40, 0x00, 0x00, 0xC0];
        let fmt_24 = CaptureFormat {
            sample_rate: 16_000,
            channels: 1,
            bits_per_sample: 24,
            block_align: 3,
            kind: SampleKind::Pcm24,
        };
        let out24 = decode_to_mono_f32(&b24, 2, fmt_24);
        assert!((out24[0] - 0.5).abs() < 1e-4);
        assert!((out24[1] + 0.5).abs() < 1e-4);

        // Mono PCM32
        let mut b32 = Vec::new();
        b32.extend_from_slice(&1_073_741_824i32.to_le_bytes());
        let fmt_32 = CaptureFormat {
            sample_rate: 16_000,
            channels: 1,
            bits_per_sample: 32,
            block_align: 4,
            kind: SampleKind::Pcm32,
        };
        let out32 = decode_to_mono_f32(&b32, 1, fmt_32);
        assert!((out32[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn resampler_passthrough_and_downsampling_rates() {
        let mut pass = LinearResampler::new(16_000, 16_000);
        let input = vec![0.1, 0.2, 0.3, 0.4];
        assert_eq!(pass.push(&input), input);

        // 48 kHz -> 16 kHz (3:1) over two chunks should produce ~16000 samples for 48000 input.
        let mut r48 = LinearResampler::new(48_000, 16_000);
        let mut total = 0;
        for _ in 0..48 {
            let chunk: Vec<f32> = (0..1000).map(|i| (i as f32 / 1000.0).sin()).collect();
            total += r48.push(&chunk).len();
        }
        assert!((15_998..=16_002).contains(&total), "total={total}");

        // 44.1 kHz -> 16 kHz
        let mut r44 = LinearResampler::new(44_100, 16_000);
        let mut total44 = 0;
        for _ in 0..44 {
            let chunk = vec![0.25f32; 1000];
            total44 += r44.push(&chunk).len();
        }
        let expected = (44_000.0 * 16_000.0 / 44_100.0) as usize;
        assert!(
            total44.abs_diff(expected) <= 4,
            "total44={total44}, expected={expected}"
        );
    }
}
