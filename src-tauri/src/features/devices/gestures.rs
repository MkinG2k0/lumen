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
/// Игнорируем первые миллисекунды после нажатия боковой кнопки — в этот момент палец
/// физически толкает корпус мыши вбок и даёт ложный импульс по X/Y.
const PRESS_SETTLE_MS: u64 = 45;
/// Пауза после срабатывания непрерывного жеста, чтобы хвост того же свайпа не дал ложный повтор,
/// но при удержании можно было осознанно сделать второй жест подряд.
const CONTINUOUS_DEBOUNCE_MS: u64 = 380;

#[derive(Debug, Default, Clone)]
pub struct GestureState {
    active_cid: Option<u16>,
    acc_x: i32,
    acc_y: i32,
    threshold: i32,
    continuous: bool,
    triggered: bool,
    start_ms: u64,
    last_trigger_ms: u64,
}

impl GestureState {
    pub fn start(&mut self, cid: u16, threshold: u16, continuous: bool, now_ms: u64) {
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
        self.start_ms = now_ms;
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
        self.start_ms = 0;
        self.last_trigger_ms = 0;
    }

    pub fn on_raw_xy(&mut self, dx: i16, dy: i16, now_ms: u64) -> Option<GestureTrigger> {
        self.active_cid?;
        if now_ms.saturating_sub(self.start_ms) < PRESS_SETTLE_MS {
            return None;
        }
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

pub fn radial_sector_for_vector(
    acc_x: i32,
    acc_y: i32,
    deadzone: u16,
    slot_count: usize,
) -> Option<usize> {
    if slot_count == 0 {
        return None;
    }
    let dist = f64::from(acc_x).hypot(f64::from(acc_y));
    if dist < f64::from(deadzone) {
        return None;
    }
    let theta = f64::from(acc_x)
        .atan2(-f64::from(acc_y))
        .rem_euclid(std::f64::consts::TAU);
    let step = std::f64::consts::TAU / (slot_count as f64);
    let idx = (((theta + step * 0.5) / step).floor() as usize) % slot_count;
    Some(idx)
}

pub fn clamp_radial_vector(acc_x: i32, acc_y: i32, max_radius: i32) -> (i32, i32) {
    let max_r = f64::from(max_radius.max(1));
    let dist = f64::from(acc_x).hypot(f64::from(acc_y));
    if dist <= max_r {
        (acc_x, acc_y)
    } else {
        let scale = max_r / dist;
        (
            (f64::from(acc_x) * scale).round() as i32,
            (f64::from(acc_y) * scale).round() as i32,
        )
    }
}

#[derive(Debug, Default, Clone)]
pub struct RadialMenuState {
    active_cid: Option<u16>,
    acc_x: i32,
    acc_y: i32,
    deadzone: u16,
    max_radius: i32,
    slot_count: usize,
    active_slot: Option<usize>,
    origin: (i32, i32),
}

impl RadialMenuState {
    pub fn start(&mut self, cid: u16, deadzone: u16, slot_count: usize, origin: (i32, i32)) {
        let dz = deadzone.max(10);
        self.active_cid = Some(cid);
        self.acc_x = 0;
        self.acc_y = 0;
        self.deadzone = dz;
        self.max_radius = (i32::from(dz) * 2).max(180);
        self.slot_count = slot_count;
        self.active_slot = None;
        self.origin = origin;
    }

    pub fn is_active(&self) -> bool {
        self.active_cid.is_some()
    }

    #[allow(dead_code)]
    pub fn active_cid(&self) -> Option<u16> {
        self.active_cid
    }

    pub fn origin(&self) -> (i32, i32) {
        self.origin
    }

    pub fn reset(&mut self) {
        self.active_cid = None;
        self.acc_x = 0;
        self.acc_y = 0;
        self.slot_count = 0;
        self.active_slot = None;
    }

    pub fn on_raw_xy(&mut self, dx: i16, dy: i16) -> Option<(Option<usize>, bool, (i32, i32))> {
        self.active_cid?;
        let next_x = self.acc_x.saturating_add(i32::from(dx));
        let next_y = self.acc_y.saturating_add(i32::from(dy));
        let (cx, cy) = clamp_radial_vector(next_x, next_y, self.max_radius);
        self.acc_x = cx;
        self.acc_y = cy;
        let next_slot = radial_sector_for_vector(cx, cy, self.deadzone, self.slot_count);
        let changed = next_slot != self.active_slot;
        self.active_slot = next_slot;
        Some((next_slot, changed, (cx, cy)))
    }

    pub fn on_release(&mut self, cid: u16) -> Option<Option<usize>> {
        if self.active_cid != Some(cid) {
            return None;
        }
        let slot = self.active_slot;
        self.reset();
        Some(slot)
    }
}

#[derive(Debug, Default, Clone)]
pub struct LowBatteryTracker {
    was_above_threshold: bool,
    triggered: bool,
}

impl LowBatteryTracker {
    pub fn update(&mut self, percent: u8, charging: bool, threshold: u8) -> bool {
        let thresh = threshold.clamp(5, 50);
        let reset_level = thresh.saturating_add(5).min(100);
        if charging {
            self.triggered = false;
            self.was_above_threshold = percent > thresh;
            return false;
        }
        if percent > reset_level {
            self.triggered = false;
            self.was_above_threshold = true;
            return false;
        }
        if percent > thresh {
            self.was_above_threshold = true;
            return false;
        }
        if self.was_above_threshold && !self.triggered {
            self.triggered = true;
            self.was_above_threshold = false;
            return true;
        }
        false
    }
}

#[derive(Debug, Default, Clone)]
pub struct CooldownGate {
    last_ms: Option<u64>,
}

impl CooldownGate {
    pub fn try_trigger(&mut self, now_ms: u64, cooldown_ms: u64) -> bool {
        if let Some(prev) = self.last_ms {
            if now_ms.saturating_sub(prev) < cooldown_ms {
                return false;
            }
        }
        self.last_ms = Some(now_ms);
        true
    }
}

#[derive(Debug, Default, Clone)]
pub struct UpsEdgeDetector {
    prev_on_battery: Option<bool>,
    cooldown: CooldownGate,
}

impl UpsEdgeDetector {
    pub fn update(&mut self, on_battery: bool, now_ms: u64) -> bool {
        let rising = self.prev_on_battery == Some(false) && on_battery;
        self.prev_on_battery = Some(on_battery);
        if rising {
            self.cooldown.try_trigger(now_ms, 30_000)
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesture_click_when_no_movement_or_under_threshold() {
        let mut g = GestureState::default();
        g.start(0x00c3, 180, true, 100);
        // Импульс при нажатии (в первые 45 мс) игнорируется.
        assert_eq!(g.on_raw_xy(-250, 0, 120), None);
        assert_eq!(g.on_raw_xy(10, -15, 160), None);
        assert_eq!(g.on_release(0x00c3), Some(GestureTrigger::Click));
        assert!(!g.is_active());
    }

    #[test]
    fn gesture_continuous_triggers_four_directions_and_debounces() {
        let mut g = GestureState::default();

        g.start(0x00c3, 120, true, 100);
        assert_eq!(
            g.on_raw_xy(-130, 5, 160),
            Some(GestureTrigger::Swipe(GestureDirection::Left))
        );
        // Внутри окна паузы (380 мс) хвост свайпа игнорируется.
        assert_eq!(g.on_raw_xy(-200, 0, 420), None);
        // После паузы можно сделать второй жест подряд.
        assert_eq!(
            g.on_raw_xy(-130, 0, 560),
            Some(GestureTrigger::Swipe(GestureDirection::Left))
        );
        assert_eq!(g.on_release(0x00c3), None);

        g.start(0x00c3, 120, true, 600);
        assert_eq!(
            g.on_raw_xy(130, 0, 660),
            Some(GestureTrigger::Swipe(GestureDirection::Right))
        );
        assert_eq!(g.on_release(0x00c3), None);

        g.start(0x00c3, 120, true, 800);
        assert_eq!(
            g.on_raw_xy(5, -130, 860),
            Some(GestureTrigger::Swipe(GestureDirection::Up))
        );
        assert_eq!(g.on_release(0x00c3), None);

        g.start(0x00c3, 120, true, 1000);
        assert_eq!(
            g.on_raw_xy(5, 130, 1060),
            Some(GestureTrigger::Swipe(GestureDirection::Down))
        );
        assert_eq!(g.on_release(0x00c3), None);
    }

    #[test]
    fn gesture_non_continuous_triggers_on_release() {
        let mut g = GestureState::default();
        g.start(0x00c3, 120, false, 100);
        assert_eq!(g.on_raw_xy(-300, 0, 120), None); // игнорируется settle-окном
        assert_eq!(g.on_raw_xy(130, 10, 160), None);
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

    #[test]
    fn radial_sectors_split_4_6_8_and_respect_deadzone() {
        assert_eq!(radial_sector_for_vector(0, 0, 90, 6), None);
        assert_eq!(radial_sector_for_vector(60, -60, 90, 6), None); // hypot ~84.8 < 90
        assert_eq!(radial_sector_for_vector(0, -90, 90, 6), Some(0));

        // 4 sectors: Top(0), Right(1), Bottom(2), Left(3)
        assert_eq!(radial_sector_for_vector(0, -120, 90, 4), Some(0));
        assert_eq!(radial_sector_for_vector(120, 0, 90, 4), Some(1));
        assert_eq!(radial_sector_for_vector(0, 120, 90, 4), Some(2));
        assert_eq!(radial_sector_for_vector(-120, 0, 90, 4), Some(3));

        // 6 sectors: Top(0), UpRight(1), DownRight(2), Bottom(3), DownLeft(4), UpLeft(5)
        assert_eq!(radial_sector_for_vector(0, -120, 90, 6), Some(0));
        assert_eq!(radial_sector_for_vector(104, -60, 90, 6), Some(1));
        assert_eq!(radial_sector_for_vector(104, 60, 90, 6), Some(2));
        assert_eq!(radial_sector_for_vector(0, 120, 90, 6), Some(3));
        assert_eq!(radial_sector_for_vector(-104, 60, 90, 6), Some(4));
        assert_eq!(radial_sector_for_vector(-104, -60, 90, 6), Some(5));

        // 8 sectors clockwise from Up
        assert_eq!(radial_sector_for_vector(0, -120, 90, 8), Some(0));
        assert_eq!(radial_sector_for_vector(90, -90, 90, 8), Some(1));
        assert_eq!(radial_sector_for_vector(120, 0, 90, 8), Some(2));
        assert_eq!(radial_sector_for_vector(90, 90, 90, 8), Some(3));
        assert_eq!(radial_sector_for_vector(0, 120, 90, 8), Some(4));
        assert_eq!(radial_sector_for_vector(-90, 90, 90, 8), Some(5));
        assert_eq!(radial_sector_for_vector(-120, 0, 90, 8), Some(6));
        assert_eq!(radial_sector_for_vector(-90, -90, 90, 8), Some(7));
    }

    #[test]
    fn radial_menu_state_clamps_vector_and_tracks_sector_changes() {
        let mut r = RadialMenuState::default();
        r.start(0x01a0, 90, 4, (500, 500));
        assert!(r.is_active());

        // Inside deadzone -> active slot None
        let (slot, changed, vec) = r.on_raw_xy(30, -30).unwrap();
        assert_eq!(slot, None);
        assert!(!changed);
        assert_eq!(vec, (30, -30));

        // Move far right -> clamped to max_radius (180), sector 1
        let (slot, changed, vec) = r.on_raw_xy(500, 30).unwrap();
        assert_eq!(slot, Some(1));
        assert!(changed);
        assert!(f64::from(vec.0).hypot(f64::from(vec.1)) <= 181.0);

        // Stay in sector 1 -> changed = false
        let (slot, changed, _) = r.on_raw_xy(20, 0).unwrap();
        assert_eq!(slot, Some(1));
        assert!(!changed);

        // Release returns active slot and resets
        assert_eq!(r.on_release(0x01a0), Some(Some(1)));
        assert!(!r.is_active());
    }

    #[test]
    fn ups_edge_detector_triggers_only_on_rising_edge_with_30s_cooldown() {
        let mut ups = UpsEdgeDetector::default();
        // Initial poll already on battery -> no trigger (not a rising edge from online)
        assert!(!ups.update(true, 1_000));
        assert!(!ups.update(false, 2_000));
        // Transition false -> true triggers
        assert!(ups.update(true, 5_000));
        // Rapid flicker within 30s does not re-trigger
        assert!(!ups.update(false, 10_000));
        assert!(!ups.update(true, 15_000));
        // After 30s cooldown, next rising edge triggers
        assert!(!ups.update(false, 34_000));
        assert!(ups.update(true, 36_000));
    }

    #[test]
    fn low_battery_tracker_fires_once_per_discharge_cycle_with_hysteresis() {
        let mut bat = LowBatteryTracker::default();
        assert!(!bat.update(50, false, 15));
        assert!(!bat.update(16, false, 15));
        // Drops to threshold -> triggers once
        assert!(bat.update(15, false, 15));
        assert!(!bat.update(14, false, 15));
        assert!(!bat.update(10, false, 15));
        // Small bounce <= threshold + 5 (20%) does not reset
        assert!(!bat.update(18, false, 15));
        assert!(!bat.update(14, false, 15));
        // Recovery above threshold + 5 resets flag
        assert!(!bat.update(21, false, 15));
        assert!(bat.update(15, false, 15));
        // Charging resets flag
        assert!(!bat.update(15, true, 15));
        assert!(!bat.update(35, true, 15));
        assert!(!bat.update(35, false, 15));
        assert!(bat.update(15, false, 15));
    }

    #[test]
    fn cooldown_gate_debounces_volume_and_zone_bounds() {
        let mut gate = CooldownGate::default();
        assert!(gate.try_trigger(1000, 300));
        assert!(!gate.try_trigger(1150, 300));
        assert!(!gate.try_trigger(1299, 300));
        assert!(gate.try_trigger(1300, 300));
    }
}
