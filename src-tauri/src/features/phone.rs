use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::debug;
use crate::core::state::{guard, AppState};
use crate::shell::off_ui;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SCRCPY_LATEST_API: &str = "https://api.github.com/repos/Genymobile/scrcpy/releases/latest";

#[derive(Default)]
struct PhoneRuntime {
    pid: Option<u32>,
    running_serial: Option<String>,
    gen: u64,
    stopping: bool,
    installing: bool,
    last_error: Option<String>,
    qr_gen: u64,
    qr_session: Option<PhoneQrSession>,
}

#[derive(Default)]
pub struct PhoneState {
    inner: Mutex<PhoneRuntime>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneDevice {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub transport: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneQrSession {
    pub payload: String,
    pub service_name: String,
    pub state: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStatus {
    pub scrcpy_found: bool,
    pub scrcpy_path: Option<String>,
    pub adb_found: bool,
    pub adb_path: Option<String>,
    pub installing: bool,
    pub running: bool,
    pub running_serial: Option<String>,
    pub last_error: Option<String>,
    pub devices: Vec<PhoneDevice>,
    pub qr: Option<PhoneQrSession>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneMirrorOptions {
    pub serial: Option<String>,
    pub always_on_top: bool,
    pub turn_screen_off: bool,
    pub audio: bool,
    pub borderless: bool,
    pub max_size: Option<u32>,
}

#[derive(Deserialize)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub(crate) struct ResolvedTools {
    pub(crate) scrcpy: Option<PathBuf>,
    pub(crate) adb: Option<PathBuf>,
}

pub(crate) fn app_root(app: &AppHandle) -> PathBuf {
    app.try_state::<AppState>()
        .map(|s| s.root.clone())
        .unwrap_or_else(|| std::env::temp_dir().join("lumen"))
}

pub(crate) fn managed_scrcpy_dir(root: &Path) -> PathBuf {
    root.join("tools").join("scrcpy")
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_exe_one_level(dir: &Path, exe_name: &str) -> Option<PathBuf> {
    let direct = dir.join(exe_name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let nested = path.join(exe_name);
            if nested.is_file() {
                return Some(nested);
            }
        }
    }
    None
}

fn find_scrcpy(root: &Path) -> Option<PathBuf> {
    let managed = managed_scrcpy_dir(root);
    if let Some(found) = find_exe_one_level(&managed, "scrcpy.exe") {
        return Some(found);
    }
    if let Some(found) = find_in_path("scrcpy.exe") {
        return Some(found);
    }

    let mut candidates = Vec::new();
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("scrcpy.exe"),
        );
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(profile).join("scoop");
        candidates.push(p.join("shims").join("scrcpy.exe"));
        candidates.push(p.join("apps").join("scrcpy").join("current").join("scrcpy.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files\scrcpy\scrcpy.exe"));
    candidates.push(PathBuf::from(r"C:\tools\scrcpy\scrcpy.exe"));

    candidates.into_iter().find(|p| p.is_file())
}

fn find_adb(root: &Path, scrcpy_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(scrcpy) = scrcpy_path {
        if let Some(parent) = scrcpy.parent() {
            let beside = parent.join("adb.exe");
            if beside.is_file() {
                return Some(beside);
            }
        }
    }
    let managed_adb = managed_scrcpy_dir(root).join("adb.exe");
    if managed_adb.is_file() {
        return Some(managed_adb);
    }
    if let Some(found) = find_in_path("adb.exe") {
        return Some(found);
    }

    let mut candidates = Vec::new();
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join("adb.exe"),
        );
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(
            PathBuf::from(profile)
                .join("scoop")
                .join("shims")
                .join("adb.exe"),
        );
    }
    candidates.push(PathBuf::from(r"C:\Program Files\Android\platform-tools\adb.exe"));

    candidates.into_iter().find(|p| p.is_file())
}

pub(crate) fn resolve_tools(root: &Path) -> ResolvedTools {
    let scrcpy = find_scrcpy(root);
    let adb = find_adb(root, scrcpy.as_deref());
    ResolvedTools { scrcpy, adb }
}

