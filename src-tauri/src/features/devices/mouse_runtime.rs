//! Событийный рантайм для мышей HID++ 2.0 (кнопки, жесты, боковое колесо, DPI/G-Shift, профили).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::core::state::{guard, AppState};

use super::actions::{foreground_exe_name, ActionRunner};
use super::config::{
    self, has_app_profiles, resolve_profile, ActionSpec, ButtonBinding, DeviceConfig, MediaCommand,
    MouseProfile, PeripheralsConfig, RadialSlot, ThumbWheelMode,
};
use super::gestures::{
    ButtonDiffState, CooldownGate, GestureDirection, GestureState, GestureTrigger,
    LowBatteryTracker, RadialMenuState, ThumbWheelState,
};
use super::hidpp::{
    FeatureTable, FEAT_BATTERY_STATUS, FEAT_FORCE_SENSING_BUTTON, FEAT_HAPTICS, FEAT_HIRES_WHEEL,
    FEAT_MOUSE_BUTTON_SPY, FEAT_ONBOARD_PROFILES, FEAT_REPROG_CONTROLS_V4, FEAT_UNIFIED_BATTERY,
};
use super::mouse;
use super::radial_overlay::{self, RadialOverlaySpec};
use super::session::{self, HidppEvent, HidppSession};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticEventKind {
    UpsBattery,
    ScreenZoneBound,
}

enum RuntimeMsg {
    Hidpp(HidppEvent),
    ReloadConfig(PeripheralsConfig),
    ApplyDevice(String),
    ApplyAll,
    TriggerEventHaptic(HapticEventKind),
    BatteryTelemetry {
        device_id: String,
        percent: u8,
        charging: bool,
    },
    RestoreAndStop(mpsc::Sender<()>),
}

struct RuntimeSlot {
    tx: mpsc::Sender<RuntimeMsg>,
    join: Option<JoinHandle<()>>,
}

static RUNTIME: OnceLock<Mutex<Option<RuntimeSlot>>> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();

fn slot() -> &'static Mutex<Option<RuntimeSlot>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

pub fn start(app: AppHandle, root: PathBuf) {
    let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return;
    }

    let initial_cfg = config::load(&root);
    let (tx, rx) = mpsc::channel();

    let event_tx = tx.clone();
    session::manager().subscribe_hidpp(move |ev| {
        let _ = event_tx.send(RuntimeMsg::Hidpp(ev.clone()));
    });

    let join = thread::Builder::new()
        .name("lumen-mouse-runtime".into())
        .spawn(move || runtime_loop(app, initial_cfg, rx))
        .ok();

    *guard = Some(RuntimeSlot { tx, join });
}

pub fn reload_config(cfg: PeripheralsConfig) {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.tx.send(RuntimeMsg::ReloadConfig(cfg));
        }
    }
}

pub fn apply_device(device_id: &str) {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.tx.send(RuntimeMsg::ApplyDevice(device_id.to_string()));
        }
    }
}

pub fn apply_all() {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.tx.send(RuntimeMsg::ApplyAll);
        }
    }
}

pub fn trigger_ups_battery_haptic() {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.tx.send(RuntimeMsg::TriggerEventHaptic(HapticEventKind::UpsBattery));
        }
    }
}

pub fn trigger_screen_zone_bound_haptic() {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt
                .tx
                .send(RuntimeMsg::TriggerEventHaptic(HapticEventKind::ScreenZoneBound));
        }
    }
}

pub fn notify_battery_telemetry(device_id: &str, percent: u8, charging: bool) {
    if let Ok(guard) = slot().lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.tx.send(RuntimeMsg::BatteryTelemetry {
                device_id: device_id.to_string(),
                percent,
                charging,
            });
        }
    }
}

