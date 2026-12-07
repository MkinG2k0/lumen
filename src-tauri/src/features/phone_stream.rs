use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::state::guard;
use crate::features::phone::{
    app_root, managed_scrcpy_dir, query_devices, resolve_tools, run_hidden, stop_mirror,
    terminate_pid,
};
use crate::shell::off_ui;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PACKET_FLAG_CONFIG: u64 = 1u64 << 63;
const PACKET_FLAG_KEY_FRAME: u64 = 1u64 << 62;
const PTS_MASK: u64 = (1u64 << 62) - 1;
const V4_PACKET_FLAG_CONFIG: u64 = 1u64 << 62;
const V4_PACKET_FLAG_KEY_FRAME: u64 = 1u64 << 61;
const V4_PTS_MASK: u64 = (1u64 << 61) - 1;

const MSG_INJECT_KEYCODE: u8 = 0;
const MSG_INJECT_TEXT: u8 = 1;
const MSG_INJECT_TOUCH_EVENT: u8 = 2;
const MSG_INJECT_SCROLL_EVENT: u8 = 3;
const MSG_BACK_OR_SCREEN_ON: u8 = 4;
const MSG_SET_CLIPBOARD: u8 = 9;
const MSG_SET_DISPLAY_POWER: u8 = 10;
const MSG_ROTATE_DEVICE: u8 = 11;

const KEY_ACTION_DOWN: u8 = 0;
const KEY_ACTION_UP: u8 = 1;

const KEYCODE_HOME: u32 = 3;
const KEYCODE_BACK: u32 = 4;
const KEYCODE_VOLUME_UP: u32 = 24;
const KEYCODE_VOLUME_DOWN: u32 = 25;
const KEYCODE_POWER: u32 = 26;
const KEYCODE_APP_SWITCH: u32 = 187;

const PRESSURE_DOWN: u16 = 0xffff;
const PRESSURE_UP: u16 = 0x0000;

struct ActiveStream {
    gen: u64,
    serial: String,
    adb: PathBuf,
    port: u16,
    child_pid: u32,
    scrcpy_major: u32,
    video_sock: TcpStream,
    control_sock: Arc<Mutex<TcpStream>>,
    clipboard_seq: u64,
}

#[derive(Default)]
struct StreamRuntime {
    gen: u64,
    active: Option<ActiveStream>,
}