pub fn parse_adb_devices(output: &str) -> Vec<PhoneDevice> {
    let mut devices = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with('*')
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };

        let mut model: Option<String> = None;
        let mut product: Option<String> = None;
        for token in parts {
            if let Some(val) = token.strip_prefix("model:") {
                if !val.is_empty() {
                    model = Some(val.replace('_', " "));
                }
            } else if let Some(val) = token.strip_prefix("product:") {
                if !val.is_empty() {
                    product = Some(val.replace('_', " "));
                }
            }
        }

        let transport = if serial.contains(':') || serial.contains("_adb-tls-connect") {
            "wifi"
        } else {
            "usb"
        };

        devices.push(PhoneDevice {
            serial: serial.to_string(),
            state: state.to_string(),
            model: model.or(product).unwrap_or_else(|| serial.to_string()),
            transport: transport.to_string(),
        });
    }
    devices
}

pub fn parse_ip_route_src(output: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for pair in tokens.windows(2) {
            if pair[0] == "src" {
                let candidate = pair[1];
                if is_valid_non_loopback_ipv4(candidate) {
                    if tokens.iter().any(|t| t.starts_with("wlan")) {
                        return Some(candidate.to_string());
                    }
                    if fallback.is_none() {
                        fallback = Some(candidate.to_string());
                    }
                }
            }
        }
    }
    fallback
}

fn is_valid_non_loopback_ipv4(value: &str) -> bool {
    if value == "127.0.0.1" {
        return false;
    }
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 4 && parts.iter().all(|part| part.parse::<u8>().is_ok())
}

pub fn normalize_wifi_address(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Укажи IP-адрес телефона (например 192.168.1.50:5555)".into());
    }
    if trimmed.contains(':') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}:5555"))
    }
}

pub fn build_scrcpy_args(opts: &PhoneMirrorOptions, model_label: Option<&str>) -> Vec<String> {
    let title = match model_label {
        Some(m) if !m.trim().is_empty() => format!("Lumen · {}", m.trim()),
        _ => "Lumen · Телефон".to_string(),
    };
    let mut args = vec!["--window-title".to_string(), title];

    if let Some(serial) = opts.serial.as_deref().map(str::trim) {
        if !serial.is_empty() {
            args.push("-s".to_string());
            args.push(serial.to_string());
        }
    }
    if opts.always_on_top {
        args.push("--always-on-top".to_string());
    }
    if opts.turn_screen_off {
        args.push("--turn-screen-off".to_string());
    }
    if opts.borderless {
        args.push("--window-borderless".to_string());
    }
    if !opts.audio {
        args.push("--no-audio".to_string());
    }
    if let Some(max_size) = opts.max_size {
        if max_size > 0 {
            args.push("--max-size".to_string());
            args.push(max_size.to_string());
        }
    }

    args
}

pub(crate) fn run_hidden(exe: &Path, args: &[&str]) -> Result<Output, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .map_err(|err| format!("Не удалось запустить {}: {err}", exe.display()))
}

