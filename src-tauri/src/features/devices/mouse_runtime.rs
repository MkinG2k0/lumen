//! Событийный рантайм для мышей HID++ 2.0 (кнопки, жесты, боковое колесо, DPI/G-Shift, профили).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use super::actions::{foreground_exe_name, ActionRunner};
use super::config::{
    self, has_app_profiles, resolve_profile, ActionSpec, ButtonBinding, DeviceConfig, MediaCommand,
    MouseProfile, PeripheralsConfig, ThumbWheelMode,
};
use super::gestures::{ButtonDiffState, GestureDirection, GestureState, GestureTrigger, ThumbWheelState};
use super::hidpp::{
    FeatureTable, FEAT_MOUSE_BUTTON_SPY, FEAT_ONBOARD_PROFILES, FEAT_REPROG_CONTROLS_V4,
};
use super::mouse;
use super::session::{self, HidppEvent, HidppSession};

enum RuntimeMsg {
    Hidpp(HidppEvent),
    ReloadConfig(PeripheralsConfig),
    ApplyDevice(String),
    ApplyAll,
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
    thumb_wheel: ThumbWheelState,
    buttons: ButtonDiffState,
    gshift: bool,
    gshift_cid: Option<u16>,
    dpi_shift_cid: Option<u16>,
    saved_dpi: Option<u16>,
    diverted_cids: Vec<(u16, bool)>,
    thumb_diverted: bool,
    spy_active: bool,
    was_onboard_mode: Option<bool>,
    last_profile_id: Option<String>,
}

struct RuntimeState {
    cfg: PeripheralsConfig,
    actions: ActionRunner,
    per_device: HashMap<String, DeviceRuntimeState>,
    cached_exe: Option<String>,
    cached_exe_ms: u64,
}

impl RuntimeState {
    fn new(app: AppHandle, cfg: PeripheralsConfig) -> Self {
        Self {
            cfg,
            actions: ActionRunner::start(Some(app)),
            per_device: HashMap::new(),
            cached_exe: None,
            cached_exe_ms: 0,
        }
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
                        state.gshift = false;
                        state.gshift_cid = None;
                        state.dpi_shift_cid = None;
                        state.saved_dpi = None;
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
                        state.gshift = false;
                        state.gshift_cid = None;
                        state.dpi_shift_cid = None;
                        state.saved_dpi = None;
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

                let dev_state = self.per_device.entry(info.id.clone()).or_default();
                if dev_state.last_profile_id.as_deref() != Some(profile.id.as_str()) {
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
                                &pressed,
                                &released,
                            );
                        }
                        0x01 => {
                            let (dx, dy) = mouse::parse_raw_xy_event(&payload);
                            if let Some(GestureTrigger::Swipe(dir)) =
                                dev_state.gestures.on_raw_xy(dx, dy, now_ms())
                            {
                                if let Some(active_cid) = dev_state.gestures.active_cid() {
                                    if let Some(ActionSpec::Gesture {
                                        up,
                                        down,
                                        left,
                                        right,
                                        haptic,
                                        ..
                                    }) = find_bound_action(&profile, active_cid, dev_state.gshift)
                                    {
                                        let chosen = match dir {
                                            GestureDirection::Up => up.as_ref(),
                                            GestureDirection::Down => down.as_ref(),
                                            GestureDirection::Left => left.as_ref(),
                                            GestureDirection::Right => right.as_ref(),
                                        };
                                        self.actions.dispatch(chosen.clone());
                                        if *haptic {
                                            if let Some(hap) = &profile.haptics {
                                                if hap.enabled && hap.on_gesture {
                                                    let _ = mouse::play_haptic_waveform(
                                                        &*session,
                                                        dev_idx,
                                                        &table,
                                                        hap.gesture_waveform,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                } else if table.index_of(super::hidpp::FEAT_THUMB_WHEEL) == Some(feat_idx)
                    && event_id == 0x00
                {
                    let (rotation, status) = mouse::parse_thumb_wheel_event(&payload);
                    if let Some(mode) = &profile.thumb_wheel {
                        handle_thumb_wheel(mode, rotation, status, dev_state, &self.actions);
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
                        &pressed,
                        &released,
                    );
                }
            }
        }
    }

    fn restore_all(&mut self) {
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
    matches!(spec, ActionSpec::Gesture { .. })
}

fn apply_profile_hardware(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    dev_state: &mut DeviceRuntimeState,
) {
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
        let _ = mouse::set_hires_wheel(session, dev_idx, table, hr);
    }
    if let Some(hap) = &profile.haptics {
        let _ = mouse::set_haptics(session, dev_idx, table, hap);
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
            ThumbWheelMode::Volume { invert, .. }
            | ThumbWheelMode::Tabs { invert, .. }
            | ThumbWheelMode::Custom { invert, .. },
        ) => {
            if mouse::set_thumb_wheel(session, dev_idx, table, true, *invert).is_ok() {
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

    dev_state.buttons.clear();
    dev_state.gestures.reset();
    dev_state.gshift = false;
    dev_state.gshift_cid = None;
    dev_state.dpi_shift_cid = None;
    dev_state.saved_dpi = None;
    dev_state.last_profile_id = None;
}

#[allow(clippy::too_many_arguments)]
fn handle_button_edges(
    session: &HidppSession,
    dev_idx: u8,
    table: &FeatureTable,
    profile: &MouseProfile,
    dev_state: &mut DeviceRuntimeState,
    actions: &ActionRunner,
    pressed: &[u16],
    released: &[u16],
) {
    for &cid in released {
        if let Some(GestureTrigger::Click) = dev_state.gestures.on_release(cid) {
            if let Some(ActionSpec::Gesture { click, .. }) =
                find_bound_action(profile, cid, dev_state.gshift)
            {
                actions.dispatch(click.as_ref().clone());
            }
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
        let play_press_haptic =
            binding.haptic == Some(true) && !matches!(spec, ActionSpec::Gesture { .. });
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
            ActionSpec::DpiCycle => {
                step_dpi(session, dev_idx, table, profile, 1);
            }
            ActionSpec::DpiUp => {
                step_dpi(session, dev_idx, table, profile, 1);
            }
            ActionSpec::DpiDown => {
                step_dpi(session, dev_idx, table, profile, -1);
            }
            ActionSpec::Gesture {
                threshold,
                continuous,
                ..
            } => {
                dev_state.gestures.start(cid, threshold, continuous);
            }
            other => actions.dispatch(other),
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

fn handle_thumb_wheel(
    mode: &ThumbWheelMode,
    rotation: i16,
    status: u8,
    dev_state: &mut DeviceRuntimeState,
    actions: &ActionRunner,
) {
    match mode {
        ThumbWheelMode::Native => {}
        ThumbWheelMode::Volume { step_units, invert } => {
            let steps = dev_state
                .thumb_wheel
                .on_event(rotation, status, now_ms(), *step_units, *invert);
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
                .on_event(rotation, status, now_ms(), *step_units, *invert);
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
                .on_event(rotation, status, now_ms(), *step_units, *invert);
            for _ in 0..steps.unsigned_abs().min(4) {
                actions.dispatch(if steps > 0 { up.clone() } else { down.clone() });
            }
        }
    }
}
