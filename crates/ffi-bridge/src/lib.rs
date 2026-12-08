//! Cross-platform C-ABI bridge exposing DualWave's Rust DSP, DualMode Mixer, and Encrypted
//! Transport to Android C++ (Oboe/AAudio) and Kotlin (Jetpack Compose) with zero JVM GC overhead
//! on the real-time audio callback thread.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::net::SocketAddr;
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio_mixer::{compute_rms_db, encode_audio, ArbiterConfig, ArbiterEvent, AudioMixer};
use dsp_engine::{parse_fac, DspSettings, HeadphoneProfileStore, SpectrumSnapshot};
use parking_lot::{Mutex, RwLock};
use protocol::{
    build_qr_pairing_uri, CodecId, ControlMessage, DeviceIdentity, DevicePlatform, DeviceRole,
    DiscoveryBeacon, DualMode, LatencyTier, MediaAction, StoredIdentity, TransportKind,
    FLAG_SILENT_HEARTBEAT, FLAG_VAD_ACTIVE, PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use transport::{
    detect_local_lan_ipv4, DiscoveryService, TransportNode, DEFAULT_AUDIO_UDP_PORT,
    DEFAULT_CTRL_PORT, DEFAULT_USB_AUDIO_TCP_PORT, DISCOVERY_PORT,
};

pub const MOBILE_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MobileSnapshot {
    pub local_device_id: u32,
    pub local_device_name: String,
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
    pub headphone_bindings: std::collections::HashMap<String, String>,
    pub connected_peer_id: Option<u32>,
    pub connected_peer_name: Option<String>,
    pub transport_kind: Option<TransportKind>,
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
    pub active_exclusive_device: Option<u32>,
    pub spectrum: Vec<f32>,
    pub connected_peer_name: Option<String>,
    pub transport_kind: Option<TransportKind>,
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
    SetPower {
        power: bool,
    },
    SetRole {
        role: DeviceRole,
    },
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
    ForceActive {
        is_local: bool,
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
    ConnectUsb {
        host_pubkey_hex: Option<String>,
        pin: Option<String>,
    },
    ReconnectTrusted {
        ip: String,
        port: u16,
        usb: bool,
    },
    Disconnect,
    RotatePin,
}

struct MutableState {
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

pub struct DualWaveEngineHandle {
    data_dir: PathBuf,
    identity: DeviceIdentity,
    transport: Arc<TransportNode>,
    discovery: Mutex<Option<DiscoveryService>>,
    mixer: Arc<Mutex<AudioMixer>>,
    spectrum: SpectrumSnapshot,
    state: Arc<RwLock<MutableState>>,
    capture: Mutex<CaptureAccum>,
    pending_remote_pause: Arc<AtomicBool>,
    state_rev: Arc<AtomicU64>,
    remote_sync_rev: Arc<AtomicU64>,
}

impl DualWaveEngineHandle {
    pub fn create(device_name: &str, data_dir: &str) -> Result<Self, String> {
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
            role: DeviceRole::Source,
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

        let state = Arc::new(RwLock::new(MutableState {
            role: DeviceRole::Source,
            latency_tier: LatencyTier::Balanced,
            arbiter,
            selected_preset: "Default".into(),
            presets,
            profiles,
            local_volume: 1.0,
            local_muted: false,
            remote_volume: 1.0,
            remote_muted: false,
            local_rms_db: -100.0,
            remote_rms_db: -100.0,
            last_sync_kind: None,
            last_sync_note: None,
        }));

        let pending_remote_pause = Arc::new(AtomicBool::new(false));
        let state_rev = Arc::new(AtomicU64::new(1));
        let remote_sync_rev = Arc::new(AtomicU64::new(0));

        // Wire incoming audio frames into AudioMixer
        {
            let mixer_rx = Arc::clone(&mixer);
            let st_rx = Arc::clone(&state);
            transport.set_on_audio(Arc::new(move |frame| {
                mixer_rx.lock().ingest_remote_packet(
                    frame.header.device_id,
                    frame.header.seq,
                    frame.header.codec,
                    frame.header.rms_db(),
                    frame.header.is_silent_heartbeat(),
                    &frame.payload,
                );
                st_rx.write().remote_rms_db = frame.header.rms_db();
            }));
        }

        // Wire incoming control messages (never echo back to prevent ping-pong loops)
        {
            let mixer_c = Arc::clone(&mixer);
            let st_c = Arc::clone(&state);
            let pause_c = Arc::clone(&pending_remote_pause);
            let rev_c = Arc::clone(&state_rev);
            let remote_rev_c = Arc::clone(&remote_sync_rev);
            let my_id = identity.device_id;
            let tr_c = Arc::clone(&transport);
            transport.set_on_control(Arc::new(move |peer_id, msg| match msg {
                ControlMessage::RemoteMediaControl {
                    target_device_id,
                    action,
                } => {
                    if target_device_id == my_id && action == MediaAction::Pause {
                        pause_c.store(true, Ordering::Release);
                    }
                }
                ControlMessage::RoleNegotiate {
                    proposed_hub_id, ..
                } => {
                    let new_role = if proposed_hub_id == my_id {
                        DeviceRole::Hub
                    } else {
                        DeviceRole::Source
                    };
                    let note = match new_role {
                        DeviceRole::Hub => "已同步电脑端：耳机连手机",
                        DeviceRole::Source => "已同步电脑端：耳机连电脑",
                    };
                    {
                        let mut s = st_c.write();
                        s.role = new_role;
                        s.last_sync_kind = Some("role".into());
                        s.last_sync_note = Some(note.into());
                    }
                    rev_c.fetch_add(1, Ordering::AcqRel);
                    remote_rev_c.fetch_add(1, Ordering::AcqRel);
                }
                ControlMessage::ModeUpdate {
                    mode,
                    arbitration,
                    debounce_ms,
                    release_ms,
                    auto_pause_displaced,
                    ducking,
                } => {
                    let updated = {
                        let mut s = st_c.write();
                        let mode_changed = s.arbiter.mode != mode;
                        s.arbiter.mode = mode;
                        s.arbiter.policy = arbitration;
                        s.arbiter.debounce_ms = debounce_ms;
                        s.arbiter.release_ms = release_ms;
                        s.arbiter.auto_pause_displaced = auto_pause_displaced;
                        s.arbiter.ducking = ducking;
                        s.last_sync_kind = Some("mode".into());
                        s.last_sync_note = Some(if mode_changed {
                            match mode {
                                DualMode::Exclusive => "已同步电脑端：模式一（独占）".into(),
                                DualMode::SimultaneousMix => "已同步电脑端：模式二（同播）".into(),
                            }
                        } else {
                            "已同步电脑端：双模闪避/仲裁参数".into()
                        });
                        s.arbiter.clone()
                    };
                    mixer_c.lock().set_arbiter_config(updated);
                    rev_c.fetch_add(1, Ordering::AcqRel);
                    remote_rev_c.fetch_add(1, Ordering::AcqRel);
                }
                ControlMessage::LatencyTierUpdate { tier } => {
                    let note = match tier {
                        LatencyTier::EsportsLowLatency => "已同步电脑端：电竞 5ms",
                        LatencyTier::Balanced => "已同步电脑端：均衡无损",
                        LatencyTier::HiFi => "已同步电脑端：母带 24-bit",
                    };
                    {
                        let mut s = st_c.write();
                        s.latency_tier = tier;
                        s.last_sync_kind = Some("tier".into());
                        s.last_sync_note = Some(note.into());
                    }
                    mixer_c.lock().set_latency_tier(tier);
                    rev_c.fetch_add(1, Ordering::AcqRel);
                    remote_rev_c.fetch_add(1, Ordering::AcqRel);
                }
                ControlMessage::ChannelVolume {
                    device_id,
                    gain,
                    muted,
                } => {
                    let clamped = gain.clamp(0.0, 1.5);
                    {
                        let mut s = st_c.write();
                        let mute_note = if device_id == my_id {
                            let toggled = s.local_muted != muted;
                            s.local_volume = clamped;
                            s.local_muted = muted;
                            if toggled {
                                Some(if muted {
                                    "已同步电脑端：手机通道静音".into()
                                } else {
                                    "已同步电脑端：手机取消静音".into()
                                })
                            } else {
                                None
                            }
                        } else {
                            let toggled = s.remote_muted != muted;
                            s.remote_volume = clamped;
                            s.remote_muted = muted;
                            if toggled {
                                Some(if muted {
                                    "已同步电脑端：电脑通道静音".into()
                                } else {
                                    "已同步电脑端：电脑取消静音".into()
                                })
                            } else {
                                None
                            }
                        };
                        s.last_sync_kind = Some("volume".into());
                        s.last_sync_note = mute_note;
                    }
                    mixer_c.lock().set_channel_volume(device_id, clamped, muted);
                    rev_c.fetch_add(1, Ordering::AcqRel);
                    remote_rev_c.fetch_add(1, Ordering::AcqRel);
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
                    let new_role = if hub_device_id == my_id {
                        DeviceRole::Hub
                    } else {
                        DeviceRole::Source
                    };
                    // From PC's perspective: pc_volume is PC (our remote), remote_volume is Android (our local).
                    let local_v = remote_volume.clamp(0.0, 1.5);
                    let remote_v = pc_volume.clamp(0.0, 1.5);
                    let mode_txt = match mode {
                        DualMode::Exclusive => "模式一",
                        DualMode::SimultaneousMix => "模式二",
                    };
                    let role_txt = match new_role {
                        DeviceRole::Hub => "耳机连手机",
                        DeviceRole::Source => "耳机连电脑",
                    };
                    let tier_txt = match latency_tier {
                        LatencyTier::EsportsLowLatency => "电竞 5ms",
                        LatencyTier::Balanced => "均衡无损",
                        LatencyTier::HiFi => "母带 24-bit",
                    };
                    let updated_arb = {
                        let mut s = st_c.write();
                        s.role = new_role;
                        s.latency_tier = latency_tier;
                        s.arbiter.mode = mode;
                        s.arbiter.policy = arbitration;
                        s.arbiter.debounce_ms = debounce_ms;
                        s.arbiter.release_ms = release_ms;
                        s.arbiter.auto_pause_displaced = auto_pause_displaced;
                        s.arbiter.ducking = ducking;
                        s.local_volume = local_v;
                        s.local_muted = remote_muted;
                        s.remote_volume = remote_v;
                        s.remote_muted = pc_muted;
                        s.last_sync_kind = Some("initial".into());
                        s.last_sync_note =
                            Some(format!("已对齐电脑设置：{mode_txt} · {role_txt} · {tier_txt}"));
                        s.arbiter.clone()
                    };
                    {
                        let mut m = mixer_c.lock();
                        m.set_arbiter_config(updated_arb);
                        m.set_latency_tier(latency_tier);
                        m.set_channel_volume(my_id, local_v, remote_muted);
                        m.set_channel_volume(peer_id, remote_v, pc_muted);
                    }
                    rev_c.fetch_add(1, Ordering::AcqRel);
                    remote_rev_c.fetch_add(1, Ordering::AcqRel);
                }
                ControlMessage::Ping { ts_us } => {
                    let _ = tr_c.send_control(&ControlMessage::Pong { ts_us });
                }
                _ => {}
            }));
        }

        Ok(Self {
            data_dir: dir,
            identity,
            transport,
            discovery: Mutex::new(discovery),
            mixer,
            spectrum,
            state,
            capture: Mutex::new(CaptureAccum {
                buf_48k: Vec::with_capacity(4096),
                encoded: Vec::with_capacity(2048),
                last_heartbeat: Instant::now(),
                last_voice_at: Instant::now() - Duration::from_secs(1),
            }),
            pending_remote_pause,
            state_rev,
            remote_sync_rev,
        })
    }

    fn persist_profiles(&self) {
        let profiles = self.state.read().profiles.clone();
        if let Ok(json) = profiles.to_json() {
            let _ = fs::write(self.data_dir.join("profiles.json"), json);
        }
    }

    fn dispatch_events(&self, events: &[ArbiterEvent]) {
        for ev in events {
            if let ArbiterEvent::PauseDisplaced { device_id } = ev {
                if *device_id == self.identity.device_id {
                    self.pending_remote_pause.store(true, Ordering::Release);
                } else {
                    let _ = self.transport.send_control(&ControlMessage::RemoteMediaControl {
                        target_device_id: *device_id,
                        action: MediaAction::Pause,
                    });
                }
            }
        }
    }

    /// Called directly from C++ Oboe real-time output callback when Android is Hub.
    pub fn process_hub_output(&self, out_stereo: &mut [f32]) {
        out_stereo.fill(0.0);
        let events = self.mixer.lock().process_mix_block(out_stereo);
        if !events.is_empty() {
            self.dispatch_events(&events);
        }
    }

    /// Called by Android AudioPlaybackCapture / Shizuku capture loop when Android is Source.
    pub fn push_source_capture(&self, input_pcm: &[f32], sample_rate: u32, channels: u32) {
        if input_pcm.is_empty() || channels == 0 {
            return;
        }
        let ch = channels as usize;
        let frames = input_pcm.len() / ch;
        let mut cap = self.capture.lock();

        // Convert to stereo 48kHz (linear step if sample_rate != 48000)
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

        let tier = self.state.read().latency_tier;
        // All tiers strictly < 1200B UDP MTU (zero IP fragmentation) & 100% lossless PCM!
        let (codec, frame_samples) = match tier {
            LatencyTier::EsportsLowLatency => (CodecId::Pcm16, 240 * 2), // 5ms = 960B
            LatencyTier::Balanced => (CodecId::Pcm16, 240 * 2),          // 5ms = 960B lossless
            LatencyTier::HiFi => (CodecId::Pcm24, 192 * 2),              // 4ms = 1152B 24-bit studio
        };

        while cap.buf_48k.len() >= frame_samples {
            let rms = compute_rms_db(&cap.buf_48k[..frame_samples]);
            self.state.write().local_rms_db = rms;
            let active = if rms > -82.0 {
                cap.last_voice_at = Instant::now();
                true
            } else {
                cap.last_voice_at.elapsed() < Duration::from_millis(400)
            };
            if active {
                let mut enc = std::mem::take(&mut cap.encoded);
                if encode_audio(codec, &cap.buf_48k[..frame_samples], &mut enc).is_ok() {
                    let _ = self.transport.send_audio_frame(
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
                let _ = self.transport.send_audio_frame(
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
        self.pending_remote_pause.swap(false, Ordering::AcqRel)
    }

    pub fn snapshot(&self) -> MobileSnapshot {
        let lan_ip = detect_local_lan_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".into());
        let pin = self.transport.pairing_pin();
        let qr_uri = build_qr_pairing_uri(&lan_ip, self.transport.ctrl_port(), &pin, &self.identity);
        let peer = self.transport.active_peer_info();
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

        MobileSnapshot {
            local_device_id: self.identity.device_id,
            local_device_name: self.identity.device_name.clone(),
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

    pub fn handle_command_json(&self, json_str: &str) -> String {
        let cmd: BridgeCommand = match serde_json::from_str(json_str) {
            Ok(c) => c,
            Err(e) => return serde_json::json!({ "error": e.to_string() }).to_string(),
        };

        let result: Result<serde_json::Value, String> = match cmd {
            BridgeCommand::GetSnapshot => serde_json::to_value(self.snapshot()).map_err(|e| e.to_string()),
            BridgeCommand::GetTelemetry => {
                let mut bands = [0.0_f32; 10];
                self.spectrum.load(&mut bands);
                let peer = self.transport.active_peer_info();
                let active = self.mixer.lock().active_exclusive_device();
                let s = self.state.read();
                let t = MobileTelemetry {
                    local_rms_db: s.local_rms_db,
                    remote_rms_db: s.remote_rms_db,
                    active_exclusive_device: active,
                    spectrum: bands.to_vec(),
                    connected_peer_name: peer.as_ref().map(|p| p.peer_name.clone()),
                    transport_kind: peer.as_ref().map(|p| p.transport),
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
            BridgeCommand::SetPower { power } => {
                let mut d = self.mixer.lock().dsp_settings().clone();
                d.power = power;
                self.mixer.lock().apply_dsp_settings(&d);
                self.state_rev.fetch_add(1, Ordering::AcqRel);
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetRole { role } => {
                self.state.write().role = role;
                self.state_rev.fetch_add(1, Ordering::AcqRel);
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
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetMode { mode } => {
                let cfg = {
                    let mut s = self.state.write();
                    s.arbiter.mode = mode;
                    s.arbiter.clone()
                };
                self.mixer.lock().set_arbiter_config(cfg.clone());
                self.state_rev.fetch_add(1, Ordering::AcqRel);
                let _ = self.transport.send_control(&ControlMessage::ModeUpdate {
                    mode: cfg.mode,
                    arbitration: cfg.policy,
                    debounce_ms: cfg.debounce_ms,
                    release_ms: cfg.release_ms,
                    auto_pause_displaced: cfg.auto_pause_displaced,
                    ducking: cfg.ducking,
                });
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::SetArbiterConfig { config } => {
                self.state.write().arbiter = config.clone();
                self.mixer.lock().set_arbiter_config(config.clone());
                self.state_rev.fetch_add(1, Ordering::AcqRel);
                let _ = self.transport.send_control(&ControlMessage::ModeUpdate {
                    mode: config.mode,
                    arbitration: config.policy,
                    debounce_ms: config.debounce_ms,
                    release_ms: config.release_ms,
                    auto_pause_displaced: config.auto_pause_displaced,
                    ducking: config.ducking,
                });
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
            BridgeCommand::SetChannelVolume {
                is_local,
                gain,
                muted,
            } => {
                let clamped = gain.clamp(0.0, 1.5);
                let target_id = if is_local {
                    let mut s = self.state.write();
                    s.local_volume = clamped;
                    s.local_muted = muted;
                    Some(self.identity.device_id)
                } else {
                    let mut s = self.state.write();
                    s.remote_volume = clamped;
                    s.remote_muted = muted;
                    self.transport.active_peer_info().map(|p| p.peer_device_id)
                };
                if let Some(dev_id) = target_id {
                    self.mixer.lock().set_channel_volume(dev_id, clamped, muted);
                    let _ = self.transport.send_control(&ControlMessage::ChannelVolume {
                        device_id: dev_id,
                        gain: clamped,
                        muted,
                    });
                }
                self.state_rev.fetch_add(1, Ordering::AcqRel);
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
            BridgeCommand::SetLatencyTier { tier } => {
                self.state.write().latency_tier = tier;
                self.mixer.lock().set_latency_tier(tier);
                self.state_rev.fetch_add(1, Ordering::AcqRel);
                let _ = self
                    .transport
                    .send_control(&ControlMessage::LatencyTierUpdate { tier });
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
                        .connect_and_pair(a, &pubkey_hex, &pin, TransportKind::LanWifi)
                        .map_err(|e| e.to_string())
                        .and_then(|_| {
                            // Do NOT push local LatencyTierUpdate here — PC pushes authoritative
                            // full StateSync automatically via `on_connected`.
                            serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
                        }),
                    Err(e) => Err(e.to_string()),
                }
            }
            BridgeCommand::ConnectUsb {
                host_pubkey_hex,
                pin,
            } => {
                // Over `adb reverse`, PC's control & USB audio ports are reachable on 127.0.0.1!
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
                    .and_then(|_| self.transport.attach_usb_audio_stream(usb_audio_addr))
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
            BridgeCommand::Disconnect => {
                self.transport.disconnect();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
            BridgeCommand::RotatePin => {
                self.transport.rotate_pairing_pin();
                serde_json::to_value(self.snapshot()).map_err(|e| e.to_string())
            }
        };

        match result {
            Ok(val) => val.to_string(),
            Err(err) => serde_json::json!({ "error": err }).to_string(),
        }
    }
}

impl Drop for DualWaveEngineHandle {
    fn drop(&mut self) {
        if let Some(mut d) = self.discovery.lock().take() {
            d.stop();
        }
        self.transport.signal_stop();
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

/// Source audio push called from Android AudioPlaybackCapture / Shizuku capture thread.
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
    if (&*handle).poll_remote_pause() {
        1
    } else {
        0
    }
}

/// Executes a JSON command and returns a newly allocated UTF-8 JSON string (free via `dw_free_string`).
#[no_mangle]
pub unsafe extern "C" fn dw_command_json(
    handle: *mut DualWaveEngineHandle,
    cmd_json_utf8: *const c_char,
) -> *mut c_char {
    if handle.is_null() || cmd_json_utf8.is_null() {
        return std::ptr::null_mut();
    }
    let eng = &*handle;
    let cmd_str = CStr::from_ptr(cmd_json_utf8).to_str().unwrap_or("{}");
    let resp = eng.handle_command_json(cmd_str);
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
        let name = CString::new("iQOO-13-Test").unwrap();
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
            assert_eq!(snap.local_device_name, "iQOO-13-Test");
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
        use protocol::{ArbitrationPolicy, DuckingConfig};

        let tmp = std::env::temp_dir().join("dualwave_ffi_sync_test");
        let _ = fs::remove_dir_all(&tmp);
        let android =
            DualWaveEngineHandle::create("Android-Sync", tmp.to_string_lossy().as_ref())
                .expect("create android handle");

        // Configure conflicting offline state on Android (matches user screenshot):
        // Hub ("耳机连手机") + Exclusive ("模式一") + Balanced ("均衡无损")
        let _ = android.handle_command_json(r#"{"cmd":"set_role","role":"hub"}"#);
        let _ = android.handle_command_json(r#"{"cmd":"set_mode","mode":"exclusive"}"#);
        let _ = android.handle_command_json(r#"{"cmd":"set_latency_tier","tier":"balanced"}"#);

        // Start simulated PC host with HiFi + SimultaneousMix + Hub ("耳机连电脑") + ducking + custom volumes
        let pc_id = DeviceIdentity::generate("XYZ-PC");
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

        // 1. Android MUST NOT overwrite PC's HiFi tier on connect!
        assert!(
            pc_received.lock().is_empty(),
            "Android should not emit backwards control packets on PairLan, got {:?}",
            *pc_received.lock()
        );

        // 2. MobileTelemetry must expose bumped remote_sync_rev + updated role/mode/tier
        let tele: MobileTelemetry =
            serde_json::from_str(&android.handle_command_json(r#"{"cmd":"get_telemetry"}"#))
                .expect("telemetry json");
        assert!(tele.remote_sync_rev >= 1);
        assert_eq!(tele.role, DeviceRole::Source);
        assert_eq!(tele.mode, DualMode::SimultaneousMix);
        assert_eq!(tele.latency_tier, LatencyTier::HiFi);
        assert_eq!(tele.last_sync_kind.as_deref(), Some("initial"));

        // 3. Snapshot must match PC's full authoritative baseline (including swapped local/remote volumes)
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

        // 4. Live change from Android propagates cleanly to PC (Plan A bidirectional)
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
}