#[derive(Default)]
pub struct PhoneStreamState {
    inner: Mutex<StreamRuntime>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStreamOptions {
    pub serial: Option<String>,
    pub turn_screen_off: bool,
    pub max_size: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStreamMeta {
    pub serial: String,
    pub device_name: String,
    pub width: u32,
    pub height: u32,
    pub scrcpy_version: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhoneStreamEnded {
    reason: Option<String>,
}

pub fn parse_scrcpy_version(output: &str) -> Option<String> {
    let first_line = output.lines().find(|l| !l.trim().is_empty())?.trim();
    let rest = first_line.strip_prefix("scrcpy ")?;
    let ver = rest.split_whitespace().next()?.trim();
    if ver.is_empty() || !ver.chars().next()?.is_ascii_digit() {
        return None;
    }
    Some(ver.to_string())
}

fn version_major(ver: &str) -> u32 {
    ver.split('.')
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .unwrap_or(3)
}

fn find_scrcpy_server(root: &Path, scrcpy_exe: &Path) -> Option<PathBuf> {
    if let Ok(canon) = std::fs::canonicalize(scrcpy_exe) {
        if let Some(dir) = canon.parent() {
            let candidate = dir.join("scrcpy-server");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(dir) = scrcpy_exe.parent() {
        let candidate = dir.join("scrcpy-server");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let managed = managed_scrcpy_dir(root).join("scrcpy-server");
    if managed.is_file() {
        return Some(managed);
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let scoop = PathBuf::from(profile)
            .join("scoop")
            .join("apps")
            .join("scrcpy")
            .join("current")
            .join("scrcpy-server");
        if scoop.is_file() {
            return Some(scoop);
        }
    }
    None
}

fn random_scid() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    let val = (hasher.finish() as u32) & 0x7fff_ffff;
    format!("{val:08x}")
}

fn pick_free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| format!("Не удалось выделить локальный порт: {err}"))?;
    let port = listener
        .local_addr()
        .map_err(|err| format!("Не удалось определить локальный порт: {err}"))?
        .port();
    Ok(port)
}

fn float_to_i16fp(value: f32) -> i16 {
    let normalized = (value / 16.0).clamp(-1.0, 1.0);
    let scaled = (normalized * 32768.0).round();
    scaled.clamp(-32768.0, 32767.0) as i16
}

pub fn encode_key_msg(action: u8, keycode: u32, repeat: u32, metastate: u32) -> [u8; 14] {
    let mut buf = [0u8; 14];
    buf[0] = MSG_INJECT_KEYCODE;
    buf[1] = action;
    buf[2..6].copy_from_slice(&keycode.to_be_bytes());
    buf[6..10].copy_from_slice(&repeat.to_be_bytes());
    buf[10..14].copy_from_slice(&metastate.to_be_bytes());
    buf
}

pub fn encode_text_msg(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut buf = Vec::with_capacity(5 + bytes.len());
    buf.push(MSG_INJECT_TEXT);
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
    buf
}

pub fn encode_touch_msg(
    action: u8,
    pointer_id: i64,
    x: i32,
    y: i32,
    width: u16,
    height: u16,
    buttons: u32,
) -> [u8; 32] {
    let mut buf = [0u8; 32];
    let pressure = if action == 1 || action == 3 {
        PRESSURE_UP
    } else {
        PRESSURE_DOWN
    };
    buf[0] = MSG_INJECT_TOUCH_EVENT;
    buf[1] = action;
    buf[2..10].copy_from_slice(&pointer_id.to_be_bytes());
    buf[10..14].copy_from_slice(&x.to_be_bytes());
    buf[14..18].copy_from_slice(&y.to_be_bytes());
    buf[18..20].copy_from_slice(&width.to_be_bytes());
    buf[20..22].copy_from_slice(&height.to_be_bytes());
    buf[22..24].copy_from_slice(&pressure.to_be_bytes());
    buf[24..28].copy_from_slice(&buttons.to_be_bytes());
    buf[28..32].copy_from_slice(&buttons.to_be_bytes());
    buf
}

pub fn encode_scroll_msg(
    x: i32,
    y: i32,
    width: u16,
    height: u16,
    hscroll: f32,
    vscroll: f32,
    buttons: u32,
) -> [u8; 21] {
    let mut buf = [0u8; 21];
    buf[0] = MSG_INJECT_SCROLL_EVENT;
    buf[1..5].copy_from_slice(&x.to_be_bytes());
    buf[5..9].copy_from_slice(&y.to_be_bytes());
    buf[9..11].copy_from_slice(&width.to_be_bytes());
    buf[11..13].copy_from_slice(&height.to_be_bytes());
    buf[13..15].copy_from_slice(&float_to_i16fp(hscroll).to_be_bytes());
    buf[15..17].copy_from_slice(&float_to_i16fp(vscroll).to_be_bytes());
    buf[17..21].copy_from_slice(&buttons.to_be_bytes());
    buf
}

pub fn encode_back_or_screen_on(action: u8) -> [u8; 2] {
    [MSG_BACK_OR_SCREEN_ON, action]
}

pub fn encode_set_clipboard_msg(sequence: u64, paste: bool, text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut buf = Vec::with_capacity(14 + bytes.len());
    buf.push(MSG_SET_CLIPBOARD);
    buf.extend_from_slice(&sequence.to_be_bytes());
    buf.push(u8::from(paste));
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
    buf
}

pub fn encode_display_power_msg(on: bool, scrcpy_major: u32) -> [u8; 2] {
    let value = if !on {
        0
    } else if scrcpy_major >= 3 {
        1
    } else {
        2
    };
    [MSG_SET_DISPLAY_POWER, value]
}

pub fn encode_rotate_msg() -> [u8; 1] {
    [MSG_ROTATE_DEVICE]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VideoHeaderKind {
    Session {
        width: u32,
        height: u32,
    },
    Media {
        is_config: bool,
        is_keyframe: bool,
        pts_us: u64,
        size: usize,
    },
}

fn parse_initial_video_meta(
    reader: &mut impl Read,
    scrcpy_major: u32,
) -> std::io::Result<(u32, u32, bool)> {
    let mut meta = [0u8; 12];
    reader.read_exact(&mut meta)?;
    // В scrcpy 4+ после 4-байтового codec_id идёт 12-байтовый session-пакет (flags 0x80.., w, h)
    if scrcpy_major >= 4 || (meta[4] & 0x80) != 0 {
        let mut tail = [0u8; 4];
        reader.read_exact(&mut tail)?;
        let width = u32::from_be_bytes([meta[8], meta[9], meta[10], meta[11]]);
        let height = u32::from_be_bytes(tail);
        Ok((width, height, true))
    } else {
        let width = u32::from_be_bytes([meta[4], meta[5], meta[6], meta[7]]);
        let height = u32::from_be_bytes([meta[8], meta[9], meta[10], meta[11]]);
        Ok((width, height, false))
    }
}

fn parse_video_packet_header(hdr: [u8; 12], v4_framing: bool) -> VideoHeaderKind {
    if v4_framing && (hdr[0] & 0x80) != 0 {
        let width = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
        let height = u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);
        return VideoHeaderKind::Session { width, height };
    }
    let pts_and_flags = u64::from_be_bytes([
        hdr[0], hdr[1], hdr[2], hdr[3], hdr[4], hdr[5], hdr[6], hdr[7],
    ]);
    let size = u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
    if v4_framing {
        VideoHeaderKind::Media {
            is_config: (pts_and_flags & V4_PACKET_FLAG_CONFIG) != 0,
            is_keyframe: (pts_and_flags & V4_PACKET_FLAG_KEY_FRAME) != 0,
            pts_us: pts_and_flags & V4_PTS_MASK,
            size,
        }
    } else {
        VideoHeaderKind::Media {
            is_config: (pts_and_flags & PACKET_FLAG_CONFIG) != 0,
            is_keyframe: (pts_and_flags & PACKET_FLAG_KEY_FRAME) != 0,
            pts_us: pts_and_flags & PTS_MASK,
            size,
        }
    }
}

pub fn pack_video_packet(
    is_config: bool,
    is_keyframe: bool,
    pts_us: u64,
    width: u32,
    height: u32,
    payload: &[u8],
) -> Vec<u8> {
    let mut flags = 0u8;
    if is_config {
        flags |= 1;
    }
    if is_keyframe {
        flags |= 2;
    }
    let mut out = Vec::with_capacity(17 + payload.len());
    out.push(flags);
    out.extend_from_slice(&pts_us.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn cleanup_active(active: ActiveStream) {
    let _ = active.video_sock.shutdown(Shutdown::Both);
    if let Ok(ctrl) = active.control_sock.lock() {
        let _ = ctrl.shutdown(Shutdown::Both);
    }
    terminate_pid(active.child_pid);
    let port_spec = format!("tcp:{}", active.port);
    let _ = run_hidden(
        &active.adb,
        &["-s", &active.serial, "forward", "--remove", &port_spec],
    );
}

pub fn shutdown(app: &AppHandle) {
    let Some(state) = app.try_state::<PhoneStreamState>() else {
        return;
    };
    let taken = {
        let mut rt = guard(&state.inner);
        rt.gen = rt.gen.wrapping_add(1);
        rt.active.take()
    };
    if let Some(active) = taken {
        cleanup_active(active);
    }
}

fn send_control(app: &AppHandle, bytes: &[u8]) -> Result<(), String> {
    let sock = {
        let state = app
            .try_state::<PhoneStreamState>()
            .ok_or_else(|| "Поток экрана не активен".to_string())?;
        let rt = guard(&state.inner);
        rt.active
            .as_ref()
            .map(|a| a.control_sock.clone())
            .ok_or_else(|| "Экран телефона не запущен".to_string())?
    };
    let mut stream = sock.lock().map_err(|_| "Канал управления занят".to_string())?;
    stream
        .write_all(bytes)
        .map_err(|err| format!("Ошибка отправки команды на телефон: {err}"))
}

fn connect_scrcpy_sockets(port: u16) -> Result<(TcpStream, TcpStream), String> {
    let addr = format!("127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(7);

    while Instant::now() < deadline {
        if let Ok(mut video) = TcpStream::connect(&addr) {
            let _ = video.set_read_timeout(Some(Duration::from_millis(600)));
            let mut dummy = [0u8; 1];
            match video.read_exact(&mut dummy) {
                Ok(()) => {
                    let _ = video.set_read_timeout(None);
                    let _ = video.set_nodelay(true);
                    let control = TcpStream::connect(&addr)
                        .map_err(|err| format!("Не удалось открыть канал управления: {err}"))?;
                    let _ = control.set_nodelay(true);
                    return Ok((video, control));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(120));
                }
            }
        } else {
            thread::sleep(Duration::from_millis(120));
        }
    }

    Err("Таймаут подключения к scrcpy-server на телефоне. Проверь экран телефона и соединение."
        .into())
}

#[tauri::command]
pub async fn phone_stream_start(
    app: AppHandle,
    options: PhoneStreamOptions,
    on_packet: Channel<Response>,
) -> Result<PhoneStreamMeta, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let scrcpy_exe = tools.scrcpy.ok_or_else(|| {
            "scrcpy не найден. Нажми «Скачать scrcpy» в карточке телефона.".to_string()
        })?;
        let adb = tools.adb.ok_or_else(|| {
            "adb.exe не найден. Нажми «Скачать scrcpy» в карточке телефона.".to_string()
        })?;
        let server_jar = find_scrcpy_server(&root, &scrcpy_exe).ok_or_else(|| {
            "Рядом с scrcpy.exe не найден файл scrcpy-server. Переустанови scrcpy кнопкой выше."
                .to_string()
        })?;

        let ver_out = run_hidden(&scrcpy_exe, &["--version"])?;
        let ver_text = String::from_utf8_lossy(&ver_out.stdout);
        let scrcpy_version = parse_scrcpy_version(&ver_text).unwrap_or_else(|| "3.1".to_string());
        let scrcpy_major = version_major(&scrcpy_version);

        let devices = query_devices(Some(&adb));
        let selected = match options.serial.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(wanted) => devices.iter().find(|d| d.serial == wanted),
            None => devices.iter().find(|d| d.state == "device"),
        };
        let serial = match selected {
            Some(dev) if dev.state == "device" => dev.serial.clone(),
            Some(dev) if dev.state == "unauthorized" => {
                return Err("Подтверди отладку по USB на экране телефона".into());
            }
            Some(dev) => return Err(format!("Телефон не готов (статус: {})", dev.state)),
            None if devices.iter().any(|d| d.state == "unauthorized") => {
                return Err("Подтверди отладку по USB на экране телефона".into());
            }
            None => {
                return Err(
                    "Телефон не найден. Подключи Android по QR-коду (Wi-Fi) или по USB.".into(),
                );
            }
        };

        // Останавливаем и внешнее окно, и прошлый встроенный стрим
        stop_mirror(&app);
        shutdown(&app);

        let server_str = server_jar.to_string_lossy().into_owned();
        let push_out = run_hidden(
            &adb,
            &["-s", &serial, "push", &server_str, "/data/local/tmp/scrcpy-server.jar"],
        )?;
        if !push_out.status.success() {
            let msg = String::from_utf8_lossy(&push_out.stderr).trim().to_string();
            return Err(if msg.is_empty() {
                "Не удалось загрузить scrcpy-server на телефон".into()
            } else {
                msg
            });
        }

        let port = pick_free_port()?;
        let scid = random_scid();
        let local_spec = format!("tcp:{port}");
        let remote_spec = format!("localabstract:scrcpy_{scid}");
        let fwd_out = run_hidden(&adb, &["-s", &serial, "forward", &local_spec, &remote_spec])?;
        if !fwd_out.status.success() {
            return Err("Не удалось пробросить порт adb forward".into());
        }

        let max_size = options.max_size.unwrap_or(1080).clamp(480, 1920);
        let server_cmd = format!(
            "CLASSPATH=/data/local/tmp/scrcpy-server.jar app_process / com.genymobile.scrcpy.Server {scrcpy_version} scid={scid} log_level=info video=true audio=false control=true video_codec=h264 max_size={max_size} max_fps=60 video_bit_rate=4000000 tunnel_forward=true send_device_meta=true send_codec_meta=true send_frame_meta=true send_dummy_byte=true cleanup=true"
        );

        let mut cmd = Command::new(&adb);
        cmd.args(["-s", &serial, "shell", &server_cmd])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let _ = run_hidden(&adb, &["-s", &serial, "forward", "--remove", &local_spec]);
                return Err(format!("Не удалось запустить scrcpy-server: {err}"));
            }
        };
        let child_pid = child.id();

        let (mut video_sock, control_sock) = match connect_scrcpy_sockets(port) {
            Ok(pair) => pair,
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = run_hidden(&adb, &["-s", &serial, "forward", "--remove", &local_spec]);
                return Err(err);
            }
        };

