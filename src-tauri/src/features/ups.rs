use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::models::UpsLink;
use crate::core::state::{guard, AppState};

#[derive(Default)]
pub struct UpsState {
    pub latest: Mutex<Option<UpsStatus>>,
    wake: (Mutex<u64>, Condvar),
}

pub fn wake(app: &AppHandle) {
    if let Some(state) = app.try_state::<UpsState>() {
        let (lock, cvar) = &state.wake;
        let mut seq = lock.lock().unwrap_or_else(|err| err.into_inner());
        *seq = seq.wrapping_add(1);
        cvar.notify_all();
    }
}

pub fn spawn(app: AppHandle) {
    thread::Builder::new()
        .name("lumen-ups".into())
        .spawn(move || poll_loop(app))
        .ok();
}

fn poll_loop(app: AppHandle) {
    let mut last_wake_seq = 0_u64;
    let mut meta_key: Option<(String, u16, String)> = None;
    let mut cached_cmds: Vec<String> = Vec::new();
    let mut cached_rw: Vec<String> = Vec::new();
    let mut meta_at = Instant::now();
    let mut has_emitted = false;
    let mut last_emitted: Option<UpsStatus> = None;
    let mut last_emit_at = Instant::now();
    let mut fail_streak: u8 = 0;
    let mut battery_edge = crate::features::devices::gestures::UpsEdgeDetector::default();
    let edge_epoch = Instant::now();

    loop {
        let current_seq = app
            .try_state::<UpsState>()
            .map(|state| *state.wake.0.lock().unwrap_or_else(|err| err.into_inner()))
            .unwrap_or(last_wake_seq);
        let woken = current_seq != last_wake_seq;
        last_wake_seq = current_seq;

        if !crate::core::catalog::enabled(&app, "ups") {
            wait_wake(&app, last_wake_seq, Duration::from_secs(2));
            continue;
        }

        let link = app
            .try_state::<AppState>()
            .map(|state| guard(&state.prefs).ups.clone())
            .unwrap_or_default();
        let key = (link.host.clone(), link.port, link.name.clone());
        let need_meta = woken
            || meta_key.as_ref() != Some(&key)
            || meta_at.elapsed() >= Duration::from_secs(60);

        let next = if need_meta {
            let fetched = query(&link).ok().flatten();
            if let Some(ref status) = fetched {
                meta_key = Some(key);
                cached_cmds = status.commands.clone();
                cached_rw = status.rw_vars.clone();
                meta_at = Instant::now();
            } else {
                meta_key = None;
            }
            fetched
        } else {
            let fetched = query_vars_only(&link, &cached_cmds, &cached_rw).ok().flatten();
            if fetched.is_none() {
                meta_key = None;
            }
            fetched
        };

        if let Some(ref status) = next {
            fail_streak = 0;
            if battery_edge.update(status.on_battery, edge_epoch.elapsed().as_millis() as u64) {
                crate::features::devices::mouse_runtime::trigger_ups_battery_haptic();
            }
            if let Some(state) = app.try_state::<UpsState>() {
                *guard(&state.latest) = next.clone();
            }
            if !has_emitted
                || next != last_emitted
                || last_emit_at.elapsed() >= Duration::from_secs(5)
            {
                has_emitted = true;
                last_emitted = next.clone();
                last_emit_at = Instant::now();
                let _ = app.emit("ups-status", &next);
            }
        } else {
            fail_streak = fail_streak.saturating_add(1);
            if !has_emitted || fail_streak >= 3 {
                if let Some(state) = app.try_state::<UpsState>() {
                    *guard(&state.latest) = None;
                }
                if !has_emitted
                    || last_emitted.is_some()
                    || last_emit_at.elapsed() >= Duration::from_secs(5)
                {
                    has_emitted = true;
                    last_emitted = None;
                    last_emit_at = Instant::now();
                    let _ = app.emit("ups-status", &None::<UpsStatus>);
                }
            }
        }

        let wait_dur = Duration::from_millis(u64::from(link.poll_ms.clamp(1_000, 60_000)));
        wait_wake(&app, last_wake_seq, wait_dur);
    }
}