pub(crate) fn terminate_pid(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(handle, 1);
            let _ = CloseHandle(handle);
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

pub(crate) fn query_devices(adb: Option<&Path>) -> Vec<PhoneDevice> {
    let Some(adb_exe) = adb else {
        return Vec::new();
    };
    let Ok(output) = run_hidden(adb_exe, &["devices", "-l"]) else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_adb_devices(&text)
}

fn build_status(app: &AppHandle) -> PhoneStatus {
    let root = app_root(app);
    let tools = resolve_tools(&root);
    let devices = query_devices(tools.adb.as_deref());

    let (installing, running, running_serial, last_error, qr) = app
        .try_state::<PhoneState>()
        .map(|state| {
            let rt = guard(&state.inner);
            (
                rt.installing,
                rt.pid.is_some(),
                rt.running_serial.clone(),
                rt.last_error.clone(),
                rt.qr_session.clone(),
            )
        })
        .unwrap_or((false, false, None, None, None));

    PhoneStatus {
        scrcpy_found: tools.scrcpy.is_some(),
        scrcpy_path: tools.scrcpy.map(|p| p.to_string_lossy().into_owned()),
        adb_found: tools.adb.is_some(),
        adb_path: tools.adb.map(|p| p.to_string_lossy().into_owned()),
        installing,
        running,
        running_serial,
        last_error,
        devices,
        qr,
    }
}

fn emit_status(app: &AppHandle) -> PhoneStatus {
    let status = build_status(app);
    let _ = app.emit("phone:status", &status);
    status
}

pub(crate) fn stop_mirror(app: &AppHandle) {
    let Some(state) = app.try_state::<PhoneState>() else {
        return;
    };
    let pid = {
        let mut rt = guard(&state.inner);
        rt.stopping = true;
        rt.running_serial = None;
        rt.pid.take()
    };
    if let Some(pid) = pid {
        terminate_pid(pid);
    }
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<PhoneState>() {
        let mut rt = guard(&state.inner);
        rt.qr_gen = rt.qr_gen.wrapping_add(1);
        rt.qr_session = None;
    }
    stop_mirror(app);
}

fn extract_last_error_line(output: &Output) -> String {
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    combined
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .next_back()
        .unwrap_or("scrcpy завершился с ошибкой")
        .to_string()
}

fn install_scrcpy_blocking(root: &Path) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("Lumen")
        .build()
        .map_err(|err| format!("HTTP-клиент не инициализировался: {err}"))?;

    let release: GithubRelease = client
        .get(SCRCPY_LATEST_API)
        .send()
        .map_err(|err| format!("Не удалось запросить релиз scrcpy: {err}"))?
        .error_for_status()
        .map_err(|err| format!("GitHub вернул ошибку: {err}"))?
        .json()
        .map_err(|err| format!("Не удалось разобрать ответ GitHub: {err}"))?;

    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name.starts_with("scrcpy-win64-") && a.name.ends_with(".zip"))
        .ok_or_else(|| "В последнем релизе scrcpy не найден архив scrcpy-win64-*.zip".to_string())?;

    let tools_dir = root.join("tools");
    fs::create_dir_all(&tools_dir)
        .map_err(|err| format!("Не удалось создать папку tools: {err}"))?;

    let zip_path = tools_dir.join("scrcpy-download.zip");
    let staging_dir = tools_dir.join("scrcpy-staging");
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&staging_dir);

    let mut resp = client
        .get(&asset.browser_download_url)
        .send()
        .map_err(|err| format!("Не удалось скачать {}: {err}", asset.name))?
        .error_for_status()
        .map_err(|err| format!("Ошибка загрузки {}: {err}", asset.name))?;

    let mut file = fs::File::create(&zip_path)
        .map_err(|err| format!("Не удалось создать {}: {err}", zip_path.display()))?;
    std::io::copy(&mut resp, &mut file)
        .map_err(|err| format!("Ошибка записи архива: {err}"))?;
    file.flush()
        .map_err(|err| format!("Ошибка сохранения архива: {err}"))?;
    drop(file);

    fs::create_dir_all(&staging_dir)
        .map_err(|err| format!("Не удалось создать staging-папку: {err}"))?;

    let zip_str = zip_path.to_string_lossy().into_owned();
    let staging_str = staging_dir.to_string_lossy().into_owned();
    let tar_out = run_hidden(Path::new("tar.exe"), &["-xf", &zip_str, "-C", &staging_str])?;
    if !tar_out.status.success() {
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!(
            "Не удалось распаковать scrcpy: {}",
            extract_last_error_line(&tar_out)
        ));
    }

    let scrcpy_exe = find_exe_one_level(&staging_dir, "scrcpy.exe")
        .ok_or_else(|| "В распакованном архиве не найден scrcpy.exe".to_string())?;
    let source_dir = scrcpy_exe
        .parent()
        .ok_or_else(|| "Некорректный путь scrcpy.exe".to_string())?
        .to_path_buf();

    let target_dir = managed_scrcpy_dir(root);
    let _ = fs::remove_dir_all(&target_dir);

    if fs::rename(&source_dir, &target_dir).is_err() {
        copy_dir_recursive(&source_dir, &target_dir)?;
    }

    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&staging_dir);
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|err| format!("Не удалось создать {}: {err}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn adb_output_text(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stdout.is_empty() {
        stderr
    } else if stderr.is_empty() {
        stdout
    } else {
        format!("{stdout}\n{stderr}")
    }
}