        // Читаем device_meta (64 байта) и заголовок видеопотока (12 байт в scrcpy 2/3 или 16 байт в scrcpy 4/5)
        let mut device_meta = [0u8; 64];
        let header_res = video_sock
            .read_exact(&mut device_meta)
            .and_then(|()| parse_initial_video_meta(&mut video_sock, scrcpy_major));
        let (width, height, v4_framing) = match header_res {
            Ok(parsed) => parsed,
            Err(err) => {
                let _ = video_sock.shutdown(Shutdown::Both);
                let _ = control_sock.shutdown(Shutdown::Both);
                let _ = child.kill();
                let _ = child.wait();
                let _ = run_hidden(&adb, &["-s", &serial, "forward", "--remove", &local_spec]);
                return Err(format!("Не удалось прочитать заголовок видеопотока: {err}"));
            }
        };

        let name_end = device_meta
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(device_meta.len());
        let device_name = String::from_utf8_lossy(&device_meta[..name_end])
            .trim()
            .to_string();

        let video_clone = video_sock
            .try_clone()
            .map_err(|err| format!("Не удалось клонировать видеосокет: {err}"))?;
        let ctrl_read_clone = control_sock
            .try_clone()
            .map_err(|err| format!("Не удалось клонировать сокет управления: {err}"))?;
        let control_arc = Arc::new(Mutex::new(control_sock));

