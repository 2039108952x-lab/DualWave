//! LAN peer discovery via UDP broadcast + multicast fallback (no external Bonjour needed).
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use protocol::DiscoveryBeacon;

pub const DISCOVERY_PORT: u16 = 47_880;
pub const DISCOVERY_MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 88);
const PEER_TTL: Duration = Duration::from_secs(6);

#[derive(Clone, Debug)]
pub struct DiscoveredPeer {
    pub beacon: DiscoveryBeacon,
    pub ip: IpAddr,
    pub last_seen_ms_ago: u64,
}

struct PeerRecord {
    beacon: DiscoveryBeacon,
    ip: IpAddr,
    seen_at: Instant,
}

/// Detects the primary outbound LAN IPv4 address without sending any network traffic.
pub fn detect_local_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.168.1.1:80")
        .or_else(|_| sock.connect("8.8.8.8:80"))
        .ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
        _ => None,
    }
}

pub struct DiscoveryService {
    stop: Arc<AtomicBool>,
    peers: Arc<RwLock<HashMap<u32, PeerRecord>>>,
    beacon: Arc<RwLock<DiscoveryBeacon>>,
    tx_handle: Option<JoinHandle<()>>,
    rx_handle: Option<JoinHandle<()>>,
}

impl DiscoveryService {
    pub fn start(local_beacon: DiscoveryBeacon, port: u16) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let peers = Arc::new(RwLock::new(HashMap::new()));
        let beacon = Arc::new(RwLock::new(local_beacon));

        // Receiver socket (best-effort bind; if port occupied, fall back to ephemeral)
        let rx_sock = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
            .or_else(|_| UdpSocket::bind("0.0.0.0:0"))?;
        let _ = rx_sock.set_broadcast(true);
        let _ = rx_sock.join_multicast_v4(&DISCOVERY_MULTICAST_V4, &Ipv4Addr::UNSPECIFIED);
        rx_sock.set_read_timeout(Some(Duration::from_millis(250)))?;

        let tx_sock = UdpSocket::bind("0.0.0.0:0")?;
        let _ = tx_sock.set_broadcast(true);

        let stop_rx = Arc::clone(&stop);
        let peers_rx = Arc::clone(&peers);
        let beacon_rx = Arc::clone(&beacon);
        let rx_handle = thread::Builder::new()
            .name("dw-discovery-rx".into())
            .spawn(move || {
                let mut buf = [0u8; 2048];
                while !stop_rx.load(Ordering::Relaxed) {
                    if let Ok((n, src)) = rx_sock.recv_from(&mut buf) {
                        if let Ok(b) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..n]) {
                            let my_id = beacon_rx.read().device_id;
                            if b.device_id != my_id {
                                peers_rx.write().insert(
                                    b.device_id,
                                    PeerRecord {
                                        beacon: b,
                                        ip: src.ip(),
                                        seen_at: Instant::now(),
                                    },
                                );
                            }
                        }
                    }
                    // Expire stale peers
                    let now = Instant::now();
                    peers_rx
                        .write()
                        .retain(|_, r| now.duration_since(r.seen_at) <= PEER_TTL);
                }
            })?;

        let stop_tx = Arc::clone(&stop);
        let beacon_tx = Arc::clone(&beacon);
        let bcast_addr = SocketAddr::from((Ipv4Addr::BROADCAST, port));
        let mcast_addr = SocketAddr::from((DISCOVERY_MULTICAST_V4, port));
        let tx_handle = thread::Builder::new()
            .name("dw-discovery-tx".into())
            .spawn(move || {
                while !stop_tx.load(Ordering::Relaxed) {
                    if let Ok(payload) = serde_json::to_vec(&*beacon_tx.read()) {
                        let _ = tx_sock.send_to(&payload, bcast_addr);
                        let _ = tx_sock.send_to(&payload, mcast_addr);
                    }
                    for _ in 0..15 {
                        if stop_tx.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })?;

        Ok(Self {
            stop,
            peers,
            beacon,
            tx_handle: Some(tx_handle),
            rx_handle: Some(rx_handle),
        })
    }

    pub fn update_beacon(&self, updated: DiscoveryBeacon) {
        *self.beacon.write() = updated;
    }

    pub fn list_peers(&self) -> Vec<DiscoveredPeer> {
        let now = Instant::now();
        self.peers
            .read()
            .values()
            .filter(|r| now.duration_since(r.seen_at) <= PEER_TTL)
            .map(|r| DiscoveredPeer {
                beacon: r.beacon.clone(),
                ip: r.ip,
                last_seen_ms_ago: now.duration_since(r.seen_at).as_millis() as u64,
            })
            .collect()
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.tx_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.rx_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for DiscoveryService {
    fn drop(&mut self) {
        self.stop();
    }
}
