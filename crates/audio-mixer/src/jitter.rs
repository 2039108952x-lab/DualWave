//! Sequence-ordered adaptive jitter buffer with click-free crossfaded PLC.
//! Licensed under AGPL-3.0-or-later.

use std::collections::BTreeMap;

const MAX_BUFFERED_PACKETS: usize = 48;
/// Crossfade length in stereo frames (~1.5ms @ 48kHz) when bridging discontinuities.
const CROSSFADE_FRAMES: usize = 72;

#[derive(Clone, Debug)]
pub struct JitterStats {
    pub received: u64,
    pub lost: u64,
    pub late_dropped: u64,
    pub target_depth: usize,
    pub current_depth: usize,
}

impl JitterStats {
    pub fn packet_loss_pct(&self) -> f32 {
        let total = self.received + self.lost;
        if total == 0 {
            0.0
        } else {
            ((self.lost as f64) * 100.0 / (total as f64)) as f32
        }
    }
}

pub struct AdaptiveJitterBuffer {
    packets: BTreeMap<u32, Vec<f32>>,
    next_play_seq: Option<u32>,
    primed: bool,
    min_depth: usize,
    max_depth: usize,
    target_depth: usize,
    last_good_frame: Vec<f32>,
    /// Last stereo frame emitted (used to crossfade smoothly after PLC or catch-up trim).
    last_tail_stereo: Vec<f32>,
    need_crossfade: bool,
    consecutive_losses: u32,
    received: u64,
    lost: u64,
    late_dropped: u64,
    default_frame_samples: usize,
}

impl AdaptiveJitterBuffer {
    /// Creates a new jitter buffer targeting `min_depth..=max_depth` packets.
    pub fn new(min_depth: usize, max_depth: usize, default_frame_samples: usize) -> Self {
        let min_d = min_depth.clamp(1, 10);
        let max_d = max_depth.max(min_d).min(18);
        Self {
            packets: BTreeMap::new(),
            next_play_seq: None,
            primed: false,
            min_depth: min_d,
            max_depth: max_d,
            target_depth: min_d,
            last_good_frame: vec![0.0; default_frame_samples],
            last_tail_stereo: Vec::new(),
            need_crossfade: false,
            consecutive_losses: 0,
            received: 0,
            lost: 0,
            late_dropped: 0,
            default_frame_samples,
        }
    }

    pub fn set_depth_bounds(&mut self, min_depth: usize, max_depth: usize) {
        self.min_depth = min_depth.clamp(1, 10);
        self.max_depth = max_depth.max(self.min_depth).min(18);
        self.target_depth = self.target_depth.clamp(self.min_depth, self.max_depth);
    }

    pub fn reset(&mut self) {
        self.packets.clear();
        self.next_play_seq = None;
        self.primed = false;
        self.consecutive_losses = 0;
        self.need_crossfade = false;
        self.last_good_frame.fill(0.0);
        self.last_tail_stereo.clear();
    }

    /// Notifies the buffer that the sender entered intentional silence (heartbeat).
    /// When the queued tail finishes draining, the next audio burst re-primes cleanly without false loss.
    pub fn mark_silence(&mut self) {
        if self.packets.is_empty() {
            self.primed = false;
            self.next_play_seq = None;
            self.consecutive_losses = 0;
            self.need_crossfade = false;
        }
    }

    pub fn push(&mut self, seq: u32, samples: Vec<f32>) {
        if let Some(expected) = self.next_play_seq {
            let delta = seq.wrapping_sub(expected) as i32;
            if delta < 0 {
                self.late_dropped += 1;
                if self.target_depth < self.max_depth {
                    self.target_depth += 1;
                }
                return;
            }
            // Huge jump (> 100 packets) => sender restarted; resync cleanly
            if delta > 100 {
                self.packets.clear();
                self.next_play_seq = Some(seq);
                self.primed = false;
                self.need_crossfade = true;
            }
        } else {
            self.next_play_seq = Some(seq);
        }

        self.received += 1;
        self.packets.insert(seq, samples);

        while self.packets.len() > MAX_BUFFERED_PACKETS {
            if let Some((&oldest, _)) = self.packets.iter().next() {
                self.packets.remove(&oldest);
                self.next_play_seq = Some(oldest.wrapping_add(1));
                self.need_crossfade = true;
            }
        }
    }

