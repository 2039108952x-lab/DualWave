//! Central desktop backend state orchestrating WinAudioEngine, TransportNode,
//! DiscoveryService, UsbAdbManager, presets (.fac + built-in + per-headphone bindings), and CLI.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use audio_mixer::ArbiterConfig;
use dsp_engine::{
    load_fac_file, DspSettings, HeadphoneProfileStore, SpectrumSnapshot,
};
use parking_lot::{Mutex, RwLock};
use protocol::{
    build_qr_pairing_uri, ControlMessage, DeviceIdentity, DevicePlatform, DeviceRole,
    DiscoveryBeacon, DualMode, LatencyTier, MediaAction, StoredIdentity, TransportKind,
    PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use transport::{
    detect_local_lan_ipv4, DiscoveryService, TransportNode, UsbAdbManager, DEFAULT_AUDIO_UDP_PORT,
    DEFAULT_CTRL_PORT, DEFAULT_USB_AUDIO_TCP_PORT, DISCOVERY_PORT,
};
use crate::prefs::{set_windows_autostart, AppPreferences, CloseAction};
use win_audio::{
    enumerate_render_devices, has_corrupt_virtual_speaker_label,
    invoke_self_elevated_driver_action, is_fxsound_process_running, pick_best_virtual_device,
    send_media_play_pause_key, AudioDeviceInfo, WinAudioEngine, WinAudioStatus, WinEngineTrack,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeerLinkSummary {
    pub peer_device_id: u32,
    pub peer_name: String,
    pub transport: TransportKind,
    pub ctrl_addr: String,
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
    pub headphone_bindings: std::collections::HashMap<String, String>,
    pub active_peer: Option<PeerLinkSummary>,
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
    pub active_exclusive_device: Option<u32>,
    pub spectrum: Vec<f32>,
    pub active_peer: Option<PeerLinkSummary>,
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

struct MutableConfig {
    arbiter: ArbiterConfig,
    selected_preset: String,
    presets: BTreeMap<String, DspSettings>,
    profiles: HeadphoneProfileStore,
    pc_volume: f32,
    pc_muted: bool,
    remote_volume: f32,
    remote_muted: bool,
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
                arbiter,
                selected_preset,
                presets,
                profiles,
                pc_volume: pc_vol,
                pc_muted: session.pc_muted,
                remote_volume: remote_vol,
                remote_muted: session.remote_muted,
                prefer_virtual: session.prefer_virtual,
                preferred_virtual_device_id: session.preferred_virtual_device_id,
                target_real_device_id: session.target_real_device_id,
                preferences,
                last_sync_kind: None,
                last_sync_note: None,
            }),
            state_rev: AtomicU64::new(1),
            remote_sync_rev: AtomicU64::new(0),
        });

        // Wire incoming control messages from Android peer
        let state_weak = Arc::downgrade(&state);
        transport.set_on_control(Arc::new(move |peer_id, msg| {
            let Some(st) = state_weak.upgrade() else {
                return;
            };
            st.handle_remote_control(peer_id, msg);
        }));

        // PC is the authoritative baseline on connect / reconnect: push full StateSync immediately.
        let conn_weak = Arc::downgrade(&state);
        transport.set_on_connected(Arc::new(move |info| {
            let Some(st) = conn_weak.upgrade() else {
                return;
            };
            st.push_full_state_sync(info.peer_device_id);
        }));

        Ok(state)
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

    pub fn push_full_state_sync(&self, peer_device_id: u32) {
        let (role, latency_tier) = {
            let eng = self.engine.lock();
            let st = eng.status();
            (st.role, st.latency_tier)
        };
        let (arbiter, pc_volume, pc_muted, remote_volume, remote_muted) = {
            let cfg = self.cfg.read();
            (
                cfg.arbiter.clone(),
                cfg.pc_volume,
                cfg.pc_muted,
                cfg.remote_volume,
                cfg.remote_muted,
            )
        };
        // Ensure persisted mobile channel gain/mute is also applied to PC's live mixer now that peer_id is known.
        self.engine
            .lock()
            .set_channel_volume(peer_device_id, remote_volume, remote_muted);

        let revision = self.bump_local_rev();
        let hub_device_id = match role {
            DeviceRole::Hub => self.identity.device_id,
            DeviceRole::Source => peer_device_id,
        };
        let _ = self.transport.send_control(&ControlMessage::StateSync {
            revision,
            hub_device_id,
            mode: arbiter.mode,
            arbitration: arbiter.policy,
            debounce_ms: arbiter.debounce_ms,
            release_ms: arbiter.release_ms,
            auto_pause_displaced: arbiter.auto_pause_displaced,
            ducking: arbiter.ducking,
            latency_tier,
            pc_volume,
            pc_muted,
            remote_volume,
            remote_muted,
        });
    }

    fn handle_remote_control(&self, _peer_id: u32, msg: ControlMessage) {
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
                let new_role = if proposed_hub_id == self.identity.device_id {
                    DeviceRole::Hub
                } else {
                    DeviceRole::Source
                };
                self.engine.lock().set_role(new_role);
                let note = match new_role {
                    DeviceRole::Hub => "已同步手机端：耳机连电脑（PC 做中枢）",
                    DeviceRole::Source => "已同步手机端：耳机连手机（PC 发往安卓）",
                };
                self.record_remote_sync("role", Some(note.to_string()));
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
                let note = if mode_changed {
                    match mode {
                        DualMode::Exclusive => Some("已同步手机端：模式一（独占）".to_string()),
                        DualMode::SimultaneousMix => Some("已同步手机端：模式二（双设备同播）".to_string()),
                    }
                } else {
                    Some("已同步手机端：双模仲裁参数".to_string())
                };
                self.record_remote_sync("mode", note);
                self.persist_session_state();
            }
            ControlMessage::LatencyTierUpdate { tier } => {
                self.engine.lock().set_latency_tier(tier);
                let note = match tier {
                    LatencyTier::EsportsLowLatency => "已同步手机端：电竞 5ms 无损",
                    LatencyTier::Balanced => "已同步手机端：均衡无损",
                    LatencyTier::HiFi => "已同步手机端：母带 24-bit 无损",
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
                    if device_id == self.identity.device_id {
                        let toggled = cfg.pc_muted != muted;
                        cfg.pc_volume = clamped;
                        cfg.pc_muted = muted;
                        if toggled {
                            Some(if muted {
                                "已同步手机端：PC 通道静音".to_string()
                            } else {
                                "已同步手机端：PC 取消静音".to_string()
                            })
                        } else {
                            None
                        }
                    } else {
                        let toggled = cfg.remote_muted != muted;
                        cfg.remote_volume = clamped;
                        cfg.remote_muted = muted;
                        if toggled {
                            Some(if muted {
                                "已同步手机端：手机通道静音".to_string()
                            } else {
                                "已同步手机端：手机取消静音".to_string()
                            })
                        } else {
                            None
                        }
                    }
                };
                self.engine.lock().set_channel_volume(device_id, clamped, muted);
                self.record_remote_sync("volume", mute_note);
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
                let new_role = if hub_device_id == self.identity.device_id {
                    DeviceRole::Hub
                } else {
                    DeviceRole::Source
                };
                let pc_v = pc_volume.clamp(0.0, 1.5);
                let rem_v = remote_volume.clamp(0.0, 1.5);
                let cloned = {
                    let mut cfg = self.cfg.write();
                    cfg.arbiter.mode = mode;
                    cfg.arbiter.policy = arbitration;
                    cfg.arbiter.debounce_ms = debounce_ms;
                    cfg.arbiter.release_ms = release_ms;
                    cfg.arbiter.auto_pause_displaced = auto_pause_displaced;
                    cfg.arbiter.ducking = ducking;
                    cfg.pc_volume = pc_v;
                    cfg.pc_muted = pc_muted;
                    cfg.remote_volume = rem_v;
                    cfg.remote_muted = remote_muted;
                    cfg.arbiter.clone()
                };
                {
                    let eng = self.engine.lock();
                    eng.set_role(new_role);
                    eng.set_arbiter_config(cloned);
                    eng.set_latency_tier(latency_tier);
                    eng.set_channel_volume(self.identity.device_id, pc_v, pc_muted);
                    eng.set_channel_volume(_peer_id, rem_v, remote_muted);
                }
                self.record_remote_sync("initial", Some("已同步对端完整配置".to_string()));
                self.persist_session_state();
            }
            ControlMessage::Ping { ts_us } => {
                let _ = self
                    .transport
                    .send_control(&ControlMessage::Pong { ts_us });
            }
            _ => {}
        }
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());
        let pin = self.transport.pairing_pin();
        let qr_uri = build_qr_pairing_uri(&lan_ip, self.transport.ctrl_port(), &pin, &self.identity);

        let (audio_status, dsp) = {
            let eng = self.engine.lock();
            (eng.status(), eng.dsp_settings())
        };
        let devices = enumerate_render_devices().unwrap_or_default();

        let active_peer = self.transport.active_peer_info().map(|p| PeerLinkSummary {
            peer_device_id: p.peer_device_id,
            peer_name: p.peer_name,
            transport: p.transport,
            ctrl_addr: p.ctrl_addr.to_string(),
        });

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
        AppSnapshot {
            local_device_id: self.identity.device_id,
            local_device_name: self.identity.device_name.clone(),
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
        let (st, dsp_power) = {
            let eng = self.engine.lock();
            (eng.status(), eng.dsp_settings().power)
        };
        let (mode, last_sync_kind, last_sync_note) = {
            let cfg = self.cfg.read();
            (
                cfg.arbiter.mode,
                cfg.last_sync_kind.clone(),
                cfg.last_sync_note.clone(),
            )
        };
        let mut bands = [0.0_f32; 10];
        self.spectrum.load(&mut bands);
        let active_peer = self.transport.active_peer_info().map(|p| PeerLinkSummary {
            peer_device_id: p.peer_device_id,
            peer_name: p.peer_name,
            transport: p.transport,
            ctrl_addr: p.ctrl_addr.to_string(),
        });
        TelemetryTick {
            local_rms_db: st.local_rms_db,
            remote_rms_db: st.remote_rms_db,
            active_exclusive_device: st.active_exclusive_device,
            spectrum: bands.to_vec(),
            active_peer,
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

    pub fn set_role(&self, role: DeviceRole) -> AppSnapshot {
        self.engine.lock().set_role(role);
        self.bump_local_rev();
        if let Some(peer) = self.transport.active_peer_info() {
            let proposed_hub_id = match role {
                DeviceRole::Hub => self.identity.device_id,
                DeviceRole::Source => peer.peer_device_id,
            };
            let _ = self.transport.send_control(&ControlMessage::RoleNegotiate {
                proposed_hub_id,
                headphone_connected: role == DeviceRole::Hub,
                headphone_name: None,
                force: true,
            });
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
        let _ = self.transport.send_control(&ControlMessage::ModeUpdate {
            mode: config.mode,
            arbitration: config.policy,
            debounce_ms: config.debounce_ms,
            release_ms: config.release_ms,
            auto_pause_displaced: config.auto_pause_displaced,
            ducking: config.ducking,
        });
    }

    pub fn apply_arbiter_config(&self, config: ArbiterConfig) -> AppSnapshot {
        self.apply_arbiter_config_live(config);
        self.persist_session_state();
        self.snapshot()
    }

    pub fn set_channel_volume_live(&self, is_local: bool, gain: f32, muted: bool) {
        let clamped = gain.clamp(0.0, 1.5);
        let target_id = if is_local {
            let mut c = self.cfg.write();
            c.pc_volume = clamped;
            c.pc_muted = muted;
            Some(self.identity.device_id)
        } else {
            let mut c = self.cfg.write();
            c.remote_volume = clamped;
            c.remote_muted = muted;
            self.transport
                .active_peer_info()
                .map(|p| p.peer_device_id)
        };
        if let Some(dev_id) = target_id {
            self.engine.lock().set_channel_volume(dev_id, clamped, muted);
            let _ = self.transport.send_control(&ControlMessage::ChannelVolume {
                device_id: dev_id,
                gain: clamped,
                muted,
            });
        }
        self.bump_local_rev();
    }

    pub fn set_channel_volume(&self, is_local: bool, gain: f32, muted: bool) -> AppSnapshot {
        self.set_channel_volume_live(is_local, gain, muted);
        self.persist_session_state();
        self.snapshot()
    }

    pub fn force_active_device(&self, is_local: bool) -> AppSnapshot {
        let target_id = if is_local {
            Some(self.identity.device_id)
        } else {
            self.transport
                .active_peer_info()
                .map(|p| p.peer_device_id)
        };
        if let Some(id) = target_id {
            self.engine.lock().force_active_device(id);
        }
        self.snapshot()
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
        // Auto-recall saved headphone EQ preset if bound!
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
        std::thread::sleep(std::time::Duration::from_millis(140));
        self.snapshot()
    }

    pub fn set_preferred_virtual_device(&self, device_id: Option<String>) -> AppSnapshot {
        let clean = device_id.filter(|s| !s.trim().is_empty());
        self.cfg.write().preferred_virtual_device_id = clean.clone();
        self.engine.lock().set_preferred_virtual_device(clean);
        self.persist_session_state();
        std::thread::sleep(std::time::Duration::from_millis(140));
        self.snapshot()
    }

    pub fn rescan_audio_devices(&self) -> AppSnapshot {
        self.engine.lock().trigger_rescan();
        std::thread::sleep(std::time::Duration::from_millis(140));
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

    pub fn install_virtual_speaker(&self, from_auto_launch: bool) -> Result<(String, AppSnapshot), String> {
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
                std::thread::sleep(std::time::Duration::from_millis(320));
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
                    return Err("已取消管理员授权；随时可点击界面「自动新增虚拟扬声器」再次启用。".into());
                }
                Err(err_str)
            }
        }
    }

    pub fn uninstall_virtual_speaker(&self) -> Result<(String, AppSnapshot), String> {
        // Release lock & restore physical output BEFORE removing virtual speaker devnode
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
        std::thread::sleep(std::time::Duration::from_millis(220));

        let msg = invoke_self_elevated_driver_action("--uninstall-virtual-driver")
            .map_err(|e| {
                let s = e.to_string();
                if s.contains("USER_CANCELLED_UAC") {
                    "已取消管理员授权，未卸载虚拟扬声器。".into()
                } else {
                    s
                }
            })?;
        self.engine.lock().trigger_rescan();
        self.persist_session_state();
        std::thread::sleep(std::time::Duration::from_millis(260));
        Ok((msg, self.snapshot()))
    }

    pub fn set_latency_tier(&self, tier: LatencyTier) -> AppSnapshot {
        self.engine.lock().set_latency_tier(tier);
        self.bump_local_rev();
        let _ = self
            .transport
            .send_control(&ControlMessage::LatencyTierUpdate { tier });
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
            .map_err(|e| format!("invalid peer address: {e}"))?;
        self.transport
            .connect_and_pair(addr, pubkey_hex, pin, TransportKind::LanWifi)
            .map_err(|e| e.to_string())?;
        // Full StateSync is pushed automatically by transport's `on_connected` callback.
        Ok(self.snapshot())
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

    pub fn disconnect_peer(&self) -> AppSnapshot {
        self.transport.disconnect();
        self.snapshot()
    }

    pub fn rotate_pairing_pin(&self) -> AppSnapshot {
        self.transport.rotate_pairing_pin();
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
        self.persist_session_state();
        self.engine.lock().stop();
        if let Some(mut d) = self.discovery.lock().take() {
            d.stop();
        }
        self.transport.signal_stop();
    }
}
