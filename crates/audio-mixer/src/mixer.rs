//! Multi-source stereo float32 mixer with continuous sample-level FIFO,
//! 20ms click-free gain ramping, and master FxSound DSP stage.
//! Licensed under AGPL-3.0-or-later.

use std::collections::{HashMap, VecDeque};

use dsp_engine::{AudioDspEngine, DspSettings, FxDspPipeline, SpectrumSnapshot};
use protocol::{CodecId, DualMode, LatencyTier};

use crate::arbiter::{ArbiterConfig, ArbiterEvent, DualModeArbiter};
use crate::codec::{compute_rms_db, decode_audio};
use crate::jitter::{AdaptiveJitterBuffer, JitterStats};

struct RemoteChannel {
    jitter: AdaptiveJitterBuffer,
    /// Sample-accurate stereo FIFO decoupling network packet sizes (4ms/5ms/10ms)
    /// from arbitrary hardware render block sizes (WASAPI 441/480/512/960 or Oboe 96/192/256).
    sample_fifo: VecDeque<f32>,
    current_gain: f32,
    last_rms_db: f32,
    decode_scratch: Vec<f32>,
    pop_scratch: Vec<f32>,
}

pub struct AudioMixer {
    sample_rate: u32,
    local_device_id: u32,
    local_gain_current: f32,
    local_last_rms_db: f32,
    latency_tier: LatencyTier,
    arbiter: DualModeArbiter,
    remotes: HashMap<u32, RemoteChannel>,
    dsp: FxDspPipeline,
    now_ms: u64,
    rms_scratch: Vec<(u32, f32)>,
}

#[inline]
fn tier_jitter_bounds(tier: LatencyTier) -> (usize, usize) {
    match tier {
        // 5ms PCM16 packets: 2..5 = 10-25ms
        LatencyTier::EsportsLowLatency => (2, 5),
        // 5ms PCM16 packets: 4..10 = 20-50ms (rock-solid on Wi-Fi)
        LatencyTier::Balanced => (4, 10),
        // 4ms PCM24 packets: 5..12 = 20-48ms (studio lossless)
        LatencyTier::HiFi => (5, 12),
    }
}

/// Transparent soft limiter active ONLY above 0.96 linear (-0.35 dBFS).
/// 100% bit-exact untouched for all signals <= 0.96; prevents harsh digital clipping
/// when Mode 2 sums two full-scale streams with DSP power disabled.
#[inline]
fn soft_ceiling(x: f32) -> f32 {
    const KNEE: f32 = 0.96;
    const HEADROOM: f32 = 0.039;
    let ax = x.abs();
    if ax <= KNEE {
        x
    } else {
        x.signum() * (KNEE + HEADROOM * ((ax - KNEE) / HEADROOM).tanh())
    }
}

impl AudioMixer {
    pub fn new(sample_rate: u32, local_device_id: u32, config: ArbiterConfig) -> Self {
        Self {
            sample_rate: sample_rate.max(8000),
            local_device_id,
            local_gain_current: 1.0,
            local_last_rms_db: -100.0,
            latency_tier: LatencyTier::Balanced,
            arbiter: DualModeArbiter::new_with_local(local_device_id, config),
            remotes: HashMap::new(),
            dsp: FxDspPipeline::new(sample_rate, 2),
            now_ms: 0,
            rms_scratch: Vec::with_capacity(8),
        }
    }

    pub fn spectrum_snapshot(&self) -> SpectrumSnapshot {
        self.dsp.spectrum_snapshot()
    }

    pub fn dsp_settings(&self) -> &DspSettings {
        self.dsp.settings()
    }

    pub fn apply_dsp_settings(&mut self, settings: &DspSettings) {
        self.dsp.apply_params(settings);
    }

    pub fn set_arbiter_config(&mut self, config: ArbiterConfig) {
        self.arbiter.set_config(config);
    }

    pub fn set_mode(&mut self, mode: DualMode) {
        self.arbiter.set_mode(mode);
    }

    pub fn set_latency_tier(&mut self, tier: LatencyTier) {
        self.latency_tier = tier;
        let (min_d, max_d) = tier_jitter_bounds(tier);
        for ch in self.remotes.values_mut() {
            ch.jitter.set_depth_bounds(min_d, max_d);
        }
    }

    pub fn set_channel_volume(&mut self, device_id: u32, gain: f32, muted: bool) {
        self.arbiter.set_channel_volume(device_id, gain, muted);
    }

    pub fn force_active_device(&mut self, device_id: u32) -> Vec<ArbiterEvent> {
        self.arbiter.force_active_device(device_id)
    }

    pub fn active_exclusive_device(&self) -> Option<u32> {
        self.arbiter.active_exclusive_device()
    }

    pub fn local_rms_db(&self) -> f32 {
        self.local_last_rms_db
    }

    pub fn remove_remote(&mut self, device_id: u32) {
        self.remotes.remove(&device_id);
        self.arbiter.remove_track(device_id);
    }

    pub fn all_rms_db(&self) -> HashMap<u32, f32> {
        let mut out = HashMap::with_capacity(self.remotes.len() + 1);
        out.insert(self.local_device_id, self.local_last_rms_db);
        for (&id, ch) in &self.remotes {
            out.insert(id, ch.last_rms_db);
        }
        out
    }

    pub fn remote_rms_db(&self, device_id: u32) -> Option<f32> {
        self.remotes.get(&device_id).map(|r| r.last_rms_db)
    }

    pub fn remote_jitter_stats(&self, device_id: u32) -> Option<JitterStats> {
        self.remotes.get(&device_id).map(|r| r.jitter.stats())
    }

