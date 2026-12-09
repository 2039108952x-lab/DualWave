//! Encrypted multi-peer control (TCP) and audio data (UDP + USB TCP tunnel) session engine.
//! Supports v2 star-topology rooms (1 Hub + up to 5 Sources, max 6 devices), per-device AEAD
//! demuxing, automatic `PairRedirect` from non-Hub members, and live disconnect detection.
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::{Mutex, RwLock};
use protocol::{
    compute_pin_proof, decode_control_body, encode_control_frame, generate_pairing_pin,
    verify_peer_signature, AudioFrameHeader, CodecId, ControlMessage, CryptoError, DeviceIdentity,
    DevicePlatform, EphemeralKeyPair, RedirectTarget, SessionCipher, TransportKind, FRAME_MAGIC,
    MAX_ROOM_MEMBERS, PROTOCOL_VERSION,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::discovery::detect_local_lan_ipv4;

pub const DEFAULT_CTRL_PORT: u16 = 47_881;
pub const DEFAULT_AUDIO_UDP_PORT: u16 = 47_882;
pub const DEFAULT_USB_AUDIO_TCP_PORT: u16 = 47_883;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("crypto error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("pairing rejected: {0}")]
    PairingRejected(String),
    #[error("not connected to peer")]
    NotConnected,
    #[error("protocol error: {0}")]
    Protocol(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrustedPeer {
    pub device_id: u32,
    pub device_name: String,
    pub pubkey_hex: String,
}

#[derive(Clone, Debug)]
pub struct ReceivedAudioFrame {
    pub header: AudioFrameHeader,
    pub payload: Vec<u8>,
    pub transport: TransportKind,
}

#[derive(Clone, Debug)]
pub struct PeerLinkInfo {
    pub peer_device_id: u32,
    pub peer_name: String,
    pub platform: DevicePlatform,
    pub pubkey_hex: String,
    pub ctrl_addr: SocketAddr,
    pub lan_ip: String,
    pub peer_ctrl_port: u16,
    pub audio_udp_addr: SocketAddr,
    pub transport: TransportKind,
    /// `true` when the remote peer connected inbound to our listening socket;
    /// `false` when we initiated the outbound TCP connection to the peer.
    pub is_inbound: bool,
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn now_unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

fn read_control_frame(stream: &mut TcpStream) -> std::io::Result<ControlMessage> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > 256 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "control frame length out of bounds",
        ));
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body)?;
    decode_control_body(&body)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
}

fn write_control_frame(stream: &mut TcpStream, msg: &ControlMessage) -> Result<(), TransportError> {
    let framed = encode_control_frame(msg)?;
    stream.write_all(&framed)?;
    stream.flush()?;
    Ok(())
}

fn shutdown_peer(peer: &ActivePeer) {
    let _ = peer.ctrl_tx.lock().shutdown(Shutdown::Both);
    if let Some(usb) = peer.usb_audio_tx.lock().take() {
        let _ = usb.shutdown(Shutdown::Both);
    }
}

pub type AudioCallback = Arc<dyn Fn(ReceivedAudioFrame) + Send + Sync>;
pub type ControlCallback = Arc<dyn Fn(u32, ControlMessage) + Send + Sync>;
pub type ConnectedCallback = Arc<dyn Fn(PeerLinkInfo) + Send + Sync>;
pub type DisconnectedCallback = Arc<dyn Fn(u32) + Send + Sync>;

struct ActivePeer {
    info: PeerLinkInfo,
    cipher: SessionCipher,
    ctrl_tx: Arc<Mutex<TcpStream>>,
    usb_audio_tx: Arc<Mutex<Option<TcpStream>>>,
}

/// Symmetric encrypted multi-peer transport node usable on Windows and Android.
pub struct TransportNode {
    identity: DeviceIdentity,
    device_name: Arc<RwLock<String>>,
    platform: DevicePlatform,
    ctrl_port: u16,
    audio_udp_port: u16,
    usb_audio_tcp_port: u16,
    udp_sock: Arc<UdpSocket>,
    pairing_pin: Arc<RwLock<String>>,
    redirect_target: Arc<RwLock<Option<RedirectTarget>>>,
    trusted_peers: Arc<RwLock<HashMap<u32, TrustedPeer>>>,
    peers: Arc<RwLock<HashMap<u32, ActivePeer>>>,
    tx_audio_seq: AtomicU32,
    tx_heartbeat_seq: AtomicU32,
    stop: Arc<AtomicBool>,
    on_audio: Arc<RwLock<Option<AudioCallback>>>,
    on_control: Arc<RwLock<Option<ControlCallback>>>,
    on_connected: Arc<RwLock<Option<ConnectedCallback>>>,
    on_disconnected: Arc<RwLock<Option<DisconnectedCallback>>>,
    threads: Vec<JoinHandle<()>>,
}

