//! Cross-platform C-ABI bridge exposing DualWave's Rust DSP, DualMode Mixer, and Encrypted
//! Transport (v2 multi-device Star + Hub Handoff + PairRedirect) to Android C++ (Oboe/AAudio)
//! and Kotlin (Jetpack Compose) with zero JVM GC overhead on the real-time audio callback thread.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, CString};
use std::fs;
use std::net::SocketAddr;
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use audio_mixer::{compute_rms_db, encode_audio, ArbiterConfig, ArbiterEvent, AudioMixer};
use dsp_engine::{parse_fac, DspSettings, HeadphoneProfileStore, SpectrumSnapshot};
use parking_lot::{Mutex, RwLock};
use protocol::{
    build_qr_pairing_uri, generate_pairing_pin, parse_qr_pairing_uri, ArbitrationPolicy, CodecId,
    ControlMessage, DeviceIdentity, DevicePlatform, DeviceRole, DiscoveryBeacon, DualMode,
    DuckingConfig, LatencyTier, MediaAction, RedirectTarget, RoomMemberState, StoredIdentity,
    TransportKind, FLAG_SILENT_HEARTBEAT, FLAG_VAD_ACTIVE, MAX_ROOM_MEMBERS, PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use transport::{
    detect_local_lan_ipv4, DiscoveryService, PeerLinkInfo, TransportNode, TrustedPeer,
    DEFAULT_AUDIO_UDP_PORT, DEFAULT_CTRL_PORT, DEFAULT_USB_AUDIO_TCP_PORT, DISCOVERY_PORT,
};

pub const MOBILE_SAMPLE_RATE: u32 = 48_000;
const HUB_RECONNECT_WINDOW_MS: u64 = 15_000;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sort_members(mut list: Vec<RoomMemberState>, hub_id: u32) -> Vec<RoomMemberState> {
    list.sort_by_key(|m| (m.device_id != hub_id, m.device_id));
    list
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MobileSnapshot {
    pub local_device_id: u32,
    pub local_device_name: String,
    pub local_platform: DevicePlatform,
    pub local_lan_ip: String,
    pub ctrl_port: u16,
    pub pairing_pin: String,
    pub qr_uri: String,
    pub role: DeviceRole,
    pub latency_tier: LatencyTier,
    pub dsp: DspSettings,
    pub arbiter: ArbiterConfig,
    pub selected_preset: String,
    pub presets: Vec<String>,
    pub headphone_bindings: HashMap<String, String>,
    pub connected_peer_id: Option<u32>,
    pub connected_peer_name: Option<String>,
    pub transport_kind: Option<TransportKind>,
    pub hub_device_id: u32,
    pub room_members: Vec<RoomMemberState>,
    pub connected_count: usize,
    pub max_room_members: usize,
    pub hub_offline: bool,
    pub hub_reconnect_sec: u32,
    pub discovered_peers: Vec<DiscoveredPeerDto>,
    pub local_rms_db: f32,
    pub remote_rms_db: f32,
    pub active_exclusive_device: Option<u32>,
    pub local_volume: f32,
    pub local_muted: bool,
    pub remote_volume: f32,
    pub remote_muted: bool,
    pub spectrum: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredPeerDto {
    pub device_id: u32,
    pub device_name: String,
    pub platform: String,
    pub ip: String,
    pub ctrl_port: u16,
    pub pubkey_hex: String,
    pub role: DeviceRole,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MobileTelemetry {
    pub local_rms_db: f32,
    pub remote_rms_db: f32,
    pub member_rms_db: HashMap<u32, f32>,
    pub active_exclusive_device: Option<u32>,
    pub spectrum: Vec<f32>,
    pub connected_peer_name: Option<String>,
    pub transport_kind: Option<TransportKind>,
    pub hub_device_id: u32,
    pub connected_count: usize,
    pub hub_offline: bool,
    pub hub_reconnect_sec: u32,
    pub role: DeviceRole,
    pub mode: DualMode,
    pub latency_tier: LatencyTier,
    pub state_rev: u64,
    pub remote_sync_rev: u64,
    pub last_sync_kind: Option<String>,
    pub last_sync_note: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum BridgeCommand {
    GetSnapshot,
    GetTelemetry,
    SetPlatform {
        platform: DevicePlatform,
    },
    SetPower {
        power: bool,
    },
    SetRole {
        role: DeviceRole,
    },
    SetHubDevice {
        device_id: u32,
    },
    TakeoverAsHub,
    SetMode {
        mode: DualMode,
    },
    SetArbiterConfig {
        config: ArbiterConfig,
    },
    SetDspSettings {
        settings: DspSettings,
    },
    SelectPreset {
        name: String,
    },
    SaveCustomPreset {
        name: String,
    },
    ImportFacText {
        content: String,
    },
    BindHeadphone {
        headphone_id: String,
        preset_name: String,
    },
    OnHeadphoneChanged {
        headphone_id: Option<String>,
        #[allow(dead_code)]
        headphone_name: Option<String>,
    },
    SetChannelVolume {
        is_local: bool,
        gain: f32,
        muted: bool,
    },
    SetMemberVolume {
        device_id: u32,
        gain: f32,
        muted: bool,
    },
    ForceActive {
        is_local: bool,
    },
    ForceActiveMember {
        device_id: u32,
    },
    RenameDevice {
        device_id: u32,
        name: String,
    },
    SetLatencyTier {
        tier: LatencyTier,
    },
    PairLan {
        ip: String,
        port: u16,
        pubkey_hex: String,
        pin: String,
    },
    PairUri {
        uri: String,
    },
    ConnectUsb {
        host_pubkey_hex: Option<String>,
        pin: Option<String>,
    },
    ReconnectTrusted {
        ip: String,
        port: u16,
        usb: bool,
    },
    DisconnectMember {
        device_id: u32,
    },
    Disconnect,
    RotatePin,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct LastHubTarget {
    device_id: u32,
    name: String,
    ctrl_addr: SocketAddr,
    lan_ip: String,
    ctrl_port: u16,
    pubkey_hex: String,
    transport: TransportKind,
}

struct MutableState {
    local_device_name: String,
    local_platform: DevicePlatform,
    role: DeviceRole,
    latency_tier: LatencyTier,
    arbiter: ArbiterConfig,
    selected_preset: String,
    presets: BTreeMap<String, DspSettings>,
    profiles: HeadphoneProfileStore,
    local_volume: f32,
    local_muted: bool,
    remote_volume: f32,
    remote_muted: bool,
    device_volumes: HashMap<u32, (f32, bool)>,
    hub_device_id: u32,
    room_members: BTreeMap<u32, RoomMemberState>,
    hub_offline: bool,
    hub_reconnect_deadline_ms: Option<u64>,
    last_hub_target: Option<LastHubTarget>,
    local_rms_db: f32,
    remote_rms_db: f32,
    last_sync_kind: Option<String>,
    last_sync_note: Option<String>,
}

struct CaptureAccum {
    buf_48k: Vec<f32>,
    encoded: Vec<u8>,
    last_heartbeat: Instant,
    last_voice_at: Instant,
}

struct EngineCore {
    data_dir: PathBuf,
    identity: DeviceIdentity,
    transport: Arc<TransportNode>,
    discovery: Mutex<Option<DiscoveryService>>,
    mixer: Arc<Mutex<AudioMixer>>,
    spectrum: SpectrumSnapshot,
    state: RwLock<MutableState>,
    capture: Mutex<CaptureAccum>,
    pending_remote_pause: AtomicBool,
    state_rev: AtomicU64,
    remote_sync_rev: AtomicU64,
    reconnect_gen: AtomicU64,
    handoff_in_progress: AtomicBool,
    suppress_disconnect_recovery: AtomicBool,
    self_weak: Mutex<Option<Weak<EngineCore>>>,
}

impl EngineCore {
    fn create(device_name: &str, data_dir: &str) -> Result<Arc<Self>, String> {
        let dir = PathBuf::from(data_dir);
        let _ = fs::create_dir_all(&dir);

        let id_path = dir.join("identity.json");
        let identity = fs::read_to_string(&id_path)
            .ok()
            .and_then(|s| serde_json::from_str::<StoredIdentity>(&s).ok())
            .and_then(|st| DeviceIdentity::from_stored(&st).ok())
            .unwrap_or_else(|| {
                let id = DeviceIdentity::generate(device_name);
                if let Ok(json) = serde_json::to_string_pretty(&id.to_stored()) {
                    let _ = fs::write(&id_path, json);
                }
                id
            });

        let profiles = fs::read_to_string(dir.join("profiles.json"))
            .ok()
            .and_then(|s| HeadphoneProfileStore::from_json(&s).ok())
            .unwrap_or_default();

        let transport = Arc::new(
            TransportNode::start(
                identity.clone(),
                DevicePlatform::Android,
                DEFAULT_CTRL_PORT,
                DEFAULT_AUDIO_UDP_PORT,
                DEFAULT_USB_AUDIO_TCP_PORT,
            )
            .or_else(|_| TransportNode::start(identity.clone(), DevicePlatform::Android, 0, 0, 0))
            .map_err(|e| format!("transport start failed: {e}"))?,
        );

        let beacon = DiscoveryBeacon {
            device_id: identity.device_id,
            device_name: identity.device_name.clone(),
            platform: DevicePlatform::Android,
            ctrl_port: transport.ctrl_port(),
            audio_port: transport.audio_udp_port(),
            pubkey_hex: identity.public_key_hex(),
            role: DeviceRole::Hub,
            protocol_version: PROTOCOL_VERSION,
        };
        let discovery = DiscoveryService::start(beacon, DISCOVERY_PORT).ok();

        let mut presets = BTreeMap::new();
        for (name, settings) in DspSettings::builtin_presets() {
            presets.insert(name.to_string(), settings);
        }
        for (name, settings) in &profiles.custom_presets {
            presets.insert(name.clone(), settings.clone());
        }

        let arbiter = ArbiterConfig::default();
        let mut mixer = AudioMixer::new(MOBILE_SAMPLE_RATE, identity.device_id, arbiter.clone());
        if let Some(flat) = presets.get("Default") {
            mixer.apply_dsp_settings(flat);
        }
        let spectrum = mixer.spectrum_snapshot();
        let mixer = Arc::new(Mutex::new(mixer));

        let local_id = identity.device_id;
        let local_name = identity.device_name.clone();
        let local_lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());
        let mut device_volumes = HashMap::new();
        device_volumes.insert(local_id, (1.0, false));
        let mut room_members = BTreeMap::new();
        room_members.insert(
            local_id,
            RoomMemberState {
                device_id: local_id,
                device_name: local_name.clone(),
                platform: DevicePlatform::Android,
                role: DeviceRole::Hub,
                transport: TransportKind::LanWifi,
                lan_ip: local_lan_ip,
                ctrl_port: transport.ctrl_port(),
                pubkey_hex: identity.public_key_hex(),
                volume: 1.0,
                muted: false,
                online: true,
            },
        );

        let core = Arc::new(Self {
            data_dir: dir,
            identity,
            transport: Arc::clone(&transport),
            discovery: Mutex::new(discovery),
            mixer: Arc::clone(&mixer),
            spectrum,
            state: RwLock::new(MutableState {
                local_device_name: local_name,
                local_platform: DevicePlatform::Android,
                role: DeviceRole::Hub,
                latency_tier: LatencyTier::Balanced,
                arbiter,
                selected_preset: "Default".into(),
                presets,
                profiles,
                local_volume: 1.0,
                local_muted: false,
                remote_volume: 1.0,
                remote_muted: false,
                device_volumes,
                hub_device_id: local_id,
                room_members,
                hub_offline: false,
                hub_reconnect_deadline_ms: None,
                last_hub_target: None,
                local_rms_db: -100.0,
                remote_rms_db: -100.0,
                last_sync_kind: None,
                last_sync_note: None,
            }),
            capture: Mutex::new(CaptureAccum {
                buf_48k: Vec::with_capacity(4096),
                encoded: Vec::with_capacity(2048),
                last_heartbeat: Instant::now(),
                last_voice_at: Instant::now() - Duration::from_secs(1),
            }),
            pending_remote_pause: AtomicBool::new(false),
            state_rev: AtomicU64::new(1),
            remote_sync_rev: AtomicU64::new(0),
            reconnect_gen: AtomicU64::new(0),
            handoff_in_progress: AtomicBool::new(false),
            suppress_disconnect_recovery: AtomicBool::new(false),
            self_weak: Mutex::new(None),
        });
        *core.self_weak.lock() = Some(Arc::downgrade(&core));

        // Wire incoming audio frames into AudioMixer
        {
            let weak_rx = Arc::downgrade(&core);
            transport.set_on_audio(Arc::new(move |frame| {
                if let Some(c) = weak_rx.upgrade() {
                    c.mixer.lock().ingest_remote_packet(
                        frame.header.device_id,
                        frame.header.seq,
                        frame.header.codec,
                        frame.header.rms_db(),
                        frame.header.is_silent_heartbeat(),
                        &frame.payload,
                    );
                    c.state.write().remote_rms_db = frame.header.rms_db();
                }
            }));
        }

        // Wire incoming control messages
        {
            let weak_c = Arc::downgrade(&core);
            transport.set_on_control(Arc::new(move |peer_id, msg| {
                if let Some(c) = weak_c.upgrade() {
                    c.handle_remote_control(peer_id, msg);
                }
            }));
        }

        // Wire peer connected / disconnected lifecycle
        {
            let weak_conn = Arc::downgrade(&core);
            transport.set_on_connected(Arc::new(move |info| {
                if let Some(c) = weak_conn.upgrade() {
                    c.handle_peer_connected(info);
                }
            }));
        }
        {
            let weak_disc = Arc::downgrade(&core);
            transport.set_on_disconnected(Arc::new(move |peer_id| {
                if let Some(c) = weak_disc.upgrade() {
                    c.handle_peer_disconnected(peer_id);
                }
            }));
        }

        Ok(core)
    }

    fn local_lan_ip(&self) -> String {
        detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into())
    }

    fn is_hub(&self) -> bool {
        self.state.read().hub_device_id == self.identity.device_id
    }

    fn self_member_state(&self, role: DeviceRole) -> RoomMemberState {
        let s = self.state.read();
        let (volume, muted) = s
            .device_volumes
            .get(&self.identity.device_id)
            .copied()
            .unwrap_or((s.local_volume, s.local_muted));
        RoomMemberState {
            device_id: self.identity.device_id,
            device_name: s.local_device_name.clone(),
            platform: s.local_platform,
            role,
            transport: TransportKind::LanWifi,
            lan_ip: self.local_lan_ip(),
            ctrl_port: self.transport.ctrl_port(),
            pubkey_hex: self.identity.public_key_hex(),
            volume,
            muted,
            online: true,
        }
    }

    fn update_discovery_beacon(&self) {
        let (name, platform, role) = {
            let s = self.state.read();
            let role = if s.hub_device_id == self.identity.device_id {
                DeviceRole::Hub
            } else {
                DeviceRole::Source
            };
            (s.local_device_name.clone(), s.local_platform, role)
        };
        if let Some(ref disc) = *self.discovery.lock() {
            disc.update_beacon(DiscoveryBeacon {
                device_id: self.identity.device_id,
                device_name: name,
                platform,
                ctrl_port: self.transport.ctrl_port(),
                audio_port: self.transport.audio_udp_port(),
                pubkey_hex: self.identity.public_key_hex(),
                role,
                protocol_version: PROTOCOL_VERSION,
            });
        }
    }

    fn persist_profiles(&self) {
        let profiles = self.state.read().profiles.clone();
        if let Ok(json) = profiles.to_json() {
            let _ = fs::write(self.data_dir.join("profiles.json"), json);
        }
    }

    fn persist_identity_name(&self, new_name: &str) {
        let mut stored = self.identity.to_stored();
        stored.device_name = new_name.to_string();
        if let Ok(json) = serde_json::to_string_pretty(&stored) {
            let _ = fs::write(self.data_dir.join("identity.json"), json);
        }
    }

    fn bump_local_rev(&self) -> u64 {
        self.state_rev.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn record_remote_sync(&self, kind: &str, note: Option<String>) {
        {
            let mut s = self.state.write();
            s.last_sync_kind = Some(kind.to_string());
            s.last_sync_note = note;
        }
        self.state_rev.fetch_add(1, Ordering::AcqRel);
        self.remote_sync_rev.fetch_add(1, Ordering::AcqRel);
    }

    fn sanitize_arbiter_targets(arbiter: &mut ArbiterConfig, member_ids: &[u32]) {
        if let ArbitrationPolicy::PrimaryPriority(id) = arbiter.policy {
            if !member_ids.contains(&id) {
                arbiter.policy = ArbitrationPolicy::LastActiveWins;
            }
        }
        if let Some(id) = arbiter.ducking.trigger_device_id {
            if !member_ids.contains(&id) {
                arbiter.ducking.trigger_device_id = None;
            }
        }
    }

    fn build_room_members_as_hub(&self) -> Vec<RoomMemberState> {
        let peers = self.transport.active_peers_info();
        let s = self.state.read();
        let mut members = Vec::with_capacity(peers.len() + 1);
        let (self_vol, self_muted) = s
            .device_volumes
            .get(&self.identity.device_id)
            .copied()
            .unwrap_or((s.local_volume, s.local_muted));
        members.push(RoomMemberState {
            device_id: self.identity.device_id,
            device_name: s.local_device_name.clone(),
            platform: s.local_platform,
            role: DeviceRole::Hub,
            transport: TransportKind::LanWifi,
            lan_ip: self.local_lan_ip(),
            ctrl_port: self.transport.ctrl_port(),
            pubkey_hex: self.identity.public_key_hex(),
            volume: self_vol,
            muted: self_muted,
            online: true,
        });
        for p in peers {
            let (vol, muted) = s
                .device_volumes
                .get(&p.peer_device_id)
                .copied()
                .unwrap_or((1.0, false));
            let resolved_name = s
                .room_members
                .get(&p.peer_device_id)
                .map(|m| m.device_name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(p.peer_name);
            members.push(RoomMemberState {
                device_id: p.peer_device_id,
                device_name: resolved_name,
                platform: p.platform,
                role: DeviceRole::Source,
                transport: p.transport,
                lan_ip: p.lan_ip,
                ctrl_port: p.peer_ctrl_port,
                pubkey_hex: p.pubkey_hex,
                volume: vol,
                muted,
                online: true,
            });
        }
        sort_members(members, self.identity.device_id)
    }

    fn broadcast_room_state_as_hub(&self) {
        let members = self.build_room_members_as_hub();
        let member_ids: Vec<u32> = members.iter().map(|m| m.device_id).collect();
        let (arbiter, latency_tier) = {
            let mut s = self.state.write();
            Self::sanitize_arbiter_targets(&mut s.arbiter, &member_ids);
            s.role = DeviceRole::Hub;
            s.hub_device_id = self.identity.device_id;
            s.hub_offline = false;
            s.hub_reconnect_deadline_ms = None;
            s.room_members.clear();
            for m in &members {
                s.room_members.insert(m.device_id, m.clone());
                s.device_volumes.insert(m.device_id, (m.volume, m.muted));
            }
            if let Some(first_remote) = members.iter().find(|m| m.device_id != self.identity.device_id) {
                s.remote_volume = first_remote.volume;
                s.remote_muted = first_remote.muted;
            }
            (s.arbiter.clone(), s.latency_tier)
        };
        {
            let mut mix = self.mixer.lock();
            mix.set_arbiter_config(arbiter.clone());
            mix.set_latency_tier(latency_tier);
            for m in &members {
                mix.set_channel_volume(m.device_id, m.volume, m.muted);
            }
        }
        self.transport.set_redirect_target(None);
        self.update_discovery_beacon();

        if self.transport.peer_count() > 0 {
            let revision = self.bump_local_rev();
            let msg = ControlMessage::RoomStateSync {
                revision,
                hub_device_id: self.identity.device_id,
                mode: arbiter.mode,
                arbitration: arbiter.policy,
                debounce_ms: arbiter.debounce_ms,
                release_ms: arbiter.release_ms,
                auto_pause_displaced: arbiter.auto_pause_displaced,
                ducking: arbiter.ducking,
                latency_tier,
                members,
                hub_handoff_pin: self.transport.pairing_pin(),
            };
            let _ = self.transport.broadcast_control(&msg);
        }
    }

    fn handle_peer_connected(&self, info: PeerLinkInfo) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);

        if !info.pubkey_hex.is_empty() {
            self.transport.add_trusted_peer(TrustedPeer {
                device_id: info.peer_device_id,
                device_name: info.peer_name.clone(),
                pubkey_hex: info.pubkey_hex.clone(),
            });
        }

        let peer_count = self.transport.peer_count();
        let was_hub_offline = self.state.read().hub_offline;
        let already_multi_hub = !info.is_inbound && peer_count > 1 && self.is_hub();

        if (info.is_inbound && !was_hub_offline) || already_multi_hub {
            {
                let mut s = self.state.write();
                s.device_volumes
                    .entry(info.peer_device_id)
                    .or_insert((1.0, false));
                s.room_members.insert(
                    info.peer_device_id,
                    RoomMemberState {
                        device_id: info.peer_device_id,
                        device_name: info.peer_name.clone(),
                        platform: info.platform,
                        role: DeviceRole::Source,
                        transport: info.transport,
                        lan_ip: info.lan_ip.clone(),
                        ctrl_port: info.peer_ctrl_port,
                        pubkey_hex: info.pubkey_hex.clone(),
                        volume: 1.0,
                        muted: false,
                        online: true,
                    },
                );
            }
            self.broadcast_room_state_as_hub();
            self.record_remote_sync(
                "member_join",
                Some(format!("{} 已加入音频房间", info.peer_name)),
            );
        } else {
            let self_member = self.self_member_state(DeviceRole::Source);
            {
                let mut s = self.state.write();
                s.role = DeviceRole::Source;
                s.hub_device_id = info.peer_device_id;
                s.hub_offline = false;
                s.hub_reconnect_deadline_ms = None;
                s.last_hub_target = Some(LastHubTarget {
                    device_id: info.peer_device_id,
                    name: info.peer_name.clone(),
                    ctrl_addr: info.ctrl_addr,
                    lan_ip: info.lan_ip.clone(),
                    ctrl_port: info.peer_ctrl_port,
                    pubkey_hex: info.pubkey_hex.clone(),
                    transport: info.transport,
                });
                s.room_members.clear();
                s.room_members.insert(
                    info.peer_device_id,
                    RoomMemberState {
                        device_id: info.peer_device_id,
                        device_name: info.peer_name.clone(),
                        platform: info.platform,
                        role: DeviceRole::Hub,
                        transport: info.transport,
                        lan_ip: info.lan_ip.clone(),
                        ctrl_port: info.peer_ctrl_port,
                        pubkey_hex: info.pubkey_hex.clone(),
                        volume: 1.0,
                        muted: false,
                        online: true,
                    },
                );
                s.room_members.insert(self.identity.device_id, self_member);
            }
            self.update_discovery_beacon();
            self.state_rev.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn reset_to_standby(&self, note: Option<String>) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);
        self.transport.set_redirect_target(None);
        let self_member = self.self_member_state(DeviceRole::Hub);
        let arbiter = {
            let mut s = self.state.write();
            s.role = DeviceRole::Hub;
            s.hub_device_id = self.identity.device_id;
            s.hub_offline = false;
            s.hub_reconnect_deadline_ms = None;
            s.last_hub_target = None;
            s.room_members.clear();
            s.room_members.insert(self.identity.device_id, self_member);
            Self::sanitize_arbiter_targets(&mut s.arbiter, &[self.identity.device_id]);
            s.arbiter.clone()
        };
        self.mixer.lock().set_arbiter_config(arbiter);
        self.update_discovery_beacon();
        self.record_remote_sync("standby", note);
    }

    fn handle_peer_disconnected(&self, peer_id: u32) {
        self.mixer.lock().remove_remote(peer_id);

        if self.suppress_disconnect_recovery.load(Ordering::Acquire)
            || self.handoff_in_progress.load(Ordering::Acquire)
        {
            return;
        }

        let (was_hub, current_hub_id, peer_name) = {
            let s = self.state.read();
            let name = s
                .room_members
                .get(&peer_id)
                .map(|m| m.device_name.clone())
                .unwrap_or_else(|| "对端设备".into());
            (
                s.hub_device_id == self.identity.device_id,
                s.hub_device_id,
                name,
            )
        };

        if was_hub {
            self.state.write().room_members.remove(&peer_id);
            if self.transport.peer_count() > 0 {
                self.broadcast_room_state_as_hub();
                self.record_remote_sync("member_leave", Some(format!("{peer_name} 已离开房间")));
            } else {
                self.reset_to_standby(Some(format!("{peer_name} 已断开，返回待机")));
            }
        } else if peer_id == current_hub_id {
            self.transport.set_redirect_target(None);
            let deadline = now_unix_ms() + HUB_RECONNECT_WINDOW_MS;
            let target = {
                let mut s = self.state.write();
                s.hub_offline = true;
                s.hub_reconnect_deadline_ms = Some(deadline);
                s.last_hub_target.clone()
            };
            self.record_remote_sync(
                "hub_offline",
                Some(format!("中枢 {peer_name} 离线，正在自动重连（15s）…")),
            );
            self.spawn_hub_reconnect_loop(target, deadline);
        }
    }

    fn spawn_hub_reconnect_loop(&self, target: Option<LastHubTarget>, deadline_ms: u64) {
        let gen = self.reconnect_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let Some(weak) = self.self_weak.lock().clone() else {
            return;
        };
        std::thread::Builder::new()
            .name("dw-mob-reconnect".into())
            .spawn(move || {
                let backoff_ms = [1_000u64, 2_000, 3_000, 4_000, 4_500];
                for delay in backoff_ms {
                    let mut waited = 0u64;
                    while waited < delay {
                        std::thread::sleep(Duration::from_millis(200));
                        waited += 200;
                        let Some(c) = weak.upgrade() else {
                            return;
                        };
                        if c.reconnect_gen.load(Ordering::Acquire) != gen
                            || c.transport.peer_count() > 0
                        {
                            return;
                        }
                        if now_unix_ms() >= deadline_ms {
                            break;
                        }
                    }
                    let Some(c) = weak.upgrade() else {
                        return;
                    };
                    if c.reconnect_gen.load(Ordering::Acquire) != gen
                        || c.transport.peer_count() > 0
                    {
                        return;
                    }
                    if now_unix_ms() >= deadline_ms {
                        break;
                    }
                    if let Some(ref t) = target {
                        if c.transport.reconnect_trusted(t.ctrl_addr, t.transport).is_ok() {
                            return;
                        }
                        if let Ok(lan_addr) = format!("{}:{}", t.lan_ip, t.ctrl_port).parse::<SocketAddr>() {
                            if lan_addr != t.ctrl_addr
                                && c.transport
                                    .reconnect_trusted(lan_addr, TransportKind::LanWifi)
                                    .is_ok()
                            {
                                return;
                            }
                        }
                    }
                }
                loop {
                    let Some(c) = weak.upgrade() else {
                        return;
                    };
                    if c.reconnect_gen.load(Ordering::Acquire) != gen
                        || c.transport.peer_count() > 0
                    {
                        return;
                    }
                    if now_unix_ms() >= deadline_ms {
                        c.reset_to_standby(Some("重连中枢超时，已返回待机状态".into()));
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
            .ok();
    }

    fn apply_room_state_sync(
        &self,
        hub_device_id: u32,
        mode: DualMode,
        arbitration: ArbitrationPolicy,
        debounce_ms: u32,
        release_ms: u32,
        auto_pause_displaced: bool,
        ducking: DuckingConfig,
        latency_tier: LatencyTier,
        members: Vec<RoomMemberState>,
        hub_handoff_pin: String,
    ) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);

        let local_id = self.identity.device_id;
        let am_hub = hub_device_id == local_id;
        let new_role = if am_hub {
            DeviceRole::Hub
        } else {
            DeviceRole::Source
        };

        for m in &members {
            if m.device_id != local_id && !m.pubkey_hex.is_empty() {
                self.transport.add_trusted_peer(TrustedPeer {
                    device_id: m.device_id,
                    device_name: m.device_name.clone(),
                    pubkey_hex: m.pubkey_hex.clone(),
                });
            }
        }

        if am_hub {
            self.transport.set_redirect_target(None);
        } else if let Some(hub_m) = members.iter().find(|m| m.device_id == hub_device_id) {
            if !hub_m.lan_ip.is_empty() && hub_m.ctrl_port > 0 && !hub_handoff_pin.is_empty() {
                self.transport.set_redirect_target(Some(RedirectTarget {
                    hub_device_id,
                    hub_name: hub_m.device_name.clone(),
                    hub_ip: hub_m.lan_ip.clone(),
                    hub_ctrl_port: hub_m.ctrl_port,
                    hub_pubkey_hex: hub_m.pubkey_hex.clone(),
                    handoff_pin: hub_handoff_pin,
                }));
            }
        }

        let updated_arb = {
            let mut s = self.state.write();
            s.role = new_role;
            s.hub_device_id = hub_device_id;
            s.hub_offline = false;
            s.hub_reconnect_deadline_ms = None;
            s.latency_tier = latency_tier;
            s.arbiter.mode = mode;
            s.arbiter.policy = arbitration;
            s.arbiter.debounce_ms = debounce_ms;
            s.arbiter.release_ms = release_ms;
            s.arbiter.auto_pause_displaced = auto_pause_displaced;
            s.arbiter.ducking = ducking;
            s.room_members.clear();
            for m in &members {
                let g = m.volume.clamp(0.0, 1.5);
                let mut clean_m = m.clone();
                clean_m.volume = g;
                s.room_members.insert(m.device_id, clean_m);
                s.device_volumes.insert(m.device_id, (g, m.muted));
                if m.device_id == local_id {
                    s.local_volume = g;
                    s.local_muted = m.muted;
                }
            }
            if let Some(first_remote) = members.iter().find(|m| m.device_id != local_id) {
                s.remote_volume = first_remote.volume.clamp(0.0, 1.5);
                s.remote_muted = first_remote.muted;
            }
            if !am_hub {
                if let Some(hub_m) = members.iter().find(|m| m.device_id == hub_device_id) {
                    let ctrl_addr = self
                        .transport
                        .peer_info(hub_device_id)
                        .map(|p| p.ctrl_addr)
                        .or_else(|| format!("{}:{}", hub_m.lan_ip, hub_m.ctrl_port).parse().ok());
                    if let Some(addr) = ctrl_addr {
                        s.last_hub_target = Some(LastHubTarget {
                            device_id: hub_device_id,
                            name: hub_m.device_name.clone(),
                            ctrl_addr: addr,
                            lan_ip: hub_m.lan_ip.clone(),
                            ctrl_port: hub_m.ctrl_port,
                            pubkey_hex: hub_m.pubkey_hex.clone(),
                            transport: hub_m.transport,
                        });
                    }
                }
            }
            s.arbiter.clone()
        };
        {
            let mut m = self.mixer.lock();
            m.set_arbiter_config(updated_arb);
            m.set_latency_tier(latency_tier);
            for mem in &members {
                m.set_channel_volume(mem.device_id, mem.volume.clamp(0.0, 1.5), mem.muted);
            }
        }
        self.update_discovery_beacon();
    }

    fn initiate_hub_handoff(&self, target_hub_id: u32) {
        if target_hub_id == self.identity.device_id || !self.is_hub() {
            return;
        }
        let Some(target_peer) = self.transport.peer_info(target_hub_id) else {
            return;
        };
        let peer_count = self.transport.peer_count();
        let (arbiter, latency_tier) = {
            let s = self.state.read();
            (s.arbiter.clone(), s.latency_tier)
        };
        let mut new_members = self.build_room_members_as_hub();
        for m in &mut new_members {
            m.role = if m.device_id == target_hub_id {
                DeviceRole::Hub
            } else {
                DeviceRole::Source
            };
        }
        let new_members = sort_members(new_members, target_hub_id);

        if peer_count == 1 {
            // 2-device in-place swap (0ms interruption, works over pure USB!)
            let rev = self.bump_local_rev();
            {
                let mut s = self.state.write();
                s.role = DeviceRole::Source;
                s.hub_device_id = target_hub_id;
                s.room_members.clear();
                for m in &new_members {
                    s.room_members.insert(m.device_id, m.clone());
                }
                s.last_hub_target = Some(LastHubTarget {
                    device_id: target_hub_id,
                    name: target_peer.peer_name.clone(),
                    ctrl_addr: target_peer.ctrl_addr,
                    lan_ip: target_peer.lan_ip.clone(),
                    ctrl_port: target_peer.peer_ctrl_port,
                    pubkey_hex: target_peer.pubkey_hex.clone(),
                    transport: target_peer.transport,
                });
            }
            self.update_discovery_beacon();
            let _ = self.transport.send_control_to(
                target_hub_id,
                &ControlMessage::RoomStateSync {
                    revision: rev,
                    hub_device_id: target_hub_id,
                    mode: arbiter.mode,
                    arbitration: arbiter.policy,
                    debounce_ms: arbiter.debounce_ms,
                    release_ms: arbiter.release_ms,
                    auto_pause_displaced: arbiter.auto_pause_displaced,
                    ducking: arbiter.ducking,
                    latency_tier,
                    members: new_members,
                    hub_handoff_pin: String::new(),
                },
            );
            self.record_remote_sync(
                "role",
                Some(format!("耳机中枢已切换至 {}", target_peer.peer_name)),
            );
            return;
        }

        // 3..=6 devices: Star re-rooting via HubHandoff
        let handoff_pin = generate_pairing_pin();
        let rev = self.bump_local_rev();
        let handoff_msg = ControlMessage::HubHandoff {
            revision: rev,
            new_hub_id: target_hub_id,
            new_hub_name: target_peer.peer_name.clone(),
            new_hub_ip: target_peer.lan_ip.clone(),
            new_hub_ctrl_port: target_peer.peer_ctrl_port,
            new_hub_pubkey_hex: target_peer.pubkey_hex.clone(),
            handoff_pin: handoff_pin.clone(),
            members: new_members.clone(),
        };

        self.handoff_in_progress.store(true, Ordering::Release);
        {
            let mut s = self.state.write();
            s.role = DeviceRole::Source;
            s.hub_device_id = target_hub_id;
            s.room_members.clear();
            for m in &new_members {
                s.room_members.insert(m.device_id, m.clone());
            }
            if let Ok(addr) = format!("{}:{}", target_peer.lan_ip, target_peer.peer_ctrl_port).parse() {
                s.last_hub_target = Some(LastHubTarget {
                    device_id: target_hub_id,
                    name: target_peer.peer_name.clone(),
                    ctrl_addr: addr,
                    lan_ip: target_peer.lan_ip.clone(),
                    ctrl_port: target_peer.peer_ctrl_port,
                    pubkey_hex: target_peer.pubkey_hex.clone(),
                    transport: TransportKind::LanWifi,
                });
            }
        }
        self.update_discovery_beacon();

        let _ = self.transport.send_control_to(target_hub_id, &handoff_msg);
        let _ = self
            .transport
            .broadcast_control_except(target_hub_id, &handoff_msg);
        self.record_remote_sync(
            "role",
            Some(format!("正在将中枢移交至 {}…", target_peer.peer_name)),
        );

        let Some(weak) = self.self_weak.lock().clone() else {
            return;
        };
        let ip = target_peer.lan_ip;
        let port = target_peer.peer_ctrl_port;
        let pk = target_peer.pubkey_hex;
        let name = target_peer.peer_name;
        std::thread::Builder::new()
            .name("dw-mob-handoff-tx".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(120));
                let Some(c) = weak.upgrade() else {
                    return;
                };
                c.transport.disconnect();
                c.migrate_source_to_new_hub(&ip, port, &pk, &handoff_pin, &name);
            })
            .ok();
    }

    fn migrate_source_to_new_hub(
        &self,
        hub_ip: &str,
        hub_port: u16,
        hub_pk: &str,
        handoff_pin: &str,
        hub_name: &str,
    ) {
        let Ok(addr) = format!("{hub_ip}:{hub_port}").parse::<SocketAddr>() else {
            self.handoff_in_progress.store(false, Ordering::Release);
            self.reset_to_standby(Some("新中枢地址无效，已返回待机".into()));
            return;
        };
        let mut connected = false;
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(180));
            }
            if self
                .transport
                .connect_and_pair(addr, hub_pk, handoff_pin, TransportKind::LanWifi)
                .is_ok()
                || self
                    .transport
                    .reconnect_trusted(addr, TransportKind::LanWifi)
                    .is_ok()
            {
                connected = true;
                break;
            }
        }
        self.handoff_in_progress.store(false, Ordering::Release);
        if !connected {
            let deadline = now_unix_ms() + HUB_RECONNECT_WINDOW_MS;
            let target = {
                let mut s = self.state.write();
                s.hub_offline = true;
                s.hub_reconnect_deadline_ms = Some(deadline);
                s.last_hub_target.clone()
            };
            self.record_remote_sync(
                "hub_offline",
                Some(format!("迁移至新中枢 {hub_name} 失败，正在自动重试…")),
            );
            self.spawn_hub_reconnect_loop(target, deadline);
        }
    }

    fn handle_remote_control(&self, peer_id: u32, msg: ControlMessage) {
        let my_id = self.identity.device_id;
        match msg {
            ControlMessage::RemoteMediaControl {
                target_device_id,
                action,
            } => {
                if target_device_id == my_id && action == MediaAction::Pause {
                    self.pending_remote_pause.store(true, Ordering::Release);
                }
            }
            ControlMessage::RoleNegotiate {
                proposed_hub_id, ..
            } => {
                if self.is_hub() {
                    if proposed_hub_id != my_id {
                        self.initiate_hub_handoff(proposed_hub_id);
                    }
                } else if proposed_hub_id == my_id {
                    self.broadcast_room_state_as_hub();
                    self.record_remote_sync("role", Some("本机已切换为耳机中枢".into()));
                }
            }
            ControlMessage::ModeUpdate {
                mode,
                arbitration,
                debounce_ms,
                release_ms,
                auto_pause_displaced,
                ducking,
            } => {
                let (updated, mode_changed) = {
                    let mut s = self.state.write();
                    let changed = s.arbiter.mode != mode;
                    s.arbiter.mode = mode;
                    s.arbiter.policy = arbitration;
                    s.arbiter.debounce_ms = debounce_ms;
                    s.arbiter.release_ms = release_ms;
                    s.arbiter.auto_pause_displaced = auto_pause_displaced;
                    s.arbiter.ducking = ducking;
                    (s.arbiter.clone(), changed)
                };
                self.mixer.lock().set_arbiter_config(updated);
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                }
                let note = if mode_changed {
                    match mode {
                        DualMode::Exclusive => "已同步房间模式：模式一（独占）",
                        DualMode::SimultaneousMix => "已同步房间模式：模式二（多设备同播）",
                    }
                } else {
                    "已同步房间双模仲裁参数"
                };
                self.record_remote_sync("mode", Some(note.to_string()));
            }
            ControlMessage::LatencyTierUpdate { tier } => {
                self.state.write().latency_tier = tier;
                self.mixer.lock().set_latency_tier(tier);
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                }
                let note = match tier {
                    LatencyTier::EsportsLowLatency => "已同步房间音质：电竞 5ms",
                    LatencyTier::Balanced => "已同步房间音质：均衡无损",
                    LatencyTier::HiFi => "已同步房间音质：母带 24-bit",
                };
                self.record_remote_sync("tier", Some(note.to_string()));
            }
            ControlMessage::ChannelVolume {
                device_id,
                gain,
                muted,
            } => {
                let clamped = gain.clamp(0.0, 1.5);
                let mute_note = {
                    let mut s = self.state.write();
                    let prev_muted = s
                        .device_volumes
                        .get(&device_id)
                        .map(|(_, m)| *m)
                        .unwrap_or(false);
                    s.device_volumes.insert(device_id, (clamped, muted));
                    if let Some(m) = s.room_members.get_mut(&device_id) {
                        m.volume = clamped;
                        m.muted = muted;
                    }
                    if device_id == my_id {
                        s.local_volume = clamped;
                        s.local_muted = muted;
                    } else if s.room_members.keys().find(|&&id| id != my_id) == Some(&device_id) {
                        s.remote_volume = clamped;
                        s.remote_muted = muted;
                    }
                    if prev_muted != muted {
                        let name = s
                            .room_members
                            .get(&device_id)
                            .map(|m| m.device_name.clone())
                            .unwrap_or_else(|| "设备".into());
                        Some(if muted {
                            format!("已同步：{name} 静音")
                        } else {
                            format!("已同步：{name} 取消静音")
                        })
                    } else {
                        None
                    }
                };
                self.mixer.lock().set_channel_volume(device_id, clamped, muted);
                if self.is_hub() {
                    let _ = self.transport.broadcast_control_except(
                        peer_id,
                        &ControlMessage::ChannelVolume {
                            device_id,
                            gain: clamped,
                            muted,
                        },
                    );
                }
                self.record_remote_sync("volume", mute_note);
            }
            ControlMessage::MemberRename {
                device_id,
                device_name,
            } => {
                let clean: String = device_name.trim().chars().take(32).collect();
                if clean.is_empty() {
                    return;
                }
                {
                    let mut s = self.state.write();
                    if device_id == my_id {
                        s.local_device_name = clean.clone();
                    }
                    if let Some(m) = s.room_members.get_mut(&device_id) {
                        m.device_name = clean.clone();
                    }
                }
                if device_id == my_id {
                    self.persist_identity_name(&clean);
                    self.transport.set_device_name(clean.clone());
                    self.update_discovery_beacon();
                } else {
                    self.transport.update_peer_name(device_id, clean.clone());
                }
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                }
                self.record_remote_sync("rename", Some(format!("设备已更名为 {clean}")));
            }
            ControlMessage::MemberLeave { device_id } => {
                if device_id == my_id {
                    self.suppress_disconnect_recovery.store(true, Ordering::Release);
                    self.transport.disconnect();
                    self.suppress_disconnect_recovery.store(false, Ordering::Release);
                    self.reset_to_standby(Some("已离开多设备音频房间".into()));
                } else if self.is_hub() {
                    let _ = self
                        .transport
                        .send_control_to(device_id, &ControlMessage::MemberLeave { device_id });
                    self.transport.disconnect_peer(device_id);
                }
            }
            ControlMessage::RoomStateSync {
                hub_device_id,
                mode,
                arbitration,
                debounce_ms,
                release_ms,
                auto_pause_displaced,
                ducking,
                latency_tier,
                members,
                hub_handoff_pin,
                ..
            } => {
                let became_hub = hub_device_id == my_id && !self.is_hub();
                self.apply_room_state_sync(
                    hub_device_id,
                    mode,
                    arbitration,
                    debounce_ms,
                    release_ms,
                    auto_pause_displaced,
                    ducking,
                    latency_tier,
                    members,
                    hub_handoff_pin,
                );
                if became_hub {
                    self.broadcast_room_state_as_hub();
                    self.record_remote_sync("role", Some("本机已切换为耳机中枢".into()));
                } else {
                    self.record_remote_sync("room_sync", None);
                }
            }
            ControlMessage::HubHandoff {
                new_hub_id,
                new_hub_name,
                new_hub_ip,
                new_hub_ctrl_port,
                new_hub_pubkey_hex,
                handoff_pin,
                members,
                ..
            } => {
                for m in &members {
                    if m.device_id != my_id && !m.pubkey_hex.is_empty() {
                        self.transport.add_trusted_peer(TrustedPeer {
                            device_id: m.device_id,
                            device_name: m.device_name.clone(),
                            pubkey_hex: m.pubkey_hex.clone(),
                        });
                    }
                }
                self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
                if new_hub_id == my_id {
                    self.handoff_in_progress.store(true, Ordering::Release);
                    self.transport.set_pairing_pin(handoff_pin);
                    self.transport.set_redirect_target(None);
                    {
                        let mut s = self.state.write();
                        s.role = DeviceRole::Hub;
                        s.hub_device_id = my_id;
                        s.hub_offline = false;
                        s.hub_reconnect_deadline_ms = None;
                        s.room_members.clear();
                        for m in &members {
                            s.room_members.insert(m.device_id, m.clone());
                            s.device_volumes.insert(m.device_id, (m.volume, m.muted));
                        }
                    }
                    {
                        let mut mix = self.mixer.lock();
                        for m in &members {
                            mix.set_channel_volume(m.device_id, m.volume.clamp(0.0, 1.5), m.muted);
                        }
                    }
                    self.update_discovery_beacon();
                    self.record_remote_sync("role", Some("本机已接管成为耳机中枢".into()));
                    if let Some(weak) = self.self_weak.lock().clone() {
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(2500));
                            if let Some(c) = weak.upgrade() {
                                c.handoff_in_progress.store(false, Ordering::Release);
                            }
                        });
                    }
                } else {
                    self.handoff_in_progress.store(true, Ordering::Release);
                    {
                        let mut s = self.state.write();
                        s.role = DeviceRole::Source;
                        s.hub_device_id = new_hub_id;
                        s.hub_offline = false;
                        s.hub_reconnect_deadline_ms = None;
                        s.room_members.clear();
                        for m in &members {
                            s.room_members.insert(m.device_id, m.clone());
                            s.device_volumes.insert(m.device_id, (m.volume, m.muted));
                        }
                        if let Ok(addr) = format!("{new_hub_ip}:{new_hub_ctrl_port}").parse() {
                            s.last_hub_target = Some(LastHubTarget {
                                device_id: new_hub_id,
                                name: new_hub_name.clone(),
                                ctrl_addr: addr,
                                lan_ip: new_hub_ip.clone(),
                                ctrl_port: new_hub_ctrl_port,
                                pubkey_hex: new_hub_pubkey_hex.clone(),
                                transport: TransportKind::LanWifi,
                            });
                        }
                    }
                    self.update_discovery_beacon();
                    self.record_remote_sync(
                        "role",
                        Some(format!("正在迁移至新中枢 {new_hub_name}…")),
                    );
                    if let Some(weak) = self.self_weak.lock().clone() {
                        std::thread::Builder::new()
                            .name("dw-mob-handoff-rx".into())
                            .spawn(move || {
                                std::thread::sleep(Duration::from_millis(160));
                                let Some(c) = weak.upgrade() else {
                                    return;
                                };
                                c.transport.disconnect();
                                c.migrate_source_to_new_hub(
                                    &new_hub_ip,
                                    new_hub_ctrl_port,
                                    &new_hub_pubkey_hex,
                                    &handoff_pin,
                                    &new_hub_name,
                                );
                            })
                            .ok();
                    }
                }
            }
            ControlMessage::StateSync {
                hub_device_id,
                mode,
                arbitration,
                debounce_ms,
                release_ms,
                auto_pause_displaced,
                ducking,
                latency_tier,
                pc_volume,
                pc_muted,
                remote_volume,
                remote_muted,
                ..
            } => {
                // Legacy v1-style StateSync compatibility (also exercised by existing unit tests)
                let new_role = if hub_device_id == my_id {
                    DeviceRole::Hub
                } else {
                    DeviceRole::Source
                };
                let local_v = remote_volume.clamp(0.0, 1.5);
                let remote_v = pc_volume.clamp(0.0, 1.5);
                let mut members = vec![self.self_member_state(new_role)];
                members[0].volume = local_v;
                members[0].muted = remote_muted;
                if let Some(p) = self.transport.peer_info(peer_id) {
                    members.push(RoomMemberState {
                        device_id: p.peer_device_id,
                        device_name: p.peer_name,
                        platform: p.platform,
                        role: if hub_device_id == p.peer_device_id {
                            DeviceRole::Hub
                        } else {
                            DeviceRole::Source
                        },
                        transport: p.transport,
                        lan_ip: p.lan_ip,
                        ctrl_port: p.peer_ctrl_port,
                        pubkey_hex: p.pubkey_hex,
                        volume: remote_v,
                        muted: pc_muted,
                        online: true,
                    });
                }
                self.apply_room_state_sync(
                    hub_device_id,
                    mode,
                    arbitration,
                    debounce_ms,
                    release_ms,
                    auto_pause_displaced,
                    ducking,
                    latency_tier,
                    members,
                    String::new(),
                );
                let mode_txt = match mode {
                    DualMode::Exclusive => "模式一",
                    DualMode::SimultaneousMix => "模式二",
                };
                let tier_txt = match latency_tier {
                    LatencyTier::EsportsLowLatency => "电竞 5ms",
                    LatencyTier::Balanced => "均衡无损",
                    LatencyTier::HiFi => "母带 24-bit",
                };
                self.record_remote_sync("initial", Some(format!("已对齐中枢设置：{mode_txt} · {tier_txt}")));
            }
            ControlMessage::Ping { ts_us } => {
                let _ = self
                    .transport
                    .send_control_to(peer_id, &ControlMessage::Pong { ts_us });
            }
            _ => {}
        }
    }

    fn dispatch_events(&self, events: &[ArbiterEvent]) {
        for ev in events {
            if let ArbiterEvent::PauseDisplaced { device_id } = ev {
                if *device_id == self.identity.device_id {
                    self.pending_remote_pause.store(true, Ordering::Release);
                } else {
                    let _ = self.transport.send_control_to(
                        *device_id,
                        &ControlMessage::RemoteMediaControl {
                            target_device_id: *device_id,
                            action: MediaAction::Pause,
                        },
                    );
                }
            }
        }
    }

    fn hub_reconnect_sec(s: &MutableState) -> u32 {
        if !s.hub_offline {
            return 0;
        }
        let Some(deadline) = s.hub_reconnect_deadline_ms else {
            return 0;
        };
        let rem = deadline.saturating_sub(now_unix_ms());
        ((rem + 999) / 1000) as u32
    }

    fn snapshot(&self) -> MobileSnapshot {
        let lan_ip = self.local_lan_ip();
        let pin = self.transport.pairing_pin();
        let peers = self.transport.active_peers_info();
        let connected_count = peers.len();
        let peer = peers.first().cloned();
        let discovered_peers = self
            .discovery
            .lock()
            .as_ref()
            .map(|d| {
                d.list_peers()
                    .into_iter()
                    .map(|p| DiscoveredPeerDto {
                        device_id: p.beacon.device_id,
                        device_name: p.beacon.device_name,
                        platform: format!("{:?}", p.beacon.platform),
                        ip: p.ip.to_string(),
                        ctrl_port: p.beacon.ctrl_port,
                        pubkey_hex: p.beacon.pubkey_hex,
                        role: p.beacon.role,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut bands = [0.0_f32; 10];
        self.spectrum.load(&mut bands);

        let (dsp, active_excl) = {
            let m = self.mixer.lock();
            (m.dsp_settings().clone(), m.active_exclusive_device())
        };
        let s = self.state.read();
        let mut qr_ident = self.identity.clone();
        qr_ident.device_name = s.local_device_name.clone();
        let qr_uri = build_qr_pairing_uri(&lan_ip, self.transport.ctrl_port(), &pin, &qr_ident);
        let room_members = sort_members(
            s.room_members.values().cloned().collect(),
            s.hub_device_id,
        );
        let hub_reconnect_sec = Self::hub_reconnect_sec(&s);

        MobileSnapshot {
            local_device_id: self.identity.device_id,
            local_device_name: s.local_device_name.clone(),
            local_platform: s.local_platform,
            local_lan_ip: lan_ip,
            ctrl_port: self.transport.ctrl_port(),
            pairing_pin: pin,
            qr_uri,
            role: s.role,
            latency_tier: s.latency_tier,
            dsp,
            arbiter: s.arbiter.clone(),
            selected_preset: s.selected_preset.clone(),
            presets: s.presets.keys().cloned().collect(),
            headphone_bindings: s.profiles.bindings.clone(),
            connected_peer_id: peer.as_ref().map(|p| p.peer_device_id),
            connected_peer_name: peer.as_ref().map(|p| p.peer_name.clone()),
            transport_kind: peer.as_ref().map(|p| p.transport),
            hub_device_id: s.hub_device_id,
            room_members,
            connected_count,
            max_room_members: MAX_ROOM_MEMBERS,
            hub_offline: s.hub_offline,
            hub_reconnect_sec,
            discovered_peers,
            local_rms_db: s.local_rms_db,
            remote_rms_db: s.remote_rms_db,
            active_exclusive_device: active_excl,
            local_volume: s.local_volume,
            local_muted: s.local_muted,
            remote_volume: s.remote_volume,
            remote_muted: s.remote_muted,
            spectrum: bands.to_vec(),
        }
    }

    fn set_hub_device(&self, target_hub_id: u32) {
        if self.transport.peer_count() == 0 {
            return;
        }
        let current_hub = self.state.read().hub_device_id;
        if target_hub_id == current_hub {
            return;
        }
        if self.is_hub() {
            self.initiate_hub_handoff(target_hub_id);
        } else {
            let _ = self.transport.broadcast_control(&ControlMessage::RoleNegotiate {
                proposed_hub_id: target_hub_id,
                headphone_connected: target_hub_id == self.identity.device_id,
                headphone_name: None,
                force: true,
            });
        }
    }

    fn takeover_as_hub(&self) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);

        let local_id = self.identity.device_id;
        let old_hub_id = self.state.read().hub_device_id;
        let surviving: Vec<RoomMemberState> = self
            .state
            .read()
            .room_members
            .values()
            .filter(|m| m.device_id != local_id && m.device_id != old_hub_id)
            .cloned()
            .collect();

        self.transport.set_redirect_target(None);
        {
            let mut s = self.state.write();
            s.role = DeviceRole::Hub;
            s.hub_device_id = local_id;
            s.hub_offline = false;
            s.hub_reconnect_deadline_ms = None;
            s.last_hub_target = None;
        }
        self.broadcast_room_state_as_hub();
        self.record_remote_sync("role", Some("已由本机接管成为新中枢".into()));

        if !surviving.is_empty() {
            if let Some(weak) = self.self_weak.lock().clone() {
                std::thread::Builder::new()
                    .name("dw-mob-takeover".into())
                    .spawn(move || {
                        for m in surviving {
                            let Some(c) = weak.upgrade() else {
                                return;
                            };
                            if let Ok(addr) = format!("{}:{}", m.lan_ip, m.ctrl_port).parse() {
                                if c.transport
                                    .reconnect_trusted(addr, TransportKind::LanWifi)
                                    .is_ok()
                                {
                                    c.broadcast_room_state_as_hub();
                                }
                            }
                        }
                    })
                    .ok();
            }
        }
    }

    fn set_member_volume(&self, device_id: u32, gain: f32, muted: bool) {
        let clamped = gain.clamp(0.0, 1.5);
        {
            let mut s = self.state.write();
            s.device_volumes.insert(device_id, (clamped, muted));
            if let Some(m) = s.room_members.get_mut(&device_id) {
                m.volume = clamped;
                m.muted = muted;
            }
            if device_id == self.identity.device_id {
                s.local_volume = clamped;
                s.local_muted = muted;
            } else if s.room_members.keys().find(|&&id| id != self.identity.device_id)
                == Some(&device_id)
            {
                s.remote_volume = clamped;
                s.remote_muted = muted;
            }
        }
        self.mixer.lock().set_channel_volume(device_id, clamped, muted);
        if self.transport.peer_count() > 0 {
            let _ = self
                .transport
                .broadcast_control(&ControlMessage::ChannelVolume {
                    device_id,
                    gain: clamped,
                    muted,
                });
        }
        self.bump_local_rev();
    }

    fn handle_command_json(&self, json_str: &str) -> String {
        let cmd: BridgeCommand = match serde_json::from_str(json_str) {
            Ok(c) => c,
            Err(e) => return serde_json::json!({ "error": e.to_string() }).to_string(),
        };

        let result: Result<serde_json::Value, String> = match cmd {
            BridgeCommand::GetSnapshot => {
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::GetTelemetry => {
                let mut bands = [0.0_f32; 10];
                self.spectrum.load(&mut bands);
                let peers = self.transport.active_peers_info();
                let connected_count = peers.len();
                let peer = peers.into_iter().next();
                let (active, mut member_rms_db) = {
                    let mix = self.mixer.lock();
                    (mix.active_exclusive_device(), mix.all_rms_db())
                };
                let s = self.state.read();
                member_rms_db.insert(self.identity.device_id, s.local_rms_db);
                let t = MobileTelemetry {
                    local_rms_db: s.local_rms_db,
                    remote_rms_db: s.remote_rms_db,
                    member_rms_db,
                    active_exclusive_device: active,
                    spectrum: bands.to_vec(),
                    connected_peer_name: peer.as_ref().map(|p| p.peer_name.clone()),
                    transport_kind: peer.as_ref().map(|p| p.transport),
                    hub_device_id: s.hub_device_id,
                    connected_count,
                    hub_offline: s.hub_offline,
                    hub_reconnect_sec: Self::hub_reconnect_sec(&s),
                    role: s.role,
                    mode: s.arbiter.mode,
                    latency_tier: s.latency_tier,
                    state_rev: self.state_rev.load(Ordering::Acquire),
                    remote_sync_rev: self.remote_sync_rev.load(Ordering::Acquire),
                    last_sync_kind: s.last_sync_kind.clone(),
                    last_sync_note: s.last_sync_note.clone(),
                };
                serde_json::to_value(t).map_err(|e| e.to_string())
            }
            BridgeCommand::SetPlatform { platform } => {
                {
                    let mut s = self.state.write();
                    s.local_platform = platform;
                    if let Some(m) = s.room_members.get_mut(&self.identity.device_id) {
                        m.platform = platform;
                    }
                }
                self.update_discovery_beacon();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetPower { power } => {
                let mut d = self.mixer.lock().dsp_settings().clone();
                d.power = power;
                self.mixer.lock().apply_dsp_settings(&d);
                self.bump_local_rev();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetHubDevice { device_id } => {
                self.set_hub_device(device_id);
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::TakeoverAsHub => {
                self.takeover_as_hub();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetRole { role } => {
                if self.transport.peer_count() == 0 {
                    self.state.write().role = role;
                    self.bump_local_rev();
                } else {
                    let target_id = match role {
                        DeviceRole::Hub => self.identity.device_id,
                        DeviceRole::Source => self
                            .transport
                            .active_peer_info()
                            .map(|p| p.peer_device_id)
                            .unwrap_or(self.identity.device_id),
                    };
                    self.set_hub_device(target_id);
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetMode { mode } => {
                let cfg = {
                    let mut s = self.state.write();
                    s.arbiter.mode = mode;
                    s.arbiter.clone()
                };
                self.mixer.lock().set_arbiter_config(cfg.clone());
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                } else if self.transport.peer_count() > 0 {
                    self.bump_local_rev();
                    let _ = self.transport.broadcast_control(&ControlMessage::ModeUpdate {
                        mode: cfg.mode,
                        arbitration: cfg.policy,
                        debounce_ms: cfg.debounce_ms,
                        release_ms: cfg.release_ms,
                        auto_pause_displaced: cfg.auto_pause_displaced,
                        ducking: cfg.ducking,
                    });
                } else {
                    self.bump_local_rev();
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetArbiterConfig { config } => {
                self.state.write().arbiter = config.clone();
                self.mixer.lock().set_arbiter_config(config.clone());
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                } else if self.transport.peer_count() > 0 {
                    self.bump_local_rev();
                    let _ = self.transport.broadcast_control(&ControlMessage::ModeUpdate {
                        mode: config.mode,
                        arbitration: config.policy,
                        debounce_ms: config.debounce_ms,
                        release_ms: config.release_ms,
                        auto_pause_displaced: config.auto_pause_displaced,
                        ducking: config.ducking,
                    });
                } else {
                    self.bump_local_rev();
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetDspSettings { settings } => {
                self.mixer.lock().apply_dsp_settings(&settings);
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SelectPreset { name } => {
                let maybe = self.state.read().presets.get(&name).cloned();
                if let Some(mut p) = maybe {
                    p.power = self.mixer.lock().dsp_settings().power;
                    self.mixer.lock().apply_dsp_settings(&p);
                    self.state.write().selected_preset = name;
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SaveCustomPreset { name } => {
                let current = self.mixer.lock().dsp_settings().clone();
                {
                    let mut s = self.state.write();
                    let clean = s
                        .profiles
                        .save_custom_preset(&name, current.clone())
                        .map_err(|e| e.to_string());
                    match clean {
                        Ok(c) => {
                            s.presets.insert(c.clone(), current);
                            s.selected_preset = c;
                        }
                        Err(err) => return serde_json::json!({ "error": err }).to_string(),
                    }
                }
                self.persist_profiles();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::ImportFacText { content } => match parse_fac(&content) {
                Ok(fac) => {
                    let mut settings = DspSettings::default();
                    fac.apply_to(&mut settings);
                    let label = format!("FxSound · {}", fac.name);
                    {
                        let mut s = self.state.write();
                        let _ = s.profiles.save_custom_preset(&label, settings.clone());
                        s.presets.insert(label.clone(), settings.clone());
                        s.selected_preset = label;
                    }
                    self.mixer.lock().apply_dsp_settings(&settings);
                    self.persist_profiles();
                    serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                }
                Err(e) => Err(e.to_string()),
            },
            BridgeCommand::BindHeadphone {
                headphone_id,
                preset_name,
            } => {
                self.state
                    .write()
                    .profiles
                    .bind_headphone(headphone_id, preset_name);
                self.persist_profiles();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::OnHeadphoneChanged {
                headphone_id,
                headphone_name: _,
            } => {
                if let Some(id) = headphone_id {
                    let bound = self
                        .state
                        .read()
                        .profiles
                        .preset_for_headphone(&id)
                        .map(ToString::to_string);
                    if let Some(pname) = bound {
                        if let Some(p) = self.state.read().presets.get(&pname).cloned() {
                            self.mixer.lock().apply_dsp_settings(&p);
                            self.state.write().selected_preset = pname;
                        }
                    }
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetMemberVolume {
                device_id,
                gain,
                muted,
            } => {
                self.set_member_volume(device_id, gain, muted);
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetChannelVolume {
                is_local,
                gain,
                muted,
            } => {
                let target_id = if is_local {
                    Some(self.identity.device_id)
                } else {
                    self.transport.active_peer_info().map(|p| p.peer_device_id)
                };
                if let Some(id) = target_id {
                    self.set_member_volume(id, gain, muted);
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::ForceActiveMember { device_id } => {
                let evs = self.mixer.lock().force_active_device(device_id);
                self.dispatch_events(&evs);
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::ForceActive { is_local } => {
                let id = if is_local {
                    Some(self.identity.device_id)
                } else {
                    self.transport.active_peer_info().map(|p| p.peer_device_id)
                };
                if let Some(dev_id) = id {
                    let evs = self.mixer.lock().force_active_device(dev_id);
                    self.dispatch_events(&evs);
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::RenameDevice { device_id, name } => {
                let clean: String = name.trim().chars().take(32).collect();
                if clean.is_empty() {
                    Err("设备名称不能为空".into())
                } else {
                    {
                        let mut s = self.state.write();
                        if device_id == self.identity.device_id {
                            s.local_device_name = clean.clone();
                        }
                        if let Some(m) = s.room_members.get_mut(&device_id) {
                            m.device_name = clean.clone();
                        }
                    }
                    if device_id == self.identity.device_id {
                        self.persist_identity_name(&clean);
                        self.transport.set_device_name(clean.clone());
                        self.update_discovery_beacon();
                    } else {
                        self.transport.update_peer_name(device_id, clean.clone());
                    }
                    if self.is_hub() {
                        if self.transport.peer_count() > 0 {
                            self.broadcast_room_state_as_hub();
                        } else {
                            self.bump_local_rev();
                        }
                    } else if self.transport.peer_count() > 0 {
                        self.bump_local_rev();
                        let _ = self
                            .transport
                            .broadcast_control(&ControlMessage::MemberRename {
                                device_id,
                                device_name: clean,
                            });
                    }
                    serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                }
            }
            BridgeCommand::SetLatencyTier { tier } => {
                self.state.write().latency_tier = tier;
                self.mixer.lock().set_latency_tier(tier);
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                } else if self.transport.peer_count() > 0 {
                    self.bump_local_rev();
                    let _ = self
                        .transport
                        .broadcast_control(&ControlMessage::LatencyTierUpdate { tier });
                } else {
                    self.bump_local_rev();
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::PairLan {
                ip,
                port,
                pubkey_hex,
                pin,
            } => {
                let addr: Result<SocketAddr, _> = format!("{ip}:{port}").parse();
                match addr {
                    Ok(a) => self
                        .transport
                        .connect_and_pair(a, &pubkey_hex, pin.trim(), TransportKind::LanWifi)
                        .map_err(|e| e.to_string())
                        .and_then(|_| {
                            serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                        }),
                    Err(e) => Err(e.to_string()),
                }
            }
            BridgeCommand::PairUri { uri } => match parse_qr_pairing_uri(&uri) {
                None => Err("配对码格式无效，请扫描或粘贴完整的 dualwave://pair?... 链接".into()),
                Some(parsed) if parsed.protocol_version != PROTOCOL_VERSION => Err(format!(
                    "配对码来自旧版 DualWave（v{}），请先升级至 v2.0.0",
                    parsed.protocol_version
                )),
                Some(parsed) => match format!("{}:{}", parsed.ip, parsed.port).parse::<SocketAddr>() {
                    Ok(a) => self
                        .transport
                        .connect_and_pair(a, &parsed.pubkey_hex, &parsed.pin, TransportKind::LanWifi)
                        .map_err(|e| e.to_string())
                        .and_then(|_| {
                            serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                        }),
                    Err(e) => Err(e.to_string()),
                },
            },
            BridgeCommand::ConnectUsb {
                host_pubkey_hex,
                pin,
            } => {
                let ctrl_addr: SocketAddr =
                    format!("127.0.0.1:{DEFAULT_CTRL_PORT}").parse().unwrap();
                let usb_audio_addr: SocketAddr =
                    format!("127.0.0.1:{DEFAULT_USB_AUDIO_TCP_PORT}")
                        .parse()
                        .unwrap();
                let conn_res = match (host_pubkey_hex, pin) {
                    (Some(pk), Some(p)) if !pk.is_empty() && !p.is_empty() => self
                        .transport
                        .connect_and_pair(ctrl_addr, &pk, &p, TransportKind::UsbWired),
                    _ => self
                        .transport
                        .reconnect_trusted(ctrl_addr, TransportKind::UsbWired),
                };
                conn_res
                    .and_then(|info| {
                        self.transport
                            .attach_usb_audio_stream_for(info.peer_device_id, usb_audio_addr)
                    })
                    .map_err(|e| e.to_string())
                    .and_then(|_| serde_json::to_value(self.snapshot()).map_err(|e| e.to_string()))
            }
            BridgeCommand::ReconnectTrusted { ip, port, usb } => {
                let addr: Result<SocketAddr, _> = format!("{ip}:{port}").parse();
                let kind = if usb {
                    TransportKind::UsbWired
                } else {
                    TransportKind::LanWifi
                };
                match addr {
                    Ok(a) => self
                        .transport
                        .reconnect_trusted(a, kind)
                        .map_err(|e| e.to_string())
                        .and_then(|_| {
                            serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                        }),
                    Err(e) => Err(e.to_string()),
                }
            }
            BridgeCommand::DisconnectMember { device_id } => {
                if device_id == self.identity.device_id {
                    self.disconnect_all();
                } else if self.is_hub() {
                    let _ = self
                        .transport
                        .send_control_to(device_id, &ControlMessage::MemberLeave { device_id });
                    self.transport.disconnect_peer(device_id);
                } else if device_id == self.state.read().hub_device_id {
                    self.disconnect_all();
                } else {
                    let _ = self
                        .transport
                        .broadcast_control(&ControlMessage::MemberLeave { device_id });
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::Disconnect => {
                self.disconnect_all();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::RotatePin => {
                self.transport.rotate_pairing_pin();
                if self.is_hub() && self.transport.peer_count() > 0 {
                    self.broadcast_room_state_as_hub();
                } else {
                    self.bump_local_rev();
                }
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
        };

        match result {
            Ok(val) => val.to_string(),
            Err(err) => serde_json::json!({ "error": err }).to_string(),
        }
    }

    fn disconnect_all(&self) {
        let local_id = self.identity.device_id;
        if !self.is_hub() && self.transport.peer_count() > 0 {
            let _ = self.transport.broadcast_control(&ControlMessage::MemberLeave {
                device_id: local_id,
            });
        }
        self.suppress_disconnect_recovery.store(true, Ordering::Release);
        self.transport.disconnect();
        self.suppress_disconnect_recovery.store(false, Ordering::Release);
        self.reset_to_standby(Some("已断开所有设备，返回待机".into()));
    }
}

pub struct DualWaveEngineHandle {
    core: Arc<EngineCore>,
}

impl DualWaveEngineHandle {
    pub fn create(device_name: &str, data_dir: &str) -> Result<Self, String> {
        Ok(Self {
            core: EngineCore::create(device_name, data_dir)?,
        })
    }

    /// Called directly from C++ Oboe real-time output callback when Android is Hub.
    pub fn process_hub_output(&self, out_stereo: &mut [f32]) {
        out_stereo.fill(0.0);
        let events = self.core.mixer.lock().process_mix_block(out_stereo);
        if !events.is_empty() {
            self.core.dispatch_events(&events);
        }
    }

    /// Called by Android AudioPlaybackCapture / Shizuku capture loop when Android is Source.
    pub fn push_source_capture(&self, input_pcm: &[f32], sample_rate: u32, channels: u32) {
        if input_pcm.is_empty() || channels == 0 {
            return;
        }
        let ch = channels as usize;
        let frames = input_pcm.len() / ch;
        let mut cap = self.core.capture.lock();

        if sample_rate == MOBILE_SAMPLE_RATE {
            for f in 0..frames {
                let l = input_pcm[f * ch];
                let r = if ch >= 2 { input_pcm[f * ch + 1] } else { l };
                cap.buf_48k.push(l);
                cap.buf_48k.push(r);
            }
        } else {
            let ratio = (sample_rate as f64) / (MOBILE_SAMPLE_RATE as f64);
            let out_frames = ((frames as f64) / ratio).floor() as usize;
            for of in 0..out_frames {
                let pos = (of as f64) * ratio;
                let idx0 = (pos.floor() as usize).min(frames.saturating_sub(1));
                let idx1 = (idx0 + 1).min(frames.saturating_sub(1));
                let frac = (pos - (idx0 as f64)) as f32;
                let l0 = input_pcm[idx0 * ch];
                let r0 = if ch >= 2 { input_pcm[idx0 * ch + 1] } else { l0 };
                let l1 = input_pcm[idx1 * ch];
                let r1 = if ch >= 2 { input_pcm[idx1 * ch + 1] } else { l1 };
                cap.buf_48k.push(l0 + (l1 - l0) * frac);
                cap.buf_48k.push(r0 + (r1 - r0) * frac);
            }
        }

        let tier = self.core.state.read().latency_tier;
        let (codec, frame_samples) = match tier {
            LatencyTier::EsportsLowLatency => (CodecId::Pcm16, 240 * 2),
            LatencyTier::Balanced => (CodecId::Pcm16, 240 * 2),
            LatencyTier::HiFi => (CodecId::Pcm24, 192 * 2),
        };

        while cap.buf_48k.len() >= frame_samples {
            let rms = compute_rms_db(&cap.buf_48k[..frame_samples]);
            self.core.state.write().local_rms_db = rms;
            let active = if rms > -82.0 {
                cap.last_voice_at = Instant::now();
                true
            } else {
                cap.last_voice_at.elapsed() < Duration::from_millis(400)
            };
            if active {
                let mut enc = std::mem::take(&mut cap.encoded);
                if encode_audio(codec, &cap.buf_48k[..frame_samples], &mut enc).is_ok() {
                    let _ = self.core.transport.send_audio_frame(
                        codec,
                        FLAG_VAD_ACTIVE,
                        2,
                        MOBILE_SAMPLE_RATE,
                        rms,
                        &enc,
                    );
                }
                cap.encoded = enc;
                cap.last_heartbeat = Instant::now();
            } else if cap.last_heartbeat.elapsed() >= Duration::from_millis(120) {
                let _ = self.core.transport.send_audio_frame(
                    codec,
                    FLAG_SILENT_HEARTBEAT,
                    2,
                    MOBILE_SAMPLE_RATE,
                    -100.0,
                    &[],
                );
                cap.last_heartbeat = Instant::now();
            }
            cap.buf_48k.drain(..frame_samples);
        }
    }

    pub fn poll_remote_pause(&self) -> bool {
        self.core
            .pending_remote_pause
            .swap(false, Ordering::AcqRel)
    }

    pub fn snapshot(&self) -> MobileSnapshot {
        self.core.snapshot()
    }

    pub fn handle_command_json(&self, json_str: &str) -> String {
        self.core.handle_command_json(json_str)
    }
}

impl Drop for DualWaveEngineHandle {
    fn drop(&mut self) {
        self.core.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.core
            .suppress_disconnect_recovery
            .store(true, Ordering::Release);
        if let Some(mut d) = self.core.discovery.lock().take() {
            d.stop();
        }
        self.core.transport.signal_stop();
    }
}

// =========================================================================
// C-ABI Exports for Android C++ (Oboe/JNI) and future iOS/HarmonyOS hosts
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn dw_engine_create(
    device_name_utf8: *const c_char,
    data_dir_utf8: *const c_char,
) -> *mut DualWaveEngineHandle {
    let name = if device_name_utf8.is_null() {
        "DualWave-Android"
    } else {
        CStr::from_ptr(device_name_utf8)
            .to_str()
            .unwrap_or("DualWave-Android")
    };
    let dir = if data_dir_utf8.is_null() {
        "."
    } else {
        CStr::from_ptr(data_dir_utf8).to_str().unwrap_or(".")
    };
    match DualWaveEngineHandle::create(name, dir) {
        Ok(handle) => Box::into_raw(Box::new(handle)),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dw_engine_destroy(handle: *mut DualWaveEngineHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// Real-time Hub output pull called directly inside Oboe's C++ audio callback (zero JNI/GC).
#[no_mangle]
pub unsafe extern "C" fn dw_audio_process_hub_output(
    handle: *mut DualWaveEngineHandle,
    out_stereo_f32: *mut f32,
    frames: u32,
) -> i32 {
    if handle.is_null() || out_stereo_f32.is_null() || frames == 0 {
        return 0;
    }
    let eng = &*handle;
    let slice = std::slice::from_raw_parts_mut(out_stereo_f32, (frames as usize) * 2);
    eng.process_hub_output(slice);
    frames as i32
}

/// Captures Android MediaProjection/Shizuku PCM frames and transmits encrypted frames to Hub.
#[no_mangle]
pub unsafe extern "C" fn dw_audio_push_source_capture(
    handle: *mut DualWaveEngineHandle,
    in_pcm_f32: *const f32,
    frames: u32,
    sample_rate: u32,
    channels: u32,
) {
    if handle.is_null() || in_pcm_f32.is_null() || frames == 0 || channels == 0 {
        return;
    }
    let eng = &*handle;
    let slice = std::slice::from_raw_parts(in_pcm_f32, (frames as usize) * (channels as usize));
    eng.push_source_capture(slice, sample_rate, channels);
}

#[no_mangle]
pub unsafe extern "C" fn dw_poll_remote_pause(handle: *mut DualWaveEngineHandle) -> i32 {
    if handle.is_null() {
        return 0;
    }
    i32::from((&*handle).poll_remote_pause())
}

/// JSON command gateway for Kotlin Compose UI (returns heap-allocated UTF-8 C string; free with `dw_free_string`).
#[no_mangle]
pub unsafe extern "C" fn dw_command_json(
    handle: *mut DualWaveEngineHandle,
    cmd_json_utf8: *const c_char,
) -> *mut c_char {
    if handle.is_null() || cmd_json_utf8.is_null() {
        return std::ptr::null_mut();
    }
    let cmd = match CStr::from_ptr(cmd_json_utf8).to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };
    let resp = (&*handle).handle_command_json(cmd);
    CString::new(resp)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn dw_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_c_abi_lifecycle_commands_and_hub_output() {
        let tmp = std::env::temp_dir().join("dualwave_ffi_test");
        let _ = fs::remove_dir_all(&tmp);
        let name = CString::new("Phone-Alpha").unwrap();
        let dir = CString::new(tmp.to_string_lossy().as_ref()).unwrap();

        unsafe {
            let h = dw_engine_create(name.as_ptr(), dir.as_ptr());
            assert!(!h.is_null());

            let cmd = CString::new(r#"{"cmd":"get_snapshot"}"#).unwrap();
            let resp_ptr = dw_command_json(h, cmd.as_ptr());
            assert!(!resp_ptr.is_null());
            let resp_str = CStr::from_ptr(resp_ptr).to_str().unwrap().to_string();
            dw_free_string(resp_ptr);

            let snap: MobileSnapshot = serde_json::from_str(&resp_str).expect("valid snapshot json");
            assert_eq!(snap.local_device_name, "Phone-Alpha");
            assert_eq!(snap.connected_count, 0);
            assert_eq!(snap.max_room_members, MAX_ROOM_MEMBERS);
            assert!(snap.presets.contains(&"General".to_string()));

            let mut out = vec![0.0_f32; 480 * 2];
            let written = dw_audio_process_hub_output(h, out.as_mut_ptr(), 480);
            assert_eq!(written, 480);

            dw_engine_destroy(h);
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ffi_pair_converges_to_pc_state_sync_and_syncs_bidirectional_updates() {
        let tmp = std::env::temp_dir().join("dualwave_ffi_sync_test");
        let _ = fs::remove_dir_all(&tmp);
        let android =
            DualWaveEngineHandle::create("Android-Sync", tmp.to_string_lossy().as_ref())
                .expect("create android handle");

        let _ = android.handle_command_json(r#"{"cmd":"set_role","role":"hub"}"#);
        let _ = android.handle_command_json(r#"{"cmd":"set_mode","mode":"exclusive"}"#);
        let _ = android.handle_command_json(r#"{"cmd":"set_latency_tier","tier":"balanced"}"#);

        let pc_id = DeviceIdentity::generate("Desktop-Host");
        let pc = Arc::new(
            TransportNode::start(pc_id.clone(), DevicePlatform::Windows, 0, 0, 0)
                .expect("start pc node"),
        );
        let pc_received = Arc::new(Mutex::new(Vec::<ControlMessage>::new()));
        {
            let rx = Arc::clone(&pc_received);
            pc.set_on_control(Arc::new(move |_peer_id, msg| {
                rx.lock().push(msg);
            }));
        }
        {
            let pc_w = Arc::downgrade(&pc);
            let hub_id = pc_id.device_id;
            pc.set_on_connected(Arc::new(move |_info| {
                if let Some(node) = pc_w.upgrade() {
                    let _ = node.send_control(&ControlMessage::StateSync {
                        revision: 1,
                        hub_device_id: hub_id,
                        mode: DualMode::SimultaneousMix,
                        arbitration: ArbitrationPolicy::LastActiveWins,
                        debounce_ms: 210,
                        release_ms: 550,
                        auto_pause_displaced: false,
                        ducking: DuckingConfig {
                            enabled: true,
                            duck_gain: 0.35,
                            ..DuckingConfig::default()
                        },
                        latency_tier: LatencyTier::HiFi,
                        pc_volume: 0.8,
                        pc_muted: false,
                        remote_volume: 1.25,
                        remote_muted: true,
                    });
                }
            }));
        }

        let pair_cmd = serde_json::json!({
            "cmd": "pair_lan",
            "ip": "127.0.0.1",
            "port": pc.ctrl_port(),
            "pubkey_hex": pc_id.public_key_hex(),
            "pin": pc.pairing_pin(),
        })
        .to_string();
        let pair_resp = android.handle_command_json(&pair_cmd);
        assert!(!pair_resp.contains("\"error\""), "pair failed: {pair_resp}");

        std::thread::sleep(Duration::from_millis(120));

        assert!(
            pc_received.lock().is_empty(),
            "Android should not emit backwards control packets on PairLan, got {:?}",
            *pc_received.lock()
        );

        let tele: MobileTelemetry =
            serde_json::from_str(&android.handle_command_json(r#"{"cmd":"get_telemetry"}"#))
                .expect("telemetry json");
        assert!(tele.remote_sync_rev >= 1);
        assert_eq!(tele.role, DeviceRole::Source);
        assert_eq!(tele.mode, DualMode::SimultaneousMix);
        assert_eq!(tele.latency_tier, LatencyTier::HiFi);
        assert_eq!(tele.last_sync_kind.as_deref(), Some("initial"));

        let snap: MobileSnapshot =
            serde_json::from_str(&android.handle_command_json(r#"{"cmd":"get_snapshot"}"#))
                .expect("snapshot json");
        assert_eq!(snap.role, DeviceRole::Source);
        assert_eq!(snap.arbiter.mode, DualMode::SimultaneousMix);
        assert_eq!(snap.arbiter.debounce_ms, 210);
        assert!(snap.arbiter.ducking.enabled);
        assert!((snap.arbiter.ducking.duck_gain - 0.35).abs() < 1e-4);
        assert_eq!(snap.latency_tier, LatencyTier::HiFi);
        assert!((snap.local_volume - 1.25).abs() < 1e-4);
        assert!(snap.local_muted);
        assert!((snap.remote_volume - 0.8).abs() < 1e-4);
        assert!(!snap.remote_muted);

        let _ = android.handle_command_json(r#"{"cmd":"set_role","role":"hub"}"#);
        let _ = android.handle_command_json(
            r#"{"cmd":"set_channel_volume","is_local":true,"gain":0.65,"muted":false}"#,
        );
        std::thread::sleep(Duration::from_millis(100));
        let rx = pc_received.lock();
        assert!(rx.iter().any(|m| matches!(
            m,
            ControlMessage::RoleNegotiate { proposed_hub_id, .. } if *proposed_hub_id == snap.local_device_id
        )));
        assert!(rx.iter().any(|m| matches!(
            m,
            ControlMessage::ChannelVolume { device_id, gain, muted }
                if *device_id == snap.local_device_id && (*gain - 0.65).abs() < 1e-4 && !*muted
        )));
        drop(rx);

        drop(android);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ffi_three_device_room_sync_pair_redirect_and_hub_handoff() {
        let base = std::env::temp_dir().join("dualwave_ffi_v2_star_test");
        let _ = fs::remove_dir_all(&base);
        let dir_a = base.join("a");
        let dir_b = base.join("b");
        let dir_c = base.join("c");

        let dev_a = DualWaveEngineHandle::create("Device-A", dir_a.to_string_lossy().as_ref())
            .expect("create A");
        let dev_b = DualWaveEngineHandle::create("Device-B", dir_b.to_string_lossy().as_ref())
            .expect("create B");
        let dev_c = DualWaveEngineHandle::create("Device-C", dir_c.to_string_lossy().as_ref())
            .expect("create C");

        let snap_a0 = dev_a.snapshot();
        let snap_b0 = dev_b.snapshot();

        // 1. Device B joins Device A -> A becomes Hub of [A, B], B configures PairRedirect -> A
        let pair_b_to_a = serde_json::json!({
            "cmd": "pair_lan",
            "ip": "127.0.0.1",
            "port": snap_a0.ctrl_port,
            "pubkey_hex": dev_a.core.identity.public_key_hex(),
            "pin": snap_a0.pairing_pin,
        })
        .to_string();
        assert!(!dev_b.handle_command_json(&pair_b_to_a).contains("\"error\""));
        std::thread::sleep(Duration::from_millis(160));

        let snap_b1 = dev_b.snapshot();
        assert_eq!(snap_b1.hub_device_id, snap_a0.local_device_id);
        assert_eq!(snap_b1.room_members.len(), 2);

        // 2. Device C scans NON-HUB Source B -> transparently PairRedirected straight to Hub A!
        let pair_c_to_b = serde_json::json!({
            "cmd": "pair_lan",
            "ip": "127.0.0.1",
            "port": snap_b0.ctrl_port,
            "pubkey_hex": dev_b.core.identity.public_key_hex(),
            "pin": snap_b0.pairing_pin,
        })
        .to_string();
        let res_c = dev_c.handle_command_json(&pair_c_to_b);
        assert!(!res_c.contains("\"error\""), "redirected join failed: {res_c}");
        std::thread::sleep(Duration::from_millis(200));

        assert_eq!(dev_a.snapshot().room_members.len(), 3);
        assert_eq!(dev_b.snapshot().room_members.len(), 3);
        assert_eq!(dev_c.snapshot().room_members.len(), 3);
        assert_eq!(dev_c.snapshot().hub_device_id, snap_a0.local_device_id);

        // 3. Device C toggles Mode 2 -> propagates via Hub A to Device B too!
        let _ = dev_c.handle_command_json(r#"{"cmd":"set_mode","mode":"simultaneous_mix"}"#);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(dev_a.snapshot().arbiter.mode, DualMode::SimultaneousMix);
        assert_eq!(dev_b.snapshot().arbiter.mode, DualMode::SimultaneousMix);

        // 4. Trigger Hub Handoff from A -> B! Both A and C automatically migrate to B with 0 QR scans!
        let handoff_cmd = serde_json::json!({
            "cmd": "set_hub_device",
            "device_id": snap_b0.local_device_id,
        })
        .to_string();
        let _ = dev_a.handle_command_json(&handoff_cmd);

        let mut converged = false;
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(100));
            let sa = dev_a.snapshot();
            let sb = dev_b.snapshot();
            let sc = dev_c.snapshot();
            if sb.hub_device_id == snap_b0.local_device_id
                && sb.connected_count == 2
                && sa.hub_device_id == snap_b0.local_device_id
                && sa.connected_count == 1
                && sc.hub_device_id == snap_b0.local_device_id
                && sc.connected_count == 1
            {
                converged = true;
                break;
            }
        }
        assert!(
            converged,
            "3-device Hub Handoff did not converge: A={:?}, B={:?}, C={:?}",
            (dev_a.snapshot().hub_device_id, dev_a.snapshot().connected_count),
            (dev_b.snapshot().hub_device_id, dev_b.snapshot().connected_count),
            (dev_c.snapshot().hub_device_id, dev_c.snapshot().connected_count),
        );

        drop(dev_c);
        drop(dev_b);
        drop(dev_a);
        let _ = fs::remove_dir_all(&base);
    }
}