        if options.turn_screen_off {
            if let Ok(mut ctrl) = control_arc.lock() {
                let _ = ctrl.write_all(&encode_display_power_msg(false, scrcpy_major));
            }
        }

        let my_gen = {
            let state = app
                .try_state::<PhoneStreamState>()
                .ok_or_else(|| "PhoneStreamState не инициализирован".to_string())?;
            let mut rt = guard(&state.inner);
            rt.gen = rt.gen.wrapping_add(1);
            let g = rt.gen;
            rt.active = Some(ActiveStream {
                gen: g,
                serial: serial.clone(),
                adb: adb.clone(),
                port,
                child_pid,
                scrcpy_major,
                video_sock: video_clone,
                control_sock: control_arc.clone(),
                clipboard_seq: 1,
            });
            g
        };

        // Поток дренирования входящих сообщений контрольного сокета (clipboard/ack от телефона)
        thread::Builder::new()
            .name("lumen-phone-ctrl-drain".into())
            .spawn(move || {
                let mut reader = ctrl_read_clone;
                let mut scratch = [0u8; 4096];
                while let Ok(n) = reader.read(&mut scratch) {
                    if n == 0 {
                        break;
                    }
                }
            })
            .ok();

        // Поток чтения H.264 пакетов и пересылки в WebView2 через бинарный Channel
        let stream_app = app.clone();
        thread::Builder::new()
            .name("lumen-phone-video".into())
            .spawn(move || {
                let mut hdr = [0u8; 12];
                let mut payload = Vec::new();
                let mut reason: Option<String> = None;
                let mut cur_width = width;
                let mut cur_height = height;

                loop {
                    if let Err(err) = video_sock.read_exact(&mut hdr) {
                        reason = Some(format!("Соединение прервано: {err}"));
                        break;
                    }
                    let (is_config, is_keyframe, pts_us, size) =
                        match parse_video_packet_header(hdr, v4_framing) {
                            VideoHeaderKind::Session { width: w, height: h } => {
                                if w > 0 && h > 0 {
                                    cur_width = w;
                                    cur_height = h;
                                }
                                continue;
                            }
                            VideoHeaderKind::Media {
                                is_config,
                                is_keyframe,
                                pts_us,
                                size,
                            } => (is_config, is_keyframe, pts_us, size),
                        };
                    if size == 0 || size > 32 * 1024 * 1024 {
                        debug::note(
                            "warn",
                            format!(
                                "phone stream: некорректный размер видеопакета size={size} hdr={hdr:02x?} v4={v4_framing}"
                            ),
                        );
                        reason = Some("Некорректный размер видеопакета".into());
                        break;
                    }
                    payload.resize(size, 0);
                    if let Err(err) = video_sock.read_exact(&mut payload) {
                        reason = Some(format!("Обрыв видеопотока: {err}"));
                        break;
                    }

                    let packed = pack_video_packet(
                        is_config,
                        is_keyframe,
                        pts_us,
                        cur_width,
                        cur_height,
                        &payload,
                    );
                    if on_packet.send(Response::new(packed)).is_err() {
                        break;
                    }
                }

                let _ = child.kill();
                let _ = child.wait();

                let was_active = if let Some(state) = stream_app.try_state::<PhoneStreamState>() {
                    let mut rt = guard(&state.inner);
                    if rt.active.as_ref().is_some_and(|a| a.gen == my_gen) {
                        let taken = rt.active.take();
                        drop(rt);
                        if let Some(a) = taken {
                            cleanup_active(a);
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };

                if was_active {
                    debug::note("info", "phone stream: поток завершён");
                    let _ = stream_app.emit("phone:stream-ended", PhoneStreamEnded { reason });
                }
            })
            .ok();

        debug::note(
            "info",
            format!("phone stream: старт {device_name} ({width}x{height}) scrcpy {scrcpy_version}"),
        );

        Ok(PhoneStreamMeta {
            serial,
            device_name: if device_name.is_empty() {
                "Android".to_string()
            } else {
                device_name
            },
            width,
            height,
            scrcpy_version,
        })
    })
    .await?
}