fn wait_wake(app: &AppHandle, last_wake_seq: u64, duration: Duration) {
    if let Some(state) = app.try_state::<UpsState>() {
        let (lock, cvar) = &state.wake;
        let seq = lock.lock().unwrap_or_else(|err| err.into_inner());
        let _ = cvar.wait_timeout_while(seq, duration, |current| *current == last_wake_seq);
    } else {
        thread::sleep(duration);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsStatus {
    pub charge: u8,
    pub online: bool,
    pub on_battery: bool,
    pub low_battery: bool,
    pub overload: bool,
    pub boost: bool,
    pub trim: bool,
    pub calibrating: bool,
    pub bypass: bool,
    pub forced_shutdown: bool,
    pub replace_battery: bool,
    pub voltage: Option<f64>,
    pub input_voltage: Option<f64>,
    pub output_voltage: Option<f64>,
    pub frequency: Option<f64>,
    pub temperature: Option<f64>,
    pub load: Option<u8>,
    pub watts: Option<u16>,
    pub mfr: String,
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub runtime_seconds: Option<u32>,
    pub capacity_ah: Option<f64>,
    pub beeper_status: Option<String>,
    pub input_voltage_fault: Option<f64>,
    pub ups_type: Option<String>,
    pub realpower_nominal: Option<u16>,
    pub input_voltage_nominal: Option<f64>,
    pub input_frequency_nominal: Option<f64>,
    pub input_current_nominal: Option<f64>,
    pub battery_voltage_nominal: Option<f64>,
    pub battery_voltage_high: Option<f64>,
    pub battery_voltage_low: Option<f64>,
    pub delay_shutdown: Option<u32>,
    pub delay_start: Option<u32>,
    pub driver_name: Option<String>,
    pub driver_version: Option<String>,
    pub driver_subdriver: Option<String>,
    pub driver_protocol: Option<String>,
    pub driver_state: Option<String>,
    pub driver_poll_interval: Option<u32>,
    pub driver_poll_freq: Option<u32>,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub commands: Vec<String>,
    pub rw_vars: Vec<String>,
}

#[tauri::command]
pub fn ups_status(app: AppHandle, state: State<'_, UpsState>) -> Option<UpsStatus> {
    let cached = guard(&state.latest).clone();
    if cached.is_none() {
        wake(&app);
    }
    cached
}

#[tauri::command]
pub async fn ups_command(
    app: AppHandle,
    state: State<'_, AppState>,
    command: String,
    arg: Option<String>,
) -> Result<String, String> {
    crate::core::catalog::require(&state, "ups")?;
    let (command, arg) = validate_command(&command, arg.as_deref())?;
    let link = guard(&state.prefs).ups.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (mut reader, mut writer) = connect_nut(&link)?;
        let tracked = try_enable_tracking(&mut reader, &mut writer);
        let wire = match arg {
            Some(ref value) => format!("INSTCMD {} {} {}\n", link.name, command, value),
            None => format!("INSTCMD {} {}\n", link.name, command),
        };
        send_line(&mut writer, &wire)?;
        let line = read_single_line(&mut reader)?;
        let message =
            resolve_tracked_response(&mut reader, &mut writer, tracked, &line, "Команда выполнена")?;
        if let Some(fresh) = query(&link).ok().flatten() {
            if let Some(ups_state) = app_handle.try_state::<UpsState>() {
                *guard(&ups_state.latest) = Some(fresh.clone());
            }
            let _ = app_handle.emit("ups-status", &Some(fresh));
        }
        wake(&app_handle);
        Ok(message)
    })
    .await
    .map_err(|_| "Ошибка выполнения команды".to_string())?
}

#[tauri::command]
pub async fn ups_set_var(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    value: String,
) -> Result<String, String> {
    crate::core::catalog::require(&state, "ups")?;
    let (var, parsed_value) = validate_set_var(&name, &value)?;
    let link = guard(&state.prefs).ups.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (mut reader, mut writer) = connect_nut(&link)?;
        let tracked = try_enable_tracking(&mut reader, &mut writer);
        send_line(
            &mut writer,
            &format!("SET VAR {} {} \"{}\"\n", link.name, var, parsed_value),
        )?;
        let line = read_single_line(&mut reader)?;
        let message = resolve_tracked_response(
            &mut reader,
            &mut writer,
            tracked,
            &line,
            "Значение сохранено",
        )?;
        if let Some(fresh) = query(&link).ok().flatten() {
            if let Some(ups_state) = app_handle.try_state::<UpsState>() {
                *guard(&ups_state.latest) = Some(fresh.clone());
            }
            let _ = app_handle.emit("ups-status", &Some(fresh));
        }
        wake(&app_handle);
        Ok(message)
    })
    .await
    .map_err(|_| "Ошибка сохранения параметра".to_string())?
}

