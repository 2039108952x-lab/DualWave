//! Dual-mode audio arbitration state machine supporting N devices.
//!
//! Mode 1 (`Exclusive`): LastActiveWins (default, with notification beep debounce & optional
//! remote media pause), FirstHold (Sony/Bose style), or PrimaryPriority.
//! Mode 2 (`SimultaneousMix`): Independent volume/mute + smooth Auto-Ducking.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;

use protocol::{ArbitrationPolicy, DualMode, DuckingConfig};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArbiterConfig {
    pub mode: DualMode,
    pub policy: ArbitrationPolicy,
    /// Minimum RMS level (dBFS) considered active audio (default: -48 dBFS).
    pub noise_floor_db: f32,
    /// Duration (ms) a device must sustain sound before preempting (filters short beeps).
    pub debounce_ms: u32,
    /// Silence duration (ms) before active exclusive channel releases to Idle.
    pub release_ms: u32,
    /// Whether preempting another device emits `ArbiterEvent::PauseDisplaced`.
    pub auto_pause_displaced: bool,
    pub ducking: DuckingConfig,
}

impl Default for ArbiterConfig {
    fn default() -> Self {
        Self {
            mode: DualMode::Exclusive,
            policy: ArbitrationPolicy::LastActiveWins,
            noise_floor_db: -48.0,
            debounce_ms: 350,
            release_ms: 1800,
            auto_pause_displaced: true,
            ducking: DuckingConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityPhase {
    Silent,
    Warming { since_ms: u64 },
    Active { started_ms: u64 },
    Cooldown { silent_since_ms: u64 },
}

#[derive(Clone, Debug)]
struct DeviceTrack {
    phase: ActivityPhase,
    user_gain: f32,
    muted: bool,
    last_rms_db: f32,
    last_active_ms: u64,
}

impl Default for DeviceTrack {
    fn default() -> Self {
        Self {
            phase: ActivityPhase::Silent,
            user_gain: 1.0,
            muted: false,
            last_rms_db: -100.0,
            last_active_ms: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArbiterEvent {
    ActiveDeviceChanged {
        previous: Option<u32>,
        current: Option<u32>,
    },
    PauseDisplaced {
        device_id: u32,
    },
}

#[derive(Clone, Debug)]
pub struct ArbiterOutput {
    pub active_device_id: Option<u32>,
    pub target_gains: HashMap<u32, f32>,
    pub events: Vec<ArbiterEvent>,
}

pub struct DualModeArbiter {
    local_device_id: u32,
    config: ArbiterConfig,
    tracks: HashMap<u32, DeviceTrack>,
    active_exclusive: Option<u32>,
    duck_current: f32,
    duck_last_trigger_ms: Option<u64>,
    last_tick_ms: Option<u64>,
}

impl DualModeArbiter {
    pub fn new(config: ArbiterConfig) -> Self {
        Self::new_with_local(0, config)
    }

    pub fn new_with_local(local_device_id: u32, config: ArbiterConfig) -> Self {
        Self {
            local_device_id,
            config,
            tracks: HashMap::new(),
            active_exclusive: None,
            duck_current: 1.0,
            duck_last_trigger_ms: None,
            last_tick_ms: None,
        }
    }

    pub fn remove_track(&mut self, device_id: u32) {
        self.tracks.remove(&device_id);
        if self.active_exclusive == Some(device_id) {
            self.active_exclusive = None;
        }
    }

    pub fn config(&self) -> &ArbiterConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: ArbiterConfig) {
        self.config = config;
    }

    pub fn set_mode(&mut self, mode: DualMode) {
        self.config.mode = mode;
    }

    pub fn set_channel_volume(&mut self, device_id: u32, gain: f32, muted: bool) {
        let entry = self.tracks.entry(device_id).or_default();
        entry.user_gain = gain.clamp(0.0, 1.5);
        entry.muted = muted;
    }

    pub fn active_exclusive_device(&self) -> Option<u32> {
        self.active_exclusive
    }

    /// Manually forces exclusive focus onto `device_id`.
    pub fn force_active_device(&mut self, device_id: u32) -> Vec<ArbiterEvent> {
        self.tracks.entry(device_id).or_default();
        let prev = self.active_exclusive;
        if prev == Some(device_id) {
            return Vec::new();
        }
        self.active_exclusive = Some(device_id);
        let mut events = vec![ArbiterEvent::ActiveDeviceChanged {
            previous: prev,
            current: Some(device_id),
        }];
        if self.config.auto_pause_displaced {
            if let Some(old_id) = prev {
                events.push(ArbiterEvent::PauseDisplaced { device_id: old_id });
            }
        }
        events
    }

    /// Advances state machine by updating each device's instantaneous RMS level (dBFS) at `now_ms`.
    pub fn tick(&mut self, now_ms: u64, rms_by_device: &[(u32, f32)]) -> ArbiterOutput {
        let dt_ms = self
            .last_tick_ms
            .map(|prev| now_ms.saturating_sub(prev))
            .unwrap_or(10)
            .max(1);
        self.last_tick_ms = Some(now_ms);

        let debounce = self.config.debounce_ms as u64;
        let release = self.config.release_ms as u64;
        let floor = self.config.noise_floor_db;

        let mut newly_qualified: Vec<(u32, u64)> = Vec::new();

        for &(dev_id, rms_db) in rms_by_device {
            let track = self.tracks.entry(dev_id).or_default();
            track.last_rms_db = rms_db;
            let audible = rms_db >= floor && !track.muted;

            match track.phase {
                ActivityPhase::Silent => {
                    if audible {
                        if debounce == 0 {
                            track.phase = ActivityPhase::Active { started_ms: now_ms };
                            track.last_active_ms = now_ms;
                            newly_qualified.push((dev_id, now_ms));
                        } else {
                            track.phase = ActivityPhase::Warming { since_ms: now_ms };
                        }
                    }
                }
                ActivityPhase::Warming { since_ms } => {
                    if !audible {
                        track.phase = ActivityPhase::Silent;
                    } else if now_ms.saturating_sub(since_ms) >= debounce {
                        track.phase = ActivityPhase::Active { started_ms: now_ms };
                        track.last_active_ms = now_ms;
                        newly_qualified.push((dev_id, now_ms));
                    }
                }
                ActivityPhase::Active { started_ms } => {
                    if audible {
                        track.last_active_ms = now_ms;
                        let _ = started_ms;
                    } else if release == 0 {
                        track.phase = ActivityPhase::Silent;
                    } else {
                        track.phase = ActivityPhase::Cooldown {
                            silent_since_ms: now_ms,
                        };
                    }
                }
                ActivityPhase::Cooldown { silent_since_ms } => {
                    if audible {
                        track.phase = ActivityPhase::Active { started_ms: now_ms };
                        track.last_active_ms = now_ms;
                    } else if now_ms.saturating_sub(silent_since_ms) >= release {
                        track.phase = ActivityPhase::Silent;
                    }
                }
            }
        }

        let mut events = Vec::new();
        let mut target_gains = HashMap::with_capacity(self.tracks.len());

        match self.config.mode {
            DualMode::Exclusive => {
                // Release current active device if it reached Silent or muted
                if let Some(cur) = self.active_exclusive {
                    let is_alive = self
                        .tracks
                        .get(&cur)
                        .map(|t| {
                            !t.muted
                                && matches!(
                                    t.phase,
                                    ActivityPhase::Active { .. } | ActivityPhase::Cooldown { .. }
                                )
                        })
                        .unwrap_or(false);
                    if !is_alive {
                        let prev = self.active_exclusive.take();
                        events.push(ArbiterEvent::ActiveDeviceChanged {
                            previous: prev,
                            current: None,
                        });
                    }
                }

                let desired_next = self.pick_exclusive_winner(&newly_qualified);
                if desired_next != self.active_exclusive && desired_next.is_some() {
                    let prev = self.active_exclusive;
                    self.active_exclusive = desired_next;
                    events.push(ArbiterEvent::ActiveDeviceChanged {
                        previous: prev,
                        current: desired_next,
                    });
                    if self.config.auto_pause_displaced {
                        if let Some(old_id) = prev {
                            events.push(ArbiterEvent::PauseDisplaced { device_id: old_id });
                        }
                    }
                }

                for (&dev_id, track) in &self.tracks {
                    let g = if Some(dev_id) == self.active_exclusive && !track.muted {
                        track.user_gain
                    } else {
                        0.0
                    };
                    target_gains.insert(dev_id, g);
                }
            }
            DualMode::SimultaneousMix => {
                // Smooth Auto-Ducking in SimultaneousMix mode:
                // - `trigger_device_id == None`: any active remote source ducks the local Hub audio.
                // - `trigger_device_id == Some(id)`: that priority device ducks all other devices.
                let duck_cfg = self.config.ducking;
                let trigger_active = if duck_cfg.enabled {
                    if let Some(trig_id) = duck_cfg.trigger_device_id {
                        self.tracks
                            .get(&trig_id)
                            .map(|t| !t.muted && matches!(t.phase, ActivityPhase::Active { .. }))
                            .unwrap_or(false)
                    } else if self.local_device_id != 0 {
                        self.tracks.iter().any(|(&id, t)| {
                            id != self.local_device_id
                                && !t.muted
                                && matches!(t.phase, ActivityPhase::Active { .. })
                        })
                    } else {
                        false
                    }
                } else {
                    false
                };

                if trigger_active {
                    self.duck_last_trigger_ms = Some(now_ms);
                }
                let holding = self
                    .duck_last_trigger_ms
                    .map(|ts| now_ms.saturating_sub(ts) <= duck_cfg.hold_ms as u64)
                    .unwrap_or(false);

                let target_duck = if duck_cfg.enabled && (trigger_active || holding) {
                    duck_cfg.duck_gain.clamp(0.05, 1.0)
                } else {
                    1.0
                };

                let dt = dt_ms as f32;
                if target_duck < self.duck_current {
                    let step = dt / (duck_cfg.attack_ms.max(1) as f32);
                    self.duck_current = (self.duck_current - step).max(target_duck);
                } else if target_duck > self.duck_current {
                    let step = dt / (duck_cfg.release_ms.max(1) as f32);
                    self.duck_current = (self.duck_current + step).min(target_duck);
                }

                for (&dev_id, track) in &self.tracks {
                    let mut g = if track.muted { 0.0 } else { track.user_gain };
                    if duck_cfg.enabled {
                        if let Some(trig_id) = duck_cfg.trigger_device_id {
                            if dev_id != trig_id {
                                g *= self.duck_current;
                            }
                        } else if self.local_device_id != 0 && dev_id == self.local_device_id {
                            g *= self.duck_current;
                        }
                    }
                    target_gains.insert(dev_id, g);
                }
            }
        }

        ArbiterOutput {
            active_device_id: self.active_exclusive,
            target_gains,
            events,
        }
    }

    fn pick_exclusive_winner(&self, newly_qualified: &[(u32, u64)]) -> Option<u32> {
        let is_active = |id: u32| -> bool {
            self.tracks
                .get(&id)
                .map(|t| !t.muted && matches!(t.phase, ActivityPhase::Active { .. }))
                .unwrap_or(false)
        };

        match self.config.policy {
            ArbitrationPolicy::LastActiveWins => {
                // Newly qualified device preempts immediately
                if let Some(&(dev_id, _)) = newly_qualified
                    .iter()
                    .filter(|&&(id, _)| Some(id) != self.active_exclusive)
                    .last()
                {
                    return Some(dev_id);
                }
                if self.active_exclusive.is_some() {
                    return self.active_exclusive;
                }
                // Pick most recently active available track
                self.tracks
                    .iter()
                    .filter(|(_, t)| !t.muted && matches!(t.phase, ActivityPhase::Active { .. }))
                    .max_by_key(|(_, t)| t.last_active_ms)
                    .map(|(&id, _)| id)
            }
            ArbitrationPolicy::FirstHold => {
                if self.active_exclusive.is_some() {
                    return self.active_exclusive;
                }
                self.tracks
                    .iter()
                    .filter(|(_, t)| !t.muted && matches!(t.phase, ActivityPhase::Active { .. }))
                    .min_by_key(|(_, t)| match t.phase {
                        ActivityPhase::Active { started_ms } => started_ms,
                        _ => u64::MAX,
                    })
                    .map(|(&id, _)| id)
            }
            ArbitrationPolicy::PrimaryPriority(primary_id) => {
                if is_active(primary_id) {
                    return Some(primary_id);
                }
                if let Some(cur) = self.active_exclusive {
                    if cur != primary_id {
                        return Some(cur);
                    }
                }
                self.tracks
                    .iter()
                    .filter(|(&id, t)| {
                        id != primary_id
                            && !t.muted
                            && matches!(t.phase, ActivityPhase::Active { .. })
                    })
                    .max_by_key(|(_, t)| t.last_active_ms)
                    .map(|(&id, _)| id)
            }
        }
    }
}