fn is_adb_connect_failure(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("cannot connect") || lower.contains("failed") || lower.contains("unable")
}

#[tauri::command]
pub async fn phone_status(app: AppHandle) -> Result<PhoneStatus, String> {
    off_ui(move || build_status(&app)).await
}

#[tauri::command]
pub async fn phone_install_scrcpy(app: AppHandle) -> Result<PhoneStatus, String> {
    off_ui(move || {
        {
            let state = app
                .try_state::<PhoneState>()
                .ok_or_else(|| "PhoneState не инициализирован".to_string())?;
            let mut rt = guard(&state.inner);
            if rt.installing {
                return Err("scrcpy уже скачивается".into());
            }
            rt.installing = true;
            rt.last_error = None;
        }
        let _ = emit_status(&app);

        let root = app_root(&app);
        let result = install_scrcpy_blocking(&root);

        if let Some(state) = app.try_state::<PhoneState>() {
            let mut rt = guard(&state.inner);
            rt.installing = false;
            if let Err(ref err) = result {
                rt.last_error = Some(err.clone());
            }
        }

        match &result {
            Ok(()) => debug::note("info", "phone: scrcpy установлен в tools/scrcpy"),
            Err(err) => debug::note("error", format!("phone: установка scrcpy: {err}")),
        }

        let status = emit_status(&app);
        result.map(|()| status)
    })
    .await?
}

#[tauri::command]
pub async fn phone_mirror_start(
    app: AppHandle,
    options: PhoneMirrorOptions,
) -> Result<PhoneStatus, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let scrcpy_exe = tools.scrcpy.ok_or_else(|| {
            "scrcpy не найден. Нажми «Скачать scrcpy» в карточке телефона.".to_string()
        })?;

        let devices = query_devices(tools.adb.as_deref());
        let selected = match options.serial.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(wanted) => devices.iter().find(|d| d.serial == wanted),
            None => devices.iter().find(|d| d.state == "device"),
        };

        let target_serial = if let Some(dev) = selected {
            if dev.state == "unauthorized" {
                return Err("Подтверди отладку по USB на экране телефона".into());
            }
            if dev.state != "device" {
                return Err(format!("Телефон не готов (статус: {})", dev.state));
            }
            Some((dev.serial.clone(), Some(dev.model.clone())))
        } else if options.serial.as_deref().map(str::trim).is_some_and(|s| !s.is_empty()) {
            return Err("Выбранный телефон не найден. Нажми «Обновить».".into());
        } else if devices.iter().any(|d| d.state == "unauthorized") {
            return Err("Подтверди отладку по USB на экране телефона".into());
        } else if tools.adb.is_some() {
            return Err(
                "Телефон не найден. Подключи Android по USB (с отладкой по USB) или по Wi-Fi."
                    .into(),
            );
        } else {
            None
        };

        stop_mirror(&app);

        let mut opts = options;
        let model_label = if let Some((ref serial, ref model)) = target_serial {
            opts.serial = Some(serial.clone());
            model.clone()
        } else {
            None
        };

        let args = build_scrcpy_args(&opts, model_label.as_deref());
        let mut cmd = Command::new(&scrcpy_exe);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(adb) = tools.adb.as_deref() {
            cmd.env("ADB", adb);
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|err| format!("Не удалось запустить scrcpy: {err}"))?;
        let pid = child.id();

        let my_gen = {
            let state = app
                .try_state::<PhoneState>()
                .ok_or_else(|| "PhoneState не инициализирован".to_string())?;
            let mut rt = guard(&state.inner);
            rt.gen = rt.gen.wrapping_add(1);
            rt.pid = Some(pid);
            rt.running_serial = target_serial.as_ref().map(|(s, _)| s.clone());
            rt.stopping = false;
            rt.last_error = None;
            rt.gen
        };

        let watch_app = app.clone();
        thread::Builder::new()
            .name("lumen-scrcpy-wait".into())
            .spawn(move || {
                let output = child.wait_with_output();
                if let Some(state) = watch_app.try_state::<PhoneState>() {
                    let mut rt = guard(&state.inner);
                    if rt.gen == my_gen {
                        rt.pid = None;
                        rt.running_serial = None;
                        if !rt.stopping {
                            if let Ok(out) = output {
                                if !out.status.success() {
                                    rt.last_error = Some(extract_last_error_line(&out));
                                }
                            }
                        }
                        rt.stopping = false;
                    }
                }
                let _ = emit_status(&watch_app);
            })
            .ok();

        thread::sleep(Duration::from_millis(300));

        let immediate_error = app.try_state::<PhoneState>().and_then(|state| {
            let rt = guard(&state.inner);
            if rt.pid.is_none() {
                rt.last_error.clone()
            } else {
                None
            }
        });

        let status = emit_status(&app);
        if let Some(err) = immediate_error {
            return Err(err);
        }
        Ok(status)
    })
    .await?
}

