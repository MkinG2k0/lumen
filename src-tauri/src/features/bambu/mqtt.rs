pub(super) fn connect_packet(client: &str, user: &str, pass: &str) -> Vec<u8> {
    let mut body = Vec::new();
    put_str(&mut body, "MQTT");
    body.push(4);
    body.push(0xC2);
    body.extend_from_slice(&30u16.to_be_bytes());
    put_str(&mut body, client);
    put_str(&mut body, user);
    put_str(&mut body, pass);
    frame(0x10, &body)
}

pub(super) fn subscribe(topic: &str, packet_id: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&packet_id.to_be_bytes());
    put_str(&mut body, topic);
    body.push(0);
    frame(0x82, &body)
}

pub(super) fn publish_packet(topic: &str, payload: &str) -> Vec<u8> {
    let mut body = Vec::new();
    put_str(&mut body, topic);
    body.extend_from_slice(payload.as_bytes());
    frame(0x30, &body)
}

fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend(remaining(body.len()));
    out.extend_from_slice(body);
    out
}

fn put_str(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn remaining(mut len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out
}

// An incremental decoder preserves partial TLS reads across timeouts.
pub(super) const MAX_FRAME: usize = 512 * 1024;
pub(super) fn take_packet(bytes: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, &'static str> {
    if bytes.len() < 2 {
        return Ok(None);
    }
    let mut len = 0usize;
    let mut mul = 1usize;
    for i in 1..=4 {
        let Some(&v) = bytes.get(i) else {
            return Ok(None);
        };
        len += (v & 127) as usize * mul;
        if len > MAX_FRAME {
            return Err("MQTT: слишком большой пакет");
        }
        if v & 128 == 0 {
            let start = i + 1;
            if bytes.len() < start + len {
                return Ok(None);
            }
            let kind = bytes[0];
            let body = bytes[start..start + len].to_vec();
            bytes.drain(..start + len);
            return Ok(Some((kind, body)));
        }
        mul *= 128;
    }
    Err("MQTT: неверный пакет")
}
pub(super) fn report<'a>(kind: u8, body: &'a [u8], topic: &str) -> Option<&'a [u8]> {
    // Subscription is QoS 0. Ignore unexpected QoS/other topics.
    if kind & 0xF6 != 0x30 || body.len() < 2 {
        return None;
    }
    let len = u16::from_be_bytes([body[0], body[1]]) as usize;
    let end = 2 + len;
    if body.get(2..end)? != topic.as_bytes() {
        return None;
    }
    body.get(end..)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragments_multiple_frames_topics_and_invalid_lengths() {
        let frame = publish_packet("device/123/report", &"x".repeat(150));
        let mut input = frame[..4].to_vec();
        assert!(take_packet(&mut input).unwrap().is_none());
        input.extend_from_slice(&frame[4..]);
        input.extend_from_slice(&[0xD0, 0]);
        let (kind, payload) = take_packet(&mut input).unwrap().unwrap();
        assert_eq!(
            report(kind, &payload, "device/123/report").unwrap().len(),
            150
        );
        assert!(report(kind, &payload, "device/999/report").is_none());
        assert!(report(kind | 2, &payload, "device/123/report").is_none());
        assert_eq!(take_packet(&mut input).unwrap(), Some((0xD0, vec![])));
        assert!(take_packet(&mut vec![0x30, 0xff, 0xff, 0xff, 0xff]).is_err());
    }
}
