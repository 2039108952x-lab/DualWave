//! Central desktop backend state orchestrating WinAudioEngine, TransportNode (v2 multi-device star),
//! DiscoveryService, UsbAdbManager, presets (.fac + built-in + per-headphone bindings), and CLI.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use audio_mixer::ArbiterConfig;
use dsp_engine::{load_fac_file, DspSettings, HeadphoneProfileStore, SpectrumSnapshot};
use parking_lot::{Mutex, RwLock};
use protocol::{
    build_qr_pairing_uri, generate_pairing_pin, parse_qr_pairing_uri, ArbitrationPolicy,
    ControlMessage, DeviceIdentity, DevicePlatform, DeviceRole, DiscoveryBeacon, DualMode,
    LatencyTier, MediaAction, RedirectTarget, RoomMemberState, StoredIdentity, TransportKind,
    MAX_ROOM_MEMBERS, PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use transport::{
    detect_local_lan_ipv4, DiscoveryService, PeerLinkInfo, TransportNode, TrustedPeer,
    UsbAdbManager, DEFAULT_AUDIO_UDP_PORT, DEFAULT_CTRL_PORT, DEFAULT_USB_AUDIO_TCP_PORT,
    DISCOVERY_PORT,
};
use crate::prefs::{set_windows_autostart, AppPreferences, CloseAction};
use win_audio::{
    enumerate_render_devices, has_corrupt_virtual_speaker_label,
    invoke_self_elevated_driver_action, is_fxsound_process_running, pick_best_virtual_device,
    send_media_play_pause_key, AudioDeviceInfo, WinAudioEngine, WinAudioStatus, WinEngineTrack,
};

const HUB_RECONNECT_WINDOW_MS: u64 = 15_000;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeerLinkSummary {
    pub peer_device_id: u32,
    pub peer_name: String,
    pub platform: DevicePlatform,
    pub transport: TransportKind,
    pub ctrl_addr: String,
    pub lan_ip: String,
    pub peer_ctrl_port: u16,
}

impl From<PeerLinkInfo> for PeerLinkSummary {
    fn from(p: PeerLinkInfo) -> Self {
        Self {
            peer_device_id: p.peer_device_id,
            peer_name: p.peer_name,
            platform: p.platform,
            transport: p.transport,
            ctrl_addr: p.ctrl_addr.to_string(),
            lan_ip: p.lan_ip,
            peer_ctrl_port: p.peer_ctrl_port,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredPeerSummary {
    pub device_id: u32,
    pub device_name: String,
    pub platform: String,
    pub ip: String,
    pub ctrl_port: u16,
    pub pubkey_hex: String,
    pub role: DeviceRole,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsbDeviceSummary {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub local_device_id: u32,
    pub local_device_name: String,
    pub local_platform: DevicePlatform,
    pub local_lan_ip: String,
    pub ctrl_port: u16,
    pub pairing_pin: String,
    pub qr_uri: String,
    pub audio_status: WinAudioStatus,
    pub devices: Vec<AudioDeviceInfo>,
    pub dsp: DspSettings,
    pub arbiter: ArbiterConfig,
    pub selected_preset: String,
    pub presets: Vec<String>,
    pub headphone_bindings: HashMap<String, String>,
    pub active_peer: Option<PeerLinkSummary>,
    pub active_peers: Vec<PeerLinkSummary>,
    pub hub_device_id: u32,
    pub room_members: Vec<RoomMemberState>,
    pub connected_count: usize,
    pub max_room_members: usize,
    pub hub_offline: bool,
    pub hub_reconnect_sec: u32,
    pub discovered_peers: Vec<DiscoveredPeerSummary>,
    pub usb_devices: Vec<UsbDeviceSummary>,
    pub pc_volume: f32,
    pub pc_muted: bool,
    pub remote_volume: f32,
    pub remote_muted: bool,
    pub spectrum: Vec<f32>,
    pub prefer_virtual: bool,
    pub preferred_virtual_device_id: Option<String>,
    pub preferences: AppPreferences,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TelemetryTick {
    pub local_rms_db: f32,
    pub remote_rms_db: f32,
    pub member_rms_db: HashMap<u32, f32>,
    pub active_exclusive_device: Option<u32>,
    pub spectrum: Vec<f32>,
    pub active_peer: Option<PeerLinkSummary>,
    pub hub_device_id: u32,
    pub connected_count: usize,
    pub hub_offline: bool,
    pub hub_reconnect_sec: u32,
    pub fxsound_conflict: bool,
    pub track: WinEngineTrack,
    pub virtual_locked: bool,
    pub virtual_device_name: Option<String>,
    pub mode: DualMode,
    pub role: DeviceRole,
    pub dsp_power: bool,
    pub latency_tier: LatencyTier,
    pub state_rev: u64,
    pub remote_sync_rev: u64,
    pub last_sync_kind: Option<String>,
    pub last_sync_note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct PersistedSessionState {
    arbiter: ArbiterConfig,
    selected_preset: String,
    dsp: Option<DspSettings>,
    latency_tier: LatencyTier,
    pc_volume: f32,
    pc_muted: bool,
    remote_volume: f32,
    remote_muted: bool,
    prefer_virtual: bool,
    preferred_virtual_device_id: Option<String>,
    target_real_device_id: Option<String>,
}

impl Default for PersistedSessionState {
    fn default() -> Self {
        Self {
            arbiter: ArbiterConfig::default(),
            selected_preset: "Default".into(),
            dsp: None,
            latency_tier: LatencyTier::Balanced,
            pc_volume: 1.0,
            pc_muted: false,
            remote_volume: 1.0,
            remote_muted: false,
            prefer_virtual: true,
            preferred_virtual_device_id: None,
            target_real_device_id: None,
        }
    }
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

struct MutableConfig {
    local_device_name: String,
    arbiter: ArbiterConfig,
    selected_preset: String,
    presets: BTreeMap<String, DspSettings>,
    profiles: HeadphoneProfileStore,
    pc_volume: f32,
    pc_muted: bool,
    remote_volume: f32,
    remote_muted: bool,
    device_volumes: HashMap<u32, (f32, bool)>,
    hub_device_id: u32,
    room_members: BTreeMap<u32, RoomMemberState>,
    hub_offline: bool,
    hub_reconnect_deadline_ms: Option<u64>,
    last_hub_target: Option<LastHubTarget>,
    prefer_virtual: bool,
    preferred_virtual_device_id: Option<String>,
    target_real_device_id: Option<String>,
    preferences: AppPreferences,
    last_sync_kind: Option<String>,
    last_sync_note: Option<String>,
}

pub struct AppState {
    data_dir: PathBuf,
    identity: DeviceIdentity,
    transport: Arc<TransportNode>,
    discovery: Mutex<Option<DiscoveryService>>,
    usb_mgr: UsbAdbManager,
    engine: Arc<Mutex<WinAudioEngine>>,
    spectrum: SpectrumSnapshot,
    cfg: RwLock<MutableConfig>,
    state_rev: AtomicU64,
    remote_sync_rev: AtomicU64,
    reconnect_gen: AtomicU64,
    handoff_in_progress: AtomicBool,
    suppress_disconnect_recovery: AtomicBool,
    self_weak: Mutex<Option<Weak<AppState>>>,
}

fn resolve_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("DualWave");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    PathBuf::from(".")
}

fn load_or_create_identity(data_dir: &PathBuf) -> DeviceIdentity {
    let path = data_dir.join("identity.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(stored) = serde_json::from_str::<StoredIdentity>(&raw) {
            if let Ok(id) = DeviceIdentity::from_stored(&stored) {
                return id;
            }
        }
    }
    let host_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "DualWave-PC".into());
    let id = DeviceIdentity::generate(host_name);
    if let Ok(json) = serde_json::to_string_pretty(&id.to_stored()) {
        let _ = fs::write(&path, json);
    }
    id
}

fn load_profiles(data_dir: &PathBuf) -> HeadphoneProfileStore {
    let path = data_dir.join("profiles.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| HeadphoneProfileStore::from_json(&s).ok())
        .unwrap_or_default()
}

fn load_session_state(data_dir: &PathBuf) -> PersistedSessionState {
    let path = data_dir.join("session_state.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<PersistedSessionState>(&s).ok())
        .unwrap_or_default()
}

fn sort_members(mut list: Vec<RoomMemberState>, hub_id: u32) -> Vec<RoomMemberState> {
    list.sort_by_key(|m| (m.device_id != hub_id, m.device_id));
    list
}

impl AppState {
    pub fn initialize() -> Result<Arc<Self>, String> {
        let data_dir = resolve_data_dir();
        let identity = load_or_create_identity(&data_dir);
        let profiles = load_profiles(&data_dir);
        let preferences = AppPreferences::load(&data_dir);

        let transport = Arc::new(
            TransportNode::start(
                identity.clone(),
                DevicePlatform::Windows,
                DEFAULT_CTRL_PORT,
                DEFAULT_AUDIO_UDP_PORT,
                DEFAULT_USB_AUDIO_TCP_PORT,
            )
            .or_else(|_| TransportNode::start(identity.clone(), DevicePlatform::Windows, 0, 0, 0))
            .map_err(|e| format!("transport start failed: {e}"))?,
        );

        let beacon = DiscoveryBeacon {
            device_id: identity.device_id,
            device_name: identity.device_name.clone(),
            platform: DevicePlatform::Windows,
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

        let session = load_session_state(&data_dir);
        let selected_preset = if presets.contains_key(&session.selected_preset) {
            session.selected_preset.clone()
        } else {
            "Default".into()
        };
        let initial_dsp = session
            .dsp
            .clone()
            .or_else(|| presets.get(&selected_preset).cloned())
            .or_else(|| presets.get("Default").cloned())
            .unwrap_or_default();

        let arbiter = session.arbiter.clone();
        let mut engine = WinAudioEngine::new(
            identity.device_id,
            arbiter.clone(),
            Arc::clone(&transport),
        );
        engine.apply_dsp_settings(&initial_dsp);
        engine.set_latency_tier(session.latency_tier);
        engine.set_prefer_virtual(session.prefer_virtual);
        if let Some(ref v_id) = session.preferred_virtual_device_id {
            engine.set_preferred_virtual_device(Some(v_id.clone()));
        }
        if let Some(ref dev_id) = session.target_real_device_id {
            engine.set_target_real_device(Some(dev_id.clone()));
        }
        let pc_vol = session.pc_volume.clamp(0.0, 1.5);
        let remote_vol = session.remote_volume.clamp(0.0, 1.5);
        engine.set_channel_volume(identity.device_id, pc_vol, session.pc_muted);
        let spectrum = engine.spectrum_snapshot();
        engine.start();

        let local_lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());
        let mut device_volumes = HashMap::new();
        device_volumes.insert(identity.device_id, (pc_vol, session.pc_muted));

        let mut room_members = BTreeMap::new();
        room_members.insert(
            identity.device_id,
            RoomMemberState {
                device_id: identity.device_id,
                device_name: identity.device_name.clone(),
                platform: DevicePlatform::Windows,
                role: DeviceRole::Hub,
                transport: TransportKind::LanWifi,
                lan_ip: local_lan_ip,
                ctrl_port: transport.ctrl_port(),
                pubkey_hex: identity.public_key_hex(),
                volume: pc_vol,
                muted: session.pc_muted,
                online: true,
            },
        );

        let local_id = identity.device_id;
        let local_name = identity.device_name.clone();
        let engine = Arc::new(Mutex::new(engine));
        let state = Arc::new(Self {
            data_dir,
            identity,
            transport: Arc::clone(&transport),
            discovery: Mutex::new(discovery),
            usb_mgr: UsbAdbManager::new(),
            engine: Arc::clone(&engine),
            spectrum,
            cfg: RwLock::new(MutableConfig {
                local_device_name: local_name,
                arbiter,
                selected_preset,
                presets,
                profiles,
                pc_volume: pc_vol,
                pc_muted: session.pc_muted,
                remote_volume: remote_vol,
                remote_muted: session.remote_muted,
                device_volumes,
                hub_device_id: local_id,
                room_members,
                hub_offline: false,
                hub_reconnect_deadline_ms: None,
                last_hub_target: None,
                prefer_virtual: session.prefer_virtual,
                preferred_virtual_device_id: session.preferred_virtual_device_id,
                target_real_device_id: session.target_real_device_id,
                preferences,
                last_sync_kind: None,
                last_sync_note: None,
            }),
            state_rev: AtomicU64::new(1),
            remote_sync_rev: AtomicU64::new(0),
            reconnect_gen: AtomicU64::new(0),
            handoff_in_progress: AtomicBool::new(false),
            suppress_disconnect_recovery: AtomicBool::new(false),
            self_weak: Mutex::new(None),
        });
        *state.self_weak.lock() = Some(Arc::downgrade(&state));

        // Incoming control messages from any peer (Sources -> Hub, or Hub -> Source)
        let state_weak = Arc::downgrade(&state);
        transport.set_on_control(Arc::new(move |peer_id, msg| {
            if let Some(st) = state_weak.upgrade() {
                st.handle_remote_control(peer_id, msg);
            }
        }));

        // Peer connected (inbound or outbound): apply v2 room authority rules
        let conn_weak = Arc::downgrade(&state);
        transport.set_on_connected(Arc::new(move |info| {
            if let Some(st) = conn_weak.upgrade() {
                st.handle_peer_connected(info);
            }
        }));

        // Peer disconnected: Hub updates room; Source triggers 15s offline recovery
        let disc_weak = Arc::downgrade(&state);
        transport.set_on_disconnected(Arc::new(move |peer_id| {
            if let Some(st) = disc_weak.upgrade() {
                st.handle_peer_disconnected(peer_id);
            }
        }));

        Ok(state)
    }

    fn local_lan_ip(&self) -> String {
        detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into())
    }

    fn is_hub(&self) -> bool {
        self.cfg.read().hub_device_id == self.identity.device_id
    }

    fn self_member_state(&self, role: DeviceRole) -> RoomMemberState {
        let cfg = self.cfg.read();
        let (gain, muted) = cfg
            .device_volumes
            .get(&self.identity.device_id)
            .copied()
            .unwrap_or((cfg.pc_volume, cfg.pc_muted));
        RoomMemberState {
            device_id: self.identity.device_id,
            device_name: cfg.local_device_name.clone(),
            platform: DevicePlatform::Windows,
            role,
            transport: TransportKind::LanWifi,
            lan_ip: self.local_lan_ip(),
            ctrl_port: self.transport.ctrl_port(),
            pubkey_hex: self.identity.public_key_hex(),
            volume: gain,
            muted,
            online: true,
        }
    }

    fn update_discovery_beacon(&self) {
        let (name, role) = {
            let cfg = self.cfg.read();
            let role = if cfg.hub_device_id == self.identity.device_id {
                DeviceRole::Hub
            } else {
                DeviceRole::Source
            };
            (cfg.local_device_name.clone(), role)
        };
        if let Some(ref disc) = *self.discovery.lock() {
            disc.update_beacon(DiscoveryBeacon {
                device_id: self.identity.device_id,
                device_name: name,
                platform: DevicePlatform::Windows,
                ctrl_port: self.transport.ctrl_port(),
                audio_port: self.transport.audio_udp_port(),
                pubkey_hex: self.identity.public_key_hex(),
                role,
                protocol_version: PROTOCOL_VERSION,
            });
        }
    }

    fn persist_profiles(&self) {
        let profiles = self.cfg.read().profiles.clone();
        if let Ok(json) = profiles.to_json() {
            let _ = fs::write(self.data_dir.join("profiles.json"), json);
        }
    }

    fn persist_session_state(&self) {
        let (dsp, latency_tier) = {
            let eng = self.engine.lock();
            (eng.dsp_settings(), eng.status().latency_tier)
        };
        let cfg = self.cfg.read();
        let session = PersistedSessionState {
            arbiter: cfg.arbiter.clone(),
            selected_preset: cfg.selected_preset.clone(),
            dsp: Some(dsp),
            latency_tier,
            pc_volume: cfg.pc_volume,
            pc_muted: cfg.pc_muted,
            remote_volume: cfg.remote_volume,
            remote_muted: cfg.remote_muted,
            prefer_virtual: cfg.prefer_virtual,
            preferred_virtual_device_id: cfg.preferred_virtual_device_id.clone(),
            target_real_device_id: cfg.target_real_device_id.clone(),
        };
        drop(cfg);
        if let Ok(json) = serde_json::to_string_pretty(&session) {
            let _ = fs::write(self.data_dir.join("session_state.json"), json);
        }
    }

    fn bump_local_rev(&self) -> u64 {
        self.state_rev.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn record_remote_sync(&self, kind: &str, note: Option<String>) {
        {
            let mut cfg = self.cfg.write();
            cfg.last_sync_kind = Some(kind.to_string());
            cfg.last_sync_note = note;
        }
        self.state_rev.fetch_add(1, Ordering::AcqRel);
        self.remote_sync_rev.fetch_add(1, Ordering::AcqRel);
    }

    /// Rebuilds the authoritative room member list when this device is the active Hub.
    fn build_room_members_as_hub(&self) -> Vec<RoomMemberState> {
        let peers = self.transport.active_peers_info();
        let cfg = self.cfg.read();
        let mut members = Vec::with_capacity(peers.len() + 1);
        let (self_gain, self_muted) = cfg
            .device_volumes
            .get(&self.identity.device_id)
            .copied()
            .unwrap_or((cfg.pc_volume, cfg.pc_muted));
        members.push(RoomMemberState {
            device_id: self.identity.device_id,
            device_name: cfg.local_device_name.clone(),
            platform: DevicePlatform::Windows,
            role: DeviceRole::Hub,
            transport: TransportKind::LanWifi,
            lan_ip: self.local_lan_ip(),
            ctrl_port: self.transport.ctrl_port(),
            pubkey_hex: self.identity.public_key_hex(),
            volume: self_gain,
            muted: self_muted,
            online: true,
        });
        for p in peers {
            let (gain, muted) = cfg
                .device_volumes
                .get(&p.peer_device_id)
                .copied()
                .unwrap_or((1.0, false));
            let resolved_name = cfg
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
                volume: gain,
                muted,
                online: true,
            });
        }
        sort_members(members, self.identity.device_id)
    }

    /// Sanitizes priority/ducking device IDs against the current room roster so no stale ID lingers.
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

    /// Hub-only: persists authoritative member list into local state, applies volumes, and broadcasts `RoomStateSync`.
    pub fn broadcast_room_state_as_hub(&self) {
        let members = self.build_room_members_as_hub();
        let member_ids: Vec<u32> = members.iter().map(|m| m.device_id).collect();
        let latency_tier = self.engine.lock().status().latency_tier;
        let arbiter = {
            let mut cfg = self.cfg.write();
            Self::sanitize_arbiter_targets(&mut cfg.arbiter, &member_ids);
            cfg.hub_device_id = self.identity.device_id;
            cfg.hub_offline = false;
            cfg.hub_reconnect_deadline_ms = None;
            cfg.room_members.clear();
            for m in &members {
                cfg.room_members.insert(m.device_id, m.clone());
                cfg.device_volumes.insert(m.device_id, (m.volume, m.muted));
            }
            if let Some(first_remote) = members.iter().find(|m| m.device_id != self.identity.device_id) {
                cfg.remote_volume = first_remote.volume;
                cfg.remote_muted = first_remote.muted;
            }
            cfg.arbiter.clone()
        };

        {
            let eng = self.engine.lock();
            eng.set_role(DeviceRole::Hub);
            eng.set_arbiter_config(arbiter.clone());
            for m in &members {
                eng.set_channel_volume(m.device_id, m.volume, m.muted);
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
        // Cancel any offline-hub auto-reconnect loop immediately.
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);

        // Remember peer pubkey for seamless future reconnects & Hub Handoffs.
        if !info.pubkey_hex.is_empty() {
            self.transport.add_trusted_peer(TrustedPeer {
                device_id: info.peer_device_id,
                device_name: info.peer_name.clone(),
                pubkey_hex: info.pubkey_hex.clone(),
            });
        }

        let peer_count = self.transport.peer_count();
        let was_hub_offline = self.cfg.read().hub_offline;
        let already_multi_hub = !info.is_inbound && peer_count > 1 && self.is_hub();

        // Hub authority rule (zero race condition):
        // 1) Inbound connection while NOT recovering from an offline Hub -> we are the Hub!
        // 2) Outbound connection initiated by an already-active Hub with existing peers -> we stay Hub!
        // 3) Outbound connection from a standalone device (or inbound while we were hub_offline waiting
        //    for another member's takeover) -> remote peer is Hub and will push RoomStateSync immediately.
        if (info.is_inbound && !was_hub_offline) || already_multi_hub {
            {
                let mut cfg = self.cfg.write();
                cfg.device_volumes
                    .entry(info.peer_device_id)
                    .or_insert((1.0, false));
                cfg.room_members.insert(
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
            // We joined an existing Hub (or another device took over as Hub).
            let self_member = self.self_member_state(DeviceRole::Source);
            {
                let mut cfg = self.cfg.write();
                cfg.hub_device_id = info.peer_device_id;
                cfg.hub_offline = false;
                cfg.hub_reconnect_deadline_ms = None;
                cfg.last_hub_target = Some(LastHubTarget {
                    device_id: info.peer_device_id,
                    name: info.peer_name.clone(),
                    ctrl_addr: info.ctrl_addr,
                    lan_ip: info.lan_ip.clone(),
                    ctrl_port: info.peer_ctrl_port,
                    pubkey_hex: info.pubkey_hex.clone(),
                    transport: info.transport,
                });
                cfg.room_members.clear();
                cfg.room_members.insert(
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
                cfg.room_members.insert(self.identity.device_id, self_member);
            }
            self.engine.lock().set_role(DeviceRole::Source);
            self.update_discovery_beacon();
            self.record_remote_sync(
                "member_join",
                Some(format!("已连接中枢：{}", info.peer_name)),
            );
        }
    }

    fn reset_to_standby(&self, note: Option<String>) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);
        self.transport.set_redirect_target(None);
        let self_member = self.self_member_state(DeviceRole::Hub);
        let arbiter = {
            let mut cfg = self.cfg.write();
            cfg.hub_device_id = self.identity.device_id;
            cfg.hub_offline = false;
            cfg.hub_reconnect_deadline_ms = None;
            cfg.last_hub_target = None;
            cfg.room_members.clear();
            cfg.room_members.insert(self.identity.device_id, self_member);
            Self::sanitize_arbiter_targets(&mut cfg.arbiter, &[self.identity.device_id]);
            cfg.arbiter.clone()
        };
        {
            let eng = self.engine.lock();
            eng.set_role(DeviceRole::Hub);
            eng.set_arbiter_config(arbiter);
        }
        self.update_discovery_beacon();
        self.record_remote_sync("standby", note);
    }

    fn handle_peer_disconnected(&self, peer_id: u32) {
        self.engine.lock().remove_remote_device(peer_id);

        if self.suppress_disconnect_recovery.load(Ordering::Acquire)
            || self.handoff_in_progress.load(Ordering::Acquire)
        {
            return;
        }

        let (was_hub, current_hub_id, peer_name) = {
            let cfg = self.cfg.read();
            let name = cfg
                .room_members
                .get(&peer_id)
                .map(|m| m.device_name.clone())
                .unwrap_or_else(|| "对端设备".into());
            (
                cfg.hub_device_id == self.identity.device_id,
                cfg.hub_device_id,
                name,
            )
        };

        if was_hub {
            self.cfg.write().room_members.remove(&peer_id);
            if self.transport.peer_count() > 0 {
                self.broadcast_room_state_as_hub();
                self.record_remote_sync("member_leave", Some(format!("{peer_name} 已离开房间")));
            } else {
                self.reset_to_standby(Some(format!("{peer_name} 已断开，返回待机")));
            }
        } else if peer_id == current_hub_id {
            // Unexpected Hub drop -> enter 15s backoff auto-reconnect + offer 1-tap takeover.
            self.transport.set_redirect_target(None);
            let deadline = now_unix_ms() + HUB_RECONNECT_WINDOW_MS;
            let target = {
                let mut cfg = self.cfg.write();
                cfg.hub_offline = true;
                cfg.hub_reconnect_deadline_ms = Some(deadline);
                cfg.last_hub_target.clone()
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
            .name("dw-hub-reconnect".into())
            .spawn(move || {
                let backoff_ms = [1_000u64, 2_000, 3_000, 4_000, 4_500];
                for delay in backoff_ms {
                    let mut waited = 0u64;
                    while waited < delay {
                        std::thread::sleep(Duration::from_millis(200));
                        waited += 200;
                        let Some(st) = weak.upgrade() else {
                            return;
                        };
                        if st.reconnect_gen.load(Ordering::Acquire) != gen
                            || st.transport.peer_count() > 0
                        {
                            return;
                        }
                        if now_unix_ms() >= deadline_ms {
                            break;
                        }
                    }
                    let Some(st) = weak.upgrade() else {
                        return;
                    };
                    if st.reconnect_gen.load(Ordering::Acquire) != gen
                        || st.transport.peer_count() > 0
                    {
                        return;
                    }
                    if now_unix_ms() >= deadline_ms {
                        break;
                    }
                    if let Some(ref t) = target {
                        let primary_ok = st
                            .transport
                            .reconnect_trusted(t.ctrl_addr, t.transport)
                            .is_ok();
                        if primary_ok {
                            return;
                        }
                        if let Ok(lan_addr) = format!("{}:{}", t.lan_ip, t.ctrl_port).parse::<SocketAddr>() {
                            if lan_addr != t.ctrl_addr
                                && st
                                    .transport
                                    .reconnect_trusted(lan_addr, TransportKind::LanWifi)
                                    .is_ok()
                            {
                                return;
                            }
                        }
                    }
                }
                // Wait out any remaining milliseconds until deadline, then return cleanly to standby.
                loop {
                    let Some(st) = weak.upgrade() else {
                        return;
                    };
                    if st.reconnect_gen.load(Ordering::Acquire) != gen
                        || st.transport.peer_count() > 0
                    {
                        return;
                    }
                    if now_unix_ms() >= deadline_ms {
                        st.reset_to_standby(Some("重连中枢超时，已返回待机状态".into()));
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
        ducking: protocol::DuckingConfig,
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

        // Trust every room member so any future Hub Handoff / takeover needs zero QR re-scanning.
        for m in &members {
            if m.device_id != local_id && !m.pubkey_hex.is_empty() {
                self.transport.add_trusted_peer(TrustedPeer {
                    device_id: m.device_id,
                    device_name: m.device_name.clone(),
                    pubkey_hex: m.pubkey_hex.clone(),
                });
            }
        }

        // Configure PairRedirect when Source; clear when Hub.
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

        let cloned_arbiter = {
            let mut cfg = self.cfg.write();
            cfg.hub_device_id = hub_device_id;
            cfg.hub_offline = false;
            cfg.hub_reconnect_deadline_ms = None;
            cfg.arbiter.mode = mode;
            cfg.arbiter.policy = arbitration;
            cfg.arbiter.debounce_ms = debounce_ms;
            cfg.arbiter.release_ms = release_ms;
            cfg.arbiter.auto_pause_displaced = auto_pause_displaced;
            cfg.arbiter.ducking = ducking;
            cfg.room_members.clear();
            for m in &members {
                let g = m.volume.clamp(0.0, 1.5);
                let mut clean_m = m.clone();
                clean_m.volume = g;
                cfg.room_members.insert(m.device_id, clean_m);
                cfg.device_volumes.insert(m.device_id, (g, m.muted));
                if m.device_id == local_id {
                    cfg.pc_volume = g;
                    cfg.pc_muted = m.muted;
                }
            }
            if let Some(first_remote) = members.iter().find(|m| m.device_id != local_id) {
                cfg.remote_volume = first_remote.volume.clamp(0.0, 1.5);
                cfg.remote_muted = first_remote.muted;
            }
            if !am_hub {
                if let Some(hub_m) = members.iter().find(|m| m.device_id == hub_device_id) {
                    let ctrl_addr = self
                        .transport
                        .peer_info(hub_device_id)
                        .map(|p| p.ctrl_addr)
                        .or_else(|| format!("{}:{}", hub_m.lan_ip, hub_m.ctrl_port).parse().ok());
                    if let Some(addr) = ctrl_addr {
                        cfg.last_hub_target = Some(LastHubTarget {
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
            cfg.arbiter.clone()
        };

        {
            let eng = self.engine.lock();
            eng.set_role(new_role);
            eng.set_arbiter_config(cloned_arbiter);
            eng.set_latency_tier(latency_tier);
            for m in &members {
                eng.set_channel_volume(m.device_id, m.volume.clamp(0.0, 1.5), m.muted);
            }
        }
        self.update_discovery_beacon();
    }

    /// Hub-only: switches active Hub from self to `target_hub_id`.
    /// - 2-device room (`peer_count == 1`): 0ms in-place swap via `RoomStateSync` (works over USB-only!).
    /// - 3..=6-device room (`peer_count >= 2`): automatic ~120ms Star re-rooting via `HubHandoff`.
    fn initiate_hub_handoff(&self, target_hub_id: u32) {
        if target_hub_id == self.identity.device_id || !self.is_hub() {
            return;
        }
        let Some(target_peer) = self.transport.peer_info(target_hub_id) else {
            return;
        };
        let peer_count = self.transport.peer_count();
        let latency_tier = self.engine.lock().status().latency_tier;
        let mut new_members = self.build_room_members_as_hub();
        for m in &mut new_members {
            m.role = if m.device_id == target_hub_id {
                DeviceRole::Hub
            } else {
                DeviceRole::Source
            };
        }
        let new_members = sort_members(new_members, target_hub_id);
        let arbiter = self.cfg.read().arbiter.clone();

        if peer_count == 1 {
            // 2-device in-place swap: zero TCP teardown, zero audio drop, works over USB without Wi-Fi!
            let rev = self.bump_local_rev();
            {
                let mut cfg = self.cfg.write();
                cfg.hub_device_id = target_hub_id;
                cfg.room_members.clear();
                for m in &new_members {
                    cfg.room_members.insert(m.device_id, m.clone());
                }
                cfg.last_hub_target = Some(LastHubTarget {
                    device_id: target_hub_id,
                    name: target_peer.peer_name.clone(),
                    ctrl_addr: target_peer.ctrl_addr,
                    lan_ip: target_peer.lan_ip.clone(),
                    ctrl_port: target_peer.peer_ctrl_port,
                    pubkey_hex: target_peer.pubkey_hex.clone(),
                    transport: target_peer.transport,
                });
            }
            self.engine.lock().set_role(DeviceRole::Source);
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

        // 3..=6 devices: full Star re-rooting via HubHandoff!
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
            let mut cfg = self.cfg.write();
            cfg.hub_device_id = target_hub_id;
            cfg.room_members.clear();
            for m in &new_members {
                cfg.room_members.insert(m.device_id, m.clone());
            }
            if let Ok(addr) = format!("{}:{}", target_peer.lan_ip, target_peer.peer_ctrl_port).parse() {
                cfg.last_hub_target = Some(LastHubTarget {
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
        self.engine.lock().set_role(DeviceRole::Source);
        self.update_discovery_beacon();

        // Notify new Hub FIRST so it arms `handoff_pin` & trusted peers before others reconnect.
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
            .name("dw-hub-handoff-tx".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(120));
                let Some(st) = weak.upgrade() else {
                    return;
                };
                st.transport.disconnect();
                st.migrate_source_to_new_hub(&ip, port, &pk, &handoff_pin, &name);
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
                let mut cfg = self.cfg.write();
                cfg.hub_offline = true;
                cfg.hub_reconnect_deadline_ms = Some(deadline);
                cfg.last_hub_target.clone()
            };
            self.record_remote_sync(
                "hub_offline",
                Some(format!("迁移至新中枢 {hub_name} 失败，正在自动重试…")),
            );
            self.spawn_hub_reconnect_loop(target, deadline);
        }
    }

    fn handle_remote_control(&self, peer_id: u32, msg: ControlMessage) {
        match msg {
            ControlMessage::RemoteMediaControl {
                target_device_id,
                action,
            } => {
                if target_device_id == self.identity.device_id && action == MediaAction::Pause {
                    send_media_play_pause_key();
                }
            }
            ControlMessage::RoleNegotiate {
                proposed_hub_id, ..
            } => {
                if self.is_hub() {
                    if proposed_hub_id != self.identity.device_id {
                        self.initiate_hub_handoff(proposed_hub_id);
                    }
                } else if proposed_hub_id == self.identity.device_id {
                    self.broadcast_room_state_as_hub();
                    self.record_remote_sync("role", Some("本机已切换为音频中枢".into()));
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
                let (cloned, mode_changed) = {
                    let mut cfg = self.cfg.write();
                    let changed = cfg.arbiter.mode != mode;
                    cfg.arbiter.mode = mode;
                    cfg.arbiter.policy = arbitration;
                    cfg.arbiter.debounce_ms = debounce_ms;
                    cfg.arbiter.release_ms = release_ms;
                    cfg.arbiter.auto_pause_displaced = auto_pause_displaced;
                    cfg.arbiter.ducking = ducking;
                    (cfg.arbiter.clone(), changed)
                };
                self.engine.lock().set_arbiter_config(cloned);
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                }
                let note = if mode_changed {
                    match mode {
                        DualMode::Exclusive => Some("已同步房间模式：模式一（独占）".into()),
                        DualMode::SimultaneousMix => Some("已同步房间模式：模式二（多设备同播）".into()),
                    }
                } else {
                    Some("已同步房间双模仲裁参数".into())
                };
                self.record_remote_sync("mode", note);
                self.persist_session_state();
            }
            ControlMessage::LatencyTierUpdate { tier } => {
                self.engine.lock().set_latency_tier(tier);
                if self.is_hub() {
                    self.broadcast_room_state_as_hub();
                }
                let note = match tier {
                    LatencyTier::EsportsLowLatency => "已同步房间音质：电竞 5ms 无损",
                    LatencyTier::Balanced => "已同步房间音质：均衡无损",
                    LatencyTier::HiFi => "已同步房间音质：母带 24-bit 无损",
                };
                self.record_remote_sync("tier", Some(note.to_string()));
                self.persist_session_state();
            }
            ControlMessage::ChannelVolume {
                device_id,
                gain,
                muted,
            } => {
                let clamped = gain.clamp(0.0, 1.5);
                let mute_note = {
                    let mut cfg = self.cfg.write();
                    let prev_muted = cfg
                        .device_volumes
                        .get(&device_id)
                        .map(|(_, m)| *m)
                        .unwrap_or(false);
                    cfg.device_volumes.insert(device_id, (clamped, muted));
                    if let Some(m) = cfg.room_members.get_mut(&device_id) {
                        m.volume = clamped;
                        m.muted = muted;
                    }
                    if device_id == self.identity.device_id {
                        cfg.pc_volume = clamped;
                        cfg.pc_muted = muted;
                    } else if cfg.room_members.keys().find(|&&id| id != self.identity.device_id)
                        == Some(&device_id)
                    {
                        cfg.remote_volume = clamped;
                        cfg.remote_muted = muted;
                    }
                    if prev_muted != muted {
                        let dev_name = cfg
                            .room_members
                            .get(&device_id)
                            .map(|m| m.device_name.clone())
                            .unwrap_or_else(|| "设备".into());
                        Some(if muted {
                            format!("已同步：{dev_name} 静音")
                        } else {
                            format!("已同步：{dev_name} 取消静音")
                        })
                    } else {
                        None
                    }
                };
                self.engine.lock().set_channel_volume(device_id, clamped, muted);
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
                device_name: new_name,
            } => {
                let clean = new_name.trim().chars().take(32).collect::<String>();
                if clean.is_empty() {
                    return;
                }
                {
                    let mut cfg = self.cfg.write();
                    if device_id == self.identity.device_id {
                        cfg.local_device_name = clean.clone();
                    }
                    if let Some(m) = cfg.room_members.get_mut(&device_id) {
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
                    self.broadcast_room_state_as_hub();
                }
                self.record_remote_sync("rename", Some(format!("设备已更名为 {clean}")));
            }
            ControlMessage::MemberLeave { device_id } => {
                if device_id == self.identity.device_id {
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
                let became_hub = hub_device_id == self.identity.device_id && !self.is_hub();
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
                    // Confirm our new Hub authority + current pairing PIN back to peer(s).
                    self.broadcast_room_state_as_hub();
                    self.record_remote_sync("role", Some("本机已切换为耳机中枢".into()));
                } else {
                    self.record_remote_sync("room_sync", None);
                }
                self.persist_session_state();
            }
            ControlMessage::HubHandoff {
                new_hub_id,
                new_hub_ip,
                new_hub_ctrl_port,
                new_hub_pubkey_hex,
                handoff_pin,
                members,
                ..
            } => {
                let local_id = self.identity.device_id;
                for m in &members {
                    if m.device_id != local_id && !m.pubkey_hex.is_empty() {
                        self.transport.add_trusted_peer(TrustedPeer {
                            device_id: m.device_id,
                            device_name: m.device_name.clone(),
                            pubkey_hex: m.pubkey_hex.clone(),
                        });
                    }
                }
                let new_hub_name = members
                    .iter()
                    .find(|m| m.device_id == new_hub_id)
                    .map(|m| m.device_name.clone())
                    .unwrap_or_else(|| "新中枢".into());

                self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
                if new_hub_id == local_id {
                    // WE are becoming the new Hub for the room!
                    self.handoff_in_progress.store(true, Ordering::Release);
                    self.transport.set_pairing_pin(handoff_pin);
                    self.transport.set_redirect_target(None);
                    {
                        let mut cfg = self.cfg.write();
                        cfg.hub_device_id = local_id;
                        cfg.hub_offline = false;
                        cfg.hub_reconnect_deadline_ms = None;
                        cfg.room_members.clear();
                        for m in &members {
                            cfg.room_members.insert(m.device_id, m.clone());
                            cfg.device_volumes.insert(m.device_id, (m.volume, m.muted));
                        }
                    }
                    {
                        let eng = self.engine.lock();
                        eng.set_role(DeviceRole::Hub);
                        for m in &members {
                            eng.set_channel_volume(m.device_id, m.volume.clamp(0.0, 1.5), m.muted);
                        }
                    }
                    self.update_discovery_beacon();
                    self.record_remote_sync("role", Some("本机已接管成为耳机中枢".into()));

                    // Safety timeout to clear handoff guard if peers take slightly longer.
                    if let Some(weak) = self.self_weak.lock().clone() {
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(2500));
                            if let Some(st) = weak.upgrade() {
                                st.handoff_in_progress.store(false, Ordering::Release);
                            }
                        });
                    }
                } else {
                    // WE are a Source migrating from the old Hub to `new_hub_id`!
                    self.handoff_in_progress.store(true, Ordering::Release);
                    {
                        let mut cfg = self.cfg.write();
                        cfg.hub_device_id = new_hub_id;
                        cfg.hub_offline = false;
                        cfg.hub_reconnect_deadline_ms = None;
                        cfg.room_members.clear();
                        for m in &members {
                            cfg.room_members.insert(m.device_id, m.clone());
                            cfg.device_volumes.insert(m.device_id, (m.volume, m.muted));
                        }
                        if let Ok(addr) = format!("{new_hub_ip}:{new_hub_ctrl_port}").parse() {
                            cfg.last_hub_target = Some(LastHubTarget {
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
                    self.engine.lock().set_role(DeviceRole::Source);
                    self.update_discovery_beacon();
                    self.record_remote_sync("role", Some(format!("正在迁移至新中枢 {new_hub_name}…")));

                    if let Some(weak) = self.self_weak.lock().clone() {
                        std::thread::Builder::new()
                            .name("dw-hub-handoff-rx".into())
                            .spawn(move || {
                                std::thread::sleep(Duration::from_millis(160));
                                let Some(st) = weak.upgrade() else {
                                    return;
                                };
                                st.transport.disconnect();
                                st.migrate_source_to_new_hub(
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
                // Legacy compatibility fallback
                let mut members = vec![self.self_member_state(if hub_device_id == self.identity.device_id {
                    DeviceRole::Hub
                } else {
                    DeviceRole::Source
                })];
                members[0].volume = pc_volume.clamp(0.0, 1.5);
                members[0].muted = pc_muted;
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
                        volume: remote_volume.clamp(0.0, 1.5),
                        muted: remote_muted,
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
                self.record_remote_sync("initial", Some("已同步对端完整配置".into()));
                self.persist_session_state();
            }
            ControlMessage::Ping { ts_us } => {
                let _ = self
                    .transport
                    .send_control_to(peer_id, &ControlMessage::Pong { ts_us });
            }
            _ => {}
        }
    }

    fn persist_identity_name(&self, new_name: &str) {
        let mut stored = self.identity.to_stored();
        stored.device_name = new_name.to_string();
        if let Ok(json) = serde_json::to_string_pretty(&stored) {
            let _ = fs::write(self.data_dir.join("identity.json"), json);
        }
    }

    fn hub_reconnect_sec(cfg: &MutableConfig) -> u32 {
        if !cfg.hub_offline {
            return 0;
        }
        let Some(deadline) = cfg.hub_reconnect_deadline_ms else {
            return 0;
        };
        let rem = deadline.saturating_sub(now_unix_ms());
        ((rem + 999) / 1000) as u32
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let lan_ip = self.local_lan_ip();
        let pin = self.transport.pairing_pin();

        let (audio_status, dsp) = {
            let eng = self.engine.lock();
            (eng.status(), eng.dsp_settings())
        };
        let devices = enumerate_render_devices().unwrap_or_default();

        let active_peers: Vec<PeerLinkSummary> = self
            .transport
            .active_peers_info()
            .into_iter()
            .map(PeerLinkSummary::from)
            .collect();
        let active_peer = active_peers.first().cloned();
        let connected_count = active_peers.len();

        let discovered_peers = self
            .discovery
            .lock()
            .as_ref()
            .map(|d| {
                d.list_peers()
                    .into_iter()
                    .map(|p| DiscoveredPeerSummary {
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

        let usb_devices = self
            .usb_mgr
            .list_usb_devices()
            .unwrap_or_default()
            .into_iter()
            .map(|u| UsbDeviceSummary {
                serial: u.serial,
                state: u.state,
                model: u.model,
            })
            .collect();

        let mut bands = [0.0_f32; 10];
        self.spectrum.load(&mut bands);

        let cfg = self.cfg.read();
        let mut qr_ident = self.identity.clone();
        qr_ident.device_name = cfg.local_device_name.clone();
        let qr_uri = build_qr_pairing_uri(&lan_ip, self.transport.ctrl_port(), &pin, &qr_ident);

        let room_members = sort_members(
            cfg.room_members.values().cloned().collect(),
            cfg.hub_device_id,
        );
        let hub_reconnect_sec = Self::hub_reconnect_sec(&cfg);

        AppSnapshot {
            local_device_id: self.identity.device_id,
            local_device_name: cfg.local_device_name.clone(),
            local_platform: DevicePlatform::Windows,
            local_lan_ip: lan_ip,
            ctrl_port: self.transport.ctrl_port(),
            pairing_pin: pin,
            qr_uri,
            audio_status,
            devices,
            dsp,
            arbiter: cfg.arbiter.clone(),
            selected_preset: cfg.selected_preset.clone(),
            presets: cfg.presets.keys().cloned().collect(),
            headphone_bindings: cfg.profiles.bindings.clone(),
            active_peer,
            active_peers,
            hub_device_id: cfg.hub_device_id,
            room_members,
            connected_count,
            max_room_members: MAX_ROOM_MEMBERS,
            hub_offline: cfg.hub_offline,
            hub_reconnect_sec,
            discovered_peers,
            usb_devices,
            pc_volume: cfg.pc_volume,
            pc_muted: cfg.pc_muted,
            remote_volume: cfg.remote_volume,
            remote_muted: cfg.remote_muted,
            spectrum: bands.to_vec(),
            prefer_virtual: cfg.prefer_virtual,
            preferred_virtual_device_id: cfg.preferred_virtual_device_id.clone(),
            preferences: cfg.preferences.clone(),
        }
    }

    pub fn telemetry(&self) -> TelemetryTick {
        let (st, dsp_power, member_rms_db) = {
            let eng = self.engine.lock();
            (eng.status(), eng.dsp_settings().power, eng.all_rms_db())
        };
        let (mode, hub_device_id, hub_offline, hub_reconnect_sec, last_sync_kind, last_sync_note) = {
            let cfg = self.cfg.read();
            (
                cfg.arbiter.mode,
                cfg.hub_device_id,
                cfg.hub_offline,
                Self::hub_reconnect_sec(&cfg),
                cfg.last_sync_kind.clone(),
                cfg.last_sync_note.clone(),
            )
        };
        let mut bands = [0.0_f32; 10];
        self.spectrum.load(&mut bands);
        let active_peers = self.transport.active_peers_info();
        let connected_count = active_peers.len();
        let active_peer = active_peers.into_iter().next().map(PeerLinkSummary::from);
        TelemetryTick {
            local_rms_db: st.local_rms_db,
            remote_rms_db: st.remote_rms_db,
            member_rms_db,
            active_exclusive_device: st.active_exclusive_device,
            spectrum: bands.to_vec(),
            active_peer,
            hub_device_id,
            connected_count,
            hub_offline,
            hub_reconnect_sec,
            fxsound_conflict: st.fxsound_conflict,
            track: st.track,
            virtual_locked: st.virtual_locked,
            virtual_device_name: st.virtual_device.map(|d| d.friendly_name),
            mode,
            role: st.role,
            dsp_power,
            latency_tier: st.latency_tier,
            state_rev: self.state_rev.load(Ordering::Acquire),
            remote_sync_rev: self.remote_sync_rev.load(Ordering::Acquire),
            last_sync_kind,
            last_sync_note,
        }
    }

    pub fn set_power(&self, power: bool) -> AppSnapshot {
        let mut s = self.engine.lock().dsp_settings();
        s.power = power;
        self.engine.lock().apply_dsp_settings(&s);
        self.bump_local_rev();
        self.persist_session_state();
        self.snapshot()
    }

    pub fn toggle_power(&self) {
        let mut s = self.engine.lock().dsp_settings();
        s.power = !s.power;
        self.engine.lock().apply_dsp_settings(&s);
        self.bump_local_rev();
        self.persist_session_state();
    }

    /// Selects ANY room member as the active Hub (triggers automatic in-place swap or Star HubHandoff).
    pub fn set_hub_device(&self, target_hub_id: u32) -> AppSnapshot {
        if self.transport.peer_count() == 0 {
            return self.snapshot();
        }
        let current_hub_id = self.cfg.read().hub_device_id;
        if target_hub_id == current_hub_id {
            return self.snapshot();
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
        self.snapshot()
    }

    /// Legacy 2-device role command routed through v2 `set_hub_device`.
    pub fn set_role(&self, role: DeviceRole) -> AppSnapshot {
        let target_id = match role {
            DeviceRole::Hub => self.identity.device_id,
            DeviceRole::Source => self
                .transport
                .active_peer_info()
                .map(|p| p.peer_device_id)
                .unwrap_or(self.identity.device_id),
        };
        if target_id == self.identity.device_id && self.transport.peer_count() == 0 {
            self.engine.lock().set_role(DeviceRole::Hub);
            self.bump_local_rev();
            return self.snapshot();
        }
        self.set_hub_device(target_id)
    }

    /// Manual 1-tap Hub takeover (used when the previous Hub went offline unexpectedly).
    pub fn takeover_as_hub(&self) -> AppSnapshot {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.handoff_in_progress.store(false, Ordering::Release);

        let local_id = self.identity.device_id;
        let old_hub_id = self.cfg.read().hub_device_id;
        let surviving_peers: Vec<RoomMemberState> = self
            .cfg
            .read()
            .room_members
            .values()
            .filter(|m| m.device_id != local_id && m.device_id != old_hub_id)
            .cloned()
            .collect();

        self.transport.set_redirect_target(None);
        {
            let mut cfg = self.cfg.write();
            cfg.hub_device_id = local_id;
            cfg.hub_offline = false;
            cfg.hub_reconnect_deadline_ms = None;
            cfg.last_hub_target = None;
        }
        self.engine.lock().set_role(DeviceRole::Hub);
        self.broadcast_room_state_as_hub();
        self.record_remote_sync("role", Some("已由本机接管成为新中枢".into()));

        // Proactively pull any surviving room members into our newly promoted Hub.
        if !surviving_peers.is_empty() {
            if let Some(weak) = self.self_weak.lock().clone() {
                std::thread::Builder::new()
                    .name("dw-hub-takeover".into())
                    .spawn(move || {
                        for m in surviving_peers {
                            let Some(st) = weak.upgrade() else {
                                return;
                            };
                            if let Ok(addr) = format!("{}:{}", m.lan_ip, m.ctrl_port).parse() {
                                if st
                                    .transport
                                    .reconnect_trusted(addr, TransportKind::LanWifi)
                                    .is_ok()
                                {
                                    st.broadcast_room_state_as_hub();
                                }
                            }
                        }
                    })
                    .ok();
            }
        }
        self.snapshot()
    }

    pub fn set_mode(&self, mode: DualMode) -> AppSnapshot {
        let cfg = {
            let mut c = self.cfg.write();
            c.arbiter.mode = mode;
            c.arbiter.clone()
        };
        self.apply_arbiter_config(cfg)
    }

    pub fn apply_arbiter_config_live(&self, config: ArbiterConfig) {
        self.cfg.write().arbiter = config.clone();
        self.engine.lock().set_arbiter_config(config.clone());
        self.bump_local_rev();
        if self.transport.peer_count() > 0 {
            let _ = self.transport.broadcast_control(&ControlMessage::ModeUpdate {
                mode: config.mode,
                arbitration: config.policy,
                debounce_ms: config.debounce_ms,
                release_ms: config.release_ms,
                auto_pause_displaced: config.auto_pause_displaced,
                ducking: config.ducking,
            });
        }
    }

    pub fn apply_arbiter_config(&self, config: ArbiterConfig) -> AppSnapshot {
        self.cfg.write().arbiter = config.clone();
        self.engine.lock().set_arbiter_config(config.clone());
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
        self.persist_session_state();
        self.snapshot()
    }

    pub fn set_member_volume_live(&self, device_id: u32, gain: f32, muted: bool) {
        let clamped = gain.clamp(0.0, 1.5);
        {
            let mut c = self.cfg.write();
            c.device_volumes.insert(device_id, (clamped, muted));
            if let Some(m) = c.room_members.get_mut(&device_id) {
                m.volume = clamped;
                m.muted = muted;
            }
            if device_id == self.identity.device_id {
                c.pc_volume = clamped;
                c.pc_muted = muted;
            } else if c.room_members.keys().find(|&&id| id != self.identity.device_id)
                == Some(&device_id)
            {
                c.remote_volume = clamped;
                c.remote_muted = muted;
            }
        }
        self.engine.lock().set_channel_volume(device_id, clamped, muted);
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

    pub fn set_member_volume(&self, device_id: u32, gain: f32, muted: bool) -> AppSnapshot {
        self.set_member_volume_live(device_id, gain, muted);
        if self.is_hub() && self.transport.peer_count() > 0 {
            self.broadcast_room_state_as_hub();
        }
        self.persist_session_state();
        self.snapshot()
    }

    pub fn set_channel_volume_live(&self, is_local: bool, gain: f32, muted: bool) {
        let target_id = if is_local {
            Some(self.identity.device_id)
        } else {
            self.transport.active_peer_info().map(|p| p.peer_device_id)
        };
        if let Some(id) = target_id {
            self.set_member_volume_live(id, gain, muted);
        }
    }

    pub fn set_channel_volume(&self, is_local: bool, gain: f32, muted: bool) -> AppSnapshot {
        let target_id = if is_local {
            Some(self.identity.device_id)
        } else {
            self.transport.active_peer_info().map(|p| p.peer_device_id)
        };
        if let Some(id) = target_id {
            return self.set_member_volume(id, gain, muted);
        }
        self.snapshot()
    }

    pub fn force_active_member(&self, device_id: u32) -> AppSnapshot {
        self.engine.lock().force_active_device(device_id);
        self.snapshot()
    }

    pub fn force_active_device(&self, is_local: bool) -> AppSnapshot {
        let target_id = if is_local {
            Some(self.identity.device_id)
        } else {
            self.transport.active_peer_info().map(|p| p.peer_device_id)
        };
        if let Some(id) = target_id {
            self.engine.lock().force_active_device(id);
        }
        self.snapshot()
    }

    pub fn rename_device(&self, device_id: u32, name: &str) -> Result<AppSnapshot, String> {
        let clean: String = name.trim().chars().take(32).collect();
        if clean.is_empty() {
            return Err("设备名称不能为空".into());
        }
        {
            let mut cfg = self.cfg.write();
            if device_id == self.identity.device_id {
                cfg.local_device_name = clean.clone();
            }
            if let Some(m) = cfg.room_members.get_mut(&device_id) {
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
        Ok(self.snapshot())
    }

    pub fn set_dsp_settings_live(&self, settings: DspSettings) {
        self.engine.lock().apply_dsp_settings(&settings);
    }

    pub fn set_dsp_settings(&self, settings: DspSettings) -> AppSnapshot {
        self.set_dsp_settings_live(settings);
        self.persist_session_state();
        self.snapshot()
    }

    pub fn select_preset(&self, name: &str) -> AppSnapshot {
        let maybe_preset = self.cfg.read().presets.get(name).cloned();
        if let Some(mut p) = maybe_preset {
            let current_power = self.engine.lock().dsp_settings().power;
            p.power = current_power;
            self.engine.lock().apply_dsp_settings(&p);
            self.cfg.write().selected_preset = name.to_string();
            self.persist_session_state();
        }
        self.snapshot()
    }

    pub fn save_custom_preset(&self, name: &str) -> Result<AppSnapshot, String> {
        let current = self.engine.lock().dsp_settings();
        {
            let mut c = self.cfg.write();
            let clean = c
                .profiles
                .save_custom_preset(name, current.clone())
                .map_err(|e| e.to_string())?;
            c.presets.insert(clean.clone(), current);
            c.selected_preset = clean;
        }
        self.persist_profiles();
        Ok(self.snapshot())
    }

    pub fn import_installed_fxsound_presets(&self) -> Result<(usize, AppSnapshot), String> {
        let dir = PathBuf::from(r"C:\Program Files\FxSound LLC\FxSound\Factsoft");
        if !dir.is_dir() {
            return Ok((0, self.snapshot()));
        }
        let mut imported = 0usize;
        let entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("fac") {
                if let Ok(fac) = load_fac_file(&path) {
                    let mut settings = DspSettings::default();
                    fac.apply_to(&mut settings);
                    let label = format!("FxSound · {}", fac.name);
                    let mut c = self.cfg.write();
                    let _ = c.profiles.save_custom_preset(&label, settings.clone());
                    c.presets.insert(label, settings);
                    imported += 1;
                }
            }
        }
        if imported > 0 {
            self.persist_profiles();
        }
        Ok((imported, self.snapshot()))
    }

    pub fn bind_preset_to_current_headphone(&self, preset_name: &str) -> AppSnapshot {
        let real_id = self
            .engine
            .lock()
            .status()
            .target_real_device
            .map(|d| d.id);
        if let Some(id) = real_id {
            self.cfg
                .write()
                .profiles
                .bind_headphone(id, preset_name.to_string());
            self.persist_profiles();
        }
        self.snapshot()
    }

    pub fn set_target_real_device(&self, device_id: &str) -> AppSnapshot {
        self.cfg.write().target_real_device_id = Some(device_id.to_string());
        self.engine
            .lock()
            .set_target_real_device(Some(device_id.to_string()));
        let bound = self
            .cfg
            .read()
            .profiles
            .preset_for_headphone(device_id)
            .map(ToString::to_string);
        if let Some(preset_name) = bound {
            return self.select_preset(&preset_name);
        }
        self.persist_session_state();
        self.snapshot()
    }

    pub fn set_prefer_virtual(&self, prefer: bool) -> AppSnapshot {
        self.cfg.write().prefer_virtual = prefer;
        self.engine.lock().set_prefer_virtual(prefer);
        self.persist_session_state();
        std::thread::sleep(Duration::from_millis(140));
        self.snapshot()
    }

    pub fn set_preferred_virtual_device(&self, device_id: Option<String>) -> AppSnapshot {
        let clean = device_id.filter(|s| !s.trim().is_empty());
        self.cfg.write().preferred_virtual_device_id = clean.clone();
        self.engine.lock().set_preferred_virtual_device(clean);
        self.persist_session_state();
        std::thread::sleep(Duration::from_millis(140));
        self.snapshot()
    }

    pub fn rescan_audio_devices(&self) -> AppSnapshot {
        self.engine.lock().trigger_rescan();
        std::thread::sleep(Duration::from_millis(140));
        self.snapshot()
    }

    pub fn should_auto_install_virtual_speaker(&self) -> bool {
        let cfg = self.cfg.read();
        if !cfg.prefer_virtual || cfg.preferences.auto_virtual_driver_declined {
            return false;
        }
        drop(cfg);
        if is_fxsound_process_running() {
            return false;
        }
        if has_corrupt_virtual_speaker_label() {
            return true;
        }
        match enumerate_render_devices() {
            Ok(devs) => pick_best_virtual_device(&devs).is_none(),
            Err(_) => false,
        }
    }

    pub fn needs_virtual_speaker_label_repair(&self) -> bool {
        !is_fxsound_process_running() && has_corrupt_virtual_speaker_label()
    }

    pub fn install_virtual_speaker(
        &self,
        from_auto_launch: bool,
    ) -> Result<(String, AppSnapshot), String> {
        match invoke_self_elevated_driver_action("--install-virtual-driver") {
            Ok(msg) => {
                {
                    let mut c = self.cfg.write();
                    c.prefer_virtual = true;
                    c.preferred_virtual_device_id = None;
                    if c.preferences.auto_virtual_driver_declined {
                        c.preferences.auto_virtual_driver_declined = false;
                        let _ = c.preferences.save(&self.data_dir);
                    }
                }
                {
                    let eng = self.engine.lock();
                    eng.set_prefer_virtual(true);
                    eng.set_preferred_virtual_device(None);
                    eng.trigger_rescan();
                }
                self.persist_session_state();
                std::thread::sleep(Duration::from_millis(320));
                Ok((msg, self.snapshot()))
            }
            Err(e) => {
                let err_str = e.to_string();
                if err_str.contains("USER_CANCELLED_UAC") {
                    if from_auto_launch {
                        let mut c = self.cfg.write();
                        c.preferences.auto_virtual_driver_declined = true;
                        let _ = c.preferences.save(&self.data_dir);
                    }
                    return Err(
                        "已取消管理员授权；随时可点击界面「自动新增虚拟扬声器」再次启用。".into(),
                    );
                }
                Err(err_str)
            }
        }
    }

    pub fn uninstall_virtual_speaker(&self) -> Result<(String, AppSnapshot), String> {
        {
            let mut c = self.cfg.write();
            c.prefer_virtual = false;
            c.preferred_virtual_device_id = None;
            c.preferences.auto_virtual_driver_declined = true;
            let _ = c.preferences.save(&self.data_dir);
        }
        {
            let eng = self.engine.lock();
            eng.set_prefer_virtual(false);
            eng.set_preferred_virtual_device(None);
            eng.trigger_rescan();
        }
        std::thread::sleep(Duration::from_millis(220));

        let msg = invoke_self_elevated_driver_action("--uninstall-virtual-driver").map_err(|e| {
            let s = e.to_string();
            if s.contains("USER_CANCELLED_UAC") {
                "已取消管理员授权，未卸载虚拟扬声器。".into()
            } else {
                s
            }
        })?;
        self.engine.lock().trigger_rescan();
        self.persist_session_state();
        std::thread::sleep(Duration::from_millis(260));
        Ok((msg, self.snapshot()))
    }

    pub fn set_latency_tier(&self, tier: LatencyTier) -> AppSnapshot {
        self.engine.lock().set_latency_tier(tier);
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
        self.persist_session_state();
        self.snapshot()
    }

    pub fn pair_with_peer(
        &self,
        ip: &str,
        port: u16,
        pubkey_hex: &str,
        pin: &str,
    ) -> Result<AppSnapshot, String> {
        let addr: SocketAddr = format!("{ip}:{port}")
            .parse()
            .map_err(|e| format!("无效的设备地址：{e}"))?;
        self.transport
            .connect_and_pair(addr, pubkey_hex, pin.trim(), TransportKind::LanWifi)
            .map_err(|e| e.to_string())?;
        Ok(self.snapshot())
    }

    pub fn pair_with_uri(&self, uri: &str) -> Result<AppSnapshot, String> {
        let parsed = parse_qr_pairing_uri(uri)
            .ok_or_else(|| "配对码格式无效，请粘贴完整的 dualwave://pair?... 链接".to_string())?;
        if parsed.protocol_version != PROTOCOL_VERSION {
            return Err(format!(
                "配对码来自旧版 DualWave（v{}），请先将该设备升级至 v2.0.0",
                parsed.protocol_version
            ));
        }
        self.pair_with_peer(&parsed.ip, parsed.port, &parsed.pubkey_hex, &parsed.pin)
    }

    pub fn connect_usb_tunnel(&self, serial: &str) -> Result<AppSnapshot, String> {
        self.usb_mgr
            .setup_reverse_tunnels(
                serial,
                self.transport.ctrl_port(),
                self.transport.usb_audio_tcp_port(),
            )
            .map_err(|e| e.to_string())?;
        Ok(self.snapshot())
    }

    pub fn disconnect_member(&self, device_id: u32) -> AppSnapshot {
        if device_id == self.identity.device_id {
            return self.disconnect_all();
        }
        if self.is_hub() {
            let _ = self
                .transport
                .send_control_to(device_id, &ControlMessage::MemberLeave { device_id });
            self.transport.disconnect_peer(device_id);
        } else if device_id == self.cfg.read().hub_device_id {
            return self.disconnect_all();
        } else {
            let _ = self
                .transport
                .broadcast_control(&ControlMessage::MemberLeave { device_id });
        }
        self.snapshot()
    }

    pub fn disconnect_all(&self) -> AppSnapshot {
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
        self.snapshot()
    }

    pub fn disconnect_peer(&self) -> AppSnapshot {
        self.disconnect_all()
    }

    pub fn rotate_pairing_pin(&self) -> AppSnapshot {
        self.transport.rotate_pairing_pin();
        if self.is_hub() && self.transport.peer_count() > 0 {
            self.broadcast_room_state_as_hub();
        } else {
            self.bump_local_rev();
        }
        self.snapshot()
    }

    pub fn toggle_mode(&self) -> AppSnapshot {
        let cur = self.cfg.read().arbiter.mode;
        let next = match cur {
            DualMode::Exclusive => DualMode::SimultaneousMix,
            DualMode::SimultaneousMix => DualMode::Exclusive,
        };
        self.set_mode(next)
    }

    pub fn toggle_active_exclusive(&self) -> AppSnapshot {
        let cur = self.engine.lock().status().active_exclusive_device;
        let ids: Vec<u32> = {
            let cfg = self.cfg.read();
            sort_members(cfg.room_members.values().cloned().collect(), cfg.hub_device_id)
                .into_iter()
                .map(|m| m.device_id)
                .collect()
        };
        if ids.len() >= 2 {
            let next_idx = cur
                .and_then(|c| ids.iter().position(|&id| id == c))
                .map(|i| (i + 1) % ids.len())
                .unwrap_or(0);
            return self.force_active_member(ids[next_idx]);
        }
        let is_local = cur != Some(self.identity.device_id);
        self.force_active_device(is_local)
    }

    /// Applies FxSound-style `--key=value` CLI options live (also used by single-instance forwarding).
    pub fn apply_cli_args(&self, args: &[String]) {
        for arg in args {
            if let Some(val) = arg.strip_prefix("--mode=") {
                match val {
                    "exclusive" => {
                        let _ = self.set_mode(DualMode::Exclusive);
                    }
                    "mix" | "simultaneous" => {
                        let _ = self.set_mode(DualMode::SimultaneousMix);
                    }
                    _ => {}
                }
            } else if let Some(val) = arg.strip_prefix("--power=") {
                if let Ok(n) = val.parse::<u8>() {
                    let _ = self.set_power(n != 0);
                }
            } else if let Some(val) = arg.strip_prefix("--role=") {
                match val {
                    "hub" => {
                        let _ = self.set_role(DeviceRole::Hub);
                    }
                    "source" => {
                        let _ = self.set_role(DeviceRole::Source);
                    }
                    _ => {}
                }
            } else if let Some(val) = arg.strip_prefix("--preset=") {
                let _ = self.select_preset(val);
            }
        }
    }

    pub fn preferences(&self) -> AppPreferences {
        self.cfg.read().preferences.clone()
    }

    pub fn update_preferences(&self, prefs: AppPreferences) -> Result<AppSnapshot, String> {
        set_windows_autostart(prefs.autostart_enabled, prefs.start_minimized)?;
        prefs.save(&self.data_dir)?;
        self.cfg.write().preferences = prefs;
        Ok(self.snapshot())
    }

    pub fn record_close_choice(&self, action: CloseAction, remember: bool) -> Result<(), String> {
        let mut cfg = self.cfg.write();
        cfg.preferences.close_action = action;
        cfg.preferences.remember_close_choice = remember;
        cfg.preferences.save(&self.data_dir)
    }

    pub fn shutdown(&self) {
        self.reconnect_gen.fetch_add(1, Ordering::AcqRel);
        self.suppress_disconnect_recovery.store(true, Ordering::Release);
        self.persist_session_state();
        self.engine.lock().stop();
        if let Some(mut d) = self.discovery.lock().take() {
            d.stop();
        }
        self.transport.signal_stop();
    }
}
