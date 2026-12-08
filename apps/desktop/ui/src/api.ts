import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppPreferences,
  AppSnapshot,
  ArbiterConfig,
  CloseAction,
  DeviceRole,
  DspSettings,
  DualMode,
  LatencyTier,
  TelemetryTick,
} from "./types";

const isTauri = () =>
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

const DEFAULT_10_FREQS = [
  62.5, 115.734, 214.311, 396.85, 734.867, 1360.79, 2519.84, 4666.12, 8640.48, 16000,
];

let mockState: AppSnapshot = {
  local_device_id: 1001,
  local_device_name: "XYZ-PC",
  local_lan_ip: "192.168.10.105",
  ctrl_port: 47881,
  pairing_pin: "482915",
  qr_uri: "dualwave://pair?ip=192.168.10.105&port=47881&pin=482915&pk=mock&name=XYZ-PC",
  audio_status: {
    running: true,
    role: "hub",
    track: "driverless_fallback",
    virtual_locked: false,
    virtual_device: null,
    target_real_device: {
      id: "realtek-1",
      friendly_name: "扬声器 (Realtek(R) Audio)",
      is_default: true,
      virtual_kind: null,
    },
    fxsound_conflict: true,
    local_rms_db: -24.5,
    remote_rms_db: -100,
    active_exclusive_device: 1001,
    latency_tier: "balanced",
    last_error: null,
  },
  devices: [
    {
      id: "realtek-1",
      friendly_name: "扬声器 (Realtek(R) Audio)",
      is_default: true,
      virtual_kind: null,
    },
    {
      id: "nvidia-1",
      friendly_name: "XG27UCGR (NVIDIA High Definition Audio)",
      is_default: false,
      virtual_kind: null,
    },
  ],
  dsp: {
    power: true,
    true_bypass_when_off: true,
    eq_enabled: true,
    num_bands: "Bands10",
    band_freqs_hz: [...DEFAULT_10_FREQS],
    band_gains_db: [0, 0, 1, 2, 0, -1, 0, -1, -2, 0],
    filter_q: 1.0,
    master_gain_db: 0,
    balance_db: 0,
    normalization_db: 0,
    volume_leveling: 0,
    clarity: 3.9,
    ambience: 0,
    surround: 1.6,
    dynamic_boost: 4.7,
    bass_boost: 4.7,
  },
  arbiter: {
    mode: "exclusive",
    policy: "last_active_wins",
    noise_floor_db: -48,
    debounce_ms: 350,
    release_ms: 1800,
    auto_pause_displaced: true,
    ducking: {
      enabled: false,
      trigger_device_id: null,
      duck_gain: 0.3,
      attack_ms: 60,
      hold_ms: 1000,
      release_ms: 450,
    },
  },
  selected_preset: "General",
  presets: ["Default", "General", "Music", "Gaming", "Movies", "Voice", "Bass Boost"],
  headphone_bindings: {},
  active_peer: null,
  discovered_peers: [],
  usb_devices: [],
  pc_volume: 1.0,
  pc_muted: false,
  remote_volume: 1.0,
  remote_muted: false,
  spectrum: [0.3, 0.45, 0.52, 0.4, 0.35, 0.48, 0.32, 0.25, 0.18, 0.1],
  prefer_virtual: true,
  preferred_virtual_device_id: null,
  preferences: {
    autostart_enabled: false,
    start_minimized: true,
    close_action: "minimize_to_tray",
    remember_close_choice: false,
    color_scheme: "system",
    ui_style: "acoustic_studio",
    default_lite_view: false,
    dismissed_multipoint_notice: false,
    auto_virtual_driver_declined: false,
    extensions: {},
  },
};