pub fn restore_all_on_exit() {
    let taken = {
        let mut guard = slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    let Some(mut rt) = taken else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::channel();
    if rt.tx.send(RuntimeMsg::RestoreAndStop(ack_tx)).is_ok() {
        let _ = ack_rx.recv_timeout(Duration::from_millis(1500));
    }
    if let Some(handle) = rt.join.take() {
        let _ = handle.join();
    }
}

#[derive(Default)]
struct DeviceRuntimeState {
    gestures: GestureState,
    radial: RadialMenuState,
    thumb_wheel: ThumbWheelState,
    buttons: ButtonDiffState,
    low_battery: LowBatteryTracker,
    volume_bound_gate: CooldownGate,
    zone_bound_gate: CooldownGate,
    gshift: bool,
    gshift_cid: Option<u16>,
    dpi_shift_cid: Option<u16>,
    saved_dpi: Option<u16>,
    diverted_cids: Vec<(u16, bool)>,
    thumb_diverted: bool,
    wheel_diverted: bool,
    wheel_multiplier: u8,
    wheel_rem: i32,
    original_force: Option<u16>,
    spy_active: bool,
    was_onboard_mode: Option<bool>,
    last_profile_id: Option<String>,
}

struct RuntimeState {
    app: AppHandle,
    cfg: PeripheralsConfig,
    actions: ActionRunner,
    per_device: HashMap<String, DeviceRuntimeState>,
    cached_exe: Option<String>,
    cached_exe_ms: u64,
}

impl RuntimeState {
    fn new(app: AppHandle, cfg: PeripheralsConfig) -> Self {
        Self {
            actions: ActionRunner::start(Some(app.clone())),
            app,
            cfg,
            per_device: HashMap::new(),
            cached_exe: None,
            cached_exe_ms: 0,
        }
    }

    fn current_theme(&self) -> String {
        self.app
            .try_state::<AppState>()
            .map(|state| guard(&state.prefs).theme.clone())
            .unwrap_or_else(|| "graphite".into())
    }

    fn active_exe(&mut self) -> Option<String> {
        if !has_app_profiles(&self.cfg) {
            return None;
        }
        let now = now_ms();
        if now.saturating_sub(self.cached_exe_ms) >= 150 {
            self.cached_exe = foreground_exe_name();
            self.cached_exe_ms = now;
        }
        self.cached_exe.clone()
    }

    fn find_device_config(&self, id: &str, legacy_ids: &[String]) -> Option<&DeviceConfig> {
        self.cfg.devices.get(id).or_else(|| {
            legacy_ids
                .iter()
                .find_map(|legacy| self.cfg.devices.get(legacy))
        })
    }

    fn apply_all(&mut self) {
        let ids: Vec<String> = session::manager()
            .cached_peripherals()
            .into_iter()
            .map(|p| p.id)
            .collect();
        for id in ids {
            self.apply_device(&id);
        }
    }

    fn apply_device(&mut self, device_id: &str) {
        let Some((session, dev_idx, table, info)) = session::manager().lookup_hidpp(device_id) else {
            return;
        };
        let active_exe = self.active_exe();
        let Some(dev_cfg) = self
            .find_device_config(&info.id, &info.legacy_ids)
            .cloned()
        else {
            if let Some(state) = self.per_device.get_mut(&info.id) {
                restore_device(&session, dev_idx, &table, state);
            }
            return;
        };

        let dev_state = self.per_device.entry(info.id.clone()).or_default();
        if !dev_cfg.enabled {
            restore_device(&session, dev_idx, &table, dev_state);
            return;
        }

        let Some(profile) = resolve_profile(&dev_cfg, active_exe.as_deref()) else {
            return;
        };
        apply_profile_hardware(&session, dev_idx, &table, profile, dev_state);
    }

    fn handle_event(&mut self, ev: HidppEvent) {
        match ev {
            HidppEvent::ReceiverConnection {
                endpoint_key,
                dev_idx,
                connected: true,
                ..
            } => {
                if let Some((_session, _table, info)) =
                    session::manager().lookup_hidpp_by_slot(&endpoint_key, dev_idx)
                {
                    if let Some(state) = self.per_device.get_mut(&info.id) {
                        state.buttons.clear();
                        state.gestures.reset();
                        if state.radial.is_active() {
                            state.radial.reset();
                            radial_overlay::hide();
                        }
                        state.gshift = false;
                        state.gshift_cid = None;
                        state.dpi_shift_cid = None;
                        state.saved_dpi = None;
                        state.wheel_rem = 0;
                    }
                    thread::sleep(Duration::from_millis(150));
                    self.apply_device(&info.id);
                }
            }
            HidppEvent::ReceiverConnection {
                endpoint_key,
                dev_idx,
                connected: false,
                ..
            } => {
                if let Some((_session, _table, info)) =
                    session::manager().lookup_hidpp_by_slot(&endpoint_key, dev_idx)
                {
                    if let Some(state) = self.per_device.get_mut(&info.id) {
                        state.buttons.clear();
                        state.gestures.reset();
                        if state.radial.is_active() {
                            state.radial.reset();
                            radial_overlay::hide();
                        }
                        state.gshift = false;
                        state.gshift_cid = None;
                        state.dpi_shift_cid = None;
                        state.saved_dpi = None;
                        state.wheel_rem = 0;
                    }
                }
            }
            HidppEvent::FeatureNotification {
                endpoint_key,
                dev_idx,
                feat_idx,
                event_id,
                payload,
            } => {
                let Some((session, table, info)) =
                    session::manager().lookup_hidpp_by_slot(&endpoint_key, dev_idx)
                else {
                    return;
                };
                let active_exe = self.active_exe();
                let Some(dev_cfg) = self
                    .find_device_config(&info.id, &info.legacy_ids)
                    .cloned()
                else {
                    return;
                };
                if !dev_cfg.enabled {
                    return;
                }
                let Some(profile) = resolve_profile(&dev_cfg, active_exe.as_deref()).cloned() else {
                    return;
                };
                let theme = self.current_theme();

                let dev_state = self.per_device.entry(info.id.clone()).or_default();
                if dev_state.last_profile_id.as_deref() != Some(profile.id.as_str()) {
                    if dev_state.radial.is_active() {
                        dev_state.radial.reset();
                        radial_overlay::hide();
                    }
                    apply_profile_hardware(&session, dev_idx, &table, &profile, dev_state);
                }

                if table.index_of(FEAT_REPROG_CONTROLS_V4) == Some(feat_idx) {
                    match event_id {
                        0x00 => {
                            let cids = mouse::parse_diverted_buttons_event(&payload);
                            let (pressed, released) = dev_state.buttons.update_cids(&cids);
                            handle_button_edges(
                                &session,
                                dev_idx,
                                &table,
                                &profile,
                                dev_state,
                                &self.actions,
                                &theme,
                                &pressed,
                                &released,
                            );
                        }
                        0x01 => {
                            let (dx, dy) = mouse::parse_raw_xy_event(&payload);
                            if dev_state.radial.is_active() {
                                if let Some((active_slot, changed, vec)) =
                                    dev_state.radial.on_raw_xy(dx, dy)
                                {
                                    if let Some(active_cid) = dev_state.radial.active_cid() {
                                        if let Some(ActionSpec::RadialMenu {
                                            slots,
                                            center_action,
                                            deadzone,
                                            radius,
                                            haptic,
                                            sector_waveform,
                                        }) = find_bound_action(&profile, active_cid, dev_state.gshift)
                                        {
                                            let origin = dev_state.radial.origin();
                                            radial_overlay::show(build_radial_spec(
                                                origin,
                                                *radius,
                                                *deadzone,
                                                slots,
                                                center_action,
                                                active_slot,
                                                vec,
                                                &theme,
                                            ));
                                            if changed && active_slot.is_some() && *haptic {
                                                let haptics_enabled = profile
                                                    .haptics
                                                    .as_ref()
                                                    .map(|h| h.enabled)
                                                    .unwrap_or(true);
                                                if haptics_enabled && table.has(FEAT_HAPTICS) {
                                                    let _ = mouse::play_haptic_waveform(
                                                        &*session,
                                                        dev_idx,
                                                        &table,
                                                        *sector_waveform,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if let Some(GestureTrigger::Swipe(dir)) =
                                dev_state.gestures.on_raw_xy(dx, dy, now_ms())
                            {
                                if let Some(active_cid) = dev_state.gestures.active_cid() {
                                    dispatch_gesture_trigger(
                                        &session,
                                        dev_idx,
                                        &table,
                                        &profile,
                                        &self.actions,
                                        active_cid,
                                        dev_state.gshift,
                                        GestureTrigger::Swipe(dir),
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                } else if table.index_of(FEAT_HIRES_WHEEL) == Some(feat_idx) && event_id == 0x00 {
                    let (is_hires, delta_v) = mouse::parse_hires_wheel_event(&payload);
                    if delta_v != 0 {
                        if is_hires {
                            let mult = i32::from(dev_state.wheel_multiplier.max(1));
                            let total = i32::from(delta_v) * 120 + dev_state.wheel_rem;
                            let send = total / mult;
                            dev_state.wheel_rem = total % mult;
                            if send != 0 {
                                self.actions.vscroll(send);
                            }
                        } else {
                            self.actions.vscroll(i32::from(delta_v) * 120);
                        }
                    }
                } else if table.index_of(super::hidpp::FEAT_THUMB_WHEEL) == Some(feat_idx)
                    && event_id == 0x00
                {
                    let (rotation, status) = mouse::parse_thumb_wheel_event(&payload);
                    if let Some(mode) = &profile.thumb_wheel {
                        handle_thumb_wheel(
                            &session,
                            dev_idx,
                            &table,
                            &profile,
                            mode,
                            rotation,
                            status,
                            dev_state,
                            &self.actions,
                        );
                    }
                } else if table.index_of(FEAT_MOUSE_BUTTON_SPY) == Some(feat_idx)
                    && event_id == 0x00
                {
                    let mask = mouse::parse_button_spy_event(&payload);
                    let (pressed, released) = dev_state.buttons.update_bitmask(mask, 6, 0x0101);
                    handle_button_edges(
                        &session,
                        dev_idx,
                        &table,
                        &profile,
                        dev_state,
                        &self.actions,
                        &theme,
                        &pressed,
                        &released,
                    );
                } else if table.index_of(FEAT_UNIFIED_BATTERY) == Some(feat_idx)
                    && event_id == 0x00
                {
                    let pct = payload[0].min(100);
                    let charging = matches!(payload[2], 1 | 2 | 4);
                    self.handle_battery_telemetry(&info.id, pct, charging);
                } else if table.index_of(FEAT_BATTERY_STATUS) == Some(feat_idx)
                    && event_id == 0x00
                {
                    let pct = payload[0].min(100);
                    let charging = matches!(payload[2], 1 | 2 | 4);
                    self.handle_battery_telemetry(&info.id, pct, charging);
                }
            }
        }
    }

    fn handle_event_haptic(&mut self, kind: HapticEventKind) {
        let active_exe = self.active_exe();
        let peripherals = session::manager().cached_peripherals();
        let now = now_ms();
        for p in peripherals {
            let Some((session, dev_idx, table, info)) = session::manager().lookup_hidpp(&p.id)
            else {
                continue;
            };
            if !table.has(FEAT_HAPTICS) {
                continue;
            }
            let Some(dev_cfg) = self
                .find_device_config(&info.id, &info.legacy_ids)
                .cloned()
            else {
                continue;
            };
            if !dev_cfg.enabled {
                continue;
            }
            let Some(profile) = resolve_profile(&dev_cfg, active_exe.as_deref()) else {
                continue;
            };
            if profile.onboard_mode == Some(true) {
                continue;
            }
            let Some(hap) = &profile.haptics else {
                continue;
            };
            if !hap.enabled {
                continue;
            }
            let dev_state = self.per_device.entry(info.id.clone()).or_default();
            match kind {
                HapticEventKind::UpsBattery => {
                    if let Some(alerts) = &hap.alerts {
                        if alerts.on_ups_battery {
                            let _ = mouse::play_haptic_waveform(
                                &*session,
                                dev_idx,
                                &table,
                                alerts.ups_waveform,
                            );
                        }
                    }
                }
                HapticEventKind::ScreenZoneBound => {
                    if let Some(edges) = &hap.edges {
                        if edges.screen_zones_bounds
                            && dev_state.zone_bound_gate.try_trigger(now, 200)
                        {
                            let _ = mouse::play_haptic_waveform(
                                &*session,
                                dev_idx,
                                &table,
                                edges.screen_zones_waveform,
                            );
                        }
                    }
                }
            }
        }
    }

    fn handle_battery_telemetry(&mut self, device_id: &str, percent: u8, charging: bool) {
        let Some((session, dev_idx, table, info)) = session::manager().lookup_hidpp(device_id)
        else {
            return;
        };
        let active_exe = self.active_exe();
        let Some(dev_cfg) = self
            .find_device_config(&info.id, &info.legacy_ids)
            .cloned()
        else {
            return;
        };
        if !dev_cfg.enabled {
            return;
        }
        let Some(profile) = resolve_profile(&dev_cfg, active_exe.as_deref()) else {
            return;
        };
        if profile.onboard_mode == Some(true) {
            return;
        }
        let Some(hap) = &profile.haptics else {
            return;
        };
        let Some(alerts) = &hap.alerts else {
            return;
        };
        let dev_state = self.per_device.entry(info.id.clone()).or_default();
        if dev_state
            .low_battery
            .update(percent, charging, alerts.low_mouse_battery_percent)
            && hap.enabled
            && alerts.on_low_mouse_battery
            && table.has(FEAT_HAPTICS)
        {
            let _ = mouse::play_haptic_waveform(
                &*session,
                dev_idx,
                &table,
                alerts.low_battery_waveform,
            );
        }
    }

    fn restore_all(&mut self) {
        radial_overlay::hide();
        let entries: Vec<(String, DeviceRuntimeState)> = self.per_device.drain().collect();
        for (id, mut state) in entries {
            if let Some((session, dev_idx, table, _info)) = session::manager().lookup_hidpp(&id) {
                restore_device(&session, dev_idx, &table, &mut state);
            }
        }
    }
}

fn runtime_loop(app: AppHandle, initial_cfg: PeripheralsConfig, rx: mpsc::Receiver<RuntimeMsg>) {
    let mut state = RuntimeState::new(app, initial_cfg);
    while let Ok(msg) = rx.recv() {
        match msg {
            RuntimeMsg::Hidpp(ev) => state.handle_event(ev),
            RuntimeMsg::ReloadConfig(next) => {
                state.cfg = next;
                state.apply_all();
            }
            RuntimeMsg::ApplyDevice(id) => state.apply_device(&id),
            RuntimeMsg::ApplyAll => state.apply_all(),
            RuntimeMsg::TriggerEventHaptic(kind) => state.handle_event_haptic(kind),
            RuntimeMsg::BatteryTelemetry {
                device_id,
                percent,
                charging,
            } => state.handle_battery_telemetry(&device_id, percent, charging),
            RuntimeMsg::RestoreAndStop(ack) => {
                state.restore_all();
                let _ = ack.send(());
                break;
            }
        }
    }
    state.actions.stop();
}

fn find_binding(profile: &MouseProfile, cid: u16) -> Option<&ButtonBinding> {
    profile.buttons.iter().find(|b| {
        b.cid == cid || ((0x0101..=0x0106).contains(&cid) && b.cid == cid - 0x0100)
    })
}

fn find_bound_action(profile: &MouseProfile, cid: u16, gshift: bool) -> Option<&ActionSpec> {
    let binding = find_binding(profile, cid)?;
    if gshift {
        binding.gshift.as_ref().or(Some(&binding.normal))
    } else {
        Some(&binding.normal)
    }
}

fn action_needs_divert(spec: &ActionSpec) -> bool {
    !matches!(spec, ActionSpec::Default)
}

fn action_needs_raw_xy(spec: &ActionSpec) -> bool {
    matches!(
        spec,
        ActionSpec::Gesture { .. } | ActionSpec::RadialMenu { .. }
    )
}

fn apply_profile_hardware(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    dev_state: &mut DeviceRuntimeState,
) {
    if profile.onboard_mode == Some(true) && table.has(FEAT_ONBOARD_PROFILES) {
        for &(cid, _) in &dev_state.diverted_cids {
            let _ = mouse::set_cid_reporting(session, dev_idx, table, cid, false, false);
        }
        dev_state.diverted_cids.clear();
        if dev_state.spy_active {
            let _ = mouse::set_button_mapping(session, dev_idx, table, &[1, 2, 3, 4, 5, 6]);
            let _ = mouse::stop_button_spy(session, dev_idx, table);
            dev_state.spy_active = false;
        }
        dev_state.was_onboard_mode = None;
        let _ = mouse::set_onboard_mode(session, dev_idx, table, true);
        dev_state.last_profile_id = Some(profile.id.clone());
        return;
    }

    if let Some(dpi) = &profile.dpi {
        if dpi.active_dpi > 0 {
            let _ = mouse::set_dpi(session, dev_idx, table, dpi.active_dpi);
        }
    }
    if let Some(rate) = profile.report_rate {
        let _ = mouse::set_report_rate(session, dev_idx, table, rate);
    }
    if let Some(ss) = &profile.smart_shift {
        let _ = mouse::set_smart_shift(session, dev_idx, table, ss);
    }
    if let Some(hr) = &profile.hi_res_wheel {
        if hr.hires && dev_state.wheel_multiplier == 0 {
            dev_state.wheel_multiplier = mouse::get_hires_wheel_multiplier(session, dev_idx, table);
        }
        if mouse::set_hires_wheel(session, dev_idx, table, hr).is_ok() {
            dev_state.wheel_diverted = hr.hires;
            if !hr.hires {
                dev_state.wheel_rem = 0;
            }
        }
    } else if dev_state.wheel_diverted {
        let _ = mouse::set_hires_wheel(
            session,
            dev_idx,
            table,
            &super::config::HiResWheelConfig {
                hires: false,
                invert: false,
            },
        );
        dev_state.wheel_diverted = false;
        dev_state.wheel_rem = 0;
    }
    if let Some(hap) = &profile.haptics {
        let _ = mouse::set_haptics(session, dev_idx, table, hap);
    }

    if table.has(FEAT_FORCE_SENSING_BUTTON) {
        if let Some(force) = profile.force_threshold {
            if dev_state.original_force.is_none() {
                dev_state.original_force =
                    mouse::get_button_force(session, dev_idx, table, 0).ok();
            }
            let _ = mouse::set_button_force(session, dev_idx, table, 0, force);
        } else if let Some(orig) = dev_state.original_force.take() {
            let _ = mouse::set_button_force(session, dev_idx, table, 0, orig);
        }
    }

    if let Some(onboard) = profile.onboard_mode {
        if table.has(FEAT_ONBOARD_PROFILES) {
            let _ = mouse::set_onboard_mode(session, dev_idx, table, onboard);
        }
    }

    match &profile.thumb_wheel {
        None | Some(ThumbWheelMode::Native) => {
            if dev_state.thumb_diverted {
                let _ = mouse::set_thumb_wheel(session, dev_idx, table, false, false);
                dev_state.thumb_diverted = false;
            }
        }
        Some(ThumbWheelMode::HorizontalScroll { invert }) => {
            let _ = mouse::set_thumb_wheel(session, dev_idx, table, false, *invert);
            dev_state.thumb_diverted = false;
        }
        Some(
            ThumbWheelMode::Volume { .. }
            | ThumbWheelMode::Tabs { .. }
            | ThumbWheelMode::Custom { .. },
        ) => {
            // При divert инверсию применяем только в софте, иначе железо + софт дают двойную инверсию.
            if mouse::set_thumb_wheel(session, dev_idx, table, true, false).is_ok() {
                dev_state.thumb_diverted = true;
            }
        }
    }

    if table.has(FEAT_REPROG_CONTROLS_V4) {
        let mut desired: Vec<(u16, bool)> = Vec::new();
        for b in &profile.buttons {
            let need = action_needs_divert(&b.normal)
                || b.gshift.as_ref().is_some_and(action_needs_divert);
            if need {
                let raw = action_needs_raw_xy(&b.normal)
                    || b.gshift.as_ref().is_some_and(action_needs_raw_xy);
                desired.push((b.cid, raw));
            }
        }
        for &(old_cid, _) in &dev_state.diverted_cids {
            if !desired.iter().any(|&(c, _)| c == old_cid) {
                let _ = mouse::set_cid_reporting(session, dev_idx, table, old_cid, false, false);
            }
        }
        let mut active = Vec::new();
        for &(cid, raw) in &desired {
            if mouse::set_cid_reporting(session, dev_idx, table, cid, true, raw).is_ok() {
                active.push((cid, raw));
            }
        }
        dev_state.diverted_cids = active;
    } else if table.has(FEAT_MOUSE_BUTTON_SPY) {
        let mut mapping = [1u8, 2, 3, 4, 5, 6];
        let mut any_remapped = false;
        for b in &profile.buttons {
            let idx = if (0x0101..=0x0106).contains(&b.cid) {
                Some(usize::from(b.cid - 0x0101))
            } else if (1..=6).contains(&b.cid) {
                Some(usize::from(b.cid - 1))
            } else {
                None
            };
            if let Some(i) = idx {
                let need = action_needs_divert(&b.normal)
                    || b.gshift.as_ref().is_some_and(action_needs_divert);
                if need {
                    mapping[i] = 0;
                    any_remapped = true;
                }
            }
        }

        if any_remapped && profile.onboard_mode != Some(true) {
            if table.has(FEAT_ONBOARD_PROFILES) {
                if dev_state.was_onboard_mode.is_none() {
                    dev_state.was_onboard_mode =
                        mouse::get_onboard_mode(session, dev_idx, table).ok();
                }
                let _ = mouse::set_onboard_mode(session, dev_idx, table, false);
            }
            if mouse::start_button_spy(session, dev_idx, table).is_ok() {
                let _ = mouse::set_button_mapping(session, dev_idx, table, &mapping);
                dev_state.spy_active = true;
            }
        } else if dev_state.spy_active {
            let _ = mouse::set_button_mapping(session, dev_idx, table, &[1, 2, 3, 4, 5, 6]);
            let _ = mouse::stop_button_spy(session, dev_idx, table);
            if let Some(was_onboard) = dev_state.was_onboard_mode.take() {
                if table.has(FEAT_ONBOARD_PROFILES) {
                    let _ = mouse::set_onboard_mode(session, dev_idx, table, was_onboard);
                }
            }
            dev_state.spy_active = false;
        }
    }

    dev_state.last_profile_id = Some(profile.id.clone());
}

fn restore_device(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    dev_state: &mut DeviceRuntimeState,
) {
    for &(cid, _) in &dev_state.diverted_cids {
        let _ = mouse::set_cid_reporting(session, dev_idx, table, cid, false, false);
    }
    dev_state.diverted_cids.clear();

    if dev_state.thumb_diverted {
        let _ = mouse::set_thumb_wheel(session, dev_idx, table, false, false);
        dev_state.thumb_diverted = false;
    }

    if dev_state.wheel_diverted {
        let _ = mouse::set_hires_wheel(
            session,
            dev_idx,
            table,
            &super::config::HiResWheelConfig {
                hires: false,
                invert: false,
            },
        );
        dev_state.wheel_diverted = false;
        dev_state.wheel_rem = 0;
    }

    if dev_state.spy_active {
        let _ = mouse::set_button_mapping(session, dev_idx, table, &[1, 2, 3, 4, 5, 6]);
        let _ = mouse::stop_button_spy(session, dev_idx, table);
        dev_state.spy_active = false;
    }
    if let Some(was_onboard) = dev_state.was_onboard_mode.take() {
        if table.has(FEAT_ONBOARD_PROFILES) {
            let _ = mouse::set_onboard_mode(session, dev_idx, table, was_onboard);
        }
    }
    if let Some(orig_force) = dev_state.original_force.take() {
        let _ = mouse::set_button_force(session, dev_idx, table, 0, orig_force);
    }

    dev_state.buttons.clear();
    dev_state.gestures.reset();
    if dev_state.radial.is_active() {
        dev_state.radial.reset();
        radial_overlay::hide();
    }
    dev_state.gshift = false;
    dev_state.gshift_cid = None;
    dev_state.dpi_shift_cid = None;
    dev_state.saved_dpi = None;
    dev_state.last_profile_id = None;
}

fn short_action_label(spec: &ActionSpec) -> String {
    match spec {
        ActionSpec::None => "Отмена".into(),
        ActionSpec::Default => "Штатно".into(),
        ActionSpec::Hotkey { keys } => {
            if keys.trim().is_empty() {
                "Хоткей".into()
            } else {
                keys.clone()
            }
        }
        ActionSpec::Media { command } => match command {
            MediaCommand::PlayPause => "Пауза".into(),
            MediaCommand::NextTrack => "След. трек".into(),
            MediaCommand::PrevTrack => "Пред. трек".into(),
            MediaCommand::Stop => "Стоп".into(),
            MediaCommand::VolumeUp => "Громк. +".into(),
            MediaCommand::VolumeDown => "Громк. −".into(),
            MediaCommand::Mute => "Mute".into(),
        },
        ActionSpec::MouseButton { .. } => "Кнопка".into(),
        ActionSpec::System { command } => match command {
            super::config::SystemCommand::ShowDesktop => "Раб. стол".into(),
            super::config::SystemCommand::TaskView => "Все окна".into(),
            super::config::SystemCommand::LockScreen => "Блок".into(),
            super::config::SystemCommand::SwitchDesktopLeft => "Стол ←".into(),
            super::config::SystemCommand::SwitchDesktopRight => "Стол →".into(),
        },
        ActionSpec::Lumen { action } => match action.as_str() {
            "panel.toggle" => "Lumen".into(),
            "clipboard.open" => "Буфер".into(),
            "audio.open" => "Аудио".into(),
            "capture.region" => "Скриншот".into(),
            "translate.overlay" => "Перевод".into(),
            "translate.copy" => "OCR".into(),
            "chat.open" => "AI чат".into(),
            "startMenu.toggle" => "Пуск".into(),
            "zones.prev" => "Зона ←".into(),
            "zones.next" => "Зона →".into(),
            _ => "Lumen".into(),
        },
        ActionSpec::SwitchHost { host } => format!("ПК {}", host.saturating_add(1)),
        ActionSpec::DpiCycle => "Смена DPI".into(),
        ActionSpec::DpiUp => "DPI +".into(),
        ActionSpec::DpiDown => "DPI −".into(),
        ActionSpec::DpiShift { dpi } => format!("{dpi} DPI"),
        ActionSpec::GShift => "G-Shift".into(),
        ActionSpec::Gesture { .. } => "Жест".into(),
        ActionSpec::RadialMenu { .. } => "Кольцо".into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_radial_spec(
    origin: (i32, i32),
    radius: u16,
    deadzone: u16,
    slots: &[RadialSlot],
    center_action: &ActionSpec,
    active_slot: Option<usize>,
    vector: (i32, i32),
    theme: &str,
) -> RadialOverlaySpec {
    let labels = slots
        .iter()
        .map(|slot| {
            let trimmed = slot.label.trim();
            if trimmed.is_empty() {
                short_action_label(&slot.action)
            } else {
                trimmed.to_string()
            }
        })
        .collect();
    RadialOverlaySpec {
        cursor_x: origin.0,
        cursor_y: origin.1,
        radius,
        deadzone,
        labels,
        center_label: short_action_label(center_action),
        active_slot,
        vector,
        theme: theme.to_string(),
    }
}

fn dispatch_bound_action(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    actions: &ActionRunner,
    spec: ActionSpec,
) {
    match spec {
        ActionSpec::SwitchHost { host } => {
            let _ = mouse::switch_host(session, dev_idx, table, host);
        }
        ActionSpec::DpiCycle | ActionSpec::DpiUp => {
            step_dpi(session, dev_idx, table, profile, 1);
        }
        ActionSpec::DpiDown => {
            step_dpi(session, dev_idx, table, profile, -1);
        }
        other => actions.dispatch(other),
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_gesture_trigger(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    actions: &ActionRunner,
    cid: u16,
    gshift: bool,
    trigger: GestureTrigger,
) {
    let Some(ActionSpec::Gesture {
        click,
        up,
        down,
        left,
        right,
        haptic,
        ..
    }) = find_bound_action(profile, cid, gshift)
    else {
        return;
    };
    let chosen = match trigger {
        GestureTrigger::Click => click.as_ref(),
        GestureTrigger::Swipe(GestureDirection::Up) => up.as_ref(),
        GestureTrigger::Swipe(GestureDirection::Down) => down.as_ref(),
        GestureTrigger::Swipe(GestureDirection::Left) => left.as_ref(),
        GestureTrigger::Swipe(GestureDirection::Right) => right.as_ref(),
    };
    dispatch_bound_action(session, dev_idx, table, profile, actions, chosen.clone());
    if *haptic {
        let haptics_enabled = profile.haptics.as_ref().map(|h| h.enabled).unwrap_or(true);
        if haptics_enabled {
            let wave = profile
                .haptics
                .as_ref()
                .map(|h| h.gesture_waveform)
                .unwrap_or(4);
            let _ = mouse::play_haptic_waveform(session, dev_idx, table, wave);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_button_edges(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    dev_state: &mut DeviceRuntimeState,
    actions: &ActionRunner,
    theme: &str,
    pressed: &[u16],
    released: &[u16],
) {
    for &cid in released {
        if let Some(selected_idx) = dev_state.radial.on_release(cid) {
            radial_overlay::hide();
            if let Some(ActionSpec::RadialMenu {
                slots,
                center_action,
                ..
            }) = find_bound_action(profile, cid, dev_state.gshift)
            {
                let chosen = selected_idx
                    .and_then(|idx| slots.get(idx))
                    .map(|slot| slot.action.clone())
                    .unwrap_or_else(|| (**center_action).clone());
                dispatch_bound_action(session, dev_idx, table, profile, actions, chosen);
            }
        }
        if let Some(trigger) = dev_state.gestures.on_release(cid) {
            dispatch_gesture_trigger(
                session,
                dev_idx,
                table,
                profile,
                actions,
                cid,
                dev_state.gshift,
                trigger,
            );
        }
        if dev_state.gshift_cid == Some(cid) {
            dev_state.gshift = false;
            dev_state.gshift_cid = None;
        }
        if dev_state.dpi_shift_cid == Some(cid) {
            dev_state.dpi_shift_cid = None;
            if let Some(prev) = dev_state.saved_dpi.take() {
                let _ = mouse::set_dpi(session, dev_idx, table, prev);
            }
        }
    }

    for &cid in pressed {
        let Some(binding) = find_binding(profile, cid) else {
            continue;
        };
        let spec = if dev_state.gshift {
            binding
                .gshift
                .as_ref()
                .unwrap_or(&binding.normal)
                .clone()
        } else {
            binding.normal.clone()
        };
        let play_press_haptic = binding.haptic == Some(true)
            && !matches!(
                spec,
                ActionSpec::Gesture { .. } | ActionSpec::RadialMenu { .. }
            );
        match spec {
            ActionSpec::GShift => {
                dev_state.gshift = true;
                dev_state.gshift_cid = Some(cid);
            }
            ActionSpec::DpiShift { dpi } => {
                if dev_state.saved_dpi.is_none() {
                    if let Ok((cur, _)) = mouse::get_dpi(session, dev_idx, table) {
                        dev_state.saved_dpi = Some(cur);
                    }
                }
                dev_state.dpi_shift_cid = Some(cid);
                let _ = mouse::set_dpi(session, dev_idx, table, dpi);
            }
            ActionSpec::Gesture {
                threshold,
                continuous,
                ..
            } => {
                dev_state.gestures.start(cid, threshold, continuous, now_ms());
            }
            ActionSpec::RadialMenu {
                slots,
                center_action,
                deadzone,
                radius,
                ..
            } => {
                let mut pt = POINT::default();
                let origin = unsafe {
                    if GetCursorPos(&mut pt).is_ok() {
                        (pt.x, pt.y)
                    } else {
                        (0, 0)
                    }
                };
                dev_state.radial.start(cid, deadzone, slots.len(), origin);
                radial_overlay::show(build_radial_spec(
                    origin,
                    radius,
                    deadzone,
                    &slots,
                    &center_action,
                    None,
                    (0, 0),
                    theme,
                ));
            }
            other => dispatch_bound_action(session, dev_idx, table, profile, actions, other),
        }
        if play_press_haptic {
            if let Some(hap) = &profile.haptics {
                if hap.enabled {
                    let _ =
                        mouse::play_haptic_waveform(session, dev_idx, table, hap.gesture_waveform);
                }
            }
        }
    }
}

fn step_dpi(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    delta: isize,
) {
    let stages = profile
        .dpi
        .as_ref()
        .map(|d| d.stages.as_slice())
        .unwrap_or(&[]);
    if stages.is_empty() {
        return;
    }
    let current = mouse::get_dpi(session, dev_idx, table)
        .map(|(c, _)| c)
        .unwrap_or_else(|_| stages[0]);
    let pos = stages
        .iter()
        .enumerate()
        .min_by_key(|(_, s)| s.abs_diff(current))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let len = stages.len() as isize;
    let next_idx = ((pos as isize + delta).rem_euclid(len)) as usize;
    let _ = mouse::set_dpi(session, dev_idx, table, stages[next_idx]);
}

#[allow(clippy::too_many_arguments)]
fn handle_thumb_wheel(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    mode: &ThumbWheelMode,
    rotation: i16,
    status: u8,
    dev_state: &mut DeviceRuntimeState,
    actions: &ActionRunner,
) {
    match mode {
        ThumbWheelMode::Native => {}
        ThumbWheelMode::Volume { step_units, invert } => {
            // На боковом колесе 0x2150 прокрутка вперёд (от себя) приходит со знаком «−»,
            // поэтому при «По умолчанию» (invert = false) инвертируем знак в софте.
            let now = now_ms();
            let steps = dev_state
                .thumb_wheel
                .on_event(rotation, status, now, *step_units, !*invert);
            if steps != 0 {
                if let Some(hap) = &profile.haptics {
                    if hap.enabled && table.has(FEAT_HAPTICS) {
                        if let Some(edges) = &hap.edges {
                            if edges.volume_bounds {
                                if let Some((vol, muted)) =
                                    crate::features::audio::master_volume_state()
                                {
                                    let hit_upper = steps > 0 && vol >= 99;
                                    let hit_lower = steps < 0 && (vol <= 1 || muted);
                                    if (hit_upper || hit_lower)
                                        && dev_state.volume_bound_gate.try_trigger(now, 300)
                                    {
                                        let _ = mouse::play_haptic_waveform(
                                            session,
                                            dev_idx,
                                            table,
                                            edges.volume_bounds_waveform,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for _ in 0..steps.unsigned_abs().min(8) {
                actions.dispatch(ActionSpec::Media {
                    command: if steps > 0 {
                        MediaCommand::VolumeUp
                    } else {
                        MediaCommand::VolumeDown
                    },
                });
            }
        }
        ThumbWheelMode::Tabs { step_units, invert } => {
            let steps = dev_state
                .thumb_wheel
                .on_event(rotation, status, now_ms(), *step_units, !*invert);
            for _ in 0..steps.unsigned_abs().min(4) {
                actions.dispatch(ActionSpec::Hotkey {
                    keys: if steps > 0 {
                        "ctrl+tab".into()
                    } else {
                        "ctrl+shift+tab".into()
                    },
                });
            }
        }
        ThumbWheelMode::HorizontalScroll { invert } => {
            let raw = if *invert {
                -i32::from(rotation)
            } else {
                i32::from(rotation)
            };
            actions.hscroll(raw * 8);
        }
        ThumbWheelMode::Custom {
            up,
            down,
            step_units,
            invert,
        } => {
            let steps = dev_state
                .thumb_wheel
                .on_event(rotation, status, now_ms(), *step_units, !*invert);
            for _ in 0..steps.unsigned_abs().min(4) {
                dispatch_bound_action(
                    session,
                    dev_idx,
                    table,
                    profile,
                    actions,
                    if steps > 0 { up.clone() } else { down.clone() },
                );
            }
        }
    }
}
