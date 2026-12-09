//! Машины состояний для 4-сторонних жестов, бокового колеса и нажатий кнопок мыши.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureTrigger {
    Click,
    Swipe(GestureDirection),
}

const DEFAULT_THRESHOLD: i32 = 180;
const CONTINUOUS_DEBOUNCE_MS: u64 = 220;

#[derive(Debug, Default, Clone)]
pub struct GestureState {
    active_cid: Option<u16>,
    acc_x: i32,
    acc_y: i32,
    threshold: i32,
    continuous: bool,
    triggered: bool,
    last_trigger_ms: u64,
}

impl GestureState {
    pub fn start(&mut self, cid: u16, threshold: u16, continuous: bool) {
        self.active_cid = Some(cid);
        self.acc_x = 0;
        self.acc_y = 0;
        self.threshold = if threshold == 0 {
            DEFAULT_THRESHOLD
        } else {
            i32::from(threshold)
        };
        self.continuous = continuous;
        self.triggered = false;
        self.last_trigger_ms = 0;
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.active_cid.is_some()
    }

    pub fn active_cid(&self) -> Option<u16> {
        self.active_cid
    }

    pub fn reset(&mut self) {
        self.active_cid = None;
        self.acc_x = 0;
        self.acc_y = 0;
        self.triggered = false;
        self.last_trigger_ms = 0;
    }

    pub fn on_raw_xy(&mut self, dx: i16, dy: i16, now_ms: u64) -> Option<GestureTrigger> {
        self.active_cid?;
        if !self.continuous {
            self.acc_x = self.acc_x.saturating_add(i32::from(dx));
            self.acc_y = self.acc_y.saturating_add(i32::from(dy));
            return None;
        }

        if self.triggered && now_ms.saturating_sub(self.last_trigger_ms) < CONTINUOUS_DEBOUNCE_MS {
            return None;
        }

        self.acc_x = self.acc_x.saturating_add(i32::from(dx));
        self.acc_y = self.acc_y.saturating_add(i32::from(dy));

        if self.acc_x.abs().max(self.acc_y.abs()) < self.threshold {
            return None;
        }

        let dir = dominant_direction(self.acc_x, self.acc_y);
        self.acc_x = 0;
        self.acc_y = 0;
        self.triggered = true;
        self.last_trigger_ms = now_ms;
        Some(GestureTrigger::Swipe(dir))
    }

    pub fn on_release(&mut self, cid: u16) -> Option<GestureTrigger> {
        if self.active_cid != Some(cid) {
            return None;
        }
        let triggered = self.triggered;
        let continuous = self.continuous;
        let acc_x = self.acc_x;
        let acc_y = self.acc_y;
        let threshold = self.threshold;
        self.reset();

        if triggered {
            return None;
        }

        if !continuous && acc_x.abs().max(acc_y.abs()) >= threshold {
            return Some(GestureTrigger::Swipe(dominant_direction(acc_x, acc_y)));
        }

        Some(GestureTrigger::Click)
    }
}

fn dominant_direction(acc_x: i32, acc_y: i32) -> GestureDirection {
    if acc_x.abs() >= acc_y.abs() {
        if acc_x < 0 {
            GestureDirection::Left
        } else {
            GestureDirection::Right
        }
    } else if acc_y < 0 {
        GestureDirection::Up
    } else {
        GestureDirection::Down
    }
}

const THUMB_IDLE_RESET_MS: u64 = 300;
const DEFAULT_THUMB_STEP: i32 = 15;

#[derive(Debug, Default, Clone)]
pub struct ThumbWheelState {
    acc: i32,
    last_ms: u64,
}

impl ThumbWheelState {
    pub fn on_event(
        &mut self,
        rotation: i16,
        status: u8,
        now_ms: u64,
        step_units: u16,
        invert: bool,
    ) -> i32 {
        if now_ms.saturating_sub(self.last_ms) > THUMB_IDLE_RESET_MS || status == 1 {
            self.acc = 0;
        }
        self.last_ms = now_ms;

        let signed = if invert {
            -i32::from(rotation)
        } else {
            i32::from(rotation)
        };
        self.acc = self.acc.saturating_add(signed);

        let step = if step_units == 0 {
            DEFAULT_THUMB_STEP
        } else {
            i32::from(step_units)
        };
        let steps = self.acc / step;
        self.acc %= step;

        if status == 3 {
            self.acc = 0;
        }
        steps
    }
}

#[derive(Debug, Default, Clone)]
pub struct ButtonDiffState {
    down: HashSet<u16>,
}