pub fn normalize_ups_link(link: UpsLink) -> Result<UpsLink, String> {
    let host = link.host.trim();
    if host.is_empty()
        || host.len() > 253
        || host.contains([' ', '/', '\\', ':', '\n', '\r'])
    {
        return Err("Сервер: имя или IPv4, без порта".into());
    }
    if link.port == 0 {
        return Err("Порт от 1 до 65535".into());
    }
    let name = link.name.trim();
    let name_ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.');
    if !name_ok {
        return Err("Имя ИБП: латиница, цифры, точка, _ и -".into());
    }
    let user = link.user.trim();
    if user.len() > 64 || user.chars().any(|ch| ch.is_whitespace()) {
        return Err("Логин без пробелов".into());
    }
    if link.password.len() > 128 || link.password.chars().any(|ch| ch == '\n' || ch == '\r') {
        return Err("Пароль без переноса строки, до 128 знаков".into());
    }
    Ok(UpsLink {
        host: host.to_string(),
        port: link.port,
        name: name.to_string(),
        poll_ms: link.poll_ms.clamp(1_000, 60_000),
        user: user.to_string(),
        password: link.password,
    })
}

fn validate_command(command: &str, arg: Option<&str>) -> Result<(&'static str, Option<String>), String> {
    if command.chars().any(|ch| ch.is_whitespace()) {
        return Err("Команда не разрешена".into());
    }
    const ALLOWED: &[&str] = &[
        "beeper.toggle",
        "beeper.enable",
        "beeper.disable",
        "beeper.mute",
        "test.battery.start",
        "test.battery.start.quick",
        "test.battery.start.deep",
        "test.battery.stop",
        "shutdown.default",
        "shutdown.return",
        "shutdown.stayoff",
        "shutdown.stop",
        "load.off",
        "load.on",
    ];
    let matched = ALLOWED
        .iter()
        .copied()
        .find(|item| *item == command)
        .ok_or_else(|| "Команда не разрешена".to_string())?;
    let validated_arg = match arg.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => {
            if matched != "test.battery.start" {
                return Err("Эта команда не принимает аргумент".into());
            }
            let minutes: u8 = raw
                .parse()
                .map_err(|_| "Укажите длительность теста от 1 до 99 минут".to_string())?;
            if !(1..=99).contains(&minutes) {
                return Err("Укажите длительность теста от 1 до 99 минут".into());
            }
            Some(minutes.to_string())
        }
        None => None,
    };
    Ok((matched, validated_arg))
}

fn try_enable_tracking(reader: &mut BufReader<TcpStream>, writer: &mut TcpStream) -> bool {
    if send_line(writer, "SET TRACKING ON\n").is_err() {
        return false;
    }
    read_single_line(reader)
        .map(|line| line.trim_start().starts_with("OK"))
        .unwrap_or(false)
}

