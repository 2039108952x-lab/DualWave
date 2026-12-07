//! FxSound control-to-DSP parameter mappings (1:1 port of `controls.js` / `dfxpComm.cpp`).
//!
//! Licensed under AGPL-3.0-or-later.

use crate::eq_stage::{calc_parametric, BiquadCoeffs};

pub const TWO_PI: f64 = 6.283185307;
pub const MIDI_MAX: usize = 127;

#[inline]
pub fn linear_table(min: f32, max: f32) -> [f32; 128] {
    let mut t = [0.0_f32; 128];
    let scale = (max - min) / (MIDI_MAX as f32);
    for (i, slot) in t.iter_mut().enumerate() {
        *slot = min + (scale * (i as f32));
    }
    t[MIDI_MAX] = max;
    t
}

#[inline]
pub fn exp_table(min: f32, max: f32) -> [f32; 128] {
    let mut t = [0.0_f32; 128];
    let ratio = (max / min) as f64;
    let factor = ratio.powf(1.0 / (MIDI_MAX as f64)) as f32;
    t[0] = min;
    t[MIDI_MAX] = max;
    for i in 1..MIDI_MAX {
        t[i] = t[i - 1] * factor;
    }
    t
}

/// QNT_RESPONSE_MAXI_BOOST_DSP: piecewise dB grid built with f32 loops, then dB -> linear.
pub fn maxi_boost_dsp_table() -> [f32; 128] {
    let mut t = [0.0_f32; 128];
    t[0] = 0.0;
    t[MIDI_MAX] = 30.0;
    let mut index = 0usize;
    let s1 = 0.1_f32;
    let s2 = 0.2_f32;
    let s3 = 0.5_f32;

    let mut v = 0usize;
    loop {
        let tmp = (v as f32) * s1;
        if tmp >= 6.0_f32 {
            break;
        }
        t[index] = tmp;
        index += 1;
        v += 1;
    }
    v = 0;
    loop {
        let tmp = ((v as f32) * s2) + 6.0_f32;
        if tmp >= 12.0_f32 {
            break;
        }
        t[index] = tmp;
        index += 1;
        v += 1;
    }
    v = 0;
    loop {
        let tmp = ((v as f32) * s3) + 12.0_f32;
        if tmp >= 30.0_f32 {
            break;
        }
        t[index] = tmp;
        index += 1;
        v += 1;
    }
    t[126] = t[127];
    for slot in &mut t {
        *slot = 10.0_f64.powf((*slot as f64) / 20.0_f64) as f32;
    }
    t
}

#[derive(Clone, Copy, Debug)]
pub struct ButterworthHp {
    pub gain: f32,
    pub a1: f32,
    pub a0: f32,
}

pub fn butterworth_high_pass(omega: f32) -> ButterworthHp {
    let omega2 = omega * omega;
    let two_root2_omega = ((2.0_f64 * 2.0_f64.sqrt()) as f32) * omega;
    let tmp = 1.0_f32 / ((4.0_f32 + omega2) + two_root2_omega);
    ButterworthHp {
        gain: 4.0_f32 * tmp,
        a1: (8.0_f32 - (2.0_f32 * omega2)) * tmp,
        a0: ((two_root2_omega - 4.0_f32) - omega2) * tmp,
    }
}

pub fn simple_lowpass_coeff(omega: f32) -> f32 {
    let c = (omega as f64).cos() as f32;
    let radicand = ((c * c) - (4.0_f32 * c)) + 3.0_f32;
    let root = (radicand as f64).sqrt() as f32;
    (2.0_f32 - c) - root
}