export const api = {
  isDesktop: isTauri,

  async getSnapshot(): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("get_snapshot");
  },

  async getTelemetry(): Promise<TelemetryTick> {
    if (!isTauri()) {
      const t = Date.now() / 350;
      const spec = mockState.spectrum.map((_, i) =>
        mockState.dsp.power ? Math.max(0.05, Math.min(0.95, 0.32 + 0.28 * Math.sin(t + i * 0.65))) : 0.02
      );
      return {
        local_rms_db: mockState.dsp.power ? -22 + Math.sin(t) * 6 : -100,
        remote_rms_db: -100,
        active_exclusive_device: mockState.audio_status.active_exclusive_device,
        spectrum: spec,
        active_peer: mockState.active_peer,
        fxsound_conflict: mockState.audio_status.fxsound_conflict,
        track: mockState.audio_status.track,
        virtual_locked: mockState.audio_status.virtual_locked,
        virtual_device_name: mockState.audio_status.virtual_device?.friendly_name ?? null,
        mode: mockState.arbiter.mode,
        role: mockState.audio_status.role,
        dsp_power: mockState.dsp.power,
        latency_tier: mockState.audio_status.latency_tier,
        state_rev: 1,
        remote_sync_rev: 0,
        last_sync_kind: null,
        last_sync_note: null,
      };
    }
    return invoke<TelemetryTick>("get_telemetry");
  },

  async setPower(power: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.dsp.power = power;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_power", { power });
  },

  async setRole(role: DeviceRole): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.audio_status.role = role;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_role", { role });
  },

  async setMode(mode: DualMode): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.arbiter.mode = mode;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_mode", { mode });
  },

  async setArbiterConfig(config: ArbiterConfig): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.arbiter = config;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_arbiter_config", { config });
  },

  async setArbiterConfigLive(config: ArbiterConfig): Promise<void> {
    if (!isTauri()) {
      mockState.arbiter = config;
      return;
    }
    await invoke<void>("set_arbiter_config_live", { config });
  },

  async setChannelVolume(
    isLocal: boolean,
    gain: number,
    muted: boolean
  ): Promise<AppSnapshot> {
    if (!isTauri()) {
      if (isLocal) {
        mockState.pc_volume = gain;
        mockState.pc_muted = muted;
      } else {
        mockState.remote_volume = gain;
        mockState.remote_muted = muted;
      }
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_channel_volume", { isLocal, gain, muted });
  },

  async setChannelVolumeLive(isLocal: boolean, gain: number, muted: boolean): Promise<void> {
    if (!isTauri()) {
      if (isLocal) {
        mockState.pc_volume = gain;
        mockState.pc_muted = muted;
      } else {
        mockState.remote_volume = gain;
        mockState.remote_muted = muted;
      }
      return;
    }
    await invoke<void>("set_channel_volume_live", { isLocal, gain, muted });
  },

  async forceActiveDevice(isLocal: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.audio_status.active_exclusive_device = isLocal
        ? mockState.local_device_id
        : mockState.active_peer?.peer_device_id ?? null;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("force_active_device", { isLocal });
  },

  async setDspSettings(settings: DspSettings): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.dsp = settings;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_dsp_settings", { settings });
  },

  async setDspSettingsLive(settings: DspSettings): Promise<void> {
    if (!isTauri()) {
      mockState.dsp = settings;
      return;
    }
    await invoke<void>("set_dsp_settings_live", { settings });
  },

  async selectPreset(name: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.selected_preset = name;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("select_preset", { name });
  },

  async saveCustomPreset(name: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      if (!mockState.presets.includes(name)) mockState.presets.push(name);
      mockState.selected_preset = name;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("save_custom_preset", { name });
  },

  async importInstalledFxSoundPresets(): Promise<{ count: number; snapshot: AppSnapshot }> {
    if (!isTauri()) {
      return { count: 0, snapshot: structuredClone(mockState) };
    }
    return invoke<{ count: number; snapshot: AppSnapshot }>("import_installed_fxsound_presets");
  },

  async bindPresetToCurrentHeadphone(presetName: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      const id = mockState.audio_status.target_real_device?.id;
      if (id) mockState.headphone_bindings[id] = presetName;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("bind_preset_to_current_headphone", { presetName });
  },

  async setTargetRealDevice(deviceId: string): Promise<AppSnapshot> {
    if (!isTauri()) {
      const found = mockState.devices.find((d) => d.id === deviceId) ?? null;
      mockState.audio_status.target_real_device = found;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_target_real_device", { deviceId });
  },

  async setPreferVirtual(prefer: boolean): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.prefer_virtual = prefer;
      mockState.audio_status.virtual_locked = prefer;
      mockState.audio_status.track = prefer ? "virtual_full" : "driverless_fallback";
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_prefer_virtual", { prefer });
  },

  async setPreferredVirtualDevice(deviceId: string | null): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.preferred_virtual_device_id = deviceId;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_preferred_virtual_device", { deviceId });
  },

  async rescanAudioDevices(): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("rescan_audio_devices");
  },

  async installVirtualSpeaker(): Promise<{ message: string; snapshot: AppSnapshot }> {
    if (!isTauri()) {
      return {
        message: "预览模式：真实环境已内置 WHQL 签名虚拟扬声器并自动新增锁定",
        snapshot: structuredClone(mockState),
      };
    }
    return invoke<{ message: string; snapshot: AppSnapshot }>("install_virtual_speaker");
  },

  async uninstallVirtualSpeaker(): Promise<{ message: string; snapshot: AppSnapshot }> {
    if (!isTauri()) {
      return {
        message: "预览模式：已卸载虚拟扬声器",
        snapshot: structuredClone(mockState),
      };
    }
    return invoke<{ message: string; snapshot: AppSnapshot }>("uninstall_virtual_speaker");
  },

  async setLatencyTier(tier: LatencyTier): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.audio_status.latency_tier = tier;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("set_latency_tier", { tier });
  },

  async pairWithPeer(
    ip: string,
    port: number,
    pubkeyHex: string,
    pin: string
  ): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("pair_with_peer", { ip, port, pubkeyHex, pin });
  },

  async connectUsbTunnel(serial: string): Promise<AppSnapshot> {
    if (!isTauri()) return structuredClone(mockState);
    return invoke<AppSnapshot>("connect_usb_tunnel", { serial });
  },

  async disconnectPeer(): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.active_peer = null;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("disconnect_peer");
  },

  async rotatePairingPin(): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.pairing_pin = String(Math.floor(100000 + Math.random() * 900000));
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("rotate_pairing_pin");
  },

  async setViewMode(lite: boolean): Promise<void> {
    if (!isTauri()) return;
    await invoke("set_view_mode", { lite });
  },

  async updatePreferences(preferences: AppPreferences): Promise<AppSnapshot> {
    if (!isTauri()) {
      mockState.preferences = preferences;
      return structuredClone(mockState);
    }
    return invoke<AppSnapshot>("update_preferences", { preferences });
  },

  async confirmCloseAction(action: CloseAction, remember: boolean): Promise<void> {
    if (!isTauri()) {
      mockState.preferences.close_action = action;
      mockState.preferences.remember_close_choice = remember;
      return;
    }
    await invoke("confirm_close_action", { action, remember });
  },

  async onCloseRequested(handler: () => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    return listen("dualwave://close-requested", () => handler());
  },

  async onDriverNotice(handler: (message: string) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    return listen<string>("dualwave://driver-notice", (ev) => handler(String(ev.payload ?? "")));
  },
};