#[tauri::command]
pub async fn phone_mirror_stop(app: AppHandle) -> Result<PhoneStatus, String> {
    off_ui(move || {
        stop_mirror(&app);
        Ok(emit_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_wifi_connect(app: AppHandle, address: String) -> Result<PhoneStatus, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let adb = tools
            .adb
            .ok_or_else(|| "adb.exe не найден. Сначала установи scrcpy или Android Platform Tools.".to_string())?;
        let normalized = normalize_wifi_address(&address)?;
        let output = run_hidden(&adb, &["connect", &normalized])?;
        let text = adb_output_text(&output);
        if !output.status.success() || is_adb_connect_failure(&text) {
            return Err(if text.is_empty() {
                format!("Не удалось подключиться к {normalized}")
            } else {
                text
            });
        }
        Ok(emit_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_wifi_pair(
    app: AppHandle,
    address: String,
    code: String,
) -> Result<String, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let adb = tools
            .adb
            .ok_or_else(|| "adb.exe не найден. Сначала установи scrcpy или Android Platform Tools.".to_string())?;
        let addr = address.trim();
        let pin = code.trim();
        if addr.is_empty() || !addr.contains(':') {
            return Err("Для сопряжения укажи адрес с портом (например 192.168.1.50:37123)".into());
        }
        if pin.is_empty() {
            return Err("Укажи 6-значный код сопряжения с экрана телефона".into());
        }
        let output = run_hidden(&adb, &["pair", addr, pin])?;
        let text = adb_output_text(&output);
        if !output.status.success() || is_adb_connect_failure(&text) {
            return Err(if text.is_empty() {
                "Не удалось выполнить сопряжение ADB".into()
            } else {
                text
            });
        }
        Ok(if text.is_empty() {
            "Сопряжение выполнено".into()
        } else {
            text
        })
    })
    .await?
}

#[tauri::command]
pub async fn phone_switch_tcpip(app: AppHandle, serial: String) -> Result<PhoneStatus, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let adb = tools
            .adb
            .ok_or_else(|| "adb.exe не найден. Сначала установи scrcpy или Android Platform Tools.".to_string())?;
        let target = serial.trim();
        if target.is_empty() {
            return Err("Не указан серийный номер устройства".into());
        }

        let route_out = run_hidden(&adb, &["-s", target, "shell", "ip", "route"])?;
        let route_text = String::from_utf8_lossy(&route_out.stdout);
        let ip = parse_ip_route_src(&route_text).ok_or_else(|| {
            "Не удалось определить Wi-Fi IP телефона. Проверь, что телефон подключён к той же Wi-Fi сети.".to_string()
        })?;

        let tcpip_out = run_hidden(&adb, &["-s", target, "tcpip", "5555"])?;
        if !tcpip_out.status.success() {
            let msg = adb_output_text(&tcpip_out);
            return Err(if msg.is_empty() {
                "Не удалось переключить ADB на порт 5555".into()
            } else {
                msg
            });
        }

        thread::sleep(Duration::from_millis(800));
        let endpoint = format!("{ip}:5555");
        let conn_out = run_hidden(&adb, &["connect", &endpoint])?;
        let conn_text = adb_output_text(&conn_out);
        if !conn_out.status.success() || is_adb_connect_failure(&conn_text) {
            return Err(if conn_text.is_empty() {
                format!("Порт 5555 открыт, но не удалось подключиться к {endpoint}")
            } else {
                conn_text
            });
        }

        Ok(emit_status(&app))
    })
    .await?
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdnsService {
    pub instance: String,
    pub service_type: String,
    pub endpoint: String,
}

