//! Менеджер постоянных HID-сессий с фоновым event-loop и кэшем discovery.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use super::centurion::{
    self, classify_centurion, encode_bridged, encode_direct, looks_like_centurion_product,
    CenturionPacket, CenturionTransport, CENTURION_PIDS, CENTURION_SW_ID, CENTURION_USAGE_PAGE,
};
use super::hidpp::{
    classify_report, derive_capabilities, encode_long_request, enrich_capabilities,
    enumerate_features, ping, read_battery, read_device_fw_info, read_device_name, FeatureTable,
    HidppError, HidppPacket, HidppTransport, BOLT_PIDS, LIGHTSPEED_PIDS, LOGITECH_VID,
    RECEIVER_PIDS, REPORT_SHORT, SW_ID,
};
use super::types::{
    DeviceCapabilities, PeripheralInfo, PeripheralKind, PeripheralTelemetry, TransportKind,
};
use super::{kind_from_name, DeviceBattery};

const PING_TIMEOUT: Duration = Duration::from_millis(260);
const RPC_TIMEOUT: Duration = Duration::from_millis(600);
const CENTURION_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Debug, Clone)]
pub enum HidppEvent {
    FeatureNotification {
        endpoint_key: String,
        dev_idx: u8,
        feat_idx: u8,
        event_id: u8,
        payload: [u8; 16],
    },
    ReceiverConnection {
        endpoint_key: String,
        dev_idx: u8,
        connected: bool,
        #[allow(dead_code)]
        payload: [u8; 4],
    },
    DeviceReady {
        device_id: String,
    },
}

pub type HidppEventListener = Box<dyn Fn(&HidppEvent) + Send + Sync>;

/// Нормализует Windows HID path, объединяя `col01`/`col02`/`col03` одного физического интерфейса.
pub fn endpoint_group_key(vid: u16, pid: u16, iface: i32, path: &str) -> String {
    let lower = path.trim().to_ascii_lowercase();
    let without_guid = lower
        .rsplit_once("#{")
        .map(|(head, _)| head)
        .unwrap_or(&lower);
    let stripped_col = strip_col_segment(without_guid);
    if stripped_col.is_empty() {
        format!("{vid:04x}:{pid:04x}:{iface}")
    } else {
        format!("{vid:04x}:{pid:04x}:{iface}:{stripped_col}")
    }
}

