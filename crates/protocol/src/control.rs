//! Control-plane JSON messages for pairing, role negotiation, dual-mode settings, and media control.
//! Licensed under AGPL-3.0-or-later.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicePlatform {
    Windows,
    Android,
    AndroidTablet,
    HarmonyOs,
    MacOs,
    Linux,
    Ios,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRole {
    /// Connected to headphone: receives remote audio, mixes/switches with local, applies DSP.
    Hub,
    /// Captures local audio, encodes, and streams to Hub.
    Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DualMode {
    /// Mode 1: Only one active device outputs audio at a time.
    Exclusive,
    /// Mode 2: Both/all connected devices mix simultaneously.
    SimultaneousMix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArbitrationPolicy {
    /// Default: newly active device preempts after debounce_ms.
    LastActiveWins,
    /// Sony/Bose-style: current active device holds until silent for release_ms.
    FirstHold,
    /// Specified device_id always takes priority whenever active.
    PrimaryPriority(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DuckingConfig {
    pub enabled: bool,
    /// Device whose activity triggers ducking on other devices (None = remote ducks local).
    pub trigger_device_id: Option<u32>,
    /// Attenuated gain multiplier (e.g. 0.30 = 30% volume).
    pub duck_gain: f32,
    pub attack_ms: u32,
    pub hold_ms: u32,
    pub release_ms: u32,
}

impl Default for DuckingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger_device_id: None,
            duck_gain: 0.30,
            attack_ms: 60,
            hold_ms: 1000,
            release_ms: 450,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatencyTier {
    /// 5ms lossless 16-bit PCM (960B payload, MTU-safe, tight jitter 10-25ms).
    EsportsLowLatency,
    /// 5ms lossless 16-bit PCM (960B payload, MTU-safe, Wi-Fi resilient jitter 20-50ms).
    Balanced,
    /// 4ms studio lossless 24-bit PCM (1152B payload, MTU-safe, 144dB dynamic range).
    HiFi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportKind {
    LanWifi,
    UsbWired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Pause,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub device_id: u32,
    pub device_name: String,
    pub platform: DevicePlatform,
    pub ctrl_port: u16,
    pub audio_port: u16,
    pub pubkey_hex: String,
    pub role: DeviceRole,
    pub protocol_version: u8,
}

/// Full room participant metadata synchronized across all members in a v2 star room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomMemberState {
    pub device_id: u32,
    pub device_name: String,
    pub platform: DevicePlatform,
    pub role: DeviceRole,
    pub transport: TransportKind,
    #[serde(default)]
    pub lan_ip: String,
    #[serde(default)]
    pub ctrl_port: u16,
    #[serde(default)]
    pub pubkey_hex: String,
    #[serde(default = "default_unit_gain")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_true")]
    pub online: bool,
}

/// Returned in `PairResponse` when a newcomer connects to a non-Hub room member so it can
/// transparently reconnect straight to the active Hub without rescanning a different QR code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RedirectTarget {
    pub hub_device_id: u32,
    pub hub_name: String,
    pub hub_ip: String,
    pub hub_ctrl_port: u16,
    pub hub_pubkey_hex: String,
    pub handoff_pin: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlMessage {
    Hello {
        device_id: u32,
        device_name: String,
        platform: DevicePlatform,
        protocol_version: u8,
        pubkey_hex: String,
        audio_port: u16,
    },
    PairRequest {
        device_id: u32,
        device_name: String,
        platform: DevicePlatform,
        ephemeral_x25519_hex: String,
        identity_ed25519_hex: String,
        pin_proof_hex: String,
        audio_port: u16,
        #[serde(default)]
        protocol_version: u8,
        #[serde(default)]
        lan_ip: String,
        #[serde(default)]
        ctrl_port: u16,
    },
    PairResponse {
        accepted: bool,
        device_id: u32,
        device_name: String,
        ephemeral_x25519_hex: String,
        identity_ed25519_hex: String,
        session_salt_hex: String,
        audio_port: u16,
        reason: Option<String>,
        #[serde(default)]
        protocol_version: u8,
        #[serde(default)]
        platform: Option<DevicePlatform>,
        #[serde(default)]
        lan_ip: String,
        #[serde(default)]
        ctrl_port: u16,
        #[serde(default)]
        redirect: Option<RedirectTarget>,
    },
    AuthResume {
        device_id: u32,
        ephemeral_x25519_hex: String,
        timestamp_ms: u64,
        signature_hex: String,
        audio_port: u16,
        #[serde(default)]
        protocol_version: u8,
        #[serde(default)]
        device_name: String,
        #[serde(default)]
        platform: Option<DevicePlatform>,
        #[serde(default)]
        lan_ip: String,
        #[serde(default)]
        ctrl_port: u16,
    },
    RoleNegotiate {
        proposed_hub_id: u32,
        headphone_connected: bool,
        headphone_name: Option<String>,
        force: bool,
    },
    ModeUpdate {
        mode: DualMode,
        arbitration: ArbitrationPolicy,
        debounce_ms: u32,
        release_ms: u32,
        auto_pause_displaced: bool,
        ducking: DuckingConfig,
    },
    RemoteMediaControl {
        target_device_id: u32,
        action: MediaAction,
    },
    LatencyTierUpdate {
        tier: LatencyTier,
    },
    ChannelVolume {
        device_id: u32,
        gain: f32,
        muted: bool,
    },
    /// Full authoritative state snapshot pushed by PC upon connection / reconnect so both ends
    /// immediately converge on role, dual-mode, arbitration, latency tier, and channel volumes.
    StateSync {
        revision: u64,
        hub_device_id: u32,
        mode: DualMode,
        arbitration: ArbitrationPolicy,
        debounce_ms: u32,
        release_ms: u32,
        auto_pause_displaced: bool,
        ducking: DuckingConfig,
        latency_tier: LatencyTier,
        #[serde(default = "default_unit_gain")]
        pc_volume: f32,
        #[serde(default)]
        pc_muted: bool,
        #[serde(default = "default_unit_gain")]
        remote_volume: f32,
        #[serde(default)]
        remote_muted: bool,
    },
    /// Authoritative full room state snapshot broadcast by the active Hub in DualWave v2.
    RoomStateSync {
        revision: u64,
        hub_device_id: u32,
        mode: DualMode,
        arbitration: ArbitrationPolicy,
        debounce_ms: u32,
        release_ms: u32,
        auto_pause_displaced: bool,
        ducking: DuckingConfig,
        latency_tier: LatencyTier,
        members: Vec<RoomMemberState>,
        /// Live room join PIN of the active Hub so any Source can issue `PairRedirect`.
        #[serde(default)]
        hub_handoff_pin: String,
    },
    /// Issued by the current Hub when transferring headset Hub duty to `new_hub_id`.
    /// All remaining Sources automatically reconnect to `new_hub_ip:new_hub_ctrl_port` using
    /// `handoff_pin` without re-scanning QR codes.
    HubHandoff {
        revision: u64,
        new_hub_id: u32,
        new_hub_name: String,
        new_hub_ip: String,
        new_hub_ctrl_port: u16,
        new_hub_pubkey_hex: String,
        handoff_pin: String,
        members: Vec<RoomMemberState>,
    },
    /// Broadcast / sent to Hub when a member updates its custom display name.
    MemberRename {
        device_id: u32,
        device_name: String,
    },
    /// Sent cleanly when a member voluntarily leaves the room.
    MemberLeave {
        device_id: u32,
    },
    Telemetry {
        device_id: u32,
        active_source_id: Option<u32>,
        rtt_ms: f32,
        packet_loss_pct: f32,
        transport: TransportKind,
    },
    Ping {
        ts_us: u64,
    },
    Pong {
        ts_us: u64,
    },
}

fn default_unit_gain() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

/// Encodes a control message with a 4-byte big-endian length prefix for TCP framing.
pub fn encode_control_frame(msg: &ControlMessage) -> Result<Vec<u8>, serde_json::Error> {
    let body = serde_json::to_vec(msg)?;
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decodes a JSON control message payload (without the 4-byte length prefix).
pub fn decode_control_body(body: &[u8]) -> Result<ControlMessage, serde_json::Error> {
    serde_json::from_slice(body)
}
