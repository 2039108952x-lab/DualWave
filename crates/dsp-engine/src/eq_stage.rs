//! FxSound Graphic EQ stage: parametric biquads (5/10/15/20/31 bands), Master Gain,
//! Balance, Normalization, and adaptive Volume Leveling.
//!
//! 1:1 port of `sos.js`, `FiltCalcBiqd.cpp`, `GraphicEqSet.cpp`, and `SosProcess.cpp`.
//! Licensed under AGPL-3.0-or-later.

use serde::{Deserialize, Serialize};

const PI: f64 = 3.141592653589793238462643;
const SPN: f32 = 1.65436e-24;
const SOS_FLOAT_BIAS: f32 = 1.0e-30;
const MAX_BOOST_OR_CUT: f32 = 20.0;

pub const BANDS_5: [f32; 5] = [62.5, 250.0, 1000.0, 4000.0, 16000.0];
pub const BANDS_10: [f32; 10] = [
    62.5, 115.734, 214.311, 396.85, 734.867, 1360.79, 2519.84, 4666.12, 8640.48, 16000.0,
];
pub const BANDS_15: [f32; 15] = [
    25.0, 40.0, 63.0, 100.0, 160.0, 250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0,
    10000.0, 16000.0,
];
pub const BANDS_20: [f32; 20] = [
    20.0, 31.5, 40.0, 63.0, 80.0, 125.0, 160.0, 250.0, 315.0, 500.0, 630.0, 1000.0, 1250.0,
    2000.0, 2500.0, 4000.0, 5000.0, 8000.0, 10000.0, 16000.0,
];
pub const BANDS_31: [f32; 31] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqBandCount {
    Bands5 = 5,
    Bands10 = 10,
    Bands15 = 15,
    Bands20 = 20,
    Bands31 = 31,
}

impl EqBandCount {
    pub fn as_usize(self) -> usize {
        self as usize
    }

    pub fn from_usize(n: usize) -> Option<Self> {
        match n {
            5 => Some(Self::Bands5),
            10 => Some(Self::Bands10),
            15 => Some(Self::Bands15),
            20 => Some(Self::Bands20),
            31 => Some(Self::Bands31),
            _ => None,
        }
    }

    pub fn default_freqs(self) -> &'static [f32] {
        match self {
            Self::Bands5 => &BANDS_5,
            Self::Bands10 => &BANDS_10,
            Self::Bands15 => &BANDS_15,
            Self::Bands20 => &BANDS_20,
            Self::Bands31 => &BANDS_31,
        }
    }

    pub fn freq_bounds(self) -> (f64, f64) {
        match self {
            Self::Bands5 | Self::Bands10 => (62.5, 16000.0),
            Self::Bands15 => (25.0, 16000.0),
            Self::Bands20 => (20.0, 16000.0),
            Self::Bands31 => (20.0, 20000.0),
        }
    }
}

pub fn default_band_freqs(num_bands: usize) -> Vec<f32> {
    if let Some(kind) = EqBandCount::from_usize(num_bands) {
        return kind.default_freqs().to_vec();
    }
    let n = num_bands.clamp(1, 31);
    if n == 1 {
        return vec![1000.0];
    }
    let min_f = 20.0_f64;
    let max_f = 20000.0_f64;
    let ratio = max_f / min_f;
    (0..n)
        .map(|i| (min_f * ratio.powf((i as f64) / ((n - 1) as f64))) as f32)
        .collect()
}

pub fn band_q(num_bands: usize, q_multiplier: f32) -> f32 {
    if num_bands <= 1 {
        return 1.0_f32.max(q_multiplier);
    }
    let (min_f, max_f) = EqBandCount::from_usize(num_bands)
        .map(|b| b.freq_bounds())
        .unwrap_or((20.0, 20000.0));
    let r = (max_f / min_f).powf(1.0 / ((num_bands - 1) as f64));
    let base_q = (r.sqrt() / (r - 1.0)) as f32;
    let mut q = base_q * q_multiplier;
    if q < 1.0_f32 {
        q = 1.0_f32;
    }
    q
}