fn parse_tracking_id(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("OK TRACKING ")
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TrackingOutcome {
    Done(Result<String, String>),
    Pending,
}

fn interpret_tracking_status(line: &str, success_msg: &str) -> TrackingOutcome {
    let trimmed = line.trim();
    if trimmed.starts_with("ERR ") {
        return TrackingOutcome::Done(Err(translate_nut_error(trimmed)));
    }
    match trimmed {
        "SUCCESS" => TrackingOutcome::Done(Ok(success_msg.to_string())),
        "PENDING" => TrackingOutcome::Pending,
        "FAILED" => TrackingOutcome::Done(Err("ИБП не выполнил команду (FAILED)".into())),
        "IGNORED" => TrackingOutcome::Done(Err(
            "ИБП проигнорировал команду (не поддерживается моделью)".into(),
        )),
        "INVALID-ARGUMENT" => {
            TrackingOutcome::Done(Err("ИБП отклонил аргумент команды (INVALID-ARGUMENT)".into()))
        }
        "UNKNOWN" => TrackingOutcome::Done(Ok("Команда отправлена в NUT".into())),
        _ => TrackingOutcome::Done(Ok(success_msg.to_string())),
    }
}

fn resolve_tracked_response(
    reader: &mut BufReader<TcpStream>,
    writer: &mut TcpStream,
    tracked: bool,
    response_line: &str,
    success_msg: &str,
) -> Result<String, String> {
    if tracked {
        if let Some(id) = parse_tracking_id(response_line) {
            for _ in 0..20 {
                send_line(writer, &format!("GET TRACKING {id}\n"))?;
                let track_line = read_single_line(reader)?;
                match interpret_tracking_status(&track_line, success_msg) {
                    TrackingOutcome::Done(result) => return result,
                    TrackingOutcome::Pending => thread::sleep(Duration::from_millis(150)),
                }
            }
            return Ok("Команда отправлена в NUT (ожидает выполнения)".into());
        }
    }
    if response_line.trim_start().starts_with("OK") {
        Ok(success_msg.into())
    } else {
        Err(translate_nut_error(response_line))
    }
}

fn validate_set_var(name: &str, value: &str) -> Result<(&'static str, u32), String> {
    let trimmed_name = name.trim();
    let var = match trimmed_name {
        "ups.delay.shutdown" => "ups.delay.shutdown",
        "ups.delay.start" => "ups.delay.start",
        _ => return Err("Изменение этого параметра не поддерживается".into()),
    };
    let parsed: u32 = value
        .trim()
        .parse()
        .map_err(|_| "Введите целое число секунд от 0 до 3600".to_string())?;
    if parsed > 3600 {
        return Err("Допустимо значение от 0 до 3600 секунд".into());
    }
    Ok((var, parsed))
}

fn translate_nut_error(line: &str) -> String {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return "Нет ответа от службы NUT".into();
    }
    if trimmed.contains("ACCESS-DENIED")
        || trimmed.contains("USERNAME-REQUIRED")
        || trimmed.contains("PASSWORD-REQUIRED")
    {
        return "NUT отклонил команду: укажите логин и пароль из upsd.users в настройках ИБП".into();
    }
    if trimmed.contains("CMD-NOT-SUPPORTED") {
        return "ИБП не поддерживает эту команду".into();
    }
    if trimmed.contains("VAR-NOT-SUPPORTED") {
        return "ИБП не поддерживает изменение этого параметра".into();
    }
    if trimmed.contains("READONLY") {
        return "Параметр доступен только для чтения".into();
    }
    if trimmed.contains("INVALID-VALUE") {
        return "NUT отклонил значение параметра".into();
    }
    if trimmed.contains("UNKNOWN-UPS") {
        return "ИБП с таким именем не найден в NUT".into();
    }
    if trimmed.contains("DATA-STALE") {
        return "Нет свежих данных от ИБП (DATA-STALE)".into();
    }
    if trimmed.contains("DRIVER-NOT-CONNECTED") {
        return "Драйвер NUT не подключён к ИБП".into();
    }
    if trimmed.contains("FAILED") {
        return "ИБП отклонил команду — прошивка не поддерживает её (или недоступна в текущем режиме)"
            .into();
    }
    if trimmed.contains("IGNORED") {
        return "ИБП проигнорировал команду (не поддерживается моделью)".into();
    }
    if trimmed.contains("INVALID-ARGUMENT") {
        return "ИБП отклонил аргумент команды (INVALID-ARGUMENT)".into();
    }
    format!("Ошибка NUT: {trimmed}")
}

fn connect_nut(link: &UpsLink) -> Result<(BufReader<TcpStream>, TcpStream), String> {
    let addr = format!("{}:{}", link.host, link.port)
        .to_socket_addrs()
        .map_err(|_| "Не удалось разрешить адрес сервера NUT".to_string())?
        .next()
        .ok_or_else(|| "Не найден адрес сервера NUT".to_string())?;
    let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|_| "Служба NUT не отвечает".to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(2_500)))
        .map_err(|_| "Не удалось настроить таймаут чтения NUT".to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_millis(800)))
        .map_err(|_| "Не удалось настроить таймаут записи NUT".to_string())?;
    let mut writer = stream
        .try_clone()
        .map_err(|_| "Не удалось открыть поток записи NUT".to_string())?;
    let mut reader = BufReader::new(stream);
    if !link.user.is_empty() {
        send_line(&mut writer, &format!("USERNAME {}\n", link.user))?;
        let user_resp = read_single_line(&mut reader)?;
        if user_resp.trim_start().starts_with("ERR ") {
            return Err(translate_nut_error(&user_resp));
        }
        send_line(&mut writer, &format!("PASSWORD {}\n", link.password))?;
        let pass_resp = read_single_line(&mut reader)?;
        if pass_resp.trim_start().starts_with("ERR ") {
            return Err(translate_nut_error(&pass_resp));
        }
    }
    Ok((reader, writer))
}

fn send_line(writer: &mut TcpStream, line: &str) -> Result<(), String> {
    writer
        .write_all(line.as_bytes())
        .and_then(|_| writer.flush())
        .map_err(|_| "Не удалось отправить запрос в NUT".to_string())
}

fn read_single_line(reader: &mut BufReader<TcpStream>) -> Result<String, String> {
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => Err("Служба NUT закрыла соединение".into()),
        Ok(_) => Ok(line),
        Err(_) => Err("Таймаут ответа от службы NUT".into()),
    }
}

