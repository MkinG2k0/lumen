use std::time::{Duration, Instant};

use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

pub fn enabled() -> bool {
    let mut enabled = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled.as_bool()
}

pub struct Motion {
    started: Instant,
    duration: Duration,
    from: f32,
    to: f32,
}

impl Motion {
    pub fn new(from: f32, to: f32, millis: u64) -> Self {
        Self {
            started: Instant::now(),
            duration: Duration::from_millis(millis),
            from,
            to,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32()).clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        self.from + (self.to - self.from) * eased
    }

    pub fn advance(animation: &mut Option<Self>, now: Instant) -> bool {
        let Some(motion) = animation else {
            return false;
        };
        if now.saturating_duration_since(motion.started) >= motion.duration {
            *animation = None;
        }
        true
    }
}