/// Remaps EQ gains when switching band counts (GraphicEqSetNumBands).
pub fn remap_gains(old_gains: &[f32], new_num_bands: usize) -> Vec<f32> {
    let old_n = old_gains.len();
    if new_num_bands == 0 {
        return Vec::new();
    }
    if old_n == 0 {
        return vec![0.0; new_num_bands];
    }
    if old_n == new_num_bands {
        return old_gains.to_vec();
    }
    let mut out = Vec::with_capacity(new_num_bands);
    for i in 1..=new_num_bands {
        let val = if old_n == 1 {
            old_gains[0]
        } else if new_num_bands == 1 {
            old_gains[0]
        } else if new_num_bands < old_n {
            let source_index = 1 + ((((i - 1) as f64) * ((old_n - 1) as f64)
                / ((new_num_bands - 1) as f64)
                + 0.5) as usize);
            old_gains[source_index.saturating_sub(1).min(old_n - 1)]
        } else {
            let source_index = 1.0_f32
                + ((i - 1) as f32) * ((old_n - 1) as f32) / ((new_num_bands - 1) as f32);
            let lower = source_index as usize;
            let upper = lower + 1;
            let frac = source_index - (lower as f32);
            if upper <= old_n {
                old_gains[lower - 1] + (old_gains[upper - 1] - old_gains[lower - 1]) * frac
            } else {
                old_gains[lower - 1]
            }
        };
        out.push(val);
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct BiquadCoeffs {
    pub on: bool,
    pub boost: f32,
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
    pub q: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            on: false,
            boost: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            q: 1.0,
        }
    }
}

pub fn bw2angle(a: f32, bandwidth: f32) -> f32 {
    let two_pi = (2.0_f64 * PI) as f32;
    let t = ((two_pi * bandwidth) as f64).tan() as f32;
    let a2 = a * a;
    let a4 = a2 * a2;
    let mut d = (2.0_f32 * a2) * t;
    let sn = (1.0_f32 + a4) * t;
    let cs = 1.0_f32 - a4;
    let mag = (((sn * sn) + (cs * cs)) as f64).sqrt() as f32;
    d /= mag;
    let delta = (sn as f64).atan2(cs as f64) as f32;
    let asnd = (d as f64).asin() as f32;
    let mut theta = 0.5_f32 * (((PI as f32) - asnd) - delta);
    let tmp = 0.5_f32 * (asnd - delta);
    if tmp > 0.0_f32 && tmp < theta {
        theta = tmp;
    }
    if bandwidth >= 0.5_f32 {
        theta = 0.005_f32;
    }
    theta / two_pi
}