fn read_block(
    reader: &mut BufReader<TcpStream>,
    writer: &mut TcpStream,
    command: &str,
    end_marker: &str,
) -> Result<String, ()> {
    send_line(writer, command).map_err(|_| ())?;
    let mut out = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim_start();
                if trimmed.starts_with("ERR ") {
                    return Err(());
                }
                out.push_str(&line);
                if trimmed.starts_with(end_marker) {
                    break;
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::TimedOut
                    || err.kind() == std::io::ErrorKind::WouldBlock =>
            {
                break;
            }
            Err(_) => return Err(()),
        }
    }
    Ok(out)
}

fn query(link: &UpsLink) -> Result<Option<UpsStatus>, ()> {
    let (mut reader, mut writer) = connect_nut(link).map_err(|_| ())?;
    let vars_text = read_block(
        &mut reader,
        &mut writer,
        &format!("LIST VAR {}\n", link.name),
        "END LIST VAR",
    )?;
    let cmds_text = read_block(
        &mut reader,
        &mut writer,
        &format!("LIST CMD {}\n", link.name),
        "END LIST CMD",
    )
    .unwrap_or_default();
    let rw_text = read_block(
        &mut reader,
        &mut writer,
        &format!("LIST RW {}\n", link.name),
        "END LIST RW",
    )
    .unwrap_or_default();
    Ok(parse_snapshot(&vars_text, &cmds_text, &rw_text))
}

fn query_vars_only(
    link: &UpsLink,
    cached_cmds: &[String],
    cached_rw: &[String],
) -> Result<Option<UpsStatus>, ()> {
    let (mut reader, mut writer) = connect_nut(link).map_err(|_| ())?;
    let vars_text = read_block(
        &mut reader,
        &mut writer,
        &format!("LIST VAR {}\n", link.name),
        "END LIST VAR",
    )?;
    let mut status = parse_snapshot(&vars_text, "", "");
    if let Some(ref mut item) = status {
        item.commands = cached_cmds.to_vec();
        item.rw_vars = cached_rw.to_vec();
    }
    Ok(status)
}

#[allow(dead_code)]
fn parse_list(text: &str) -> Option<UpsStatus> {
    parse_snapshot(text, "", "")
}

fn parse_snapshot(vars_text: &str, cmds_text: &str, rw_text: &str) -> Option<UpsStatus> {
    let vars = var_map(vars_text);
    let charge = vars.get("battery.charge")?.parse::<f64>().ok()?;
    if !(0.0..=100.0).contains(&charge) {
        return None;
    }
    let flags: Vec<&str> = vars
        .get("ups.status")
        .map(|status| status.split_whitespace().collect())
        .unwrap_or_default();
    let load = vars.get("ups.load").and_then(|value| value.parse::<f64>().ok());
    let nominal = vars
        .get("ups.realpower.nominal")
        .and_then(|value| value.parse::<f64>().ok());
    let watts = match (load, nominal) {
        (Some(load), Some(nominal)) if nominal > 0.0 => {
            Some((load * nominal / 100.0).round().clamp(0.0, 5000.0) as u16)
        }
        _ => None,
    };
    let on_battery = flags.contains(&"OB");
    Some(UpsStatus {
        charge: charge.round() as u8,
        online: flags.contains(&"OL") && !on_battery,
        on_battery,
        low_battery: flags.contains(&"LB"),
        overload: flags.contains(&"OVER"),
        boost: flags.contains(&"BOOST"),
        trim: flags.contains(&"TRIM"),
        calibrating: flags.contains(&"CAL"),
        bypass: flags.contains(&"BYPASS"),
        forced_shutdown: flags.contains(&"FSD"),
        replace_battery: flags.contains(&"RB"),
        voltage: number(&vars, "battery.voltage"),
        input_voltage: number(&vars, "input.voltage"),
        output_voltage: number(&vars, "output.voltage"),
        frequency: number(&vars, "input.frequency"),
        temperature: number(&vars, "ups.temperature"),
        load: load.map(|value| value.round().clamp(0.0, 100.0) as u8),
        watts,
        mfr: vars.get("ups.mfr").cloned().unwrap_or_default(),
        model: vars.get("ups.model").cloned().unwrap_or_default(),
        serial: vars.get("ups.serial").cloned().unwrap_or_default(),
        firmware: vars.get("ups.firmware").cloned().unwrap_or_default(),
        runtime_seconds: number(&vars, "battery.runtime").and_then(|value| {
            if value > 0.0 && value < 86_400.0 {
                Some(value.floor() as u32)
            } else {
                None
            }
        }),
        capacity_ah: number(&vars, "battery.capacity").filter(|value| *value > 0.0),
        beeper_status: opt_str(&vars, "ups.beeper.status"),
        input_voltage_fault: number(&vars, "input.voltage.fault"),
        ups_type: opt_str(&vars, "ups.type"),
        realpower_nominal: nominal
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value.round().clamp(0.0, 50_000.0) as u16),
        input_voltage_nominal: number(&vars, "input.voltage.nominal"),
        input_frequency_nominal: number(&vars, "input.frequency.nominal"),
        input_current_nominal: number(&vars, "input.current.nominal"),
        battery_voltage_nominal: number(&vars, "battery.voltage.nominal"),
        battery_voltage_high: number(&vars, "battery.voltage.high"),
        battery_voltage_low: number(&vars, "battery.voltage.low"),
        delay_shutdown: opt_u32(&vars, "ups.delay.shutdown"),
        delay_start: opt_u32(&vars, "ups.delay.start"),
        driver_name: opt_str(&vars, "driver.name"),
        driver_version: opt_str(&vars, "driver.version"),
        driver_subdriver: opt_str(&vars, "driver.parameter.subdriver"),
        driver_protocol: opt_str(&vars, "driver.version.data"),
        driver_state: opt_str(&vars, "driver.state"),
        driver_poll_interval: opt_u32(&vars, "driver.parameter.pollinterval"),
        driver_poll_freq: opt_u32(&vars, "driver.parameter.pollfreq"),
        vendor_id: opt_str(&vars, "ups.vendorid"),
        product_id: opt_str(&vars, "ups.productid"),
        commands: parse_cmds(cmds_text),
        rw_vars: parse_rw(rw_text),
    })
}

