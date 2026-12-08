//! Encrypted peer-to-peer control (TCP) and audio data (UDP + USB TCP tunnel) session engine.
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::{Mutex, RwLock};
use protocol::{
    compute_pin_proof, decode_control_body, encode_control_frame, generate_pairing_pin,
    verify_peer_signature, AudioFrameHeader, CodecId, ControlMessage, CryptoError, DeviceIdentity,
    DevicePlatform, EphemeralKeyPair, SessionCipher, TransportKind, FRAME_MAGIC, PROTOCOL_VERSION,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;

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
    pub ctrl_addr: SocketAddr,
    pub audio_udp_addr: SocketAddr,
    pub transport: TransportKind,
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

pub type AudioCallback = Arc<dyn Fn(ReceivedAudioFrame) + Send + Sync>;
pub type ControlCallback = Arc<dyn Fn(u32, ControlMessage) + Send + Sync>;
pub type ConnectedCallback = Arc<dyn Fn(PeerLinkInfo) + Send + Sync>;

struct ActivePeer {
    info: PeerLinkInfo,
    cipher: SessionCipher,
    ctrl_tx: Arc<Mutex<TcpStream>>,
    usb_audio_tx: Arc<Mutex<Option<TcpStream>>>,
}

/// Symmetric encrypted peer-to-peer transport node usable on both Windows and Android.
pub struct TransportNode {
    identity: DeviceIdentity,
    platform: DevicePlatform,
    ctrl_port: u16,
    audio_udp_port: u16,
    usb_audio_tcp_port: u16,
    udp_sock: Arc<UdpSocket>,
    pairing_pin: Arc<RwLock<String>>,
    trusted_peers: Arc<RwLock<HashMap<u32, TrustedPeer>>>,
    active_peer: Arc<RwLock<Option<ActivePeer>>>,
    tx_audio_seq: AtomicU32,
    tx_heartbeat_seq: AtomicU32,
    stop: Arc<AtomicBool>,
    on_audio: Arc<RwLock<Option<AudioCallback>>>,
    on_control: Arc<RwLock<Option<ControlCallback>>>,
    on_connected: Arc<RwLock<Option<ConnectedCallback>>>,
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

        let pairing_pin = Arc::new(RwLock::new(generate_pairing_pin()));
        let trusted_peers = Arc::new(RwLock::new(HashMap::new()));
        let active_peer: Arc<RwLock<Option<ActivePeer>>> = Arc::new(RwLock::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let on_audio: Arc<RwLock<Option<AudioCallback>>> = Arc::new(RwLock::new(None));
        let on_control: Arc<RwLock<Option<ControlCallback>>> = Arc::new(RwLock::new(None));
        let on_connected: Arc<RwLock<Option<ConnectedCallback>>> = Arc::new(RwLock::new(None));

        let mut threads = Vec::new();

        // 1. UDP Audio Receiver Thread
        {
            let stop_c = Arc::clone(&stop);
            let sock_c = Arc::clone(&udp_sock);
            let active_c = Arc::clone(&active_peer);
            let cb_c = Arc::clone(&on_audio);
            threads.push(
                thread::Builder::new()
                    .name("dw-audio-udp-rx".into())
                    .spawn(move || {
                        let mut buf = [0u8; 4096];
                        while !stop_c.load(Ordering::Relaxed) {
                            if let Ok((n, _src)) = sock_c.recv_from(&mut buf) {
                                let cipher_opt = active_c.read().as_ref().map(|p| p.cipher.clone());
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

        // 2. USB Audio TCP Receiver Thread (length-prefixed encrypted frames over ADB loopback)
        {
            let stop_c = Arc::clone(&stop);
            let active_c = Arc::clone(&active_peer);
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
                                    let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
                                    let mut len_buf = [0u8; 2];
                                    let mut pkt = Vec::with_capacity(2048);
                                    while !stop_c.load(Ordering::Relaxed) {
                                        match stream.read_exact(&mut len_buf) {
                                            Ok(()) => {
                                                let sz = u16::from_be_bytes(len_buf) as usize;
                                                if sz == 0 || sz > 4096 {
                                                    break;
                                                }
                                                pkt.resize(sz, 0);
                                                if stream.read_exact(&mut pkt).is_err() {
                                                    break;
                                                }
                                                let cipher_opt =
                                                    active_c.read().as_ref().map(|p| p.cipher.clone());
                                                if let Some(cipher) = cipher_opt {
                                                    if let Ok((header, payload)) =
                                                        cipher.open_frame(&pkt)
                                                    {
                                                        if let Some(cb) = cb_c.read().clone() {
                                                            cb(ReceivedAudioFrame {
                                                                header,
                                                                payload,
                                                                transport: TransportKind::UsbWired,
                                                            });
                                                        }
                                                    }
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
            let pin_c = Arc::clone(&pairing_pin);
            let trusted_c = Arc::clone(&trusted_peers);
            let active_c = Arc::clone(&active_peer);
            let cb_c = Arc::clone(&on_control);
            let conn_c = Arc::clone(&on_connected);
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
                                    let pin_h = Arc::clone(&pin_c);
                                    let trusted_h = Arc::clone(&trusted_c);
                                    let active_h = Arc::clone(&active_c);
                                    let cb_h = Arc::clone(&cb_c);
                                    let conn_h = Arc::clone(&conn_c);
                                    let stop_h = Arc::clone(&stop_c);
                                    let _ = thread::Builder::new()
                                        .name("dw-ctrl-peer".into())
                                        .spawn(move || {
                                            Self::handle_incoming_ctrl(
                                                stream,
                                                addr,
                                                id_h,
                                                actual_udp_port,
                                                pin_h,
                                                trusted_h,
                                                active_h,
                                                cb_h,
                                                conn_h,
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
            platform,
            ctrl_port: actual_ctrl_port,
            audio_udp_port: actual_udp_port,
            usb_audio_tcp_port: actual_usb_port,
            udp_sock,
            pairing_pin,
            trusted_peers,
            active_peer,
            tx_audio_seq: AtomicU32::new(1),
            tx_heartbeat_seq: AtomicU32::new(1),
            stop,
            on_audio,
            on_control,
            on_connected,
            threads,
        })
    }

    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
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

    pub fn add_trusted_peer(&self, peer: TrustedPeer) {
        self.trusted_peers.write().insert(peer.device_id, peer);
    }

    pub fn trusted_peers(&self) -> Vec<TrustedPeer> {
        self.trusted_peers.read().values().cloned().collect()
    }

    pub fn active_peer_info(&self) -> Option<PeerLinkInfo> {
        self.active_peer.read().as_ref().map(|p| p.info.clone())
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

    /// Initiates a first-time PIN/QR authenticated encrypted connection to a peer host.
    pub fn connect_and_pair(
        &self,
        host_ctrl_addr: SocketAddr,
        host_pubkey_hex: &str,
        pin: &str,
        transport: TransportKind,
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

        write_control_frame(
            &mut stream,
            &ControlMessage::PairRequest {
                device_id: self.identity.device_id,
                device_name: self.identity.device_name.clone(),
                platform: self.platform,
                ephemeral_x25519_hex: eph.public_hex(),
                identity_ed25519_hex: self.identity.public_key_hex(),
                pin_proof_hex,
                audio_port: self.audio_udp_port,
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
        } = resp
        else {
            return Err(TransportError::Protocol("expected PairResponse".into()));
        };

        if !accepted {
            return Err(TransportError::PairingRejected(
                reason.unwrap_or_else(|| "rejected by host".into()),
            ));
        }

        let salt = hex::decode(&session_salt_hex)
            .map_err(|e| TransportError::Crypto(CryptoError::InvalidKey(e.to_string())))?;
        let cipher = eph.derive_session(&ephemeral_x25519_hex, &salt)?;

        self.trusted_peers.write().insert(
            device_id,
            TrustedPeer {
                device_id,
                device_name: device_name.clone(),
                pubkey_hex: identity_ed25519_hex,
            },
        );

        let info = PeerLinkInfo {
            peer_device_id: device_id,
            peer_name: device_name,
            ctrl_addr: host_ctrl_addr,
            audio_udp_addr: SocketAddr::new(host_ctrl_addr.ip(), audio_port),
            transport,
        };
        self.install_active_peer(stream, info.clone(), cipher)?;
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
        let challenge = format!("DualWave-Resume:{}:{ts_ms}:{}", self.identity.device_id, eph.public_hex());
        let sig_hex = hex::encode(self.identity.sign(challenge.as_bytes()));

        write_control_frame(
            &mut stream,
            &ControlMessage::AuthResume {
                device_id: self.identity.device_id,
                ephemeral_x25519_hex: eph.public_hex(),
                timestamp_ms: ts_ms,
                signature_hex: sig_hex,
                audio_port: self.audio_udp_port,
            },
        )?;

        let resp = read_control_frame(&mut stream)?;
        let ControlMessage::PairResponse {
            accepted,
            device_id,
            device_name,
            ephemeral_x25519_hex,
            session_salt_hex,
            audio_port,
            reason,
            ..
        } = resp
        else {
            return Err(TransportError::Protocol("expected PairResponse".into()));
        };

        if !accepted {
            return Err(TransportError::PairingRejected(
                reason.unwrap_or_else(|| "resume rejected".into()),
            ));
        }
        let salt = hex::decode(&session_salt_hex)
            .map_err(|e| TransportError::Crypto(CryptoError::InvalidKey(e.to_string())))?;
        let cipher = eph.derive_session(&ephemeral_x25519_hex, &salt)?;
        let info = PeerLinkInfo {
            peer_device_id: device_id,
            peer_name: device_name,
            ctrl_addr: host_ctrl_addr,
            audio_udp_addr: SocketAddr::new(host_ctrl_addr.ip(), audio_port),
            transport,
        };
        self.install_active_peer(stream, info.clone(), cipher)?;
        Ok(info)
    }

    fn install_active_peer(
        &self,
        stream: TcpStream,
        info: PeerLinkInfo,
        cipher: SessionCipher,
    ) -> Result<(), TransportError> {
        let mut reader = stream.try_clone()?;
        let _ = reader.set_read_timeout(Some(Duration::from_millis(200)));
        let ctrl_tx = Arc::new(Mutex::new(stream));

        let ctrl_tx_guard = Arc::clone(&ctrl_tx);
        let prev_peer = self.active_peer.write().replace(ActivePeer {
            info: info.clone(),
            cipher,
            ctrl_tx,
            usb_audio_tx: Arc::new(Mutex::new(None)),
        });
        if let Some(old) = prev_peer {
            let _ = old.ctrl_tx.lock().shutdown(std::net::Shutdown::Both);
            if let Some(usb) = old.usb_audio_tx.lock().take() {
                let _ = usb.shutdown(std::net::Shutdown::Both);
            }
        }

        let stop_c = Arc::clone(&self.stop);
        let cb_c = Arc::clone(&self.on_control);
        let active_c = Arc::clone(&self.active_peer);
        let peer_id = info.peer_device_id;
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
                let mut guard = active_c.write();
                if guard
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx_guard))
                {
                    *guard = None;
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
        local_udp_port: u16,
        pairing_pin: Arc<RwLock<String>>,
        trusted_peers: Arc<RwLock<HashMap<u32, TrustedPeer>>>,
        active_peer: Arc<RwLock<Option<ActivePeer>>>,
        on_control: Arc<RwLock<Option<ControlCallback>>>,
        on_connected: Arc<RwLock<Option<ConnectedCallback>>>,
        stop: Arc<AtomicBool>,
    ) {
        let Ok(first_msg) = read_control_frame(&mut stream) else {
            return;
        };

        let host_eph = EphemeralKeyPair::generate();
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let salt_hex = hex::encode(salt);

        let handshake_result: Option<(PeerLinkInfo, SessionCipher, ControlMessage)> = match first_msg
        {
            ControlMessage::PairRequest {
                device_id,
                device_name,
                ephemeral_x25519_hex,
                identity_ed25519_hex,
                pin_proof_hex,
                audio_port,
                ..
            } => {
                let pin = pairing_pin.read().clone();
                let client_eph_bytes = hex::decode(&ephemeral_x25519_hex)
                    .ok()
                    .and_then(|b| <[u8; 32]>::try_from(b).ok());
                let valid = client_eph_bytes.map(|eb| {
                    compute_pin_proof(&pin, &eb, &identity.public_key_bytes()) == pin_proof_hex
                });

                if valid == Some(true) {
                    if let Ok(cipher) = host_eph.derive_session(&ephemeral_x25519_hex, &salt) {
                        trusted_peers.write().insert(
                            device_id,
                            TrustedPeer {
                                device_id,
                                device_name: device_name.clone(),
                                pubkey_hex: identity_ed25519_hex,
                            },
                        );
                        let resp = ControlMessage::PairResponse {
                            accepted: true,
                            device_id: identity.device_id,
                            device_name: identity.device_name.clone(),
                            ephemeral_x25519_hex: host_eph.public_hex(),
                            identity_ed25519_hex: identity.public_key_hex(),
                            session_salt_hex: salt_hex,
                            audio_port: local_udp_port,
                            reason: None,
                        };
                        let transport = if addr.ip().is_loopback() {
                            TransportKind::UsbWired
                        } else {
                            TransportKind::LanWifi
                        };
                        Some((
                            PeerLinkInfo {
                                peer_device_id: device_id,
                                peer_name: device_name,
                                ctrl_addr: addr,
                                audio_udp_addr: SocketAddr::new(addr.ip(), audio_port),
                                transport,
                            },
                            cipher,
                            resp,
                        ))
                    } else {
                        None
                    }
                } else {
                    let _ = write_control_frame(
                        &mut stream,
                        &ControlMessage::PairResponse {
                            accepted: false,
                            device_id: identity.device_id,
                            device_name: identity.device_name.clone(),
                            ephemeral_x25519_hex: String::new(),
                            identity_ed25519_hex: identity.public_key_hex(),
                            session_salt_hex: String::new(),
                            audio_port: local_udp_port,
                            reason: Some("invalid pairing PIN".into()),
                        },
                    );
                    None
                }
            }
            ControlMessage::AuthResume {
                device_id,
                ephemeral_x25519_hex,
                timestamp_ms,
                signature_hex,
                audio_port,
            } => {
                let trusted = trusted_peers.read().get(&device_id).cloned();
                let challenge =
                    format!("DualWave-Resume:{device_id}:{timestamp_ms}:{ephemeral_x25519_hex}");
                let ok = trusted.as_ref().is_some_and(|tp| {
                    verify_peer_signature(&tp.pubkey_hex, challenge.as_bytes(), &signature_hex)
                        .is_ok()
                });
                if ok {
                    let tp = trusted.unwrap();
                    if let Ok(cipher) = host_eph.derive_session(&ephemeral_x25519_hex, &salt) {
                        let resp = ControlMessage::PairResponse {
                            accepted: true,
                            device_id: identity.device_id,
                            device_name: identity.device_name.clone(),
                            ephemeral_x25519_hex: host_eph.public_hex(),
                            identity_ed25519_hex: identity.public_key_hex(),
                            session_salt_hex: salt_hex,
                            audio_port: local_udp_port,
                            reason: None,
                        };
                        let transport = if addr.ip().is_loopback() {
                            TransportKind::UsbWired
                        } else {
                            TransportKind::LanWifi
                        };
                        Some((
                            PeerLinkInfo {
                                peer_device_id: device_id,
                                peer_name: tp.device_name,
                                ctrl_addr: addr,
                                audio_udp_addr: SocketAddr::new(addr.ip(), audio_port),
                                transport,
                            },
                            cipher,
                            resp,
                        ))
                    } else {
                        None
                    }
                } else {
                    let _ = write_control_frame(
                        &mut stream,
                        &ControlMessage::PairResponse {
                            accepted: false,
                            device_id: identity.device_id,
                            device_name: identity.device_name.clone(),
                            ephemeral_x25519_hex: String::new(),
                            identity_ed25519_hex: identity.public_key_hex(),
                            session_salt_hex: String::new(),
                            audio_port: local_udp_port,
                            reason: Some("untrusted device or bad signature".into()),
                        },
                    );
                    None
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

        // Install the new session cipher BEFORE sending PairResponse so the peer's very first
        // encrypted audio packet is guaranteed to decrypt with the new session key.
        let ctrl_tx = Arc::new(Mutex::new(stream));
        *active_peer.write() = Some(ActivePeer {
            info: info.clone(),
            cipher,
            ctrl_tx: Arc::clone(&ctrl_tx),
            usb_audio_tx: Arc::new(Mutex::new(None)),
        });
        if write_control_frame(&mut ctrl_tx.lock(), &resp_msg).is_err() {
            let mut guard = active_peer.write();
            if guard.as_ref().is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx)) {
                *guard = None;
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
                        cb(info.peer_device_id, msg);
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
        let mut guard = active_peer.write();
        if guard.as_ref().is_some_and(|p| Arc::ptr_eq(&p.ctrl_tx, &ctrl_tx)) {
            *guard = None;
        }
    }

    /// Sends a JSON control message over the authenticated TCP control channel.
    pub fn send_control(&self, msg: &ControlMessage) -> Result<(), TransportError> {
        let ctrl_tx = self
            .active_peer
            .read()
            .as_ref()
            .map(|p| Arc::clone(&p.ctrl_tx))
            .ok_or(TransportError::NotConnected)?;
        let mut guard = ctrl_tx.lock();
        write_control_frame(&mut guard, msg)
    }

    /// Enables USB TCP audio framing over loopback (`127.0.0.1:<usb_port>`) for ~10ms wired streaming.
    pub fn attach_usb_audio_stream(&self, addr: SocketAddr) -> Result<(), TransportError> {
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_nodelay(true)?;
        let mut guard = self.active_peer.write();
        let peer = guard.as_mut().ok_or(TransportError::NotConnected)?;
        *peer.usb_audio_tx.lock() = Some(stream);
        peer.info.transport = TransportKind::UsbWired;
        Ok(())
    }

    /// Encrypts and transmits an audio frame (or silent RMS heartbeat) to the connected peer.
    /// Uses USB TCP tunnel when attached, otherwise low-latency UDP.
    pub fn send_audio_frame(
        &self,
        codec: CodecId,
        flags: u8,
        channels: u8,
        sample_rate_hz: u32,
        rms_db: f32,
        payload: &[u8],
    ) -> Result<u32, TransportError> {
        let (cipher, udp_addr, usb_tx) = {
            let guard = self.active_peer.read();
            let peer = guard.as_ref().ok_or(TransportError::NotConnected)?;
            (
                peer.cipher.clone(),
                peer.info.audio_udp_addr,
                Arc::clone(&peer.usb_audio_tx),
            )
        };

        let is_heartbeat = (flags & protocol::FLAG_SILENT_HEARTBEAT) != 0;
        // Separate monotonic counters for audio vs silent heartbeats:
        // - Keeps audio `seq` contiguous so heartbeats never look like lost packets in jitter buffer
        // - Preserves strict ChaCha20-Poly1305 nonce uniqueness (flags differ in nonce byte 8)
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
        let packet = cipher.seal_frame(hdr, payload)?;

        // Prefer USB wired TCP tunnel if active; gracefully fall back to LAN UDP on disconnect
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
            self.udp_sock.send_to(&packet, udp_addr)?;
        }
        Ok(seq)
    }

    pub fn disconnect(&self) {
        if let Some(peer) = self.active_peer.write().take() {
            let _ = peer.ctrl_tx.lock().shutdown(std::net::Shutdown::Both);
            if let Some(usb) = peer.usb_audio_tx.lock().take() {
                let _ = usb.shutdown(std::net::Shutdown::Both);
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