#[tauri::command]
pub async fn phone_stream_stop(app: AppHandle) -> Result<(), String> {
    off_ui(move || {
        shutdown(&app);
        Ok(())
    })
    .await?
}

#[tauri::command]
pub fn phone_input_touch(
    app: AppHandle,
    action: u8,
    pointer_id: i64,
    x: i32,
    y: i32,
    width: u16,
    height: u16,
    buttons: u32,
) -> Result<(), String> {
    let msg = encode_touch_msg(action, pointer_id, x, y, width, height, buttons);
    send_control(&app, &msg)
}

#[tauri::command]
pub fn phone_input_scroll(
    app: AppHandle,
    x: i32,
    y: i32,
    width: u16,
    height: u16,
    hscroll: f32,
    vscroll: f32,
    buttons: u32,
) -> Result<(), String> {
    let msg = encode_scroll_msg(x, y, width, height, hscroll, vscroll, buttons);
    send_control(&app, &msg)
}

#[tauri::command]
pub fn phone_input_key(
    app: AppHandle,
    action: u8,
    keycode: u32,
    repeat: u32,
    metastate: u32,
) -> Result<(), String> {
    let msg = encode_key_msg(action, keycode, repeat, metastate);
    send_control(&app, &msg)
}

#[tauri::command]
pub fn phone_input_text(app: AppHandle, text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    let pure_ascii = text.bytes().all(|b| (0x20..=0x7e).contains(&b));
    if pure_ascii {
        let msg = encode_text_msg(&text);
        send_control(&app, &msg)
    } else {
        let seq = {
            let state = app
                .try_state::<PhoneStreamState>()
                .ok_or_else(|| "Поток экрана не активен".to_string())?;
            let mut rt = guard(&state.inner);
            let active = rt
                .active
                .as_mut()
                .ok_or_else(|| "Экран телефона не запущен".to_string())?;
            active.clipboard_seq = active.clipboard_seq.wrapping_add(1);
            active.clipboard_seq
        };
        let msg = encode_set_clipboard_msg(seq, true, &text);
        send_control(&app, &msg)
    }
}