fn opt_str(vars: &HashMap<String, String>, key: &str) -> Option<String> {
    vars.get(key)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn opt_u32(vars: &HashMap<String, String>, key: &str) -> Option<u32> {
    number(vars, key)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.round() as u32)
}

fn number(vars: &HashMap<String, String>, key: &str) -> Option<f64> {
    vars.get(key)?.parse().ok()
}

fn var_map(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("VAR ") else {
            continue;
        };
        let mut parts = rest.splitn(3, ' ');
        let _ups = parts.next();
        let Some(key) = parts.next() else { continue };
        let Some(raw) = parts.next() else { continue };
        let value = raw.trim().trim_matches('"').replace("\\\"", "\"");
        map.insert(key.to_string(), value);
    }
    map
}

fn parse_cmds(text: &str) -> Vec<String> {
    let mut cmds = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("CMD ") else {
            continue;
        };
        let mut parts = rest.splitn(2, ' ');
        let _ups = parts.next();
        let Some(cmd) = parts.next() else { continue };
        let cmd = cmd.trim();
        if !cmd.is_empty() {
            cmds.push(cmd.to_string());
        }
    }
    cmds
}

fn parse_rw(text: &str) -> Vec<String> {
    let mut vars = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("RW ") else {
            continue;
        };
        let mut parts = rest.splitn(3, ' ');
        let _ups = parts.next();
        let Some(var) = parts.next() else { continue };
        let var = var.trim();
        if !var.is_empty() {
            vars.push(var.to_string());
        }
    }
    vars
}

#[cfg(test)]
mod tests {
    use super::{
        interpret_tracking_status, normalize_ups_link, parse_cmds, parse_list, parse_rw,
        parse_snapshot, parse_tracking_id, translate_nut_error, validate_command, validate_set_var,
        TrackingOutcome,
    };
    use crate::core::models::UpsLink;

    #[test]
    fn reads_online_exegate_snapshot() {
        let text = r#"BEGIN LIST VAR exegate
VAR exegate battery.charge "100"
VAR exegate battery.voltage "26.8"
VAR exegate input.voltage "220.0"
VAR exegate output.voltage "218.0"
VAR exegate input.frequency "50.0"
VAR exegate ups.temperature "20.8"
VAR exegate ups.load "20"
VAR exegate ups.realpower.nominal "1200"
VAR exegate ups.status "OL"
VAR exegate ups.mfr "ExeGate"
VAR exegate ups.model "SpecialPro Smart LLB-2000"
VAR exegate ups.firmware "V3.65"
END LIST VAR exegate
"#;
        let status = parse_list(text).expect("status");
        assert_eq!(status.charge, 100);
        assert!(status.online);
        assert!(!status.on_battery);
        assert!(!status.low_battery);
        assert!(!status.overload);
        assert_eq!(status.mfr, "ExeGate");
        let temperature = status.temperature.expect("temperature");
        assert!((temperature - 20.8).abs() < 0.05);
        assert_eq!(status.voltage, Some(26.8));
        assert_eq!(status.load, Some(20));
        assert_eq!(status.watts, Some(240));
        assert_eq!(status.model, "SpecialPro Smart LLB-2000");
    }