#[derive(Clone, Copy, Debug)]
pub struct FixedAuralParams {
    pub gain: f32,
    pub a1: f32,
    pub a0: f32,
    pub odd: f32,
    pub even: f32,
    pub wet: f32,
    pub dry: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct FixedLexParams {
    pub roomsize: f32,
    pub bandwidth: f32,
    pub one_minus_bandwidth: f32,
    pub damping: f32,
    pub one_minus_damping: f32,
    pub lat1: f32,
    pub lat3: f32,
    pub lat5: f32,
    pub pre_delay: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct FixedMaxiParams {
    pub release_beta: f32,
    pub target_level: f32,
    pub max_output: f32,
    pub max_delay: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct FixedParams {
    pub fs: f32,
    pub aural: FixedAuralParams,
    pub lex: FixedLexParams,
    pub maxi: FixedMaxiParams,
}

pub fn fixed_params(fs_in: f32) -> FixedParams {
    let fs = fs_in;
    let period = 1.0_f32 / fs;

    // c_play.h fixed MIDI indices
    const AURAL_TUNE: usize = 53;
    const ROOM_SIZE: usize = 64;
    const ROLLOFF: usize = 89;
    const DAMPING: usize = 81;
    const RELEASE_BETA: usize = 85;

    let two_pi_f = TWO_PI as f32;
    let omega_min = (two_pi_f * 500.0_f32) * period;
    let omega_max = (two_pi_f * 10000.0_f32) * period;
    let factor = ((omega_max / omega_min) as f64).powf(1.0 / (MIDI_MAX as f64)) as f32;
    let mut omega = omega_min;
    for _ in 1..=AURAL_TUNE {
        omega *= factor;
    }
    let hp = butterworth_high_pass(omega);

    let knob = exp_table(1.0_f32, 20.0_f32);
    let lowpass_at = |m: usize| -> f32 {
        let freq = knob[m] * 1.0e3_f32;
        simple_lowpass_coeff((two_pi_f * freq) * period)
    };
    let bandwidth = lowpass_at(ROLLOFF);
    let damping = lowpass_at(DAMPING);

    let tc = exp_table(0.1_f32, 100.0_f32)[RELEASE_BETA];
    let beta = (-(1.0_f32 / ((tc * 0.001_f32) * fs)) as f64).exp() as f32;

    let max_delay = ((fs * 0.00075_f32).trunc() as usize).clamp(1, 95);

    FixedParams {
        fs,
        aural: FixedAuralParams {
            gain: hp.gain,
            a1: hp.a1,
            a0: hp.a0,
            odd: 1.5_f32,
            even: 0.0_f32,
            wet: 0.377953_f32,
            dry: 0.622047_f32,
        },
        lex: FixedLexParams {
            roomsize: linear_table(0.5_f32, 1.5_f32)[ROOM_SIZE],
            bandwidth,
            one_minus_bandwidth: 1.0_f32 - bandwidth,
            damping,
            one_minus_damping: 1.0_f32 - damping,
            lat1: 0.75_f32,
            lat3: 0.625_f32,
            lat5: 0.70_f32,
            pre_delay: 1,
        },
        maxi: FixedMaxiParams {
            release_beta: beta,
            target_level: 0.32_f32,
            max_output: 0.966051_f32,
            max_delay,
        },
    }
}

pub struct StaticTables {
    pub fidelity: [f32; 128],
    pub ambience: [f32; 128],
    pub surround: [f32; 128],
    pub dynamic_boost: [f32; 128],
}

impl StaticTables {
    pub fn new() -> Self {
        let drive_max = ((TWO_PI / 4.0 * 1.8 * 2.0 * 0.75) as f32) * 0.8_f32;
        Self {
            fidelity: linear_table(0.0_f32, drive_max),
            ambience: exp_table(0.095_f32, 0.95_f32),
            surround: linear_table(0.0_f32, 1.0_f32 * 0.7_f32),
            dynamic_boost: maxi_boost_dsp_table(),
        }
    }
}

impl Default for StaticTables {
    fn default() -> Self {
        Self::new()
    }
}

pub fn bass_table(fs: f32) -> [BiquadCoeffs; 128] {
    let factor = 15.0_f32 / 127.0_f32;
    std::array::from_fn(|i| {
        let boost = (i as f32) * factor;
        calc_parametric(fs, 90.0_f32, boost, 2.5_f32)
    })
}

#[inline]
pub fn slider_to_midi(slider: f32) -> usize {
    let clamped = slider.clamp(0.0_f32, 10.0_f32);
    let knob = clamped / 10.0_f32;
    let raw = ((knob * 127.0_f32) + 0.5_f32).trunc();
    (raw as i32).clamp(0, MIDI_MAX as i32) as usize
}

#[inline]
pub fn midi_to_slider(midi: i32) -> f32 {
    let m = midi.clamp(0, MIDI_MAX as i32) as f32;
    (m / 127.0_f32) * 10.0_f32
}

#[derive(Clone, Copy, Debug)]
pub struct AuralParams {
    pub on: bool,
    pub drive: f32,
    pub odd: f32,
    pub even: f32,
    pub gain: f32,
    pub a1: f32,
    pub a0: f32,
    pub wet: f32,
    pub dry: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LexParams {
    pub on: bool,
    pub warped_midi: usize,
    pub decay: f32,
    pub lat6: f32,
    pub wet: f32,
    pub dry: f32,
    pub roomsize: f32,
    pub bandwidth: f32,
    pub one_minus_bandwidth: f32,
    pub damping: f32,
    pub one_minus_damping: f32,
    pub lat1: f32,
    pub lat3: f32,
    pub lat5: f32,
    pub pre_delay: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct WideParams {
    pub on: bool,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BassParams {
    pub on: bool,
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a2: f32,
    pub boost_db: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct MaxiParams {
    pub gain_boost: f32,
    pub gain_boost_db: f32,
    pub release_beta: f32,
    pub target_level: f32,
    pub max_output: f32,
    pub max_delay: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct PlayParams {
    pub aural: AuralParams,
    pub lex: LexParams,
    pub wide: WideParams,
    pub bass: BassParams,
    pub maxi: MaxiParams,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EffectSliders {
    pub fidelity: f32,
    pub ambience: f32,
    pub surround: f32,
    pub dynamic_boost: f32,
    pub bass: f32,
}

/// Computes exact Play chain parameters in default MUSIC2 mode.
pub fn derive_play_params(
    sliders: EffectSliders,
    fixed: &FixedParams,
    tables: &StaticTables,
    bass_tbl: &[BiquadCoeffs; 128],
) -> PlayParams {
    let m_fid = slider_to_midi(sliders.fidelity);
    let m_amb = slider_to_midi(sliders.ambience);
    let m_sur = slider_to_midi(sliders.surround);
    let m_dyn = slider_to_midi(sliders.dynamic_boost);
    let m_bass = slider_to_midi(sliders.bass);

    let drive = tables.fidelity[m_fid];

    // Ambience: MUSIC2 warp x0.34 (computed in f64 like JS `Math.trunc(f(m.ambience) * 0.34)`)
    let pc = (((m_amb as f32) as f64) * 0.34_f64).trunc() as usize;
    let roomsize = fixed.lex.roomsize;
    let decay = (tables.ambience[pc] as f64).powf(roomsize as f64) as f32;
    let lat6 = (decay + 0.15_f32).clamp(0.25_f32, 0.5_f32);
    let (wet, dry) = if pc > 40 {
        ((0.21_f64 * 1.3_f64) as f32, (0.69_f64 * 1.3_f64) as f32)
    } else {
        let wet_val = (((pc as f64) - 12.0_f64) * (1.0_f64 / 28.0_f64) * (0.21_f64 * 1.3_f64)) as f32;
        let dry_frac = (((40.0_f64 - (pc as f64)) * (1.0_f64 / 28.0_f64)) as f32) * ((1.0_f64 - 0.897_f64) as f32);
        (wet_val, 0.897_f32 + dry_frac)
    };
    let ambience_on = sliders.ambience != 0.0_f32 && m_amb > 12;

    // Dynamic Boost: MUSIC2 warp x1.8, clamp 127, then x0.7
    let mut pc_boost = (1.8_f32 * (m_dyn as f32)).trunc() as usize;
    if pc_boost > MIDI_MAX {
        pc_boost = MIDI_MAX;
    }
    if sliders.dynamic_boost == 0.0_f32 {
        pc_boost = 0;
    }
    pc_boost = ((pc_boost as f32) * 0.7_f32).trunc() as usize;
    let gain_boost = tables.dynamic_boost[pc_boost];
    let gain_boost_db = (20.0_f64 * (gain_boost as f64).log10()) as f32;

    let bass = bass_tbl[m_bass];

    PlayParams {
        aural: AuralParams {
            on: sliders.fidelity != 0.0_f32,
            drive,
            odd: fixed.aural.odd,
            even: fixed.aural.even,
            gain: fixed.aural.gain,
            a1: fixed.aural.a1,
            a0: fixed.aural.a0,
            wet: fixed.aural.wet,
            dry: fixed.aural.dry,
        },
        lex: LexParams {
            on: ambience_on,
            warped_midi: pc,
            decay,
            lat6,
            wet,
            dry,
            roomsize,
            bandwidth: fixed.lex.bandwidth,
            one_minus_bandwidth: fixed.lex.one_minus_bandwidth,
            damping: fixed.lex.damping,
            one_minus_damping: fixed.lex.one_minus_damping,
            lat1: fixed.lex.lat1,
            lat3: fixed.lex.lat3,
            lat5: fixed.lex.lat5,
            pre_delay: fixed.lex.pre_delay,
        },
        wide: WideParams {
            on: sliders.surround != 0.0_f32,
            intensity: tables.surround[m_sur],
        },
        bass: BassParams {
            on: sliders.bass != 0.0_f32,
            b0: bass.b0,
            b1: bass.b1,
            b2: bass.b2,
            a2: bass.a2,
            boost_db: bass.boost,
        },
        maxi: MaxiParams {
            gain_boost,
            gain_boost_db,
            release_beta: fixed.maxi.release_beta,
            target_level: fixed.maxi.target_level,
            max_output: fixed.maxi.max_output,
            max_delay: fixed.maxi.max_delay,
        },
    }
}