    fn apply_crossfade_if_needed(&mut self, frame: &mut [f32]) {
        if !self.need_crossfade || self.last_tail_stereo.is_empty() {
            self.need_crossfade = false;
            return;
        }
        let fade_frames = (frame.len() / 2)
            .min(self.last_tail_stereo.len() / 2)
            .min(CROSSFADE_FRAMES);
        if fade_frames > 1 {
            let tail_start = self.last_tail_stereo.len() - fade_frames * 2;
            for f in 0..fade_frames {
                // Raised-cosine equal-amplitude crossfade (zero clicks)
                let t = (f as f32) / ((fade_frames - 1) as f32);
                let w_in = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
                let w_out = 1.0 - w_in;
                let li = 2 * f;
                let ri = li + 1;
                frame[li] = self.last_tail_stereo[tail_start + li] * w_out + frame[li] * w_in;
                frame[ri] = self.last_tail_stereo[tail_start + ri] * w_out + frame[ri] * w_in;
            }
        }
        self.need_crossfade = false;
    }

    fn capture_tail(&mut self, frame: &[f32]) {
        let keep_samples = (CROSSFADE_FRAMES * 2).min(frame.len());
        self.last_tail_stereo.clear();
        if keep_samples > 0 {
            self.last_tail_stereo
                .extend_from_slice(&frame[frame.len() - keep_samples..]);
        }
    }

    /// Pops the next audio frame (or synthesizes smooth reverse-mirrored PLC decay on loss).
    /// Returns `true` if real audio/PLC was produced, `false` if waiting to prime or silent.
    pub fn pop_into(&mut self, out: &mut Vec<f32>) -> bool {
        if !self.primed {
            if self.packets.len() < self.target_depth {
                out.clear();
                out.resize(self.default_frame_samples, 0.0);
                return false;
            }
            self.primed = true;
            if let Some(&first_seq) = self.packets.keys().next() {
                self.next_play_seq = Some(first_seq);
            }
        }

        // Catch up gently (at most 1 frame per pop, with crossfade) only if queue drifts well above target
        if self.packets.len() > self.target_depth + 8 {
            if let Some(seq) = self.next_play_seq {
                self.packets.remove(&seq);
                self.next_play_seq = Some(seq.wrapping_add(1));
                self.need_crossfade = true;
            }
        }

        let Some(seq) = self.next_play_seq else {
            out.clear();
            out.resize(self.default_frame_samples, 0.0);
            return false;
        };

        if let Some(mut frame) = self.packets.remove(&seq) {
            self.next_play_seq = Some(seq.wrapping_add(1));
            self.consecutive_losses = 0;
            self.default_frame_samples = frame.len();
            self.apply_crossfade_if_needed(&mut frame);
            self.last_good_frame.clear();
            self.last_good_frame.extend_from_slice(&frame);
            self.capture_tail(&frame);
            *out = frame;
            // Slowly relax target depth back toward min_depth during steady play
            if self.received % 400 == 0 && self.target_depth > self.min_depth {
                self.target_depth -= 1;
            }
            true
        } else {
            self.lost += 1;
            self.consecutive_losses += 1;
            self.next_play_seq = Some(seq.wrapping_add(1));

            out.clear();
            let frames = self.last_good_frame.len() / 2;
            if self.consecutive_losses <= 6 && frames > 0 {
                // Reverse-mirrored smooth exponential-decay PLC:
                // Starts at the EXACT last sample of the previous frame (zero step discontinuity!)
                let base_decay = 0.72_f32.powi((self.consecutive_losses - 1) as i32);
                let end_decay = 0.72_f32.powi(self.consecutive_losses as i32);
                out.reserve(frames * 2);
                for f in 0..frames {
                    let t = (f as f32) / (frames.max(1) as f32);
                    let gain = base_decay + (end_decay - base_decay) * t;
                    // Odd losses mirror backward from tail; even losses mirror forward smoothly
                    let src_f = if self.consecutive_losses % 2 == 1 {
                        frames - 1 - f
                    } else {
                        f
                    };
                    out.push(self.last_good_frame[2 * src_f] * gain);
                    out.push(self.last_good_frame[2 * src_f + 1] * gain);
                }
                self.capture_tail(out);
                self.need_crossfade = true;
                true
            } else {
                out.resize(self.default_frame_samples, 0.0);
                self.last_tail_stereo.clear();
                self.need_crossfade = false;
                if self.consecutive_losses > 12 {
                    self.primed = false;
                    self.next_play_seq = None;
                }
                false
            }
        }
    }

    pub fn stats(&self) -> JitterStats {
        JitterStats {
            received: self.received,
            lost: self.lost,
            late_dropped: self.late_dropped,
            target_depth: self.target_depth,
            current_depth: self.packets.len(),
        }
    }
}