#[tauri::command]
pub fn phone_input_action(app: AppHandle, action: String) -> Result<(), String> {
    let scrcpy_major = app
        .try_state::<PhoneStreamState>()
        .and_then(|s| guard(&s.inner).active.as_ref().map(|a| a.scrcpy_major))
        .unwrap_or(3);

    match action.as_str() {
        "back" => {
            send_control(&app, &encode_back_or_screen_on(KEY_ACTION_DOWN))?;
            send_control(&app, &encode_back_or_screen_on(KEY_ACTION_UP))
        }
        "back_key" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_BACK, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_BACK, 0, 0))
        }
        "home" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_HOME, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_HOME, 0, 0))
        }
        "recents" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_APP_SWITCH, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_APP_SWITCH, 0, 0))
        }
        "power" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_POWER, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_POWER, 0, 0))
        }
        "vol_up" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_VOLUME_UP, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_VOLUME_UP, 0, 0))
        }
        "vol_down" => {
            send_control(&app, &encode_key_msg(KEY_ACTION_DOWN, KEYCODE_VOLUME_DOWN, 0, 0))?;
            send_control(&app, &encode_key_msg(KEY_ACTION_UP, KEYCODE_VOLUME_DOWN, 0, 0))
        }
        "screen_off" => send_control(&app, &encode_display_power_msg(false, scrcpy_major)),
        "screen_on" => send_control(&app, &encode_display_power_msg(true, scrcpy_major)),
        "rotate" => send_control(&app, &encode_rotate_msg()),
        other => Err(format!("Неизвестное действие телефона: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scrcpy_version_output() {
        assert_eq!(
            parse_scrcpy_version("scrcpy 3.3.1 <https://github.com/Genymobile/scrcpy>\nDependencies:"),
            Some("3.3.1".into())
        );
        assert_eq!(parse_scrcpy_version("scrcpy 2.7"), Some("2.7".into()));
        assert_eq!(parse_scrcpy_version("other tool 1.0"), None);
    }

    #[test]
    fn encodes_scrcpy_control_messages_exact_sizes() {
        let touch = encode_touch_msg(0, -1, 540, 1200, 1080, 2400, 1);
        assert_eq!(touch.len(), 32);
        assert_eq!(touch[0], MSG_INJECT_TOUCH_EVENT);
        assert_eq!(touch[1], 0);
        assert_eq!(&touch[2..10], &(-1i64).to_be_bytes());
        assert_eq!(&touch[10..14], &540i32.to_be_bytes());
        assert_eq!(&touch[14..18], &1200i32.to_be_bytes());
        assert_eq!(&touch[18..20], &1080u16.to_be_bytes());
        assert_eq!(&touch[20..22], &2400u16.to_be_bytes());
        assert_eq!(&touch[22..24], &PRESSURE_DOWN.to_be_bytes());

        let touch_up = encode_touch_msg(1, -1, 540, 1200, 1080, 2400, 0);
        assert_eq!(&touch_up[22..24], &PRESSURE_UP.to_be_bytes());

        let scroll = encode_scroll_msg(500, 900, 1080, 2400, 0.0, -1.0, 0);
        assert_eq!(scroll.len(), 21);
        assert_eq!(scroll[0], MSG_INJECT_SCROLL_EVENT);
        assert_eq!(&scroll[15..17], &(-2048i16).to_be_bytes());

        let key = encode_key_msg(0, KEYCODE_HOME, 0, 0);
        assert_eq!(key.len(), 14);
        assert_eq!(key[0], MSG_INJECT_KEYCODE);

        let clip = encode_set_clipboard_msg(42, true, "Привет");
        assert_eq!(clip[0], MSG_SET_CLIPBOARD);
        assert_eq!(&clip[1..9], &42u64.to_be_bytes());
        assert_eq!(clip[9], 1);
        assert_eq!(&clip[10..14], &("Привет".len() as u32).to_be_bytes());

        assert_eq!(encode_display_power_msg(false, 3), [10, 0]);
        assert_eq!(encode_display_power_msg(true, 3), [10, 1]);
        assert_eq!(encode_display_power_msg(true, 2), [10, 2]);
    }

    #[test]
    fn packs_video_packet_header_and_payload() {
        let pkt = pack_video_packet(true, true, 123_456, 1080, 2400, &[0, 0, 0, 1, 0x67]);
        assert_eq!(pkt.len(), 17 + 5);
        assert_eq!(pkt[0], 3);
        assert_eq!(u64::from_le_bytes(pkt[1..9].try_into().unwrap()), 123_456);
        assert_eq!(u32::from_le_bytes(pkt[9..13].try_into().unwrap()), 1080);
        assert_eq!(u32::from_le_bytes(pkt[13..17].try_into().unwrap()), 2400);
        assert_eq!(&pkt[17..], &[0, 0, 0, 1, 0x67]);
    }

    #[test]
    fn parses_initial_video_meta_for_v3_and_v5() {
        use std::io::Cursor;

        // scrcpy v3: codec_id(4B) + width(4B) + height(4B)
        let mut v3 = Vec::new();
        v3.extend_from_slice(&0x6832_3634u32.to_be_bytes());
        v3.extend_from_slice(&486u32.to_be_bytes());
        v3.extend_from_slice(&1080u32.to_be_bytes());
        let mut c3 = Cursor::new(v3);
        assert_eq!(parse_initial_video_meta(&mut c3, 3).unwrap(), (486, 1080, false));

        // scrcpy v5: codec_id(4B) + session flags(0x80000000) + width(4B) + height(4B)
        let mut v5 = Vec::new();
        v5.extend_from_slice(&0x6832_3634u32.to_be_bytes());
        v5.extend_from_slice(&0x8000_0000u32.to_be_bytes());
        v5.extend_from_slice(&486u32.to_be_bytes());
        v5.extend_from_slice(&1080u32.to_be_bytes());

        let mut c5 = Cursor::new(v5.clone());
        assert_eq!(parse_initial_video_meta(&mut c5, 5).unwrap(), (486, 1080, true));

        // Автоопределение по флагу 0x80, даже если версия определена как 3
        let mut c5_auto = Cursor::new(v5);
        assert_eq!(parse_initial_video_meta(&mut c5_auto, 3).unwrap(), (486, 1080, true));
    }

    #[test]
    fn parses_video_packet_headers_for_v3_and_v5() {
        // v3 media config+keyframe
        let mut hdr_v3 = [0u8; 12];
        let flags_v3 = PACKET_FLAG_CONFIG | PACKET_FLAG_KEY_FRAME | 42_000u64;
        hdr_v3[0..8].copy_from_slice(&flags_v3.to_be_bytes());
        hdr_v3[8..12].copy_from_slice(&512u32.to_be_bytes());
        assert_eq!(
            parse_video_packet_header(hdr_v3, false),
            VideoHeaderKind::Media {
                is_config: true,
                is_keyframe: true,
                pts_us: 42_000,
                size: 512,
            }
        );

        // v5 media config+keyframe (byte 0: 0CK.....)
        let mut hdr_v5 = [0u8; 12];
        let flags_v5 = V4_PACKET_FLAG_CONFIG | V4_PACKET_FLAG_KEY_FRAME | 99_000u64;
        hdr_v5[0..8].copy_from_slice(&flags_v5.to_be_bytes());
        hdr_v5[8..12].copy_from_slice(&2048u32.to_be_bytes());
        assert_eq!(
            parse_video_packet_header(hdr_v5, true),
            VideoHeaderKind::Media {
                is_config: true,
                is_keyframe: true,
                pts_us: 99_000,
                size: 2048,
            }
        );

        // v5 mid-stream session rotation packet (byte 0 bit 7 set)
        let mut hdr_sess = [0u8; 12];
        hdr_sess[0..4].copy_from_slice(&0x8000_0001u32.to_be_bytes());
        hdr_sess[4..8].copy_from_slice(&1080u32.to_be_bytes());
        hdr_sess[8..12].copy_from_slice(&486u32.to_be_bytes());
        assert_eq!(
            parse_video_packet_header(hdr_sess, true),
            VideoHeaderKind::Session {
                width: 1080,
                height: 486,
            }
        );
    }
}
