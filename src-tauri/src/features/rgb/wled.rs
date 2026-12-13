use std::collections::HashMap;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const DRGB_MODE: u8 = 2;
const DNRGB_MODE: u8 = 4;
const DRGB_MAX_LEDS: usize = 490;
const DNRGB_CHUNK_LEDS: usize = 489;
const FAILED_RESOLVE_RETRY: Duration = Duration::from_secs(5);

pub fn encode_wled_packets(leds: &[[u8; 3]], timeout_secs: u8) -> Vec<Vec<u8>> {
    if leds.is_empty() {
        return Vec::new();
    }
    let timeout = timeout_secs.max(1);
    if leds.len() <= DRGB_MAX_LEDS {
        let mut pkt = Vec::with_capacity(2 + leds.len() * 3);
        pkt.push(DRGB_MODE);
        pkt.push(timeout);
        for rgb in leds {
            pkt.extend_from_slice(rgb);
        }
        return vec![pkt];
    }

    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset < leds.len() {
        let end = (offset + DNRGB_CHUNK_LEDS).min(leds.len());
        let chunk = &leds[offset..end];
        let mut pkt = Vec::with_capacity(4 + chunk.len() * 3);
        pkt.push(DNRGB_MODE);
        pkt.push(timeout);
        let start = offset.min(u16::MAX as usize) as u16;
        pkt.extend_from_slice(&start.to_be_bytes());
        for rgb in chunk {
            pkt.extend_from_slice(rgb);
        }
        out.push(pkt);
        offset = end;
    }
    out
}

enum CachedAddr {
    Resolved(SocketAddr),
    Failed(Instant),
}

pub struct WledSender {
    socket: Option<UdpSocket>,
    addr_cache: Mutex<HashMap<(String, u16), CachedAddr>>,
}

impl WledSender {
    pub fn new() -> Self {
        let socket = UdpSocket::bind("0.0.0.0:0").ok();
        if let Some(s) = &socket {
            let _ = s.set_nonblocking(true);
        }
        Self {
            socket,
            addr_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn clear_cache(&self) {
        if let Ok(mut cache) = self.addr_cache.lock() {
            cache.clear();
        }
    }

    fn resolve(&self, host: &str, port: u16) -> Option<SocketAddr> {
        let key = (host.to_string(), port);
        let now = Instant::now();
        if let Ok(cache) = self.addr_cache.lock() {
            match cache.get(&key) {
                Some(CachedAddr::Resolved(addr)) => return Some(*addr),
                Some(CachedAddr::Failed(ts)) if now.duration_since(*ts) < FAILED_RESOLVE_RETRY => {
                    return None;
                }
                _ => {}
            }
        }
        let resolved = format!("{host}:{port}")
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.next());
        if let Ok(mut cache) = self.addr_cache.lock() {
            let entry = match resolved {
                Some(addr) => CachedAddr::Resolved(addr),
                None => CachedAddr::Failed(now),
            };
            cache.insert(key, entry);
        }
        resolved
    }

    pub fn send(&self, host: &str, port: u16, leds: &[[u8; 3]]) {
        let Some(sock) = &self.socket else {
            return;
        };
        let Some(addr) = self.resolve(host, port) else {
            return;
        };
        for pkt in encode_wled_packets(leds, 2) {
            let _ = sock.send_to(&pkt, addr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_drgb_under_490_leds_and_chunks_dnrgb_over_490() {
        let short = vec![[1, 2, 3]; 60];
        let pkts = encode_wled_packets(&short, 2);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0][0], 2);
        assert_eq!(pkts[0].len(), 2 + 60 * 3);

        let long = vec![[9, 8, 7]; 600];
        let chunked = encode_wled_packets(&long, 2);
        assert_eq!(chunked.len(), 2);
        assert_eq!(chunked[0][0], 4);
        assert_eq!(u16::from_be_bytes([chunked[0][2], chunked[0][3]]), 0);
        assert_eq!(u16::from_be_bytes([chunked[1][2], chunked[1][3]]), 489);
    }

    #[test]
    fn failed_resolve_is_not_cached_as_resolved() {
        let sender = WledSender::new();
        assert!(sender.resolve("nonexistent.invalid.local", 21324).is_none());
        let cache = sender.addr_cache.lock().unwrap();
        let entry = cache.get(&("nonexistent.invalid.local".to_string(), 21324));
        assert!(matches!(entry, Some(CachedAddr::Failed(_))));
    }
}