/// Exact port of `filtCalcParametric` (FiltCalcBiqd.cpp / sos.js).
pub fn calc_parametric(samp_freq: f32, center_freq: f32, boost: f32, mut q: f32) -> BiquadCoeffs {
    if boost == 0.0_f32 {
        return BiquadCoeffs {
            on: false,
            boost: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            q,
        };
    }
    if center_freq < 60.0_f32 {
        let max_q = ((center_freq - 20.0_f32) * (19.0_f32 / 40.0_f32)) + 1.0_f32;
        if q > max_q {
            q = max_q;
        }
    }
    let abs_boost = boost.abs();
    if abs_boost < 6.0_f32 {
        let max_q = (abs_boost * ((20.0_f32 - 0.2_f32) / 6.0_f32)) + 0.2_f32;
        if q > max_q {
            q = max_q;
        }
    }
    let center = center_freq / samp_freq;
    let bandwidth = center / q;
    let a = (((PI as f32) * (center - 0.25_f32)) as f64).tan() as f32;
    let asq = a * a;
    let big_a = 10.0_f64.powf((boost / 20.0_f32) as f64) as f32;
    let big_f = if boost < 6.0_f32 && boost > -6.0_f32 {
        (big_a as f64).sqrt() as f32
    } else if big_a > 1.0_f32 {
        big_a / (2.0_f64.sqrt() as f32)
    } else {
        big_a * (2.0_f64.sqrt() as f32)
    };
    let xfmbw = bw2angle(a, bandwidth);
    let c = 1.0_f32 / ((((2.0_f64 * PI) as f32) * xfmbw) as f64).tan() as f32;
    let f2 = big_f * big_f;
    let tmp = (big_a * big_a) - f2;
    let alphad = if tmp.abs() <= SPN {
        c
    } else {
        ((((c * c) * (f2 - 1.0_f32)) / tmp) as f64).sqrt() as f32
    };
    let alphan = big_a * alphad;
    let a2plus1 = 1.0_f32 + asq;
    let ma2plus1 = 1.0_f32 - asq;
    let mut b0 = a2plus1 + (alphan * ma2plus1);
    let mut b1 = 4.0_f32 * a;
    let mut b2 = a2plus1 - (alphan * ma2plus1);
    let a0 = a2plus1 + (alphad * ma2plus1);
    let mut a2 = a2plus1 - (alphad * ma2plus1);
    let recip = 1.0_f32 / a0;
    b0 *= recip;
    b1 *= recip;
    b2 *= recip;
    a2 *= recip;
    BiquadCoeffs {
        on: true,
        boost,
        b0,
        b1,
        b2,
        a1: b1,
        a2,
        q,
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct BiquadSection {
    on: bool,
    b0: f32,
    b1: f32,
    b2: f32,
    a2: f32,
    // Up to 8 channels state (TDF2: s1, s2 per channel)
    s1: [f32; 8],
    s2: [f32; 8],
}

// Volume Leveling constants (SosProcess.cpp)
mod vl_k {
    pub const CEILING: f32 = 1.0;
    pub const ATTACK_ALPHA: f32 = 0.10;
    pub const RELEASE_ALPHA_FAST: f32 = 0.05;
    pub const RELEASE_ALPHA_SLOW: f32 = 0.02;
    pub const RELEASE_GAP_THRESHOLD: f32 = 0.15;
    pub const PREDICTION_STRENGTH: f32 = 0.35;
    pub const PREDICTION_CLAMP: f32 = 0.15;
    pub const PREDICTION_MISS_RATIO: f32 = 0.35;
    pub const SIDECHAIN_HPF_HZ: f32 = 120.0;
    pub const TONE_LOW_HZ: f32 = 180.0;
    pub const TONE_BODY_HZ: f32 = 1200.0;
    pub const TONE_PRESENCE_HZ: f32 = 4500.0;
    pub const MIN_RATIO_PER_BUFFER: f32 = 0.891_250_938_133_745_6_f32;
    pub const TONALITY_DB_RANGE: f32 = 7.0;
    pub const TONALITY_SMOOTHING: f32 = 0.08;
    pub const MUFFLED_TARGET_BOOST: f32 = 0.12;
    pub const CLEAR_TARGET_REDUCTION: f32 = 0.18;
    pub const CLEAR_CEILING_REDUCTION: f32 = 0.08;
    pub const HEADROOM_TIME_SECONDS: f32 = 60.0;
    pub const HEADROOM_TARGET_BOOST: f32 = 0.08;
    pub const HEADROOM_TARGET_REDUCTION: f32 = 0.14;
    pub const HEADROOM_COMFORT_THRESHOLD: f32 = 0.18;
    pub const HEADROOM_NEAR_CEILING_THRESHOLD: f32 = 0.985;
    pub const HEADROOM_HIT_THRESHOLD: f32 = 0.002;
    pub const VERY_QUIET_RMS_THRESHOLD: f32 = 0.035;
    pub const QUIET_AUDIBLE_PEAK_THRESHOLD: f32 = 0.0035;
    pub const QUIET_FULL_BOOST_PEAK: f32 = 0.02;
    pub const QUIET_MAX_GAIN: f32 = 10.0;
    pub const QUIET_RELEASE_ALPHA: f32 = 0.18;
    pub const QUIET_ACTIVATION_SECONDS: f32 = 10.0;
    pub const QUIET_ACTIVATION_RAMP_SECONDS: f32 = 2.0;
    pub const QUIET_FLOOR_RELEASE_RMS_THRESHOLD: f32 = 0.06;
    pub const QUIET_FLOOR_RELEASE_ALPHA: f32 = 0.02;
    pub const QUIET_FLOOR_SILENCE_DECAY_ALPHA: f32 = 0.08;
    pub const QUIET_PEAK_BUCKET_SECONDS: f32 = 1.0;
    pub const QUIET_PEAK_TARGET_RATIO: f32 = 0.98;
    pub const QUIET_PEAK_FLOOR_RAISE_TIME_SECONDS: f32 = 6.0;
    pub const PI: f32 = 3.141_592_653_589_793_238_46_f32;
    pub const HISTORY_SIZE: usize = 6;
    pub const PEAK_WINDOW_SIZE: usize = 30;
}

#[inline]
fn clamp_real(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

#[inline]
fn one_pole_alpha(cutoff: f32, fs: f32) -> f32 {
    let dt = 1.0_f32 / fs;
    let rc = 1.0_f32 / ((2.0_f32 * vl_k::PI) * cutoff);
    dt / (rc + dt)
}

#[derive(Clone, Debug)]
struct VolumeLevelingState {
    gain: f32,
    power_history: [f32; vl_k::HISTORY_SIZE],
    power_sum: f32,
    power_index: usize,
    power_count: usize,
    prev_avg: f32,
    prev_pred: f32,
    alpha_fs: f32,
    sc_alpha: f32,
    low_a: f32,
    body_a: f32,
    pres_a: f32,
    sc_prev_in: [f32; 8],
    sc_prev_out: [f32; 8],
    tone: [[f32; 3]; 8],
    tonality: f32,
    headroom: f32,
    quiet_duration: f32,
    quiet_floor: f32,
    peak_history: [f32; vl_k::PEAK_WINDOW_SIZE],
    peak_index: usize,
    peak_count: usize,
    bucket_max: f32,
    bucket_seconds: f32,
}

impl Default for VolumeLevelingState {
    fn default() -> Self {
        Self {
            gain: 1.0,
            power_history: [0.0; vl_k::HISTORY_SIZE],
            power_sum: 0.0,
            power_index: 0,
            power_count: 0,
            prev_avg: 0.0,
            prev_pred: 0.0,
            alpha_fs: 0.0,
            sc_alpha: 0.0,
            low_a: 0.0,
            body_a: 0.0,
            pres_a: 0.0,
            sc_prev_in: [0.0; 8],
            sc_prev_out: [0.0; 8],
            tone: [[0.0; 3]; 8],
            tonality: 0.0,
            headroom: 0.0,
            quiet_duration: 0.0,
            quiet_floor: 1.0,
            peak_history: [0.0; vl_k::PEAK_WINDOW_SIZE],
            peak_index: 0,
            peak_count: 0,
            bucket_max: 0.0,
            bucket_seconds: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct EqStage {
    fs: f32,
    q: f32,
    num_bands: usize,
    sections: [BiquadSection; 31],
    master_gain: f32,
    balance_left: f32,
    balance_right: f32,
    target_rms: f32,
    normalization_gain: f32,
    vl_target_rms: f32,
    vl: VolumeLevelingState,
}

impl EqStage {
    pub fn new(fs: f32) -> Self {
        Self {
            fs,
            q: band_q(10, 1.0),
            num_bands: 10,
            sections: [BiquadSection::default(); 31],
            master_gain: 1.0,
            balance_left: 1.0,
            balance_right: 1.0,
            target_rms: 1.0,
            normalization_gain: 1.0,
            vl_target_rms: 0.0,
            vl: VolumeLevelingState::default(),
        }
    }

    pub fn current_q(&self) -> f32 {
        self.q
    }

    pub fn current_leveling_gain(&self) -> f32 {
        self.vl.gain
    }

    pub fn reset_state(&mut self) {
        for sec in &mut self.sections {
            sec.s1 = [0.0; 8];
            sec.s2 = [0.0; 8];
        }
        self.normalization_gain = 1.0;
        self.vl = VolumeLevelingState::default();
    }

    pub fn set_sample_rate(&mut self, fs: f32) {
        if (self.fs - fs).abs() > 0.5 {
            self.fs = fs;
            self.reset_state();
        }
    }

    /// Updates all EQ coefficients & scalar parameters without allocating or dropping filter states
    /// unless `num_bands` changed.
    #[allow(clippy::too_many_arguments)]
    pub fn configure(
        &mut self,
        freqs: &[f32],
        gains: &[f32],
        q_multiplier: f32,
        master_gain_db: f32,
        balance_db: f32,
        normalization_db: f32,
        volume_leveling: f32,
    ) {
        let n = freqs.len().min(gains.len()).clamp(1, 31);
        if n != self.num_bands {
            self.num_bands = n;
            for sec in &mut self.sections {
                sec.s1 = [0.0; 8];
                sec.s2 = [0.0; 8];
            }
        }
        let q = band_q(n, q_multiplier);
        self.q = q;

        for i in 0..n {
            let mut g = gains[i];
            if g > MAX_BOOST_OR_CUT {
                g = MAX_BOOST_OR_CUT;
            }
            if g < -MAX_BOOST_OR_CUT {
                g = -MAX_BOOST_OR_CUT;
            }
            let fc = freqs[i];
            let sec = &mut self.sections[i];
            if g == 0.0_f32 || (fc * 2.0_f32) >= self.fs {
                sec.on = false;
                sec.b0 = 1.0;
                sec.b1 = 0.0;
                sec.b2 = 0.0;
                sec.a2 = 0.0;
            } else {
                let c = calc_parametric(self.fs, fc, g, q);
                sec.on = c.on;
                sec.b0 = c.b0;
                sec.b1 = c.b1;
                sec.b2 = c.b2;
                sec.a2 = c.a2;
            }
        }
        for i in n..31 {
            self.sections[i].on = false;
        }

        self.master_gain = 10.0_f64.powf((master_gain_db / 20.0_f32) as f64) as f32;
        self.balance_left = 1.0_f32;
        self.balance_right = 1.0_f32;
        if balance_db > 0.0_f32 {
            self.balance_left = 10.0_f64.powf(((-balance_db) / 20.0_f32) as f64) as f32;
        } else if balance_db < 0.0_f32 {
            self.balance_right = 10.0_f64.powf((balance_db / 20.0_f32) as f64) as f32;
        }
        self.target_rms = 10.0_f64.powf((normalization_db / 20.0_f32) as f64) as f32;
        let vl = volume_leveling.clamp(0.0_f32, 4.0_f32);
        self.vl_target_rms = (vl / 4.0_f32) * 0.5_f32;
    }

    /// Power off but EQ on: GraphicEqProcess_MasterGainOnly.
    pub fn process_master_gain_only(&self, buf: &mut [f32]) {
        let mg = self.master_gain;
        for sample in buf.iter_mut() {
            *sample *= mg;
        }
    }

    /// Processes interleaved PCM in place (supports 1, 2, 6, 8 channels; 4-ch quad skipped per FxSound).
    pub fn process(&mut self, buf: &mut [f32], channels: usize) {
        if channels == 0 || channels == 4 || channels > 8 {
            return;
        }
        let frames = buf.len() / channels;
        if frames == 0 {
            return;
        }

        let mg = self.master_gain;
        let bl = self.balance_left;
        let br = self.balance_right;
        let do_norm = self.target_rms != 1.0_f32;
        let mut sum_squares = 0.0_f32;

        if channels == 2 {
            let mut k = 0;
            for _ in 0..frames {
                let mut in1 = buf[k];
                let mut in2 = buf[k + 1];
                let mut out1 = in1;
                let mut out2 = in2;
                for i in 0..self.num_bands {
                    let s = &mut self.sections[i];
                    if !s.on {
                        continue;
                    }
                    out1 = (s.s1[0] + (s.b0 * in1)) + SOS_FLOAT_BIAS;
                    s.s1[0] = ((in1 - out1) * s.b1) + s.s2[0];
                    s.s2[0] = (s.b2 * in1) - (s.a2 * out1);
                    in1 = out1;

                    out2 = (s.s1[1] + (s.b0 * in2)) + SOS_FLOAT_BIAS;
                    s.s1[1] = ((in2 - out2) * s.b1) + s.s2[1];
                    s.s2[1] = (s.b2 * in2) - (s.a2 * out2);
                    in2 = out2;
                }
                let l = (out1 * mg) * bl;
                let r = (out2 * mg) * br;
                buf[k] = l;
                buf[k + 1] = r;
                if do_norm {
                    sum_squares += (l * l) + (r * r);
                }
                k += 2;
            }
        } else {
            let mut k = 0;
            for _ in 0..frames {
                for ch in 0..channels {
                    let mut x = buf[k + ch];
                    let mut y = x;
                    for i in 0..self.num_bands {
                        let s = &mut self.sections[i];
                        if !s.on {
                            continue;
                        }
                        y = (s.s1[ch] + (s.b0 * x)) + SOS_FLOAT_BIAS;
                        s.s1[ch] = ((x - y) * s.b1) + s.s2[ch];
                        s.s2[ch] = (s.b2 * x) - (s.a2 * y);
                        x = y;
                    }
                    let bal = match ch {
                        0 => bl,
                        1 => br,
                        _ => 1.0_f32,
                    };
                    let v = (y * mg) * bal;
                    buf[k + ch] = v;
                    if do_norm {
                        sum_squares += v * v;
                    }
                }
                k += channels;
            }
        }

        if do_norm {
            self.normalize(buf, frames, channels, sum_squares);
        }
        // In 5.1/7.1, LFE is channel 3; in mono/stereo no channel excluded (-1)
        let excluded: i32 = if channels >= 6 { 3 } else { -1 };
        self.apply_volume_leveling(buf, frames, channels, excluded);
    }

    fn normalize(&mut self, buf: &mut [f32], frames: usize, channels: usize, sum_squares: f32) {
        let total = (frames * channels) as f32;
        let mut current_rms = ((sum_squares / total) as f64).sqrt() as f32;
        if current_rms < 1e-6_f32 {
            current_rms = 1e-6_f32;
        }
        let target_gain = clamp_real(self.target_rms / current_rms, 0.01_f32, 1.0_f32);
        let diff = (target_gain - self.normalization_gain).abs();
        let mut smoothing = if target_gain > self.normalization_gain {
            0.0005_f32 + (diff * 0.001_f32)
        } else {
            1.0_f32
        };
        smoothing = smoothing.min(0.5_f32);
        self.normalization_gain += (target_gain - self.normalization_gain) * smoothing;
        let g = self.normalization_gain;
        for sample in buf.iter_mut().take(frames * channels) {
            *sample *= g;
        }
    }

    fn update_quiet_peak_window(&mut self, post_peak: f32, dur: f32) {
        let v = &mut self.vl;
        if post_peak > v.bucket_max {
            v.bucket_max = post_peak;
        }
        v.bucket_seconds += dur;
        while v.bucket_seconds >= vl_k::QUIET_PEAK_BUCKET_SECONDS {
            v.peak_history[v.peak_index] = v.bucket_max;
            v.peak_index = (v.peak_index + 1) % vl_k::PEAK_WINDOW_SIZE;
            if v.peak_count < vl_k::PEAK_WINDOW_SIZE {
                v.peak_count += 1;
            }
            v.bucket_seconds -= vl_k::QUIET_PEAK_BUCKET_SECONDS;
            v.bucket_max = 0.0;
        }
    }

    fn quiet_peak_window_max(&self) -> f32 {
        let v = &self.vl;
        let mut m = v.bucket_max;
        for i in 0..v.peak_count {
            if v.peak_history[i] > m {
                m = v.peak_history[i];
            }
        }
        m
    }

    fn apply_volume_leveling(&mut self, buf: &mut [f32], n: usize, ch: usize, excluded: i32) {
        if self.vl_target_rms <= 0.0_f32 || n == 0 || ch == 0 {
            self.vl.gain = 1.0_f32;
            return;
        }
        let analyzed = if excluded >= 0 { ch - 1 } else { ch };
        if analyzed == 0 {
            return;
        }

        let fs = if self.fs > 1000.0_f32 {
            self.fs
        } else {
            48000.0_f32
        };
        {
            let v = &mut self.vl;
            if v.alpha_fs != fs {
                let dt = 1.0_f32 / fs;
                let rc = 1.0_f32 / ((2.0_f32 * vl_k::PI) * vl_k::SIDECHAIN_HPF_HZ);
                v.sc_alpha = rc / (rc + dt);
                v.low_a = one_pole_alpha(vl_k::TONE_LOW_HZ, fs);
                v.body_a = one_pole_alpha(vl_k::TONE_BODY_HZ, fs);
                v.pres_a = one_pole_alpha(vl_k::TONE_PRESENCE_HZ, fs);
                v.alpha_fs = fs;
            }
        }

        let mut sum_squares = 0.0_f32;
        let mut peak = 0.0_f32;
        let mut low = 0.0_f32;
        let mut body = 0.0_f32;
        let mut pres = 0.0_f32;
        let mut air = 0.0_f32;

        {
            let v = &mut self.vl;
            let mut idx = 0;
            for _ in 0..n {
                for c in 0..ch {
                    if c as i32 == excluded {
                        continue;
                    }
                    let value = buf[idx + c];
                    let sc = v.sc_alpha * ((v.sc_prev_out[c] + value) - v.sc_prev_in[c]);
                    v.sc_prev_in[c] = value;
                    v.sc_prev_out[c] = sc;
                    sum_squares += sc * sc;
                    let av = sc.abs();
                    if av > peak {
                        peak = av;
                    }
                    let t = &mut v.tone[c];
                    t[0] += v.low_a * (value - t[0]);
                    t[1] += v.body_a * (value - t[1]);
                    t[2] += v.pres_a * (value - t[2]);
                    let lb = t[0];
                    let bb = t[1] - t[0];
                    let pb = t[2] - t[1];
                    let ab = value - t[2];
                    low += lb * lb;
                    body += bb * bb;
                    pres += pb * pb;
                    air += ab * ab;
                }
                idx += ch;
            }
        }

        let current_power = sum_squares / ((n * analyzed) as f32);
        let current_rms = (current_power as f64).sqrt() as f32;
        let mut gain_start = self.vl.gain;
        let mut gain_end = gain_start;
        let h_reduce = self.vl.headroom.max(0.0_f32);
        let h_boost = (-self.vl.headroom).max(0.0_f32);
        let mut floor = self.vl.quiet_floor.max(1.0_f32);
        let quiet_before = self.vl.quiet_duration;

        let num = (pres + (air * 0.75_f32)) + 1e-12_f32;
        let den = ((body * 1.15_f32) + (low * 0.85_f32)) + 1e-12_f32;
        let tonality_db = (10.0_f64 * ((num / den) as f64).log10()) as f32;
        let target_tonality = clamp_real(tonality_db / vl_k::TONALITY_DB_RANGE, -1.0_f32, 1.0_f32);
        self.vl.tonality = (self.vl.tonality * (1.0_f32 - vl_k::TONALITY_SMOOTHING))
            + (target_tonality * vl_k::TONALITY_SMOOTHING);

        let clear = self.vl.tonality.max(0.0_f32);
        let muffled = (-self.vl.tonality).max(0.0_f32);
        let dur = (n as f32) / fs;
        let up_auth = clamp_real((1.0_f32 - (h_reduce * 1.5_f32)) + (h_boost * 0.25_f32), 0.0_f32, 1.0_f32);
        let down_auth = clamp_real(0.35_f32 + (up_auth * 0.65_f32), 0.35_f32, 1.0_f32);
        let g_muffled = muffled * up_auth;
        let g_clear = clear * down_auth;
        let eff_target = self.vl_target_rms
            * ((((1.0_f32 + (g_muffled * vl_k::MUFFLED_TARGET_BOOST))
                - (g_clear * vl_k::CLEAR_TARGET_REDUCTION))
                + (h_boost * vl_k::HEADROOM_TARGET_BOOST))
                - (h_reduce * vl_k::HEADROOM_TARGET_REDUCTION));
        let ceiling = clamp_real(
            vl_k::CEILING * (1.0_f32 - (g_clear * vl_k::CLEAR_CEILING_REDUCTION)),
            0.92_f32,
            vl_k::CEILING,
        );
        let mut max_gain_cap = (eff_target / 0.125_f32).max(floor);

        {
            let v = &mut self.vl;
            if v.power_count == vl_k::HISTORY_SIZE {
                v.power_sum -= v.power_history[v.power_index];
            } else {
                v.power_count += 1;
            }
            v.power_history[v.power_index] = current_power;
            v.power_sum += current_power;
            v.power_index = (v.power_index + 1) % vl_k::HISTORY_SIZE;
        }

        let averaged = if self.vl.power_count > 0 {
            ((self.vl.power_sum / (self.vl.power_count as f32)) as f64).sqrt() as f32
        } else {
            current_rms
        };

        let mut predicted = averaged;
        let mut missed = false;
        if self.vl.prev_avg > 1e-6_f32 {
            let pd = self.vl.prev_pred - self.vl.prev_avg;
            let ad = averaged - self.vl.prev_avg;
            let miss_threshold = (self.vl.prev_avg * 0.01_f32).max(1e-5_f32);
            if pd.abs() > miss_threshold {
                let wrong = (pd * ad) < 0.0_f32;
                let overshot = ad.abs() < (pd.abs() * vl_k::PREDICTION_MISS_RATIO);
                if wrong || overshot {
                    missed = true;
                }
            }
        }
        if self.vl.prev_avg > 1e-6_f32 {
            let gradient = averaged - self.vl.prev_avg;
            predicted += gradient * vl_k::PREDICTION_STRENGTH;
            predicted = clamp_real(
                predicted,
                averaged * (1.0_f32 - vl_k::PREDICTION_CLAMP),
                averaged * (1.0_f32 + vl_k::PREDICTION_CLAMP),
            );
        }
        if missed {
            predicted = averaged;
        }
        predicted = predicted.max(1e-6_f32);
        self.vl.prev_avg = averaged;
        self.vl.prev_pred = predicted;

        if current_rms > 1e-6_f32 {
            let q_activation = clamp_real(
                (self.vl.quiet_duration - vl_k::QUIET_ACTIVATION_SECONDS)
                    / vl_k::QUIET_ACTIVATION_RAMP_SECONDS,
                0.0_f32,
                1.0_f32,
            );
            let q_rms = clamp_real(
                (vl_k::VERY_QUIET_RMS_THRESHOLD - predicted) / vl_k::VERY_QUIET_RMS_THRESHOLD,
                0.0_f32,
                1.0_f32,
            );
            let q_peak = clamp_real(
                (peak - vl_k::QUIET_AUDIBLE_PEAK_THRESHOLD)
                    / (vl_k::QUIET_FULL_BOOST_PEAK - vl_k::QUIET_AUDIBLE_PEAK_THRESHOLD),
                0.0_f32,
                1.0_f32,
            );
            let q_boost = (q_rms * q_peak) * q_activation;
            if q_boost > 0.0_f32 {
                let q_cap = max_gain_cap.max(vl_k::QUIET_MAX_GAIN);
                max_gain_cap += (q_cap - max_gain_cap) * q_boost;
            }
            let mut desired = eff_target / predicted;
            desired = desired.min(max_gain_cap).max(floor);
            let mut alpha = vl_k::ATTACK_ALPHA;
            if desired >= self.vl.gain {
                let gap = desired - self.vl.gain;
                let ratio = gap / self.vl.gain.max(1e-6_f32);
                alpha = if ratio > vl_k::RELEASE_GAP_THRESHOLD {
                    vl_k::RELEASE_ALPHA_SLOW
                } else {
                    vl_k::RELEASE_ALPHA_FAST
                };
                alpha *= clamp_real(
                    (1.0_f32 + (g_muffled * 0.20_f32)) - (g_clear * 0.35_f32),
                    0.55_f32,
                    1.20_f32,
                );
                alpha = alpha.max(vl_k::QUIET_RELEASE_ALPHA * q_boost);
            }
            gain_end = (self.vl.gain * (1.0_f32 - alpha)) + (desired * alpha);
        }

        if gain_end < gain_start {
            let min_end = gain_start * vl_k::MIN_RATIO_PER_BUFFER;
            if gain_end < min_end {
                gain_end = min_end;
            }
        }
        if peak > 1e-6_f32 {
            let safe = ceiling / peak;
            if gain_end > safe {
                gain_end = safe;
            }
            if gain_start > safe {
                gain_start = safe;
            }
        }
        gain_start = clamp_real(gain_start, 0.0_f32, max_gain_cap);
        gain_end = clamp_real(gain_end, 0.0_f32, max_gain_cap);
        self.vl.gain = gain_end;

        let mut post_sum = 0.0_f32;
        let mut post_peak = 0.0_f32;
        let mut hits = 0usize;
        let mut idx = 0;
        for sm in 0..n {
            let tt = (sm as f32) / (n as f32);
            let g = gain_start + (tt * (gain_end - gain_start));
            for cc in 0..ch {
                if cc as i32 == excluded {
                    continue;
                }
                let mut o = buf[idx + cc] * g;
                let oa = o.abs();
                post_sum += o * o;
                if oa > post_peak {
                    post_peak = oa;
                }
                if oa >= (ceiling * vl_k::HEADROOM_NEAR_CEILING_THRESHOLD) {
                    hits += 1;
                }
                if o > ceiling {
                    o = ceiling;
                } else if o < -ceiling {
                    o = -ceiling;
                }
                buf[idx + cc] = o;
            }
            idx += ch;
        }

        let post_rms = ((post_sum / ((n * analyzed) as f32)) as f64).sqrt() as f32;
        self.update_quiet_peak_window(post_peak, dur);
        let rolling = self.quiet_peak_window_max();
        if peak > vl_k::QUIET_AUDIBLE_PEAK_THRESHOLD && post_rms < vl_k::VERY_QUIET_RMS_THRESHOLD {
            self.vl.quiet_duration += dur;
        } else {
            self.vl.quiet_duration = 0.0;
        }

        if quiet_before >= vl_k::QUIET_ACTIVATION_SECONDS
            && gain_end > (eff_target / 0.125_f32)
            && gain_end > floor
        {
            floor = gain_end;
        }
        let window_ready = self.vl.peak_count == vl_k::PEAK_WINDOW_SIZE;
        let floor_active = quiet_before >= vl_k::QUIET_ACTIVATION_SECONDS || floor > 1.0_f32;
        let peak_target = ceiling * vl_k::QUIET_PEAK_TARGET_RATIO;
        let headroom_avail = rolling > vl_k::QUIET_AUDIBLE_PEAK_THRESHOLD
            && rolling < peak_target
            && h_reduce < 0.25_f32;
        if window_ready && floor_active && headroom_avail {
            let mut desired_floor = floor * (peak_target / rolling.max(1e-6_f32));
            desired_floor = clamp_real(desired_floor, floor, vl_k::QUIET_MAX_GAIN);
            let raise = clamp_real(dur / vl_k::QUIET_PEAK_FLOOR_RAISE_TIME_SECONDS, 0.0005_f32, 0.05_f32);
            floor = (floor * (1.0_f32 - raise)) + (desired_floor * raise);
        }
        if peak <= vl_k::QUIET_AUDIBLE_PEAK_THRESHOLD {
            floor += (1.0_f32 - floor) * vl_k::QUIET_FLOOR_SILENCE_DECAY_ALPHA;
        } else if post_rms > vl_k::QUIET_FLOOR_RELEASE_RMS_THRESHOLD {
            floor += (1.0_f32 - floor) * vl_k::QUIET_FLOOR_RELEASE_ALPHA;
        }
        if floor < 1.0001_f32 {
            floor = 1.0_f32;
        }
        self.vl.quiet_floor = floor;

        let hit_ratio = (hits as f32) / ((n * analyzed) as f32);
        let headroom_ratio = clamp_real((ceiling - post_peak) / ceiling, 0.0_f32, 1.0_f32);
        let target_hs = if hit_ratio > vl_k::HEADROOM_HIT_THRESHOLD {
            clamp_real(hit_ratio / 0.02_f32, 0.0_f32, 1.0_f32)
        } else if post_peak >= (ceiling * vl_k::HEADROOM_NEAR_CEILING_THRESHOLD) {
            clamp_real(
                ((post_peak / ceiling) - vl_k::HEADROOM_NEAR_CEILING_THRESHOLD)
                    / (1.0_f32 - vl_k::HEADROOM_NEAR_CEILING_THRESHOLD),
                0.0_f32,
                1.0_f32,
            )
        } else if headroom_ratio > vl_k::HEADROOM_COMFORT_THRESHOLD {
            -clamp_real((headroom_ratio - vl_k::HEADROOM_COMFORT_THRESHOLD) / 0.25_f32, 0.0_f32, 1.0_f32)
        } else {
            0.0_f32
        };
        let h_alpha = clamp_real(dur / vl_k::HEADROOM_TIME_SECONDS, 0.0005_f32, 0.05_f32);
        self.vl.headroom = (self.vl.headroom * (1.0_f32 - h_alpha)) + (target_hs * h_alpha);
    }
}