    #[test]
    fn parses_extra_vars_status_flags_cmds_and_rw() {
        let vars = r#"BEGIN LIST VAR exegate
VAR exegate battery.charge "98"
VAR exegate battery.voltage "27.0"
VAR exegate battery.voltage.high "26.00"
VAR exegate battery.voltage.low "20.80"
VAR exegate battery.voltage.nominal "24.0"
VAR exegate driver.name "nutdrv_qx"
VAR exegate driver.parameter.pollfreq "30"
VAR exegate driver.parameter.pollinterval "5"
VAR exegate driver.parameter.subdriver "cypress"
VAR exegate driver.state "quiet"
VAR exegate driver.version "2.8.5"
VAR exegate driver.version.data "Megatec 0.09"
VAR exegate input.current.nominal "5.0"
VAR exegate input.frequency "50.0"
VAR exegate input.frequency.nominal "50"
VAR exegate input.voltage "202.0"
VAR exegate input.voltage.fault "0.0"
VAR exegate input.voltage.nominal "220"
VAR exegate output.voltage "220.0"
VAR exegate ups.beeper.status "disabled"
VAR exegate ups.delay.shutdown "30"
VAR exegate ups.delay.start "180"
VAR exegate ups.load "47"
VAR exegate ups.productid "5161"
VAR exegate ups.realpower.nominal "1200"
VAR exegate ups.serial "        "
VAR exegate ups.status "OL BOOST CAL RB"
VAR exegate ups.type "offline / line interactive"
VAR exegate ups.vendorid "0665"
END LIST VAR exegate
"#;
        let cmds = r#"BEGIN LIST CMD exegate
CMD exegate beeper.toggle
CMD exegate test.battery.start.quick
END LIST CMD exegate
"#;
        let rw = r#"BEGIN LIST RW exegate
RW exegate ups.delay.shutdown "30"
RW exegate ups.delay.start "180"
END LIST RW exegate
"#;
        let status = parse_snapshot(vars, cmds, rw).expect("snapshot");
        assert!(status.online);
        assert!(status.boost);
        assert!(!status.trim);
        assert!(status.calibrating);
        assert!(!status.bypass);
        assert!(!status.forced_shutdown);
        assert!(status.replace_battery);
        assert_eq!(status.beeper_status.as_deref(), Some("disabled"));
        assert_eq!(status.input_voltage_fault, Some(0.0));
        assert_eq!(status.ups_type.as_deref(), Some("offline / line interactive"));
        assert_eq!(status.realpower_nominal, Some(1200));
        assert_eq!(status.input_voltage_nominal, Some(220.0));
        assert_eq!(status.input_frequency_nominal, Some(50.0));
        assert_eq!(status.input_current_nominal, Some(5.0));
        assert_eq!(status.battery_voltage_nominal, Some(24.0));
        assert_eq!(status.battery_voltage_high, Some(26.0));
        assert_eq!(status.battery_voltage_low, Some(20.8));
        assert_eq!(status.delay_shutdown, Some(30));
        assert_eq!(status.delay_start, Some(180));
        assert_eq!(status.driver_name.as_deref(), Some("nutdrv_qx"));
        assert_eq!(status.driver_version.as_deref(), Some("2.8.5"));
        assert_eq!(status.driver_subdriver.as_deref(), Some("cypress"));
        assert_eq!(status.driver_protocol.as_deref(), Some("Megatec 0.09"));
        assert_eq!(status.driver_state.as_deref(), Some("quiet"));
        assert_eq!(status.driver_poll_interval, Some(5));
        assert_eq!(status.driver_poll_freq, Some(30));
        assert_eq!(status.vendor_id.as_deref(), Some("0665"));
        assert_eq!(status.product_id.as_deref(), Some("5161"));
        assert_eq!(status.commands, vec!["beeper.toggle", "test.battery.start.quick"]);
        assert_eq!(status.rw_vars, vec!["ups.delay.shutdown", "ups.delay.start"]);
        assert_eq!(parse_cmds(cmds).len(), 2);
        assert_eq!(parse_rw(rw).len(), 2);
    }

