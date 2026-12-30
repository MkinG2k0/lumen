use std::f64::consts::TAU;

use windows::core::PCSTR;
use windows::Win32::Media::Audio::{PlaySoundA, SND_MEMORY, SND_NODEFAULT};

use super::NoticeTone;

pub(super) fn play(tone: NoticeTone) {
    std::thread::spawn(move || {
        let wav = render_chime(tone);
        // Synchronous playback keeps the buffer alive until WinMM is done with it.
        unsafe {
            let _ = PlaySoundA(PCSTR(wav.as_ptr()), None, SND_MEMORY | SND_NODEFAULT);
        }
    });
}

fn render_chime(tone: NoticeTone) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 48_000;
    const SAMPLES: u32 = SAMPLE_RATE * 170 / 1000;
    const DATA_BYTES: u32 = SAMPLES * 2;
    const FLOOR_GAIN: f64 = 0.0001;
    const PEAK_GAIN: f64 = 0.045;

    // Same oscillator and envelope as the original WebView notice chime.
    let start_hz = match tone {
        NoticeTone::Error => 360.0,
        NoticeTone::Warning => 480.0,
        NoticeTone::Info => 540.0,
        NoticeTone::Success => 660.0,
    };

    let mut wav = Vec::with_capacity((44 + DATA_BYTES) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + DATA_BYTES).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes()); // PCM format chunk size
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // Mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes()); // Bytes per frame
    wav.extend_from_slice(&16_u16.to_le_bytes()); // Bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&DATA_BYTES.to_le_bytes());

    let mut phase = 0.0_f64;
    for frame in 0..SAMPLES {
        let time = f64::from(frame) / f64::from(SAMPLE_RATE);
        let hz = if tone == NoticeTone::Success {
            start_hz * (880.0_f64 / start_hz).powf((time / 0.08).min(1.0))
        } else {
            start_hz
        };
        let gain = if time < 0.015 {
            FLOOR_GAIN * (PEAK_GAIN / FLOOR_GAIN).powf(time / 0.015)
        } else {
            PEAK_GAIN * (FLOOR_GAIN / PEAK_GAIN).powf(((time - 0.015) / 0.145).min(1.0))
        };
        let sample = (phase.sin() * gain * f64::from(i16::MAX)).round() as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
        phase += TAU * hz / f64::from(SAMPLE_RATE);
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::{render_chime, NoticeTone};

    #[test]
    fn notice_chimes_preserve_duration_and_pitch() {
        let tones = [
            NoticeTone::Error,
            NoticeTone::Warning,
            NoticeTone::Info,
            NoticeTone::Success,
        ];
        let mut cycles = Vec::new();
        for tone in tones {
            let wav = render_chime(tone);
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[36..40], b"data");
            assert_eq!(wav.len(), 44 + 48_000 * 170 / 1000 * 2);
            let samples: Vec<_> = wav[44..]
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let rises = |samples: &[i16]| {
                samples
                    .windows(2)
                    .filter(|pair| pair[0] <= 0 && pair[1] > 0)
                    .count()
            };
            cycles.push(rises(&samples[..3840]));
            if tone == NoticeTone::Success {
                assert!(rises(&samples[3840..7680]) > rises(&samples[..3840]));
            }
        }
        assert!(cycles.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