impl ButtonDiffState {
    pub fn update_cids(&mut self, current: &[u16]) -> (Vec<u16>, Vec<u16>) {
        let next: HashSet<u16> = current.iter().copied().filter(|&c| c != 0).collect();
        let mut pressed: Vec<u16> = next.difference(&self.down).copied().collect();
        let mut released: Vec<u16> = self.down.difference(&next).copied().collect();
        pressed.sort_unstable();
        released.sort_unstable();
        self.down = next;
        (pressed, released)
    }

    pub fn update_bitmask(&mut self, mask: u16, count: u8, base_cid: u16) -> (Vec<u16>, Vec<u16>) {
        let mut cids = Vec::new();
        for bit in 0..count.min(16) {
            if (mask & (1u16 << bit)) != 0 {
                cids.push(base_cid + u16::from(bit));
            }
        }
        self.update_cids(&cids)
    }

    pub fn clear(&mut self) {
        self.down.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesture_click_when_no_movement_or_under_threshold() {
        let mut g = GestureState::default();
        g.start(0x00c3, 45, true);
        assert_eq!(g.on_raw_xy(10, -15, 100), None);
        assert_eq!(g.on_release(0x00c3), Some(GestureTrigger::Click));
        assert!(!g.is_active());
    }

    #[test]
    fn gesture_continuous_triggers_four_directions_and_debounces() {
        let mut g = GestureState::default();

        g.start(0x00c3, 45, true);
        assert_eq!(
            g.on_raw_xy(-50, 5, 100),
            Some(GestureTrigger::Swipe(GestureDirection::Left))
        );
        // Within debounce window
        assert_eq!(g.on_raw_xy(-60, 0, 200), None);
        // Past debounce window (220ms)
        assert_eq!(
            g.on_raw_xy(60, 0, 400),
            Some(GestureTrigger::Swipe(GestureDirection::Right))
        );
        // Release after already triggered must NOT fire click
        assert_eq!(g.on_release(0x00c3), None);

        g.start(0x00c3, 40, true);
        assert_eq!(
            g.on_raw_xy(5, -45, 500),
            Some(GestureTrigger::Swipe(GestureDirection::Up))
        );
        assert_eq!(g.on_release(0x00c3), None);

        g.start(0x00c3, 40, true);
        assert_eq!(
            g.on_raw_xy(5, 45, 800),
            Some(GestureTrigger::Swipe(GestureDirection::Down))
        );
        assert_eq!(g.on_release(0x00c3), None);
    }

    #[test]
    fn gesture_non_continuous_triggers_on_release() {
        let mut g = GestureState::default();
        g.start(0x00c3, 45, false);
        assert_eq!(g.on_raw_xy(60, 10, 100), None);
        assert_eq!(
            g.on_release(0x00c3),
            Some(GestureTrigger::Swipe(GestureDirection::Right))
        );
    }

    #[test]
    fn thumbwheel_accumulates_inverts_and_resets() {
        let mut tw = ThumbWheelState::default();
        assert_eq!(tw.on_event(10, 1, 1000, 15, false), 0);
        assert_eq!(tw.on_event(10, 2, 1050, 15, false), 1); // 20 / 15 = 1, rem = 5
        assert_eq!(tw.on_event(10, 2, 1100, 15, false), 1); // 15 / 15 = 1, rem = 0
        assert_eq!(tw.on_event(20, 2, 1150, 15, true), -1); // inverted
        assert_eq!(tw.on_event(0, 3, 1200, 15, false), 0); // stop resets
        assert_eq!(tw.on_event(10, 2, 1600, 15, false), 0); // idle timeout reset
    }

    #[test]
    fn button_diff_handles_cids_and_g304_bitmask() {
        let mut diff = ButtonDiffState::default();
        assert_eq!(diff.update_cids(&[0x00c3]), (vec![0x00c3], vec![]));
        assert_eq!(diff.update_cids(&[0x00c3, 0x00c4]), (vec![0x00c4], vec![]));
        assert_eq!(diff.update_cids(&[]), (vec![], vec![0x00c3, 0x00c4]));

        // G304 bitmask: bit 3 (G4) + bit 5 (G6)
        assert_eq!(
            diff.update_bitmask(0b0010_1000, 6, 0x0101),
            (vec![0x0104, 0x0106], vec![])
        );
        assert_eq!(
            diff.update_bitmask(0b0010_0000, 6, 0x0101),
            (vec![], vec![0x0104])
        );
    }
}