pub fn parse_adb_mdns_services(output: &str) -> Vec<MdnsService> {
    let mut services = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("List of discovered")
            || line.starts_with('*')
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(instance), Some(service_type), Some(endpoint)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        services.push(MdnsService {
            instance: instance.to_string(),
            service_type: service_type.to_string(),
            endpoint: endpoint.to_string(),
        });
    }
    services
}

pub fn build_adb_qr_payload(service_name: &str, password: &str) -> String {
    format!("WIFI:T:ADB;S:{service_name};P:{password};;")
}

pub fn extract_ip_from_endpoint(endpoint: &str) -> Option<&str> {
    let trimmed = endpoint.trim();
    let idx = trimmed.rfind(':')?;
    let host = trimmed[..idx].trim();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn random_alnum(len: usize, lowercase_only: bool) -> String {
    const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    const MIXED: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let alphabet = if lowercase_only { LOWER } else { MIXED };
    let mut out = String::with_capacity(len);
    for step in 0..len {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_usize(step);
        let idx = (hasher.finish() as usize) % alphabet.len();
        out.push(alphabet[idx] as char);
    }
    out
}

fn qr_is_current(app: &AppHandle, gen: u64) -> bool {
    app.try_state::<PhoneState>()
        .map(|s| guard(&s.inner).qr_gen == gen)
        .unwrap_or(false)
}

fn update_qr_state(app: &AppHandle, gen: u64, state: &str, message: impl Into<String>) {
    let updated = if let Some(phone_state) = app.try_state::<PhoneState>() {
        let mut rt = guard(&phone_state.inner);
        if rt.qr_gen == gen {
            if let Some(ref mut session) = rt.qr_session {
                session.state = state.to_string();
                session.message = message.into();
                true
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };
    if updated {
        let _ = emit_status(app);
    }
}

fn run_qr_watcher(app: AppHandle, adb: PathBuf, service_name: String, password: String, gen: u64) {
    let _ = run_hidden(&adb, &["start-server"]);

    if let Ok(check_out) = run_hidden(&adb, &["mdns", "check"]) {
        let text = adb_output_text(&check_out).to_ascii_lowercase();
        if !check_out.status.success() || text.contains("disabled") || text.contains("unavailable") {
            update_qr_state(
                &app,
                gen,
                "error",
                "ADB mDNS недоступен на этом ПК — используй подключение вручную ниже.",
            );
            return;
        }
    }

    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        if !qr_is_current(&app, gen) {
            return;
        }

        if let Ok(out) = run_hidden(&adb, &["mdns", "services"]) {
            let text = String::from_utf8_lossy(&out.stdout);
            let services = parse_adb_mdns_services(&text);
            if let Some(found) = services.into_iter().find(|svc| {
                svc.instance == service_name
                    && svc.service_type.starts_with("_adb-tls-pairing._tcp")
            }) {
                update_qr_state(&app, gen, "pairing", "Телефон найден, выполняю сопряжение…");
                debug::note("info", format!("phone qr: найден {} ({})", found.instance, found.endpoint));

                let pair_res = run_hidden(&adb, &["pair", &found.endpoint, &password]);
                match pair_res {
                    Err(err) => {
                        update_qr_state(&app, gen, "error", err);
                        return;
                    }
                    Ok(pair_out) => {
                        let pair_text = adb_output_text(&pair_out);
                        if !pair_out.status.success() || is_adb_connect_failure(&pair_text) {
                            let msg = if pair_text.is_empty() {
                                "Не удалось выполнить сопряжение по QR-коду".to_string()
                            } else {
                                pair_text
                            };
                            update_qr_state(&app, gen, "error", msg);
                            return;
                        }
                    }
                }

                update_qr_state(&app, gen, "connecting", "Сопряжено! Подключаюсь по Wi-Fi…");

                let paired_ip = extract_ip_from_endpoint(&found.endpoint).map(str::to_string);
                let connect_deadline = Instant::now() + Duration::from_secs(8);
                let mut connected = false;

                while Instant::now() < connect_deadline {
                    if !qr_is_current(&app, gen) {
                        return;
                    }
                    let devs = query_devices(Some(&adb));
                    let has_wifi = devs.iter().any(|d| {
                        d.state == "device"
                            && d.transport == "wifi"
                            && match paired_ip.as_deref() {
                                Some(ip) => {
                                    d.serial.starts_with(ip)
                                        || d.serial.contains("_adb-tls-connect")
                                }
                                None => true,
                            }
                    });
                    if has_wifi {
                        connected = true;
                        break;
                    }

                    if let Ok(svc_out) = run_hidden(&adb, &["mdns", "services"]) {
                        let svc_text = String::from_utf8_lossy(&svc_out.stdout);
                        let mdns = parse_adb_mdns_services(&svc_text);
                        let target = mdns
                            .iter()
                            .find(|s| {
                                s.service_type.starts_with("_adb-tls-connect._tcp")
                                    && paired_ip
                                        .as_deref()
                                        .is_some_and(|ip| s.endpoint.starts_with(ip))
                            })
                            .or_else(|| {
                                mdns.iter()
                                    .find(|s| s.service_type.starts_with("_adb-tls-connect._tcp"))
                            });
                        if let Some(conn_svc) = target {
                            let _ = run_hidden(&adb, &["connect", &conn_svc.endpoint]);
                        }
                    }

                    thread::sleep(Duration::from_millis(700));
                }

                if connected {
                    update_qr_state(
                        &app,
                        gen,
                        "paired",
                        "Телефон подключён по Wi-Fi! Можно открывать экран.",
                    );
                } else {
                    update_qr_state(
                        &app,
                        gen,
                        "paired",
                        "Сопряжение выполнено! Если телефон не появился в списке, нажми «Обновить».",
                    );
                }
                return;
            }
        }

        thread::sleep(Duration::from_millis(900));
    }

    update_qr_state(
        &app,
        gen,
        "error",
        "Время ожидания истекло — нажми «Новый QR» и отсканируй снова.",
    );
}

#[tauri::command]
pub async fn phone_qr_start(app: AppHandle) -> Result<PhoneStatus, String> {
    off_ui(move || {
        let root = app_root(&app);
        let tools = resolve_tools(&root);
        let adb = tools.adb.ok_or_else(|| {
            "adb.exe не найден. Сначала нажми «Скачать scrcpy» в карточке телефона.".to_string()
        })?;

        let service_name = format!("lumen-{}", random_alnum(10, true));
        let password = random_alnum(12, false);
        let payload = build_adb_qr_payload(&service_name, &password);

        let my_gen = {
            let state = app
                .try_state::<PhoneState>()
                .ok_or_else(|| "PhoneState не инициализирован".to_string())?;
            let mut rt = guard(&state.inner);
            rt.qr_gen = rt.qr_gen.wrapping_add(1);
            rt.qr_session = Some(PhoneQrSession {
                payload,
                service_name: service_name.clone(),
                state: "waiting".into(),
                message: "Жду сканирования QR-кода на телефоне…".into(),
            });
            rt.qr_gen
        };

        let watch_app = app.clone();
        thread::Builder::new()
            .name("lumen-adb-qr".into())
            .spawn(move || run_qr_watcher(watch_app, adb, service_name, password, my_gen))
            .ok();

        Ok(emit_status(&app))
    })
    .await?
}

#[tauri::command]
pub async fn phone_qr_cancel(app: AppHandle) -> Result<PhoneStatus, String> {
    off_ui(move || {
        if let Some(state) = app.try_state::<PhoneState>() {
            let mut rt = guard(&state.inner);
            rt.qr_gen = rt.qr_gen.wrapping_add(1);
            rt.qr_session = None;
        }
        Ok(emit_status(&app))
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_list() {
        let sample = "\
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
3A121FDH3001XY         device product:komodo model:Pixel_9_Pro device:komodo transport_id:1
192.168.1.50:5555      device product:husky model:Pixel_8_Pro transport_id:2
adb-3A121FDH3001XY-ab12cd._adb-tls-connect._tcp   device model:Pixel_9_Pro
R58N123456A            unauthorized usb:1-2
";
        let devices = parse_adb_devices(sample);
        assert_eq!(
            devices,
            vec![
                PhoneDevice {
                    serial: "3A121FDH3001XY".into(),
                    state: "device".into(),
                    model: "Pixel 9 Pro".into(),
                    transport: "usb".into(),
                },
                PhoneDevice {
                    serial: "192.168.1.50:5555".into(),
                    state: "device".into(),
                    model: "Pixel 8 Pro".into(),
                    transport: "wifi".into(),
                },
                PhoneDevice {
                    serial: "adb-3A121FDH3001XY-ab12cd._adb-tls-connect._tcp".into(),
                    state: "device".into(),
                    model: "Pixel 9 Pro".into(),
                    transport: "wifi".into(),
                },
                PhoneDevice {
                    serial: "R58N123456A".into(),
                    state: "unauthorized".into(),
                    model: "R58N123456A".into(),
                    transport: "usb".into(),
                },
            ]
        );
    }

    #[test]
    fn parses_ip_route_src() {
        let sample = "\
10.0.0.0/8 dev rmnet0 proto kernel scope link src 10.12.34.56
192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.42
";
        assert_eq!(parse_ip_route_src(sample).as_deref(), Some("192.168.1.42"));

        let loopback_first = "127.0.0.0/8 dev lo src 127.0.0.1\n192.168.0.0/24 dev eth0 src 192.168.0.88\n";
        assert_eq!(
            parse_ip_route_src(loopback_first).as_deref(),
            Some("192.168.0.88")
        );
        assert_eq!(parse_ip_route_src("no route here"), None);
    }

    #[test]
    fn normalizes_wifi_address() {
        assert_eq!(
            normalize_wifi_address(" 192.168.1.50 ").unwrap(),
            "192.168.1.50:5555"
        );
        assert_eq!(
            normalize_wifi_address("192.168.1.50:37123").unwrap(),
            "192.168.1.50:37123"
        );
        assert!(normalize_wifi_address("   ").is_err());
    }

    #[test]
    fn builds_scrcpy_args_from_options() {
        let opts = PhoneMirrorOptions {
            serial: Some("192.168.1.50:5555".into()),
            always_on_top: true,
            turn_screen_off: true,
            audio: false,
            borderless: true,
            max_size: Some(1280),
        };
        assert_eq!(
            build_scrcpy_args(&opts, Some("Pixel 9 Pro")),
            vec![
                "--window-title",
                "Lumen · Pixel 9 Pro",
                "-s",
                "192.168.1.50:5555",
                "--always-on-top",
                "--turn-screen-off",
                "--window-borderless",
                "--no-audio",
                "--max-size",
                "1280",
            ]
        );
    }

    #[test]
    fn parses_adb_mdns_services_output() {
        let sample = "\
List of discovered mdns services
lumen-a1b2c3d4e5\t_adb-tls-pairing._tcp\t192.168.1.50:37123
adb-3A121FDH3001XY-ab12cd\t_adb-tls-connect._tcp.\t192.168.1.50:41289
";
        let services = parse_adb_mdns_services(sample);
        assert_eq!(
            services,
            vec![
                MdnsService {
                    instance: "lumen-a1b2c3d4e5".into(),
                    service_type: "_adb-tls-pairing._tcp".into(),
                    endpoint: "192.168.1.50:37123".into(),
                },
                MdnsService {
                    instance: "adb-3A121FDH3001XY-ab12cd".into(),
                    service_type: "_adb-tls-connect._tcp.".into(),
                    endpoint: "192.168.1.50:41289".into(),
                },
            ]
        );
    }

    #[test]
    fn builds_qr_payload_and_extracts_ip() {
        assert_eq!(
            build_adb_qr_payload("lumen-1234567890", "AbCdEf123456"),
            "WIFI:T:ADB;S:lumen-1234567890;P:AbCdEf123456;;"
        );
        assert_eq!(
            extract_ip_from_endpoint("192.168.1.50:37123"),
            Some("192.168.1.50")
        );
        assert_eq!(extract_ip_from_endpoint("invalid"), None);
    }
}
