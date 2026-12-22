use super::telemetry::{merge_at, PrintNow};
use super::{mqtt, now_ms, BambuConfig, BambuSnapshot};
use native_tls::TlsConnector;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

pub(super) fn session(
    cfg: &BambuConfig,
    is_current: impl Fn() -> bool,
    emit: impl FnMut(BambuSnapshot),
) -> Result<(), &'static str> {
    let address = cfg.address()?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(4))
        .map_err(|_| "Принтер недоступен. Проверьте IP, сеть и доступность локального MQTT.")?;
    tcp.set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| "Ошибка сети")?;
    tcp.set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| "Ошибка сети")?;
    if !is_current() {
        return Ok(());
    }
    // Printers use local certificates not covered by the OS trust store.
    // Keep this compatibility behavior confined to the validated private IP.
    let connector = TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|_| "Не удалось создать TLS")?;
    let mut stream = connector
        .connect(&cfg.host, tcp)
        .map_err(|_| "Ошибка TLS при подключении к принтеру")?;
    if !is_current() {
        return Ok(());
    }
    monitor_stream(&mut stream, cfg, is_current, emit)
}

fn monitor_stream(
    stream: &mut (impl Read + Write),
    cfg: &BambuConfig,
    is_current: impl Fn() -> bool,
    mut emit: impl FnMut(BambuSnapshot),
) -> Result<(), &'static str> {
    if !is_current() {
        return Ok(());
    }
    stream
        .write_all(&mqtt::connect_packet(
            &format!("lumen-bambu-{}", std::process::id()),
            "bblp",
            &cfg.code,
        ))
        .map_err(|_| "Не удалось отправить запрос MQTT")?;
    let mut buffer = Vec::new();
    let mut read = [0u8; 8192];
    let topic = format!("device/{}/report", cfg.serial);
    let request = format!("device/{}/request", cfg.serial);
    let push = mqtt::publish_packet(
        &request,
        r#"{"pushing":{"sequence_id":"0","command":"pushall"}}"#,
    );
    let mut stage = 0;
    let mut deadline = Instant::now() + Duration::from_secs(10);
    let mut sent = Instant::now();
    let mut last_report = Instant::now();
    let mut last_push = Instant::now();
    let mut print = PrintNow::default();
    while is_current() {
        while let Some((kind, body)) = mqtt::take_packet(&mut buffer)? {
            if !is_current() {
                return Ok(());
            }
            match stage {
                0 if kind == 0x20 => {
                    if body.len() != 2 || body[1] != 0 {
                        return Err("MQTT: проверьте код доступа LAN");
                    }
                    stream
                        .write_all(&mqtt::subscribe(&topic, 1))
                        .map_err(|_| "Не удалось подписаться на принтер")?;
                    sent = Instant::now();
                    stage = 1;
                    deadline = Instant::now() + Duration::from_secs(10);
                }
                1 if kind == 0x90 => {
                    if body.as_slice() != [0, 1, 0] {
                        return Err("MQTT: принтер отклонил подписку");
                    }
                    stream
                        .write_all(&push)
                        .map_err(|_| "Не удалось запросить состояние принтера")?;
                    sent = Instant::now();
                    stage = 2;
                    last_report = Instant::now();
                    last_push = Instant::now();
                    emit(BambuSnapshot::status("waiting", None));
                }
                2 => {
                    if let Some(payload) = mqtt::report(kind, &body, &topic) {
                        if let Ok(value) = serde_json::from_slice(payload) {
                            let received_at = now_ms();
                            if merge_at(&mut print, &value, received_at) {
                                last_report = Instant::now();
                                emit(BambuSnapshot {
                                    connection: "online",
                                    message: None,
                                    updated_at: Some(received_at),
                                    print: Some(print.clone()),
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if stage != 2 && Instant::now() >= deadline {
            return Err("Принтер не ответил на MQTT");
        }
        if stage == 2 && last_report.elapsed() >= Duration::from_secs(35) {
            return Err("Нет свежих данных. Проверьте серийный номер и доступность отчётов MQTT.");
        }
        if stage == 2
            && last_report.elapsed() >= Duration::from_secs(20)
            && last_push.elapsed() >= Duration::from_secs(20)
        {
            stream
                .write_all(&push)
                .map_err(|_| "Не удалось обновить состояние принтера")?;
            sent = Instant::now();
            last_push = sent;
        }
        if stage == 2 && sent.elapsed() >= Duration::from_secs(15) {
            stream
                .write_all(&[0xC0, 0])
                .map_err(|_| "Соединение прервано")?;
            sent = Instant::now();
        }
        match stream.read(&mut read) {
            Ok(0) => return Err("Принтер закрыл соединение"),
            Ok(n) => {
                if buffer.len() + n > mqtt::MAX_FRAME + read.len() + 5 {
                    return Err("MQTT: переполнение буфера");
                }
                buffer.extend_from_slice(&read[..n]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err("Соединение прервано"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Wire {
        input: std::io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Wire {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let count = buf.len().min(7);
            self.input.read(&mut buf[..count])
        }
    }
    impl Write for Wire {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn config() -> BambuConfig {
        BambuConfig {
            host: "192.168.1.50".into(),
            serial: "TEST".into(),
            code: "12345678".into(),
        }
    }
    #[test]
    fn fake_mqtt_reports_status_then_disconnects_without_control_commands() {
        let cfg = config();
        let mut input = vec![0x20, 2, 0, 0, 0x90, 3, 0, 1, 0];
        input.extend(mqtt::publish_packet(
            "device/OTHER/report",
            r#"{"print":{"mc_percent":99}}"#,
        ));
        input.extend(mqtt::publish_packet("device/TEST/report",r#"{"print":{"gcode_state":"RUNNING","mc_percent":42,"mc_remaining_time":90,"subtask_name":"demo","nozzle_temper":215}}"#));
        input.extend(mqtt::publish_packet(
            "device/TEST/report",
            r#"{"print":{"mc_percent":43}}"#,
        ));
        let mut wire = Wire {
            input: std::io::Cursor::new(input),
            output: vec![],
        };
        let mut events = Vec::new();
        assert_eq!(
            monitor_stream(&mut wire, &cfg, || true, |s| events.push(s)),
            Err("Принтер закрыл соединение")
        );
        assert_eq!(
            events.iter().map(|s| s.connection).collect::<Vec<_>>(),
            ["waiting", "online", "online"]
        );
        let p = events.last().unwrap().print.as_ref().unwrap();
        assert_eq!(
            (p.pct, p.left, p.nozzle, p.name.as_str()),
            (Some(43), Some(90), Some(215.0), "demo")
        );
        let mut packets = vec![];
        while let Some(packet) = mqtt::take_packet(&mut wire.output).unwrap() {
            packets.push(packet);
        }
        assert_eq!(
            packets.iter().map(|p| p.0).collect::<Vec<_>>(),
            [0x10, 0x82, 0x30]
        );
        let request = mqtt::report(packets[2].0, &packets[2].1, "device/TEST/request").unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(request).unwrap()["pushing"]["command"],
            "pushall"
        );
    }
    #[test]
    fn wrong_code_and_cancel_do_not_subscribe() {
        let cfg = config();
        let mut wire = Wire {
            input: std::io::Cursor::new(vec![0x20, 2, 0, 5]),
            output: vec![],
        };
        assert!(monitor_stream(&mut wire, &cfg, || true, |_| panic!("no telemetry")).is_err());
        assert_eq!(
            mqtt::take_packet(&mut wire.output).unwrap().unwrap().0,
            0x10
        );
        assert!(wire.output.is_empty());
        assert!(monitor_stream(&mut wire, &cfg, || false, |_| panic!("no telemetry")).is_ok());
        assert!(wire.output.is_empty());
    }
}