fn strip_col_segment(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 4 <= bytes.len() && &bytes[i..i + 4] == b"&col" {
            let mut j = i + 4;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j > i + 4 {
                i = j;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

#[derive(Clone, Debug)]
pub struct HidppEndpointInfo {
    pub key: String,
    pub pid: u16,
    pub iface: i32,
    pub product: String,
    pub is_receiver: bool,
    pub transport: TransportKind,
    pub short: Option<CString>,
    pub long: CString,
    pub very_long: Option<CString>,
}

#[derive(Clone, Debug)]
pub struct CenturionEndpointInfo {
    pub key: String,
    pub pid: u16,
    pub product: String,
    pub candidates: Vec<(u16, CString)>,
}

enum HidppCmd {
    Request {
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        params: Vec<u8>,
        timeout: Duration,
        reply: mpsc::Sender<Result<[u8; 16], HidppError>>,
    },
    Shutdown,
}

pub struct HidppSession {
    pub info: HidppEndpointInfo,
    cmd_tx: mpsc::Sender<HidppCmd>,
    alive: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl HidppSession {
    pub fn open(
        api: &HidApi,
        info: HidppEndpointInfo,
        listeners: Arc<Mutex<Vec<HidppEventListener>>>,
    ) -> Result<Self, HidppError> {
        let long = api
            .open_path(&info.long)
            .map_err(|e| HidppError::Io(e.to_string()))?;
        let short = info.short.as_ref().and_then(|p| api.open_path(p).ok());
        let very_long = info.very_long.as_ref().and_then(|p| api.open_path(p).ok());

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_worker = Arc::clone(&alive);
        let ep_key = info.key.clone();
        let is_receiver = info.is_receiver;

        let join = thread::Builder::new()
            .name(format!("lumen-hidpp-{:04x}", info.pid))
            .spawn(move || {
                hidpp_worker(
                    ep_key,
                    is_receiver,
                    long,
                    short,
                    very_long,
                    cmd_rx,
                    alive_worker,
                    listeners,
                );
            })
            .map_err(|e| HidppError::Io(e.to_string()))?;

        Ok(Self {
            info,
            cmd_tx,
            alive,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn request_with_timeout(
        &self,
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        params: &[u8],
        timeout: Duration,
    ) -> Result<[u8; 16], HidppError> {
        if !self.is_alive() {
            return Err(HidppError::Disconnected);
        }
        let (tx, rx) = mpsc::channel();
        self.cmd_tx
            .send(HidppCmd::Request {
                dev_idx,
                feat_idx,
                func,
                params: params.to_vec(),
                timeout,
                reply: tx,
            })
            .map_err(|_| HidppError::Disconnected)?;
        rx.recv_timeout(timeout + Duration::from_millis(250))
            .map_err(|_| HidppError::Timeout)?
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(HidppCmd::Shutdown);
        if let Ok(mut guard) = self.join.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl HidppTransport for HidppSession {
    fn request(
        &self,
        dev_idx: u8,
        feat_idx: u8,
        func: u8,
        params: &[u8],
    ) -> Result<[u8; 16], HidppError> {
        let timeout = if feat_idx == 0x00 && func == 0x01 {
            PING_TIMEOUT
        } else {
            RPC_TIMEOUT
        };
        self.request_with_timeout(dev_idx, feat_idx, func, params, timeout)
    }
}

fn dispatch_hidpp_event(
    endpoint_key: &str,
    pkt: HidppPacket,
    listeners: &Arc<Mutex<Vec<HidppEventListener>>>,
) {
    let event = match pkt {
        HidppPacket::Notification {
            dev_idx,
            feat_idx,
            event_id,
            payload,
        } => HidppEvent::FeatureNotification {
            endpoint_key: endpoint_key.to_string(),
            dev_idx,
            feat_idx,
            event_id,
            payload,
        },
        HidppPacket::ReceiverEvent {
            dev_idx,
            sub_id,
            payload,
        } => {
            if sub_id != 0x41 {
                return;
            }
            let connected = (payload[1] & 0x40) == 0;
            HidppEvent::ReceiverConnection {
                endpoint_key: endpoint_key.to_string(),
                dev_idx,
                connected,
                payload,
            }
        }
        _ => return,
    };

    if let Ok(guard) = listeners.lock() {
        for cb in guard.iter() {
            cb(&event);
        }
    }
}

fn drain_hid_nonblocking(
    endpoint_key: &str,
    dev: &HidDevice,
    listeners: &Arc<Mutex<Vec<HidppEventListener>>>,
) {
    let mut rx = [0u8; 64];
    for _ in 0..64 {
        match dev.read_timeout(&mut rx, 0) {
            Ok(n) if n > 0 => dispatch_hidpp_event(endpoint_key, classify_report(&rx[..n]), listeners),
            _ => break,
        }
    }
}

fn enable_receiver_notifications(
    endpoint_key: &str,
    short: &HidDevice,
    listeners: &Arc<Mutex<Vec<HidppEventListener>>>,
) {
    // HID++ 1.0 GET_REGISTER 0x00 (Enable HID++ Reporting) на ресивере (dev_idx = 0xff),
    // чтобы получать мгновенные события 0x41 при выходе мыши из сна или смене Easy-Switch.
    let get_req = [REPORT_SHORT, 0xff, 0x81, 0x00, 0x00, 0x00, 0x00];
    if short.write(&get_req).is_err() {
        return;
    }

    let mut rx = [0u8; 64];
    let deadline = Instant::now() + Duration::from_millis(80);
    let mut current: Option<[u8; 3]> = None;
    while Instant::now() < deadline {
        let left = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as i32;
        match short.read_timeout(&mut rx, left.clamp(1, 20)) {
            Ok(n) if n > 0 => {
                if n >= 7
                    && rx[0] == REPORT_SHORT
                    && rx[1] == 0xff
                    && rx[2] == 0x81
                    && rx[3] == 0x00
                {
                    current = Some([rx[4], rx[5], rx[6]]);
                    break;
                }
                if n >= 6
                    && rx[0] == REPORT_SHORT
                    && rx[1] == 0xff
                    && rx[2] == 0x8f
                    && rx[3] == 0x81
                {
                    return;
                }
                dispatch_hidpp_event(endpoint_key, classify_report(&rx[..n]), listeners);
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }

    let Some([r0, r1, r2]) = current else {
        return;
    };
    if (r1 & 0x01) != 0 {
        return;
    }
    let set_req = [REPORT_SHORT, 0xff, 0x80, 0x00, r0, r1 | 0x01, r2];
    if short.write(&set_req).is_ok() {
        let ack_deadline = Instant::now() + Duration::from_millis(40);
        while Instant::now() < ack_deadline {
            match short.read_timeout(&mut rx, 10) {
                Ok(n) if n > 0 => {
                    if n >= 4
                        && rx[0] == REPORT_SHORT
                        && rx[1] == 0xff
                        && matches!(rx[2], 0x80 | 0x8f)
                    {
                        break;
                    }
                    dispatch_hidpp_event(endpoint_key, classify_report(&rx[..n]), listeners);
                }
                _ => break,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn hidpp_worker(
    endpoint_key: String,
    is_receiver: bool,
    long: HidDevice,
    short: Option<HidDevice>,
    very_long: Option<HidDevice>,
    cmd_rx: mpsc::Receiver<HidppCmd>,
    alive: Arc<AtomicBool>,
    listeners: Arc<Mutex<Vec<HidppEventListener>>>,
) {
    if is_receiver {
        if let Some(s) = &short {
            enable_receiver_notifications(&endpoint_key, s, &listeners);
        }
    }

    let mut rx = [0u8; 64];

    'outer: loop {
        match cmd_rx.try_recv() {
            Ok(HidppCmd::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => break 'outer,
            Ok(HidppCmd::Request {
                dev_idx,
                feat_idx,
                func,
                params,
                timeout,
                reply,
            }) => {
                for dev in short.iter().chain(very_long.iter()).chain(std::iter::once(&long)) {
                    drain_hid_nonblocking(&endpoint_key, dev, &listeners);
                }

                let tx = encode_long_request(dev_idx, feat_idx, func, SW_ID, &params);
                if let Err(err) = long.write(&tx) {
                    let msg = err.to_string();
                    let _ = reply.send(Err(HidppError::Io(msg)));
                    alive.store(false, Ordering::Release);
                    break 'outer;
                }

                let deadline = Instant::now() + timeout;
                let result = loop {
                    if let Some(s) = &short {
                        let mut hit = None;
                        for _ in 0..16 {
                            let Ok(n) = s.read_timeout(&mut rx, 0) else {
                                break;
                            };
                            if n == 0 {
                                break;
                            }
                            let pkt = classify_report(&rx[..n]);
                            if let Some(res) = match_hidpp_response(&pkt, dev_idx, feat_idx, func) {
                                hit = Some(res);
                                break;
                            }
                            dispatch_hidpp_event(&endpoint_key, pkt, &listeners);
                        }
                        if let Some(res) = hit {
                            break res;
                        }
                    }

                    if let Some(vl) = &very_long {
                        let mut hit = None;
                        for _ in 0..8 {
                            let Ok(n) = vl.read_timeout(&mut rx, 0) else {
                                break;
                            };
                            if n == 0 {
                                break;
                            }
                            let pkt = classify_report(&rx[..n]);
                            if let Some(res) = match_hidpp_response(&pkt, dev_idx, feat_idx, func) {
                                hit = Some(res);
                                break;
                            }
                            dispatch_hidpp_event(&endpoint_key, pkt, &listeners);
                        }
                        if let Some(res) = hit {
                            break res;
                        }
                    }

                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break Err(HidppError::Timeout);
                    }
                    let wait = left.min(Duration::from_millis(6)).as_millis() as i32;
                    match long.read_timeout(&mut rx, wait.max(1)) {
                        Ok(n) if n > 0 => {
                            let pkt = classify_report(&rx[..n]);
                            if let Some(res) = match_hidpp_response(&pkt, dev_idx, feat_idx, func) {
                                break res;
                            }
                            dispatch_hidpp_event(&endpoint_key, pkt, &listeners);
                        }
                        Ok(_) => {}
                        Err(err) => {
                            alive.store(false, Ordering::Release);
                            let _ = reply.send(Err(HidppError::Io(err.to_string())));
                            break 'outer;
                        }
                    }
                };

                let _ = reply.send(result);
            }
            Err(mpsc::TryRecvError::Empty) => {
                if let Some(s) = &short {
                    drain_hid_nonblocking(&endpoint_key, s, &listeners);
                }
                if let Some(vl) = &very_long {
                    drain_hid_nonblocking(&endpoint_key, vl, &listeners);
                }
                match long.read_timeout(&mut rx, 8) {
                    Ok(n) if n > 0 => {
                        dispatch_hidpp_event(&endpoint_key, classify_report(&rx[..n]), &listeners);
                    }
                    Ok(_) => {}
                    Err(_) => {
                        alive.store(false, Ordering::Release);
                        break 'outer;
                    }
                }
            }
        }
    }

    alive.store(false, Ordering::Release);
}

fn match_hidpp_response(
    pkt: &HidppPacket,
    dev_idx: u8,
    feat_idx: u8,
    func: u8,
) -> Option<Result<[u8; 16], HidppError>> {
    match pkt {
        HidppPacket::Response {
            dev_idx: d,
            feat_idx: f,
            func: fn_id,
            sw_id,
            payload,
        } if *d == dev_idx && *f == feat_idx && *fn_id == func && *sw_id == SW_ID => {
            Some(Ok(*payload))
        }
        HidppPacket::Error {
            dev_idx: d,
            feat_idx: f,
            func: fn_id,
            sw_id,
            code,
        } if *d == dev_idx && *f == feat_idx && *fn_id == func && *sw_id == SW_ID => {
            Some(Err(HidppError::Protocol(*code)))
        }
        HidppPacket::Hidpp10Error { dev_idx: d, code, .. } if *d == dev_idx => {
            Some(Err(HidppError::Hidpp10Error(*code)))
        }
        _ => None,
    }
}

enum CenturionCmd {
    Direct {
        feat_idx: u8,
        func: u8,
        params: Vec<u8>,
        timeout: Duration,
        reply: mpsc::Sender<Result<Vec<u8>, HidppError>>,
    },
    Bridged {
        bridge_idx: u8,
        inner_feat_idx: u8,
        inner_func: u8,
        params: Vec<u8>,
        timeout: Duration,
        reply: mpsc::Sender<Result<Vec<u8>, HidppError>>,
    },
    Shutdown,
}

pub struct CenturionSession {
    pub info: CenturionEndpointInfo,
    pub active_path: String,
    pub active_usage: u16,
    cmd_tx: mpsc::Sender<CenturionCmd>,
    alive: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl CenturionSession {
    pub fn open(api: &HidApi, info: CenturionEndpointInfo) -> Result<Self, HidppError> {
        let mut last_err = HidppError::Disconnected;
        for (usage, path) in &info.candidates {
            let Ok(device) = api.open_path(path) else {
                last_err = HidppError::Io("open_path failed".into());
                continue;
            };
            let active_path = path.to_string_lossy().into_owned();
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let alive = Arc::new(AtomicBool::new(true));
            let alive_worker = Arc::clone(&alive);
            let pid = info.pid;

            let join = thread::Builder::new()
                .name(format!("lumen-cent-{pid:04x}"))
                .spawn(move || centurion_worker(device, cmd_rx, alive_worker))
                .map_err(|e| HidppError::Io(e.to_string()))?;

            let session = Self {
                info: info.clone(),
                active_path,
                active_usage: *usage,
                cmd_tx,
                alive,
                join: Mutex::new(Some(join)),
            };
            // Если кандидатов несколько (напр. COL02 и COL03), проверяем, какой отвечает.
            if info.candidates.len() > 1 {
                let responds = session
                    .request_direct(0x00, 0x00, &[0x00, 0x01])
                    .is_ok()
                    || centurion::read_battery(&session, 0x03, 0x04).is_some();
                if !responds {
                    session.shutdown();
                    last_err = HidppError::Timeout;
                    continue;
                }
            }
            return Ok(session);
        }
        // Fallback: если ни один не ответил (например гарнитура выключена), открываем первый доступный путь.
        for (usage, path) in &info.candidates {
            if let Ok(device) = api.open_path(path) {
                let active_path = path.to_string_lossy().into_owned();
                let active_usage = *usage;
                let (cmd_tx, cmd_rx) = mpsc::channel();
                let alive = Arc::new(AtomicBool::new(true));
                let alive_worker = Arc::clone(&alive);
                let join = thread::Builder::new()
                    .name(format!("lumen-cent-{:04x}", info.pid))
                    .spawn(move || centurion_worker(device, cmd_rx, alive_worker))
                    .map_err(|e| HidppError::Io(e.to_string()))?;
                return Ok(Self {
                    info,
                    active_path,
                    active_usage,
                    cmd_tx,
                    alive,
                    join: Mutex::new(Some(join)),
                });
            }
        }
        Err(last_err)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(CenturionCmd::Shutdown);
        if let Ok(mut guard) = self.join.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl CenturionTransport for CenturionSession {
    fn request_direct(
        &self,
        feat_idx: u8,
        func: u8,
        params: &[u8],
    ) -> Result<Vec<u8>, HidppError> {
        if !self.is_alive() {
            return Err(HidppError::Disconnected);
        }
        let (tx, rx) = mpsc::channel();
        self.cmd_tx
            .send(CenturionCmd::Direct {
                feat_idx,
                func,
                params: params.to_vec(),
                timeout: CENTURION_TIMEOUT,
                reply: tx,
            })
            .map_err(|_| HidppError::Disconnected)?;
        rx.recv_timeout(CENTURION_TIMEOUT + Duration::from_millis(250))
            .map_err(|_| HidppError::Timeout)?
    }

    fn request_bridged(
        &self,
        bridge_idx: u8,
        inner_feat_idx: u8,
        inner_func: u8,
        params: &[u8],
    ) -> Result<Vec<u8>, HidppError> {
        if !self.is_alive() {
            return Err(HidppError::Disconnected);
        }
        let (tx, rx) = mpsc::channel();
        self.cmd_tx
            .send(CenturionCmd::Bridged {
                bridge_idx,
                inner_feat_idx,
                inner_func,
                params: params.to_vec(),
                timeout: CENTURION_TIMEOUT,
                reply: tx,
            })
            .map_err(|_| HidppError::Disconnected)?;
        rx.recv_timeout(CENTURION_TIMEOUT + Duration::from_millis(250))
            .map_err(|_| HidppError::Timeout)?
    }
}

fn centurion_worker(
    device: HidDevice,
    cmd_rx: mpsc::Receiver<CenturionCmd>,
    alive: Arc<AtomicBool>,
) {
    let mut rx = [0u8; 64];
    'outer: loop {
        match cmd_rx.try_recv() {
            Ok(CenturionCmd::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => break 'outer,
            Ok(CenturionCmd::Direct {
                feat_idx,
                func,
                params,
                timeout,
                reply,
            }) => {
                for _ in 0..64 {
                    if device.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                        break;
                    }
                }
                let tx = encode_direct(feat_idx, func, CENTURION_SW_ID, &params);
                if let Err(err) = device.write(&tx) {
                    let _ = reply.send(Err(HidppError::Io(err.to_string())));
                    alive.store(false, Ordering::Release);
                    break 'outer;
                }
                let deadline = Instant::now() + timeout;
                let res = loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break Err(HidppError::Timeout);
                    }
                    let wait = left.min(Duration::from_millis(25)).as_millis() as i32;
                    match device.read_timeout(&mut rx, wait.max(1)) {
                        Ok(n) if n > 0 => match classify_centurion(&rx[..n]) {
                            CenturionPacket::DirectResponse {
                                feat_idx: f,
                                func: fn_id,
                                sw_id,
                                payload,
                                ..
                            } if f == feat_idx && fn_id == func && sw_id == CENTURION_SW_ID => {
                                break Ok(payload);
                            }
                            CenturionPacket::Error { code, .. } => {
                                break Err(HidppError::Protocol(code));
                            }
                            _ => {}
                        },
                        Ok(_) => {}
                        Err(err) => {
                            alive.store(false, Ordering::Release);
                            let _ = reply.send(Err(HidppError::Io(err.to_string())));
                            break 'outer;
                        }
                    }
                };
                let _ = reply.send(res);
            }
            Ok(CenturionCmd::Bridged {
                bridge_idx,
                inner_feat_idx,
                inner_func,
                params,
                timeout,
                reply,
            }) => {
                for _ in 0..64 {
                    if device.read_timeout(&mut rx, 0).unwrap_or(0) == 0 {
                        break;
                    }
                }
                let tx = encode_bridged(bridge_idx, inner_feat_idx, inner_func, CENTURION_SW_ID, &params);
                if let Err(err) = device.write(&tx) {
                    let _ = reply.send(Err(HidppError::Io(err.to_string())));
                    alive.store(false, Ordering::Release);
                    break 'outer;
                }
                let deadline = Instant::now() + timeout;
                let res = loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break Err(HidppError::Timeout);
                    }
                    let wait = left.min(Duration::from_millis(25)).as_millis() as i32;
                    match device.read_timeout(&mut rx, wait.max(1)) {
                        Ok(n) if n > 0 => match classify_centurion(&rx[..n]) {
                            CenturionPacket::PowerEvent { online: false, .. } => {
                                break Err(HidppError::Disconnected);
                            }
                            CenturionPacket::BridgedResponse {
                                bridge_idx: b,
                                inner_feat_idx: f,
                                inner_func: fn_id,
                                inner_sw_id,
                                payload,
                                ..
                            } if b == bridge_idx
                                && f == inner_feat_idx
                                && fn_id == inner_func
                                && (inner_sw_id == CENTURION_SW_ID || inner_sw_id == 0) =>
                            {
                                break Ok(payload);
                            }
                            CenturionPacket::Error { code, .. } => {
                                break Err(HidppError::Protocol(code));
                            }
                            _ => {}
                        },
                        Ok(_) => {}
                        Err(err) => {
                            alive.store(false, Ordering::Release);
                            let _ = reply.send(Err(HidppError::Io(err.to_string())));
                            break 'outer;
                        }
                    }
                };
                let _ = reply.send(res);
            }
            Err(mpsc::TryRecvError::Empty) => match device.read_timeout(&mut rx, 15) {
                Ok(_) => {}
                Err(_) => {
                    alive.store(false, Ordering::Release);
                    break 'outer;
                }
            },
        }
    }
    alive.store(false, Ordering::Release);
}

#[derive(Clone)]
pub struct CachedHidppDevice {
    pub info: PeripheralInfo,
    pub table: FeatureTable,
}

#[derive(Clone)]
struct CachedCenturionDevice {
    pub info: PeripheralInfo,
    pub bridge_idx: u8,
    pub battery_idx: u8,
    pub child_features: Vec<super::types::FeatureRecord>,
}

pub struct SessionManager {
    hidpp_sessions: Mutex<HashMap<String, Arc<HidppSession>>>,
    centurion_sessions: Mutex<HashMap<String, Arc<CenturionSession>>>,
    discovered: Mutex<HashMap<String, CachedHidppDevice>>,
    centurion_cache: Mutex<HashMap<String, CachedCenturionDevice>>,
    listeners: Arc<Mutex<Vec<HidppEventListener>>>,
}

pub fn manager() -> &'static SessionManager {
    static MANAGER: OnceLock<SessionManager> = OnceLock::new();
    MANAGER.get_or_init(|| SessionManager {
        hidpp_sessions: Mutex::new(HashMap::new()),
        centurion_sessions: Mutex::new(HashMap::new()),
        discovered: Mutex::new(HashMap::new()),
        centurion_cache: Mutex::new(HashMap::new()),
        listeners: Arc::new(Mutex::new(Vec::new())),
    })
}

impl SessionManager {
    pub fn subscribe_hidpp<F>(&self, cb: F)
    where
        F: Fn(&HidppEvent) + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.listeners.lock() {
            guard.push(Box::new(cb));
        }
    }

    pub fn lookup_hidpp(
        &self,
        device_id: &str,
    ) -> Option<(Arc<HidppSession>, u8, FeatureTable, PeripheralInfo)> {
        let matches: Vec<CachedHidppDevice> = {
            let guard = self.discovered.lock().ok()?;
            guard
                .values()
                .filter(|d| {
                    d.info.id == device_id
                        || d.info.legacy_ids.iter().any(|legacy| legacy == device_id)
                })
                .cloned()
                .collect()
        };
        if matches.is_empty() {
            return None;
        }
        let sessions = self.hidpp_sessions.lock().ok()?;
        let resolved: Vec<(Arc<HidppSession>, CachedHidppDevice)> = matches
            .into_iter()
            .filter_map(|entry| {
                let ep_key = entry.info.endpoint_key.as_ref()?;
                let session = sessions.get(ep_key).cloned()?;
                Some((session, entry))
            })
            .collect();
        let best_idx = select_best_hidpp_index(
            resolved
                .iter()
                .map(|(session, entry)| (&entry.info, session.is_alive())),
        )?;
        let (session, entry) = resolved.into_iter().nth(best_idx)?;
        let dev_idx = entry.info.device_index?;
        Some((session, dev_idx, entry.table, entry.info))
    }

    pub fn probe_hidpp_slot(&self, endpoint_key: &str, dev_idx: u8) -> Option<PeripheralInfo> {
        let session = self
            .hidpp_sessions
            .lock()
            .ok()?
            .get(endpoint_key)
            .cloned()?;
        let (info, ready_id) = self.poll_hidpp_slot(&session, dev_idx);
        if let Some(device_id) = ready_id {
            self.emit_device_ready(&device_id);
        }
        info
    }

    fn emit_device_ready(&self, device_id: &str) {
        let event = HidppEvent::DeviceReady {
            device_id: device_id.to_string(),
        };
        if let Ok(guard) = self.listeners.lock() {
            for cb in guard.iter() {
                cb(&event);
            }
        }
    }

    pub fn lookup_hidpp_by_slot(
        &self,
        endpoint_key: &str,
        dev_idx: u8,
    ) -> Option<(Arc<HidppSession>, FeatureTable, PeripheralInfo)> {
        let slot_key = format!("{endpoint_key}|{dev_idx:02x}");
        let entry = {
            let guard = self.discovered.lock().ok()?;
            guard.get(&slot_key).cloned()?
        };
        let session = self
            .hidpp_sessions
            .lock()
            .ok()?
            .get(endpoint_key)
            .cloned()?;
        Some((session, entry.table, entry.info))
    }

    pub fn lookup_centurion(
        &self,
        device_id: &str,
    ) -> Option<(
        Arc<CenturionSession>,
        u8,
        Vec<super::types::FeatureRecord>,
        PeripheralInfo,
    )> {
        let entry = {
            let guard = self.centurion_cache.lock().ok()?;
            guard
                .values()
                .find(|d| d.info.id == device_id)
                .cloned()?
        };
        let ep_key = entry.info.endpoint_key.as_ref()?;
        let session = self
            .centurion_sessions
            .lock()
            .ok()?
            .get(ep_key)
            .cloned()?;
        Some((session, entry.bridge_idx, entry.child_features, entry.info))
    }

    pub fn shutdown(&self) {
        if let Ok(mut map) = self.hidpp_sessions.lock() {
            for (_, session) in map.drain() {
                session.shutdown();
            }
        }
        if let Ok(mut map) = self.centurion_sessions.lock() {
            for (_, session) in map.drain() {
                session.shutdown();
            }
        }
    }

    pub fn cached_peripherals(&self) -> Vec<PeripheralInfo> {
        let mut out = Vec::new();
        if let Ok(guard) = self.discovered.lock() {
            out.extend(guard.values().map(|d| d.info.clone()));
        }
        if let Ok(guard) = self.centurion_cache.lock() {
            out.extend(guard.values().map(|d| d.info.clone()));
        }
        dedupe_peripherals(out)
    }

    pub fn active_hidpp_sessions(&self) -> Vec<Arc<HidppSession>> {
        self.hidpp_sessions
            .lock()
            .map(|guard| guard.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn active_centurion_sessions(&self) -> Vec<Arc<CenturionSession>> {
        self.centurion_sessions
            .lock()
            .map(|guard| guard.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn refresh_sessions(&self, api: &HidApi) {
        self.refresh_hidpp_sessions(api);
        self.refresh_centurion_sessions(api);
    }

    pub fn refresh_hidpp_sessions(&self, api: &HidApi) {
        let hidpp_eps = enumerate_hidpp_endpoints(api);
        let live_hidpp_keys: HashSet<String> = hidpp_eps.iter().map(|e| e.key.clone()).collect();

        if let Ok(mut sessions) = self.hidpp_sessions.lock() {
            let stale: Vec<String> = sessions
                .iter()
                .filter(|(k, s)| !live_hidpp_keys.contains(*k) || !s.is_alive())
                .map(|(k, _)| k.clone())
                .collect();
            for key in stale {
                if let Some(session) = sessions.remove(&key) {
                    session.shutdown();
                }
                if let Ok(mut disc) = self.discovered.lock() {
                    disc.retain(|slot_key, _| !slot_key.starts_with(&format!("{key}|")));
                }
            }

            for ep in hidpp_eps {
                if sessions.contains_key(&ep.key) {
                    continue;
                }
                if let Ok(session) = HidppSession::open(api, ep.clone(), Arc::clone(&self.listeners)) {
                    sessions.insert(ep.key, Arc::new(session));
                }
            }
        }
    }

    pub fn refresh_centurion_sessions(&self, api: &HidApi) {
        let cent_eps = enumerate_centurion_endpoints(api);
        let live_cent_keys: HashSet<String> = cent_eps.iter().map(|e| e.key.clone()).collect();

        if let Ok(mut sessions) = self.centurion_sessions.lock() {
            let stale: Vec<String> = sessions
                .iter()
                .filter(|(k, s)| !live_cent_keys.contains(*k) || !s.is_alive())
                .map(|(k, _)| k.clone())
                .collect();
            for key in stale {
                if let Some(session) = sessions.remove(&key) {
                    session.shutdown();
                }
                if let Ok(mut cache) = self.centurion_cache.lock() {
                    cache.remove(&key);
                }
            }

            for ep in cent_eps {
                if sessions.contains_key(&ep.key) {
                    continue;
                }
                if let Ok(session) = CenturionSession::open(api, ep.clone()) {
                    sessions.insert(ep.key, Arc::new(session));
                }
            }
        }
    }

    /// Быстрое первичное сканирование только HID++ устройств (мышей) для раннего применения биндов.
    pub fn scan_hidpp_fast(&self) {
        if let Ok(api) = HidApi::new() {
            self.refresh_hidpp_sessions(&api);
        }
        for session in self.active_hidpp_sessions() {
            let _ = self.poll_hidpp_endpoint(&session);
        }
    }

    pub fn refresh_and_scan(&self) -> (Vec<DeviceBattery>, Vec<PeripheralInfo>) {
        if let Ok(api) = HidApi::new() {
            self.refresh_sessions(&api);
        }

        let mut peripherals = Vec::new();
        for session in self.active_hidpp_sessions() {
            peripherals.extend(self.poll_hidpp_endpoint(&session));
        }
        for session in self.active_centurion_sessions() {
            if let Some(info) = self.poll_centurion_endpoint(&session) {
                peripherals.push(info);
            }
        }

        let deduped = dedupe_peripherals(peripherals);
        let batteries = deduped
            .iter()
            .filter(|p| p.telemetry.connected)
            .map(peripheral_to_battery)
            .collect();
        (batteries, deduped)
    }

    fn poll_hidpp_endpoint(&self, session: &HidppSession) -> Vec<PeripheralInfo> {
        let ep = &session.info;
        let indices: Vec<u8> = if ep.is_receiver {
            (1..=6).collect()
        } else {
            let mut list = vec![0xff, 0x00];
            list.extend(1..=6);
            list
        };

        let mut out = Vec::new();
        let mut ready_ids = Vec::new();
        for dev_idx in indices {
            let (info, ready_id) = self.poll_hidpp_slot(session, dev_idx);
            if let Some(info) = info {
                out.push(info);
            }
            if let Some(device_id) = ready_id {
                ready_ids.push(device_id);
            }
        }
        for device_id in ready_ids {
            self.emit_device_ready(&device_id);
        }
        out
    }

    fn poll_hidpp_slot(
        &self,
        session: &HidppSession,
        dev_idx: u8,
    ) -> (Option<PeripheralInfo>, Option<String>) {
        let ep = &session.info;
        let slot_key = format!("{}|{dev_idx:02x}", ep.key);
        let cached = self
            .discovered
            .lock()
            .ok()
            .and_then(|g| g.get(&slot_key).cloned());

        if let Some(mut entry) = cached {
            let was_connected = entry.info.telemetry.connected;
            if let Some((pct, charging, status, mv)) =
                read_battery(session, dev_idx, &entry.table)
            {
                if entry.info.unit_id.is_none() {
                    let fw_info = read_device_fw_info(session, dev_idx, &entry.table);
                    if let Some(uid) = fw_info.unit_id {
                        let old_id = entry.info.id.clone();
                        let next_id = format!("logi:uid:{uid}");
                        if old_id != next_id && !entry.info.legacy_ids.contains(&old_id) {
                            entry.info.legacy_ids.push(old_id);
                        }
                        entry.info.id = next_id;
                        entry.info.unit_id = Some(uid);
                        entry.info.model_id = fw_info.model_id.or(entry.info.model_id);
                        entry.info.firmware = fw_info.firmware.or(entry.info.firmware);
                    }
                }
                if entry.info.name == "Logitech" {
                    let (raw_name, raw_kind) = read_device_name(session, dev_idx, &entry.table);
                    if let Some(name) = raw_name {
                        entry.info.name = name;
                    }
                    if let Some(kind) = raw_kind {
                        entry.info.kind = kind;
                    }
                }
                entry.info.telemetry.percent = Some(pct);
                entry.info.telemetry.charging = charging;
                entry.info.telemetry.charging_status = status;
                entry.info.telemetry.voltage_mv = mv;
                entry.info.telemetry.connected = true;
                entry.info.telemetry.wireless_active = true;
                if let Ok(mut g) = self.discovered.lock() {
                    g.insert(slot_key, entry.clone());
                }
                let ready = (!was_connected).then(|| entry.info.id.clone());
                return (Some(entry.info), ready);
            } else {
                entry.info.telemetry.connected = false;
                entry.info.telemetry.charging = false;
                entry.info.telemetry.wireless_active = false;
                if let Ok(mut g) = self.discovered.lock() {
                    g.insert(slot_key, entry.clone());
                }
                // Сохраняем capabilities и legacy_ids даже когда беспроводная мышь спит.
                return (Some(entry.info), None);
            }
        }

        let Ok((major, minor)) = ping(session, dev_idx) else {
            return (None, None);
        };
        let Ok(table) = enumerate_features(session, dev_idx) else {
            return (None, None);
        };
        let battery = read_battery(session, dev_idx, &table).or_else(|| {
            thread::sleep(Duration::from_millis(30));
            read_battery(session, dev_idx, &table)
        });
        let Some((pct, charging, status, mv)) = battery else {
            return (None, None);
        };
        let (raw_name, raw_kind) = read_device_name(session, dev_idx, &table);
        let mut fw_info = read_device_fw_info(session, dev_idx, &table);
        if fw_info.unit_id.is_none() {
            thread::sleep(Duration::from_millis(30));
            fw_info = read_device_fw_info(session, dev_idx, &table);
        }

        let fallback_name = if ep.is_receiver {
            "Logitech".to_string()
        } else if ep.product.is_empty() {
            "Logitech".to_string()
        } else {
            ep.product.clone()
        };
        let name = raw_name.unwrap_or(fallback_name);
        let kind = raw_kind.unwrap_or_else(|| PeripheralKind::from_str_kind(kind_from_name(&name)));

        let mut capabilities = derive_capabilities(kind, &table);
        enrich_capabilities(session, dev_idx, &table, &mut capabilities);

        let legacy_id = format!("logi:{:04x}:{}:{:02x}", ep.pid, ep.iface, dev_idx);
        let id = match &fw_info.unit_id {
            Some(uid) => format!("logi:uid:{uid}"),
            None => legacy_id.clone(),
        };
        let legacy_ids = if id != legacy_id {
            vec![legacy_id]
        } else {
            Vec::new()
        };

        let info = PeripheralInfo {
            id: id.clone(),
            legacy_ids,
            name,
            vendor_id: Some(LOGITECH_VID),
            product_id: Some(ep.pid),
            model_id: fw_info.model_id,
            unit_id: fw_info.unit_id,
            firmware: fw_info.firmware,
            kind,
            transport: ep.transport,
            device_index: Some(dev_idx),
            endpoint_key: Some(ep.key.clone()),
            protocol_version: Some(format!("{major}.{minor}")),
            features: table.records().to_vec(),
            capabilities,
            telemetry: PeripheralTelemetry {
                percent: Some(pct),
                charging,
                charging_status: status,
                voltage_mv: mv,
                connected: true,
                wireless_active: true,
                left_percent: None,
                right_percent: None,
                case_percent: None,
            },
        };

        let cached_entry = CachedHidppDevice {
            info: info.clone(),
            table,
        };
        if let Ok(mut g) = self.discovered.lock() {
            g.insert(slot_key, cached_entry);
        }
        (Some(info), Some(id))
    }

    fn poll_centurion_endpoint(&self, session: &CenturionSession) -> Option<PeripheralInfo> {
        let ep = &session.info;
        let cached = self
            .centurion_cache
            .lock()
            .ok()
            .and_then(|g| g.get(&ep.key).cloned());

        let mut entry = if let Some(cached) = cached {
            cached
        } else {
            let (dongle_features, bridge_opt) = centurion::discover_dongle_features(session)
                .unwrap_or_else(|_| (Vec::new(), Some(0x03)));
            let bridge_idx = bridge_opt.unwrap_or(0x03);
            let child_features =
                centurion::discover_child_features(session, bridge_idx).unwrap_or_default();
            let battery_idx = child_features
                .iter()
                .find(|f| f.id == centurion::CENT_BATTERY_STATUS)
                .map(|f| f.index)
                .unwrap_or(0x04);

            let mut features = Vec::new();
            features.extend(dongle_features);
            features.extend(child_features.clone());

            let name = if ep.product.is_empty() {
                "PRO X 2 LIGHTSPEED".to_string()
            } else {
                ep.product.clone()
            };

            let mut capabilities = DeviceCapabilities {
                battery: true,
                ..DeviceCapabilities::default()
            };
            apply_centurion_capabilities(&mut capabilities, &child_features);

            let info = PeripheralInfo {
                id: format!("centurion:{:04x}", ep.pid),
                legacy_ids: Vec::new(),
                name,
                vendor_id: Some(LOGITECH_VID),
                product_id: Some(ep.pid),
                model_id: None,
                unit_id: None,
                firmware: None,
                kind: PeripheralKind::Headset,
                transport: TransportKind::Centurion,
                device_index: None,
                endpoint_key: Some(ep.key.clone()),
                protocol_version: Some("Centurion".into()),
                features,
                capabilities,
                telemetry: PeripheralTelemetry {
                    connected: true,
                    ..PeripheralTelemetry::default()
                },
            };

            CachedCenturionDevice {
                info,
                bridge_idx,
                battery_idx,
                child_features,
            }
        };

        match centurion::read_battery(session, entry.bridge_idx, entry.battery_idx) {
            Some((_, _, false)) => return None,
            Some((percent, charging, true)) => {
                entry.info.telemetry.percent = Some(percent);
                entry.info.telemetry.charging = charging;
                entry.info.telemetry.connected = true;
                entry.info.telemetry.wireless_active = true;
                if entry.child_features.is_empty() {
                    if let Ok(cf) = centurion::discover_child_features(session, entry.bridge_idx) {
                        if !cf.is_empty() {
                            if let Some(bat) = cf.iter().find(|f| f.id == centurion::CENT_BATTERY_STATUS) {
                                entry.battery_idx = bat.index;
                            }
                            apply_centurion_capabilities(&mut entry.info.capabilities, &cf);
                            entry.info.features.extend(cf.clone());
                            entry.child_features = cf;
                        }
                    }
                }
            }
            None => {
                entry.info.telemetry.percent = None;
                entry.info.telemetry.charging = false;
                entry.info.telemetry.connected = true;
                entry.info.telemetry.wireless_active = false;
            }
        }

        if let Ok(mut g) = self.centurion_cache.lock() {
            g.insert(ep.key.clone(), entry.clone());
        }
        Some(entry.info)
    }
}

fn apply_centurion_capabilities(
    caps: &mut DeviceCapabilities,
    child_features: &[super::types::FeatureRecord],
) {
    let has_eq = child_features
        .iter()
        .any(|f| f.id == centurion::CENT_HEADSET_ONBOARD_EQ || f.id == centurion::CENT_AUDIO_EQ);
    let has_sidetone = child_features
        .iter()
        .any(|f| f.id == centurion::CENT_HEADSET_SIDETONE || f.id == centurion::CENT_SIDETONE);
    let has_auto_sleep = child_features
        .iter()
        .any(|f| f.id == centurion::CENT_AUTO_SLEEP_V2 || f.id == centurion::CENT_AUTO_SLEEP);
    let has_mic_mute = child_features
        .iter()
        .any(|f| f.id == centurion::CENT_SIDETONE || f.id == centurion::CENT_MIC_MUTE);

    caps.headset_eq = has_eq.then_some(super::types::EqCapability {
        bands: 5,
        min_db: -12,
        max_db: 12,
    });
    caps.sidetone = has_sidetone;
    caps.auto_sleep = has_auto_sleep;
    caps.mic_mute_status = has_mic_mute;
}

pub fn enumerate_hidpp_endpoints(api: &HidApi) -> Vec<HidppEndpointInfo> {
    struct Partial {
        key: String,
        pid: u16,
        iface: i32,
        product: String,
        short: Option<CString>,
        long: Option<CString>,
        very_long: Option<CString>,
    }

    let mut groups: Vec<Partial> = Vec::new();
    for info in api.device_list().filter(|d| d.vendor_id() == LOGITECH_VID) {
        if info.usage_page() < 0xff00 || info.usage_page() == CENTURION_USAGE_PAGE {
            continue;
        }
        let pid = info.product_id();
        let iface = info.interface_number();
        let product = info.product_string().unwrap_or_default().trim().to_string();
        let path = info.path().to_owned();
        let path_str = path.to_string_lossy();
        let key = endpoint_group_key(LOGITECH_VID, pid, iface, &path_str);

        let slot = match groups.iter().position(|g| g.key == key) {
            Some(i) => i,
            None => {
                groups.push(Partial {
                    key,
                    pid,
                    iface,
                    product,
                    short: None,
                    long: None,
                    very_long: None,
                });
                groups.len() - 1
            }
        };

        match info.usage() & 0xff {
            0x01 => groups[slot].short = Some(path),
            0x02 => groups[slot].long = Some(path),
            0x04 => groups[slot].very_long = Some(path),
            _ => {}
        }
    }

    groups
        .into_iter()
        .filter_map(|g| {
            let long = g.long?;
            let is_receiver = RECEIVER_PIDS.contains(&g.pid)
                || g.product.to_ascii_lowercase().contains("receiver");
            let transport = classify_hidpp_transport(g.pid, &g.key, is_receiver);
            Some(HidppEndpointInfo {
                key: g.key,
                pid: g.pid,
                iface: g.iface,
                product: g.product,
                is_receiver,
                transport,
                short: g.short,
                long,
                very_long: g.very_long,
            })
        })
        .collect()
}

pub fn enumerate_centurion_endpoints(api: &HidApi) -> Vec<CenturionEndpointInfo> {
    let mut groups: Vec<CenturionEndpointInfo> = Vec::new();
    for info in api.device_list().filter(|d| d.vendor_id() == LOGITECH_VID) {
        if info.usage_page() != CENTURION_USAGE_PAGE {
            continue;
        }
        let pid = info.product_id();
        if !CENTURION_PIDS.contains(&pid) && !looks_like_centurion_product(info.product_string()) {
            continue;
        }
        let iface = info.interface_number();
        let path = info.path().to_owned();
        let path_str = path.to_string_lossy();
        let key = endpoint_group_key(LOGITECH_VID, pid, iface, &path_str);
        let product = info
            .product_string()
            .unwrap_or("PRO X 2 LIGHTSPEED")
            .trim()
            .to_string();

        if let Some(existing) = groups.iter_mut().find(|g| g.key == key) {
            existing.candidates.push((info.usage(), path));
        } else {
            groups.push(CenturionEndpointInfo {
                key,
                pid,
                product,
                candidates: vec![(info.usage(), path)],
            });
        }
    }
    for group in &mut groups {
        group.candidates.sort_by_key(|(usage, _)| *usage);
    }
    groups
}

fn classify_hidpp_transport(pid: u16, key: &str, is_receiver: bool) -> TransportKind {
    if BOLT_PIDS.contains(&pid) {
        TransportKind::HidppBolt
    } else if LIGHTSPEED_PIDS.contains(&pid) {
        TransportKind::HidppLightspeed
    } else if is_receiver {
        TransportKind::HidppUnifying
    } else if key.contains("00001812") || key.contains("bthle") {
        TransportKind::HidppBle
    } else {
        TransportKind::HidppUsb
    }
}

pub fn peripheral_to_battery(info: &PeripheralInfo) -> DeviceBattery {
    DeviceBattery {
        id: info.id.clone(),
        name: info.name.clone(),
        kind: info.kind.as_str().to_string(),
        percent: info.telemetry.percent,
        charging: info.telemetry.charging,
        source: info.transport.source_label().to_string(),
        connected: info.telemetry.connected,
        left_percent: info.telemetry.left_percent,
        right_percent: info.telemetry.right_percent,
        case_percent: info.telemetry.case_percent,
    }
}

fn select_best_hidpp_index<'a>(
    candidates: impl Iterator<Item = (&'a PeripheralInfo, bool)>,
) -> Option<usize> {
    candidates
        .enumerate()
        .min_by_key(|(_, (info, alive))| (!*alive, !info.telemetry.connected, info.transport.priority()))
        .map(|(idx, _)| idx)
}

pub fn dedupe_peripherals(items: Vec<PeripheralInfo>) -> Vec<PeripheralInfo> {
    let mut by_key: HashMap<String, PeripheralInfo> = HashMap::new();
    for mut item in items {
        let key = item.id.clone();
        match by_key.get_mut(&key) {
            Some(existing) => {
                let item_better = (item.telemetry.connected && !existing.telemetry.connected)
                    || (item.telemetry.connected == existing.telemetry.connected
                        && item.transport.priority() < existing.transport.priority());
                if item_better {
                    let mut merged_legacy = existing.legacy_ids.clone();
                    merged_legacy.extend(item.legacy_ids.drain(..));
                    merged_legacy.sort();
                    merged_legacy.dedup();
                    item.legacy_ids = merged_legacy;
                    *existing = item;
                } else {
                    existing.legacy_ids.extend(item.legacy_ids);
                    existing.legacy_ids.sort();
                    existing.legacy_ids.dedup();
                }
            }
            None => {
                by_key.insert(key, item);
            }
        }
    }
    let mut out: Vec<PeripheralInfo> = by_key.into_values().collect();
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_windows_hid_collections_on_same_device() {
        let p1 = r"\\?\HID#VID_046D&PID_C548&MI_02&Col01#8&12345&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let p2 = r"\\?\HID#VID_046D&PID_C548&MI_02&Col02#8&12345&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let p_other = r"\\?\HID#VID_046D&PID_C548&MI_02&Col01#9&99999&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";

        let k1 = endpoint_group_key(0x046d, 0xc548, 2, p1);
        let k2 = endpoint_group_key(0x046d, 0xc548, 2, p2);
        let k3 = endpoint_group_key(0x046d, 0xc548, 2, p_other);

        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
    }

    #[test]
    fn dedupes_same_unit_id_preferring_bolt_over_ble() {
        let base = PeripheralInfo {
            id: "logi:uid:aabbccdd".into(),
            legacy_ids: vec!["logi:b042:0:00".into()],
            name: "MX Master 4".into(),
            vendor_id: Some(0x046d),
            product_id: Some(0xb042),
            model_id: None,
            unit_id: Some("aabbccdd".into()),
            firmware: None,
            kind: PeripheralKind::Mouse,
            transport: TransportKind::HidppBle,
            device_index: Some(0),
            endpoint_key: None,
            protocol_version: Some("4.5".into()),
            features: Vec::new(),
            capabilities: DeviceCapabilities::default(),
            telemetry: PeripheralTelemetry {
                percent: Some(75),
                connected: true,
                ..PeripheralTelemetry::default()
            },
        };
        let bolt = PeripheralInfo {
            legacy_ids: vec!["logi:c548:2:01".into()],
            product_id: Some(0xc548),
            transport: TransportKind::HidppBolt,
            device_index: Some(1),
            ..base.clone()
        };

        let deduped = dedupe_peripherals(vec![base, bolt]);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].transport, TransportKind::HidppBolt);
        assert_eq!(
            deduped[0].legacy_ids,
            vec!["logi:b042:0:00".to_string(), "logi:c548:2:01".to_string()]
        );
    }

    #[test]
    fn select_best_hidpp_prefers_alive_and_connected_over_disconnected_or_dead() {
        let disconnected_bolt = PeripheralInfo {
            id: "logi:uid:aabbccdd".into(),
            legacy_ids: vec![],
            name: "MX Master 4".into(),
            vendor_id: Some(0x046d),
            product_id: Some(0xc548),
            model_id: None,
            unit_id: Some("aabbccdd".into()),
            firmware: None,
            kind: PeripheralKind::Mouse,
            transport: TransportKind::HidppBolt,
            device_index: Some(1),
            endpoint_key: Some("bolt".into()),
            protocol_version: None,
            features: Vec::new(),
            capabilities: DeviceCapabilities::default(),
            telemetry: PeripheralTelemetry {
                connected: false,
                ..PeripheralTelemetry::default()
            },
        };
        let connected_ble = PeripheralInfo {
            product_id: Some(0xb042),
            transport: TransportKind::HidppBle,
            device_index: Some(0),
            endpoint_key: Some("ble".into()),
            telemetry: PeripheralTelemetry {
                connected: true,
                ..PeripheralTelemetry::default()
            },
            ..disconnected_bolt.clone()
        };
        let dead_bolt = PeripheralInfo {
            telemetry: PeripheralTelemetry {
                connected: true,
                ..PeripheralTelemetry::default()
            },
            ..disconnected_bolt.clone()
        };

        let idx = select_best_hidpp_index(
            [
                (&disconnected_bolt, true),
                (&dead_bolt, false),
                (&connected_ble, true),
            ]
            .into_iter(),
        );
        assert_eq!(idx, Some(2));
    }
}