impl TransportNode {
    /// Binds TCP control listener, UDP audio socket, and USB-audio TCP listener.
    /// Pass `0` for any port to bind an ephemeral port (ideal for tests).
    pub fn start(
        identity: DeviceIdentity,
        platform: DevicePlatform,
        ctrl_port: u16,
        audio_udp_port: u16,
        usb_audio_tcp_port: u16,
    ) -> Result<Self, TransportError> {
        let ctrl_listener = TcpListener::bind(("0.0.0.0", ctrl_port))?;
        ctrl_listener.set_nonblocking(true)?;
        let actual_ctrl_port = ctrl_listener.local_addr()?.port();

        let udp_sock = UdpSocket::bind(("0.0.0.0", audio_udp_port))?;
        udp_sock.set_read_timeout(Some(Duration::from_millis(100)))?;
        let actual_udp_port = udp_sock.local_addr()?.port();
        let udp_sock = Arc::new(udp_sock);

        let usb_listener = TcpListener::bind(("0.0.0.0", usb_audio_tcp_port))?;
        usb_listener.set_nonblocking(true)?;
        let actual_usb_port = usb_listener.local_addr()?.port();

        let device_name = Arc::new(RwLock::new(identity.device_name.clone()));
        let pairing_pin = Arc::new(RwLock::new(generate_pairing_pin()));
        let redirect_target: Arc<RwLock<Option<RedirectTarget>>> = Arc::new(RwLock::new(None));
        let trusted_peers = Arc::new(RwLock::new(HashMap::new()));
        let peers: Arc<RwLock<HashMap<u32, ActivePeer>>> = Arc::new(RwLock::new(HashMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let on_audio: Arc<RwLock<Option<AudioCallback>>> = Arc::new(RwLock::new(None));
        let on_control: Arc<RwLock<Option<ControlCallback>>> = Arc::new(RwLock::new(None));
        let on_connected: Arc<RwLock<Option<ConnectedCallback>>> = Arc::new(RwLock::new(None));
        let on_disconnected: Arc<RwLock<Option<DisconnectedCallback>>> =
            Arc::new(RwLock::new(None));

        let mut threads = Vec::new();

        // 1. Multi-peer UDP Audio Receiver Thread (O(1) AEAD lookup by header.device_id)
        {
            let stop_c = Arc::clone(&stop);
            let sock_c = Arc::clone(&udp_sock);
            let peers_c = Arc::clone(&peers);
            let cb_c = Arc::clone(&on_audio);
            threads.push(
                thread::Builder::new()
                    .name("dw-audio-udp-rx".into())
                    .spawn(move || {
                        let mut buf = [0u8; 4096];
                        while !stop_c.load(Ordering::Relaxed) {
                            if let Ok((n, _src)) = sock_c.recv_from(&mut buf) {
                                let Ok(hdr) = AudioFrameHeader::decode(&buf[..n]) else {
                                    continue;
                                };
                                let cipher_opt = peers_c
                                    .read()
                                    .get(&hdr.device_id)
                                    .map(|p| p.cipher.clone());
                                if let Some(cipher) = cipher_opt {
                                    if let Ok((header, payload)) = cipher.open_frame(&buf[..n]) {
                                        if let Some(cb) = cb_c.read().clone() {
                                            cb(ReceivedAudioFrame {
                                                header,
                                                payload,
                                                transport: TransportKind::LanWifi,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    })?,
            );
        }

        // 2. Multi-peer USB Audio TCP Receiver Thread (spawns reader per attached USB stream)
        {
            let stop_c = Arc::clone(&stop);
            let peers_c = Arc::clone(&peers);
            let cb_c = Arc::clone(&on_audio);
            threads.push(
                thread::Builder::new()
                    .name("dw-audio-usb-rx".into())
                    .spawn(move || {
                        while !stop_c.load(Ordering::Relaxed) {
                            match usb_listener.accept() {
                                Ok((mut stream, _)) => {
                                    let _ = stream.set_nonblocking(false);
                                    let _ = stream.set_nodelay(true);
                                    let _ =
                                        stream.set_read_timeout(Some(Duration::from_millis(150)));
                                    let stop_p = Arc::clone(&stop_c);
                                    let peers_p = Arc::clone(&peers_c);
                                    let cb_p = Arc::clone(&cb_c);
                                    let _ = thread::Builder::new()
                                        .name("dw-audio-usb-peer".into())
                                        .spawn(move || {
                                            let mut len_buf = [0u8; 2];
                                            let mut pkt = Vec::with_capacity(2048);
                                            while !stop_p.load(Ordering::Relaxed) {
                                                match stream.read_exact(&mut len_buf) {
                                                    Ok(()) => {
                                                        let sz =
                                                            u16::from_be_bytes(len_buf) as usize;
                                                        if sz == 0 || sz > 4096 {
                                                            break;
                                                        }
                                                        pkt.resize(sz, 0);
                                                        if stream.read_exact(&mut pkt).is_err() {
                                                            break;
                                                        }
                                                        let Ok(hdr) = AudioFrameHeader::decode(&pkt)
                                                        else {
                                                            continue;
                                                        };
                                                        let cipher_opt = peers_p
                                                            .read()
                                                            .get(&hdr.device_id)
                                                            .map(|p| p.cipher.clone());
                                                        if let Some(cipher) = cipher_opt {
                                                            if let Ok((header, payload)) =
                                                                cipher.open_frame(&pkt)
                                                            {
                                                                if let Some(cb) =
                                                                    cb_p.read().clone()
                                                                {
                                                                    cb(ReceivedAudioFrame {
                                                                        header,
                                                                        payload,
                                                                        transport:
                                                                            TransportKind::UsbWired,
                                                                    });
                                                                }
                                                            }
                                                        }
                                                    }
                                                    Err(e)
                                                        if e.kind()
                                                            == std::io::ErrorKind::WouldBlock
                                                            || e.kind()
                                                                == std::io::ErrorKind::TimedOut =>
                                                    {
                                                        continue;
                                                    }
                                                    Err(_) => break,
                                                }
                                            }
                                        });
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(50));
                                }
                                Err(_) => thread::sleep(Duration::from_millis(100)),
                            }
                        }
                    })?,
            );
        }

        // 3. TCP Control Accept & Handshake Thread
        {
            let stop_c = Arc::clone(&stop);
            let id_c = identity.clone();
            let name_c = Arc::clone(&device_name);
            let pin_c = Arc::clone(&pairing_pin);
            let redir_c = Arc::clone(&redirect_target);
            let trusted_c = Arc::clone(&trusted_peers);
            let peers_c = Arc::clone(&peers);
            let cb_c = Arc::clone(&on_control);
            let conn_c = Arc::clone(&on_connected);
            let disc_c = Arc::clone(&on_disconnected);
            threads.push(
                thread::Builder::new()
                    .name("dw-ctrl-accept".into())
                    .spawn(move || {
                        while !stop_c.load(Ordering::Relaxed) {
                            match ctrl_listener.accept() {
                                Ok((stream, addr)) => {
                                    let _ = stream.set_nonblocking(false);
                                    let _ = stream.set_nodelay(true);
                                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                    let id_h = id_c.clone();
                                    let name_h = Arc::clone(&name_c);
                                    let pin_h = Arc::clone(&pin_c);
                                    let redir_h = Arc::clone(&redir_c);
                                    let trusted_h = Arc::clone(&trusted_c);
                                    let peers_h = Arc::clone(&peers_c);
                                    let cb_h = Arc::clone(&cb_c);
                                    let conn_h = Arc::clone(&conn_c);
                                    let disc_h = Arc::clone(&disc_c);
                                    let stop_h = Arc::clone(&stop_c);
                                    let _ = thread::Builder::new()
                                        .name("dw-ctrl-peer".into())
                                        .spawn(move || {
                                            Self::handle_incoming_ctrl(
                                                stream,
                                                addr,
                                                id_h,
                                                name_h,
                                                platform,
                                                actual_ctrl_port,
                                                actual_udp_port,
                                                pin_h,
                                                redir_h,
                                                trusted_h,
                                                peers_h,
                                                cb_h,
                                                conn_h,
                                                disc_h,
                                                stop_h,
                                            );
                                        });
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(40));
                                }
                                Err(_) => thread::sleep(Duration::from_millis(100)),
                            }
                        }
                    })?,
            );
        }

        Ok(Self {
            identity,
            device_name,
            platform,
            ctrl_port: actual_ctrl_port,
            audio_udp_port: actual_udp_port,
            usb_audio_tcp_port: actual_usb_port,
            udp_sock,
            pairing_pin,
            redirect_target,
            trusted_peers,
            peers,
            tx_audio_seq: AtomicU32::new(1),
            tx_heartbeat_seq: AtomicU32::new(1),
            stop,
            on_audio,
            on_control,
            on_connected,
            on_disconnected,
            threads,
        })
    }

    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    pub fn device_name(&self) -> String {
        self.device_name.read().clone()
    }

    pub fn set_device_name(&self, name: String) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            *self.device_name.write() = trimmed.to_string();
        }
    }

    pub fn platform(&self) -> DevicePlatform {
        self.platform
    }

    pub fn ctrl_port(&self) -> u16 {
        self.ctrl_port
    }

    pub fn audio_udp_port(&self) -> u16 {
        self.audio_udp_port
    }

    pub fn usb_audio_tcp_port(&self) -> u16 {
        self.usb_audio_tcp_port
    }

    pub fn pairing_pin(&self) -> String {
        self.pairing_pin.read().clone()
    }

    pub fn rotate_pairing_pin(&self) -> String {
        let new_pin = generate_pairing_pin();
        *self.pairing_pin.write() = new_pin.clone();
        new_pin
    }

    /// Sets the active pairing PIN (used during automatic Hub Handoff so peers migrate seamlessly).
    pub fn set_pairing_pin(&self, pin: String) {
        if !pin.trim().is_empty() {
            *self.pairing_pin.write() = pin;
        }
    }

    /// Configures automatic `PairRedirect` when this node is a non-Hub room member.
    /// Pass `None` when standalone or acting as the active Hub.
    pub fn set_redirect_target(&self, target: Option<RedirectTarget>) {
        *self.redirect_target.write() = target;
    }

    pub fn add_trusted_peer(&self, peer: TrustedPeer) {
        self.trusted_peers.write().insert(peer.device_id, peer);
    }

    pub fn trusted_peers(&self) -> Vec<TrustedPeer> {
        self.trusted_peers.read().values().cloned().collect()
    }

    pub fn active_peers_info(&self) -> Vec<PeerLinkInfo> {
        let mut list: Vec<PeerLinkInfo> = self
            .peers
            .read()
            .values()
            .map(|p| p.info.clone())
            .collect();
        list.sort_by_key(|p| p.peer_device_id);
        list
    }

    /// Returns the first connected peer (handy for 1-to-1 / Source -> Hub callers).
    pub fn active_peer_info(&self) -> Option<PeerLinkInfo> {
        self.active_peers_info().into_iter().next()
    }

    pub fn peer_info(&self, peer_device_id: u32) -> Option<PeerLinkInfo> {
        self.peers
            .read()
            .get(&peer_device_id)
            .map(|p| p.info.clone())
    }

    pub fn update_peer_name(&self, peer_device_id: u32, name: String) {
        if let Some(p) = self.peers.write().get_mut(&peer_device_id) {
            p.info.peer_name = name;
        }
    }

    pub fn peer_count(&self) -> usize {
        self.peers.read().len()
    }

    pub fn set_on_audio(&self, cb: AudioCallback) {
        *self.on_audio.write() = Some(cb);
    }

    pub fn set_on_control(&self, cb: ControlCallback) {
        *self.on_control.write() = Some(cb);
    }

    pub fn set_on_connected(&self, cb: ConnectedCallback) {
        *self.on_connected.write() = Some(cb);
    }

    pub fn set_on_disconnected(&self, cb: DisconnectedCallback) {
        *self.on_disconnected.write() = Some(cb);
    }

    /// Initiates a first-time PIN/QR authenticated encrypted connection to a peer host.
    /// Automatically follows a single `PairRedirect` if the scanned device is a non-Hub room member.
    pub fn connect_and_pair(
        &self,
        host_ctrl_addr: SocketAddr,
        host_pubkey_hex: &str,
        pin: &str,
        transport: TransportKind,
    ) -> Result<PeerLinkInfo, TransportError> {
        self.connect_and_pair_inner(host_ctrl_addr, host_pubkey_hex, pin, transport, 0)
    }

    fn connect_and_pair_inner(
        &self,
        host_ctrl_addr: SocketAddr,
        host_pubkey_hex: &str,
        pin: &str,
        transport: TransportKind,
        redirect_hops: u8,
    ) -> Result<PeerLinkInfo, TransportError> {
        let host_pk_bytes: [u8; 32] = hex::decode(host_pubkey_hex)
            .map_err(|e| TransportError::Crypto(CryptoError::InvalidKey(e.to_string())))?
            .try_into()
            .map_err(|_| {
                TransportError::Crypto(CryptoError::InvalidKey("expected 32-byte host pubkey".into()))
            })?;

        let mut stream = TcpStream::connect_timeout(&host_ctrl_addr, Duration::from_secs(5))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;

        let eph = EphemeralKeyPair::generate();
        let pin_proof_hex = compute_pin_proof(pin, eph.public.as_bytes(), &host_pk_bytes);
        let my_lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());

        write_control_frame(
            &mut stream,
            &ControlMessage::PairRequest {
                device_id: self.identity.device_id,
                device_name: self.device_name(),
                platform: self.platform,
                ephemeral_x25519_hex: eph.public_hex(),
                identity_ed25519_hex: self.identity.public_key_hex(),
                pin_proof_hex,
                audio_port: self.audio_udp_port,
                protocol_version: PROTOCOL_VERSION,
                lan_ip: my_lan_ip,
                ctrl_port: self.ctrl_port,
            },
        )?;

        let resp = read_control_frame(&mut stream)?;
        let ControlMessage::PairResponse {
            accepted,
            device_id,
            device_name,
            ephemeral_x25519_hex,
            identity_ed25519_hex,
            session_salt_hex,
            audio_port,
            reason,
            protocol_version,
            platform,
            lan_ip,
            ctrl_port,
            redirect,
        } = resp
        else {
            return Err(TransportError::Protocol("expected PairResponse".into()));
        };

        if let Some(rt) = redirect {
            if redirect_hops >= 1 {
                return Err(TransportError::PairingRejected(
                    "重定向次数过多，请直接连接当前中枢设备".into(),
                ));
            }
            let hub_addr: SocketAddr = format!("{}:{}", rt.hub_ip, rt.hub_ctrl_port)
                .parse()
                .map_err(|e| TransportError::Protocol(format!("invalid redirect hub addr: {e}")))?;
            return self.connect_and_pair_inner(
                hub_addr,
                &rt.hub_pubkey_hex,
                &rt.handoff_pin,
                TransportKind::LanWifi,
                redirect_hops + 1,
            );
        }

        if !accepted {
            return Err(TransportError::PairingRejected(
                reason.unwrap_or_else(|| "rejected by host".into()),
            ));
        }

        if protocol_version != PROTOCOL_VERSION {
            return Err(TransportError::PairingRejected(format!(
                "对端为旧版 DualWave（v{protocol_version}），请将对端升级至 v2.0.0 以加入多设备房间"
            )));
        }

        let salt = hex::decode(&session_salt_hex)
            .map_err(|e| TransportError::Crypto(CryptoError::InvalidKey(e.to_string())))?;
        let cipher = eph.derive_session(&ephemeral_x25519_hex, &salt)?;

        self.trusted_peers.write().insert(
            device_id,
            TrustedPeer {
                device_id,
                device_name: device_name.clone(),
                pubkey_hex: identity_ed25519_hex.clone(),
            },
        );

        let peer_lan_ip = if lan_ip.is_empty() {
            host_ctrl_addr.ip().to_string()
        } else {
            lan_ip
        };
        let peer_ctrl_port = if ctrl_port == 0 {
            host_ctrl_addr.port()
        } else {
            ctrl_port
        };

        let info = PeerLinkInfo {
            peer_device_id: device_id,
            peer_name: device_name,
            platform: platform.unwrap_or(DevicePlatform::Windows),
            pubkey_hex: identity_ed25519_hex,
            ctrl_addr: host_ctrl_addr,
            lan_ip: peer_lan_ip,
            peer_ctrl_port,
            audio_udp_addr: SocketAddr::new(host_ctrl_addr.ip(), audio_port),
            transport,
            is_inbound: false,
        };
        self.install_peer(stream, info.clone(), cipher)?;
        Ok(info)
    }

    /// Reconnects silently to an already-trusted peer using an Ed25519 signed challenge.
    pub fn reconnect_trusted(
        &self,
        host_ctrl_addr: SocketAddr,
        transport: TransportKind,
    ) -> Result<PeerLinkInfo, TransportError> {
        let mut stream = TcpStream::connect_timeout(&host_ctrl_addr, Duration::from_secs(5))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;

        let eph = EphemeralKeyPair::generate();
        let ts_ms = now_unix_ms();
        let challenge = format!(
            "DualWave-Resume:{}:{ts_ms}:{}",
            self.identity.device_id,
            eph.public_hex()
        );
        let sig_hex = hex::encode(self.identity.sign(challenge.as_bytes()));
        let my_lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());

        write_control_frame(
            &mut stream,
            &ControlMessage::AuthResume {
                device_id: self.identity.device_id,
                ephemeral_x25519_hex: eph.public_hex(),
                timestamp_ms: ts_ms,
                signature_hex: sig_hex,
                audio_port: self.audio_udp_port,
                protocol_version: PROTOCOL_VERSION,
                device_name: self.device_name(),
                platform: Some(self.platform),
                lan_ip: my_lan_ip,
                ctrl_port: self.ctrl_port,
            },
        )?;

        let resp = read_control_frame(&mut stream)?;
        let ControlMessage::PairResponse {
            accepted,
            device_id,
            device_name,
            ephemeral_x25519_hex,
            identity_ed25519_hex,
            session_salt_hex,
            audio_port,
            reason,
            protocol_version,
            platform,
            lan_ip,
            ctrl_port,
            redirect,
        } = resp
        else {
            return Err(TransportError::Protocol("expected PairResponse".into()));
        };

        if let Some(rt) = redirect {
            let hub_addr: SocketAddr = format!("{}:{}", rt.hub_ip, rt.hub_ctrl_port)
                .parse()
                .map_err(|e| TransportError::Protocol(format!("invalid redirect hub addr: {e}")))?;
            return self.connect_and_pair_inner(
                hub_addr,
                &rt.hub_pubkey_hex,
                &rt.handoff_pin,
                TransportKind::LanWifi,
                1,
            );
        }

        if !accepted {
            return Err(TransportError::PairingRejected(
                reason.unwrap_or_else(|| "resume rejected".into()),
            ));
        }

        if protocol_version != PROTOCOL_VERSION {
            return Err(TransportError::PairingRejected(format!(
                "对端为旧版 DualWave（v{protocol_version}），请升级至 v2.0.0"
            )));
        }

        let salt = hex::decode(&session_salt_hex)
            .map_err(|e| TransportError::Crypto(CryptoError::InvalidKey(e.to_string())))?;
        let cipher = eph.derive_session(&ephemeral_x25519_hex, &salt)?;
        let peer_lan_ip = if lan_ip.is_empty() {
            host_ctrl_addr.ip().to_string()
        } else {
            lan_ip
        };
        let peer_ctrl_port = if ctrl_port == 0 {
            host_ctrl_addr.port()
        } else {
            ctrl_port
        };
        let info = PeerLinkInfo {
            peer_device_id: device_id,
            peer_name: device_name,
            platform: platform.unwrap_or(DevicePlatform::Windows),
            pubkey_hex: identity_ed25519_hex,
            ctrl_addr: host_ctrl_addr,
            lan_ip: peer_lan_ip,
            peer_ctrl_port,
            audio_udp_addr: SocketAddr::new(host_ctrl_addr.ip(), audio_port),
            transport,
            is_inbound: false,
        };
        self.install_peer(stream, info.clone(), cipher)?;
        Ok(info)
    }

    fn install_peer(
        &self,
        stream: TcpStream,
        info: PeerLinkInfo,
        cipher: SessionCipher,
    ) -> Result<(), TransportError> {
        let mut reader = stream.try_clone()?;
        let _ = reader.set_read_timeout(Some(Duration::from_millis(200)));
        let ctrl_tx = Arc::new(Mutex::new(stream));
        let ctrl_tx_guard = Arc::clone(&ctrl_tx);
        let peer_id = info.peer_device_id;

        let prev_peer = self.peers.write().insert(
            peer_id,
            ActivePeer {
                info: info.clone(),
                cipher,
                ctrl_tx,
                usb_audio_tx: Arc::new(Mutex::new(None)),
            },
        );
        if let Some(old) = prev_peer {
            shutdown_peer(&old);
        }

        let stop_c = Arc::clone(&self.stop);
        let cb_c = Arc::clone(&self.on_control);
        let disc_c = Arc::clone(&self.on_disconnected);
        let peers_c = Arc::clone(&self.peers);
        let _ = thread::Builder::new()
            .name("dw-ctrl-rx".into())
            .spawn(move || {
                while !stop_c.load(Ordering::Relaxed) {
                    match read_control_frame(&mut reader) {
                        Ok(msg) => {
                            if let Some(cb) = cb_c.read().clone() {
                                cb(peer_id, msg);
                            }
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    }
                }
                let removed = {
                    let mut guard = peers_c.write();
                    if guard
                        .get(&peer_id)
                        .is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx_guard))
                    {
                        guard.remove(&peer_id);
                        true
                    } else {
                        false
                    }
                };
                if removed {
                    if let Some(cb) = disc_c.read().clone() {
                        cb(peer_id);
                    }
                }
            });

        if let Some(cb) = self.on_connected.read().clone() {
            cb(info);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_incoming_ctrl(
        mut stream: TcpStream,
        addr: SocketAddr,
        identity: DeviceIdentity,
        local_name: Arc<RwLock<String>>,
        local_platform: DevicePlatform,
        local_ctrl_port: u16,
        local_udp_port: u16,
        pairing_pin: Arc<RwLock<String>>,
        redirect_target: Arc<RwLock<Option<RedirectTarget>>>,
        trusted_peers: Arc<RwLock<HashMap<u32, TrustedPeer>>>,
        peers: Arc<RwLock<HashMap<u32, ActivePeer>>>,
        on_control: Arc<RwLock<Option<ControlCallback>>>,
        on_connected: Arc<RwLock<Option<ConnectedCallback>>>,
        on_disconnected: Arc<RwLock<Option<DisconnectedCallback>>>,
        stop: Arc<AtomicBool>,
    ) {
        let Ok(first_msg) = read_control_frame(&mut stream) else {
            return;
        };

        let my_name = local_name.read().clone();
        let my_lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());
        let host_eph = EphemeralKeyPair::generate();
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let salt_hex = hex::encode(salt);

        let make_reject = |reason: String, redirect: Option<RedirectTarget>| {
            ControlMessage::PairResponse {
                accepted: false,
                device_id: identity.device_id,
                device_name: my_name.clone(),
                ephemeral_x25519_hex: String::new(),
                identity_ed25519_hex: identity.public_key_hex(),
                session_salt_hex: String::new(),
                audio_port: local_udp_port,
                reason: Some(reason),
                protocol_version: PROTOCOL_VERSION,
                platform: Some(local_platform),
                lan_ip: my_lan_ip.clone(),
                ctrl_port: local_ctrl_port,
                redirect,
            }
        };

        let handshake_result: Option<(PeerLinkInfo, SessionCipher, ControlMessage)> = match first_msg
        {
            ControlMessage::PairRequest {
                device_id,
                device_name,
                platform,
                ephemeral_x25519_hex,
                identity_ed25519_hex,
                pin_proof_hex,
                audio_port,
                protocol_version,
                lan_ip,
                ctrl_port,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    let _ = write_control_frame(
                        &mut stream,
                        &make_reject(
                            format!(
                                "协议版本不兼容：本机为 DualWave v{PROTOCOL_VERSION}，对端为 v{protocol_version}，请双方升级到 v2.0.0"
                            ),
                            None,
                        ),
                    );
                    None
                } else {
                    let pin = pairing_pin.read().clone();
                    let client_eph_bytes = hex::decode(&ephemeral_x25519_hex)
                        .ok()
                        .and_then(|b| <[u8; 32]>::try_from(b).ok());
                    let valid = client_eph_bytes.map(|eb| {
                        compute_pin_proof(&pin, &eb, &identity.public_key_bytes()) == pin_proof_hex
                    });

                    if valid != Some(true) {
                        let _ = write_control_frame(
                            &mut stream,
                            &make_reject("配对 PIN 校验失败，请确认 6 位数字一致".into(), None),
                        );
                        None
                    } else if let Some(rt) = redirect_target.read().clone() {
                        // Authenticated newcomer scanned a non-Hub member: redirect straight to Hub!
                        let _ = write_control_frame(
                            &mut stream,
                            &make_reject("正在自动引导加入当前中枢房间".into(), Some(rt)),
                        );
                        None
                    } else {
                        let at_cap = {
                            let guard = peers.read();
                            !guard.contains_key(&device_id)
                                && guard.len() >= MAX_ROOM_MEMBERS.saturating_sub(1)
                        };
                        if at_cap {
                            let _ = write_control_frame(
                                &mut stream,
                                &make_reject(
                                    format!("房间已满（最多支持 {MAX_ROOM_MEMBERS} 台设备同时在线）"),
                                    None,
                                ),
                            );
                            None
                        } else if let Ok(cipher) =
                            host_eph.derive_session(&ephemeral_x25519_hex, &salt)
                        {
                            trusted_peers.write().insert(
                                device_id,
                                TrustedPeer {
                                    device_id,
                                    device_name: device_name.clone(),
                                    pubkey_hex: identity_ed25519_hex.clone(),
                                },
                            );
                            let resp = ControlMessage::PairResponse {
                                accepted: true,
                                device_id: identity.device_id,
                                device_name: my_name.clone(),
                                ephemeral_x25519_hex: host_eph.public_hex(),
                                identity_ed25519_hex: identity.public_key_hex(),
                                session_salt_hex: salt_hex,
                                audio_port: local_udp_port,
                                reason: None,
                                protocol_version: PROTOCOL_VERSION,
                                platform: Some(local_platform),
                                lan_ip: my_lan_ip.clone(),
                                ctrl_port: local_ctrl_port,
                                redirect: None,
                            };
                            let transport = if addr.ip().is_loopback() {
                                TransportKind::UsbWired
                            } else {
                                TransportKind::LanWifi
                            };
                            let peer_lan_ip = if lan_ip.is_empty() {
                                addr.ip().to_string()
                            } else {
                                lan_ip
                            };
                            let peer_ctrl_port = if ctrl_port == 0 {
                                DEFAULT_CTRL_PORT
                            } else {
                                ctrl_port
                            };
                            Some((
                                PeerLinkInfo {
                                    peer_device_id: device_id,
                                    peer_name: device_name,
                                    platform,
                                    pubkey_hex: identity_ed25519_hex,
                                    ctrl_addr: addr,
                                    lan_ip: peer_lan_ip,
                                    peer_ctrl_port,
                                    audio_udp_addr: SocketAddr::new(addr.ip(), audio_port),
                                    transport,
                                    is_inbound: true,
                                },
                                cipher,
                                resp,
                            ))
                        } else {
                            None
                        }
                    }
                }
            }
            ControlMessage::AuthResume {
                device_id,
                ephemeral_x25519_hex,
                timestamp_ms,
                signature_hex,
                audio_port,
                protocol_version,
                device_name,
                platform,
                lan_ip,
                ctrl_port,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    let _ = write_control_frame(
                        &mut stream,
                        &make_reject(
                            format!(
                                "协议版本不兼容：本机为 DualWave v{PROTOCOL_VERSION}，请升级至 v2.0.0"
                            ),
                            None,
                        ),
                    );
                    None
                } else {
                    let trusted = trusted_peers.read().get(&device_id).cloned();
                    let challenge = format!(
                        "DualWave-Resume:{device_id}:{timestamp_ms}:{ephemeral_x25519_hex}"
                    );
                    let ok = trusted.as_ref().is_some_and(|tp| {
                        verify_peer_signature(&tp.pubkey_hex, challenge.as_bytes(), &signature_hex)
                            .is_ok()
                    });
                    if !ok {
                        let _ = write_control_frame(
                            &mut stream,
                            &make_reject("untrusted device or bad signature".into(), None),
                        );
                        None
                    } else if let Some(rt) = redirect_target.read().clone() {
                        let _ = write_control_frame(
                            &mut stream,
                            &make_reject("正在自动引导加入当前中枢房间".into(), Some(rt)),
                        );
                        None
                    } else {
                        let at_cap = {
                            let guard = peers.read();
                            !guard.contains_key(&device_id)
                                && guard.len() >= MAX_ROOM_MEMBERS.saturating_sub(1)
                        };
                        if at_cap {
                            let _ = write_control_frame(
                                &mut stream,
                                &make_reject(
                                    format!("房间已满（最多支持 {MAX_ROOM_MEMBERS} 台设备同时在线）"),
                                    None,
                                ),
                            );
                            None
                        } else {
                            let tp = trusted.unwrap();
                            if let Ok(cipher) =
                                host_eph.derive_session(&ephemeral_x25519_hex, &salt)
                            {
                                let resolved_name = if device_name.trim().is_empty() {
                                    tp.device_name.clone()
                                } else {
                                    device_name
                                };
                                let resp = ControlMessage::PairResponse {
                                    accepted: true,
                                    device_id: identity.device_id,
                                    device_name: my_name.clone(),
                                    ephemeral_x25519_hex: host_eph.public_hex(),
                                    identity_ed25519_hex: identity.public_key_hex(),
                                    session_salt_hex: salt_hex,
                                    audio_port: local_udp_port,
                                    reason: None,
                                    protocol_version: PROTOCOL_VERSION,
                                    platform: Some(local_platform),
                                    lan_ip: my_lan_ip.clone(),
                                    ctrl_port: local_ctrl_port,
                                    redirect: None,
                                };
                                let transport = if addr.ip().is_loopback() {
                                    TransportKind::UsbWired
                                } else {
                                    TransportKind::LanWifi
                                };
                                let peer_lan_ip = if lan_ip.is_empty() {
                                    addr.ip().to_string()
                                } else {
                                    lan_ip
                                };
                                let peer_ctrl_port = if ctrl_port == 0 {
                                    DEFAULT_CTRL_PORT
                                } else {
                                    ctrl_port
                                };
                                Some((
                                    PeerLinkInfo {
                                        peer_device_id: device_id,
                                        peer_name: resolved_name,
                                        platform: platform.unwrap_or(DevicePlatform::Android),
                                        pubkey_hex: tp.pubkey_hex,
                                        ctrl_addr: addr,
                                        lan_ip: peer_lan_ip,
                                        peer_ctrl_port,
                                        audio_udp_addr: SocketAddr::new(addr.ip(), audio_port),
                                        transport,
                                        is_inbound: true,
                                    },
                                    cipher,
                                    resp,
                                ))
                            } else {
                                None
                            }
                        }
                    }
                }
            }
            _ => None,
        };

        let Some((info, cipher, resp_msg)) = handshake_result else {
            return;
        };

        let Ok(mut reader) = stream.try_clone() else {
            return;
        };
        let _ = reader.set_read_timeout(Some(Duration::from_millis(200)));

        // Install cipher BEFORE sending PairResponse so the peer's very first encrypted packet decrypts cleanly.
        let ctrl_tx = Arc::new(Mutex::new(stream));
        let peer_id = info.peer_device_id;
        let prev = peers.write().insert(
            peer_id,
            ActivePeer {
                info: info.clone(),
                cipher,
                ctrl_tx: Arc::clone(&ctrl_tx),
                usb_audio_tx: Arc::new(Mutex::new(None)),
            },
        );
        if let Some(old) = prev {
            shutdown_peer(&old);
        }

        if write_control_frame(&mut ctrl_tx.lock(), &resp_msg).is_err() {
            let mut guard = peers.write();
            if guard
                .get(&peer_id)
                .is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx))
            {
                guard.remove(&peer_id);
            }
            return;
        }
        if let Some(cb) = on_connected.read().clone() {
            cb(info.clone());
        }

