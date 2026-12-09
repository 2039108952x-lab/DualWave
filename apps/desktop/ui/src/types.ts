export type DevicePlatform =
  | "windows"
  | "android"
  | "android_tablet"
  | "harmony_os"
  | "mac_os"
  | "linux"
  | "ios";

export type DeviceRole = "hub" | "source";
export type DualMode = "exclusive" | "simultaneous_mix";
export type LatencyTier = "esports_low_latency" | "balanced" | "hi_fi";
export type TransportKind = "lan_wifi" | "usb_wired";
export type WinEngineTrack = "virtual_full" | "driverless_fallback";
export type EqBandCount = "Bands5" | "Bands10" | "Bands15" | "Bands20" | "Bands31";
export type CloseAction = "minimize_to_tray" | "exit_app";
export type ColorSchemePref = "system" | "dark" | "light";
export type UiStylePref = "acoustic_studio" | "minimal_glass" | "cyber_console";

export interface AppPreferences {
  autostart_enabled: boolean;
  start_minimized: boolean;
  close_action: CloseAction;
  remember_close_choice: boolean;
  color_scheme: ColorSchemePref;
  ui_style: UiStylePref;
  default_lite_view: boolean;
  dismissed_multipoint_notice: boolean;
  auto_virtual_driver_declined: boolean;
  extensions: Record<string, unknown>;
}

export type ArbitrationPolicy =
  | "last_active_wins"
  | "first_hold"
  | { primary_priority: number };

export interface DuckingConfig {
  enabled: boolean;
  trigger_device_id: number | null;
  duck_gain: number;
  attack_ms: number;
  hold_ms: number;
  release_ms: number;
}

export interface ArbiterConfig {
  mode: DualMode;
  policy: ArbitrationPolicy;
  noise_floor_db: number;
  debounce_ms: number;
  release_ms: number;
  auto_pause_displaced: boolean;
  ducking: DuckingConfig;
}

export interface DspSettings {
  power: boolean;
  true_bypass_when_off: boolean;
  eq_enabled: boolean;
  num_bands: EqBandCount;
  band_freqs_hz: number[];
  band_gains_db: number[];
  filter_q: number;
  master_gain_db: number;
  balance_db: number;
  normalization_db: number;
  volume_leveling: number;
  clarity: number;
  ambience: number;
  surround: number;
  dynamic_boost: number;
  bass_boost: number;
}

export interface AudioDeviceInfo {
  id: string;
  friendly_name: string;
  is_default: boolean;
  virtual_kind: "dual_wave_virtual" | "fx_sound_virtual" | "vb_cable" | null;
}

export interface WinAudioStatus {
  running: boolean;
  role: DeviceRole;
  track: WinEngineTrack;
  virtual_locked: boolean;
  virtual_device: AudioDeviceInfo | null;
  target_real_device: AudioDeviceInfo | null;
  fxsound_conflict: boolean;
  local_rms_db: number;
  remote_rms_db: number;
  active_exclusive_device: number | null;
  latency_tier: LatencyTier;
  last_error: string | null;
}

export interface PeerLinkSummary {
  peer_device_id: number;
  peer_name: string;
  platform: DevicePlatform;
  transport: TransportKind;
  ctrl_addr: string;
  lan_ip: string;
  peer_ctrl_port: number;
}

export interface RoomMemberState {
  device_id: number;
  device_name: string;
  platform: DevicePlatform;
  role: DeviceRole;
  transport: TransportKind;
  lan_ip: string;
  ctrl_port: number;
  pubkey_hex: string;
  volume: number;
  muted: boolean;
  online: boolean;
}

export interface DiscoveredPeerSummary {
  device_id: number;
  device_name: string;
  platform: string;
  ip: string;
  ctrl_port: number;
  pubkey_hex: string;
  role: DeviceRole;
}

export interface UsbDeviceSummary {
  serial: string;
  state: string;
  model: string | null;
}

export interface AppSnapshot {
  local_device_id: number;
  local_device_name: string;
  local_platform: DevicePlatform;
  local_lan_ip: string;
  ctrl_port: number;
  pairing_pin: string;
  qr_uri: string;
  audio_status: WinAudioStatus;
  devices: AudioDeviceInfo[];
  dsp: DspSettings;
  arbiter: ArbiterConfig;
  selected_preset: string;
  presets: string[];
  headphone_bindings: Record<string, string>;
  active_peer: PeerLinkSummary | null;
  active_peers: PeerLinkSummary[];
  hub_device_id: number;
  room_members: RoomMemberState[];
  connected_count: number;
  max_room_members: number;
  hub_offline: boolean;
  hub_reconnect_sec: number;
  discovered_peers: DiscoveredPeerSummary[];
  usb_devices: UsbDeviceSummary[];
  pc_volume: number;
  pc_muted: boolean;
  remote_volume: number;
  remote_muted: boolean;
  spectrum: number[];
  prefer_virtual: boolean;
  preferred_virtual_device_id: string | null;
  preferences: AppPreferences;
}

export interface TelemetryTick {
  local_rms_db: number;
  remote_rms_db: number;
  member_rms_db: Record<string, number>;
  active_exclusive_device: number | null;
  spectrum: number[];
  active_peer: PeerLinkSummary | null;
  hub_device_id: number;
  connected_count: number;
  hub_offline: boolean;
  hub_reconnect_sec: number;
  fxsound_conflict: boolean;
  track: WinEngineTrack;
  virtual_locked: boolean;
  virtual_device_name: string | null;
  mode: DualMode;
  role: DeviceRole;
  dsp_power: boolean;
  latency_tier: LatencyTier;
  state_rev: number;
  remote_sync_rev: number;
  last_sync_kind: string | null;
  last_sync_note: string | null;
}