    #[test]
    fn validates_commands_and_rw_vars() {
        assert_eq!(validate_command("beeper.toggle", None).unwrap(), ("beeper.toggle", None));
        assert_eq!(
            validate_command("test.battery.start.quick", None).unwrap(),
            ("test.battery.start.quick", None)
        );
        assert_eq!(
            validate_command("test.battery.start", Some("10")).unwrap(),
            ("test.battery.start", Some("10".into()))
        );
        assert!(validate_command("test.battery.start", Some("0")).is_err());
        assert!(validate_command("test.battery.start", Some("100")).is_err());
        assert!(validate_command("beeper.toggle", Some("10")).is_err());
        assert!(validate_command("driver.killpower", None).is_err());
        assert!(validate_command("beeper.toggle\n", None).is_err());

        assert_eq!(validate_set_var("ups.delay.shutdown", "45").unwrap(), ("ups.delay.shutdown", 45));
        assert_eq!(validate_set_var("ups.delay.start", "0").unwrap(), ("ups.delay.start", 0));
        assert!(validate_set_var("ups.delay.shutdown", "3601").is_err());
        assert!(validate_set_var("driver.debug", "1").is_err());
        assert!(validate_set_var("ups.delay.start", "abc").is_err());
    }

    #[test]
    fn parses_and_interprets_tracking() {
        assert_eq!(parse_tracking_id("OK TRACKING abc-123\n"), Some("abc-123"));
        assert_eq!(parse_tracking_id("OK\n"), None);
        assert_eq!(parse_tracking_id("OK TRACKING   \n"), None);

        assert_eq!(
            interpret_tracking_status("SUCCESS\n", "Команда выполнена"),
            TrackingOutcome::Done(Ok("Команда выполнена".into()))
        );
        assert_eq!(interpret_tracking_status("PENDING\n", "Команда выполнена"), TrackingOutcome::Pending);
        assert_eq!(
            interpret_tracking_status("UNKNOWN\n", "Команда выполнена"),
            TrackingOutcome::Done(Ok("Команда отправлена в NUT".into()))
        );
        assert!(matches!(
            interpret_tracking_status("FAILED\n", "Команда выполнена"),
            TrackingOutcome::Done(Err(msg)) if msg.contains("FAILED")
        ));
        assert!(matches!(
            interpret_tracking_status("IGNORED\n", "Команда выполнена"),
            TrackingOutcome::Done(Err(msg)) if msg.contains("проигнорировал")
        ));
        assert!(matches!(
            interpret_tracking_status("INVALID-ARGUMENT\n", "Команда выполнена"),
            TrackingOutcome::Done(Err(msg)) if msg.contains("INVALID-ARGUMENT")
        ));
    }

    #[test]
    fn maps_nut_errors_to_russian() {
        assert!(translate_nut_error("ERR ACCESS-DENIED\n").contains("upsd.users"));
        assert!(translate_nut_error("ERR CMD-NOT-SUPPORTED\n").contains("не поддерживает"));
        assert!(translate_nut_error("ERR READONLY\n").contains("только для чтения"));
        assert!(translate_nut_error("ERR UNKNOWN-UPS\n").contains("не найден"));
        assert!(translate_nut_error("ERR FAILED\n").contains("отклонил команду"));
        assert!(translate_nut_error("ERR IGNORED\n").contains("проигнорировал"));
        assert!(translate_nut_error("ERR INVALID-ARGUMENT\n").contains("INVALID-ARGUMENT"));
    }

    #[test]
    fn rejects_a_name_with_a_space_and_keeps_defaults() {
        let err = normalize_ups_link(UpsLink {
            name: "exe gate".into(),
            ..UpsLink::default()
        })
        .expect_err("name");
        assert!(err.contains("Имя"));
        let link = normalize_ups_link(UpsLink {
            poll_ms: 500,
            ..UpsLink::default()
        })
        .expect("poll");
        assert_eq!(link.poll_ms, 1_000);
        assert_eq!(link.port, 3493);
        assert_eq!(link.name, "exegate");
    }

    #[test]
    fn marks_battery_and_low() {
        let text = "VAR exegate battery.charge \"40\"\nVAR exegate ups.status \"OB LB\"\n";
        let status = parse_list(text).expect("status");
        assert!(status.on_battery);
        assert!(status.low_battery);
        assert_eq!(status.watts, None);
    }

    #[test]
    fn hides_when_charge_is_missing() {
        assert!(parse_list("VAR exegate ups.status \"OL\"\n").is_none());
    }
}