        while !stop.load(Ordering::Relaxed) {
            match read_control_frame(&mut reader) {
                Ok(msg) => {
                    if let Some(cb) = on_control.read().clone() {
                        cb(peer_id, msg);
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }
        let removed = {
            let mut guard = peers.write();
            if guard
                .get(&peer_id)
                .is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx))
            {
                guard.remove(&peer_id);
                true
            } else {
                false
            }
        };
        if removed {
            if let Some(cb) = on_disconnected.read().clone() {
                cb(peer_id);
            }
        }
    }

    /// Sends a control message to a specific connected peer.
    pub fn send_control_to(
        &self,
        peer_device_id: u32,
        msg: &ControlMessage,
    ) -> Result<(), TransportError> {
        let ctrl_tx = self
            .peers
            .read()
            .get(&peer_device_id)
            .map(|p| Arc::clone(&p.ctrl_tx))
            .ok_or(TransportError::NotConnected)?;
        let mut guard = ctrl_tx.lock();
        write_control_frame(&mut guard, msg)
    }

    /// Broadcasts a control message to all connected peers, returning how many succeeded.
    pub fn broadcast_control(&self, msg: &ControlMessage) -> usize {
        let targets: Vec<Arc<Mutex<TcpStream>>> = self
            .peers
            .read()
            .values()
            .map(|p| Arc::clone(&p.ctrl_tx))
            .collect();
        let mut sent = 0usize;
        for tx in targets {
            let mut guard = tx.lock();
            if write_control_frame(&mut guard, msg).is_ok() {
                sent += 1;
            }
        }
        sent
    }