    /// Ingests an authenticated remote audio packet (or silent RMS heartbeat).
    pub fn ingest_remote_packet(
        &mut self,
        device_id: u32,
        seq: u32,
        codec: CodecId,
        rms_db: f32,
        is_silent_heartbeat: bool,
        payload: &[u8],
    ) {
        let default_samples = ((self.sample_rate as usize) / 200) * 2; // 5ms stereo default
        let (min_d, max_d) = tier_jitter_bounds(self.latency_tier);
        let ch = self.remotes.entry(device_id).or_insert_with(|| RemoteChannel {
            jitter: AdaptiveJitterBuffer::new(min_d, max_d, default_samples),
            sample_fifo: VecDeque::with_capacity(default_samples * 8),
            current_gain: 0.0,
            last_rms_db: -100.0,
            decode_scratch: Vec::with_capacity(default_samples * 2),
            pop_scratch: Vec::with_capacity(default_samples * 2),
        });
        ch.last_rms_db = rms_db;

        if is_silent_heartbeat {
            ch.jitter.mark_silence();
        } else if !payload.is_empty() {
            if decode_audio(codec, payload, &mut ch.decode_scratch).is_ok() {
                ch.jitter.push(seq, ch.decode_scratch.clone());
            }
        }
    }

    /// Mixes `local_stereo_io` in place with all active remote devices, applies 20ms click-free
    /// gain ramps, then runs the master FxSound DSP pipeline.
    ///
    /// Works seamlessly with ANY `local_stereo_io` block length regardless of network packet size!
    pub fn process_mix_block(&mut self, local_stereo_io: &mut [f32]) -> Vec<ArbiterEvent> {
        let frames = local_stereo_io.len() / 2;
        if frames == 0 {
            return Vec::new();
        }
        let block_ms = ((frames as u64) * 1000 / (self.sample_rate as u64)).max(1);
        self.now_ms += block_ms;

        let local_rms = compute_rms_db(local_stereo_io);
        self.local_last_rms_db = local_rms;

        self.rms_scratch.clear();
        self.rms_scratch.push((self.local_device_id, local_rms));
        for (&dev_id, ch) in &self.remotes {
            self.rms_scratch.push((dev_id, ch.last_rms_db));
        }

        let decision = self.arbiter.tick(self.now_ms, &self.rms_scratch);

        // Ramp speed: full 0->1 transition over 20ms (~960 frames @ 48kHz)
        let ramp_frames = ((self.sample_rate as f32) * 0.020).max(1.0);
        let max_step_per_frame = 1.0_f32 / ramp_frames;

        // 1. Scale local channel smoothly in place
        let local_target = decision
            .target_gains
            .get(&self.local_device_id)
            .copied()
            .unwrap_or(1.0);
        let mut lg = self.local_gain_current;
        for f in 0..frames {
            let diff = local_target - lg;
            if diff.abs() <= max_step_per_frame {
                lg = local_target;
            } else {
                lg += diff.signum() * max_step_per_frame;
            }
            local_stereo_io[2 * f] *= lg;
            local_stereo_io[2 * f + 1] *= lg;
        }
        self.local_gain_current = lg;

        // 2. Pull exact stereo samples from each remote FIFO and mix smoothly
        let needed_samples = frames * 2;
        let max_fifo_samples = ((self.sample_rate as usize) / 1000) * 160 * 2; // 160ms cap
        for (&dev_id, ch) in &mut self.remotes {
            let remote_target = decision.target_gains.get(&dev_id).copied().unwrap_or(0.0);

            // Top up continuous sample FIFO from packet jitter buffer until we have enough frames
            while ch.sample_fifo.len() < needed_samples {
                let produced = ch.jitter.pop_into(&mut ch.pop_scratch);
                if produced && !ch.pop_scratch.is_empty() {
                    ch.sample_fifo.extend(ch.pop_scratch.iter().copied());
                } else {
                    break;
                }
            }

            // Cap runaway FIFO backlog in extreme stalls
            if ch.sample_fifo.len() > max_fifo_samples {
                let excess = (ch.sample_fifo.len() - max_fifo_samples) & !1;
                ch.sample_fifo.drain(..excess);
            }

            if ch.sample_fifo.is_empty() && ch.current_gain == 0.0 && remote_target == 0.0 {
                continue;
            }

            let avail_frames = (ch.sample_fifo.len() / 2).min(frames);
            let mut rg = ch.current_gain;
            for f in 0..frames {
                let diff = remote_target - rg;
                if diff.abs() <= max_step_per_frame {
                    rg = remote_target;
                } else {
                    rg += diff.signum() * max_step_per_frame;
                }
                if f < avail_frames {
                    let l = ch.sample_fifo.pop_front().unwrap_or(0.0);
                    let r = ch.sample_fifo.pop_front().unwrap_or(0.0);
                    if rg > 0.0 {
                        local_stereo_io[2 * f] += l * rg;
                        local_stereo_io[2 * f + 1] += r * rg;
                    }
                }
            }
            ch.current_gain = rg;
        }

        // 3. Run master FxSound DSP (EQ + 5 effects + -0.3dBFS Maximizer limiter + 10-band spectrum)
        self.dsp.process_interleaved(local_stereo_io);

        // 4. Safety soft-ceiling when DSP power is off so Mode 2 summing never harsh-clips > ±1.0
        if !self.dsp.settings().power {
            for s in local_stereo_io.iter_mut() {
                *s = soft_ceiling(*s);
            }
        }

        decision.events
    }
}