    /// Broadcasts a control message to all connected peers except `skip_device_id`.
    pub fn broadcast_control_except(&self, skip_device_id: u32, msg: &ControlMessage) -> usize {
        let targets: Vec<Arc<Mutex<TcpStream>>> = self
            .peers
            .read()
            .iter()
            .filter(|(&id, _)| id != skip_device_id)
            .map(|(_, p)| Arc::clone(&p.ctrl_tx))
            .collect();
        let mut sent = 0usize;
        for tx in targets {
            let mut guard = tx.lock();
            if write_control_frame(&mut guard, msg).is_ok() {
                sent += 1;
            }
        }
        sent
    }

    /// Convenience alias: broadcasts a control message to all currently connected peers
    /// (on a Source with 1 Hub peer this sends straight to the Hub; on a Hub this broadcasts).
    pub fn send_control(&self, msg: &ControlMessage) -> Result<(), TransportError> {
        let targets: Vec<Arc<Mutex<TcpStream>>> = self
            .peers
            .read()
            .values()
            .map(|p| Arc::clone(&p.ctrl_tx))
            .collect();
        if targets.is_empty() {
            return Err(TransportError::NotConnected);
        }
        let mut last_err = None;
        let mut ok_any = false;
        for tx in targets {
            let mut guard = tx.lock();
            match write_control_frame(&mut guard, msg) {
                Ok(()) => ok_any = true,
                Err(e) => last_err = Some(e),
            }
        }
        if ok_any {
            Ok(())
        } else {
            Err(last_err.unwrap_or(TransportError::NotConnected))
        }
    }

    /// Attaches a USB TCP audio stream (`127.0.0.1:<usb_port>`) to a specific peer (or the first peer).
    pub fn attach_usb_audio_stream_for(
        &self,
        peer_device_id: u32,
        addr: SocketAddr,
    ) -> Result<(), TransportError> {
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_nodelay(true)?;
        let mut guard = self.peers.write();
        let peer = guard
            .get_mut(&peer_device_id)
            .ok_or(TransportError::NotConnected)?;
        *peer.usb_audio_tx.lock() = Some(stream);
        peer.info.transport = TransportKind::UsbWired;
        Ok(())
    }

    pub fn attach_usb_audio_stream(&self, addr: SocketAddr) -> Result<(), TransportError> {
        let first_id = self
            .active_peer_info()
            .map(|p| p.peer_device_id)
            .ok_or(TransportError::NotConnected)?;
        self.attach_usb_audio_stream_for(first_id, addr)
    }

    /// Encrypts and transmits an audio frame (or silent RMS heartbeat) to all connected peers
    /// (for a Source in star topology, this is its active Hub peer).
    pub fn send_audio_frame(
        &self,
        codec: CodecId,
        flags: u8,
        channels: u8,
        sample_rate_hz: u32,
        rms_db: f32,
        payload: &[u8],
    ) -> Result<u32, TransportError> {
        let targets: Vec<(SessionCipher, SocketAddr, Arc<Mutex<Option<TcpStream>>>)> = {
            let guard = self.peers.read();
            if guard.is_empty() {
                return Err(TransportError::NotConnected);
            }
            guard
                .values()
                .map(|p| {
                    (
                        p.cipher.clone(),
                        p.info.audio_udp_addr,
                        Arc::clone(&p.usb_audio_tx),
                    )
                })
                .collect()
        };

        let is_heartbeat = (flags & protocol::FLAG_SILENT_HEARTBEAT) != 0;
        let seq = if is_heartbeat {
            self.tx_heartbeat_seq.fetch_add(1, Ordering::Relaxed)
        } else {
            self.tx_audio_seq.fetch_add(1, Ordering::Relaxed)
        };
        let hdr = AudioFrameHeader {
            magic: FRAME_MAGIC,
            version: PROTOCOL_VERSION,
            codec,
            flags,
            channels,
            device_id: self.identity.device_id,
            seq,
            timestamp_us: now_unix_us(),
            sample_rate_hz,
            rms_db_x10: (rms_db * 10.0).round().clamp(-1000.0, 0.0) as i16,
            payload_len: payload.len() as u16,
        };

        for (cipher, udp_addr, usb_tx) in targets {
            let packet = cipher.seal_frame(hdr, payload)?;
            let mut sent_usb = false;
            {
                let mut usb_guard = usb_tx.lock();
                if let Some(stream) = usb_guard.as_mut() {
                    let len_prefix = (packet.len() as u16).to_be_bytes();
                    if stream.write_all(&len_prefix).is_ok() && stream.write_all(&packet).is_ok() {
                        sent_usb = true;
                    } else {
                        *usb_guard = None;
                    }
                }
            }
            if !sent_usb {
                let _ = self.udp_sock.send_to(&packet, udp_addr);
            }
        }
        Ok(seq)
    }

    /// Disconnects a single peer cleanly by `device_id`.
    pub fn disconnect_peer(&self, peer_device_id: u32) {
        if let Some(peer) = self.peers.write().remove(&peer_device_id) {
            shutdown_peer(&peer);
            if let Some(cb) = self.on_disconnected.read().clone() {
                cb(peer_device_id);
            }
        }
    }

    /// Disconnects all connected peers cleanly and clears any active redirect target.
    pub fn disconnect(&self) {
        *self.redirect_target.write() = None;
        let drained: Vec<(u32, ActivePeer)> = self.peers.write().drain().collect();
        for (peer_id, peer) in drained {
            shutdown_peer(&peer);
            if let Some(cb) = self.on_disconnected.read().clone() {
                cb(peer_id);
            }
        }
    }

    pub fn signal_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.disconnect();
    }

    pub fn stop(&mut self) {
        self.signal_stop();
        for h in self.threads.drain(..) {
            let _ = h.join();
        }
    }
}

impl Drop for TransportNode {
    fn drop(&mut self) {
        self.stop();
    }
}
