//! Top-level FxSound-compatible DSP pipeline implementing `AudioDspEngine`.
//! Licensed under AGPL-3.0-or-later.

use serde::{Deserialize, Serialize};

use crate::controls::{
    bass_table, derive_play_params, fixed_params, EffectSliders, FixedParams, PlayParams,
    StaticTables,
};
use crate::effects::play::PlayChain;
use crate::eq_stage::{default_band_freqs, remap_gains, BiquadCoeffs, EqBandCount, EqStage};
use crate::spectrum::{SpectrumAnalyzer, SpectrumSnapshot};

/// Pluggable DSP engine trait isolating the rest of DualWave from AGPL DSP internals.
pub trait AudioDspEngine: Send {
    fn set_format(&mut self, sample_rate: u32, channels: usize);
    /// Processes interleaved float32 PCM in place. Lock-free and allocation-free on hot path.
    fn process_interleaved(&mut self, buffer: &mut [f32]);
    fn apply_params(&mut self, settings: &DspSettings);
    fn read_spectrum(&self, out_bands: &mut [f32; 10]);
    fn reset(&mut self);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DspSettings {
    pub power: bool,
    /// When `power == false`:
    /// - `true`: true zero-latency pass-through (recommended for DualWave everyday use)
    /// - `false`: strict FxSound behavior (runs Master Gain only when `eq_enabled == true`)
    pub true_bypass_when_off: bool,
    pub eq_enabled: bool,
    pub num_bands: EqBandCount,
    pub band_freqs_hz: Vec<f32>,
    pub band_gains_db: Vec<f32>,
    /// Filter Q multiplier (1.0..=3.0).
    pub filter_q: f32,
    /// Master gain in dB (-20.0..=+20.0).
    pub master_gain_db: f32,
    /// Attenuation-only balance in dB (-20.0..=+20.0).
    pub balance_db: f32,
    /// Normalization target in dB (0.0 disables).
    pub normalization_db: f32,
    /// Adaptive Volume Leveling control (0.0..=4.0).
    pub volume_leveling: f32,
    /// Clarity / Fidelity slider (0.0..=10.0).
    pub clarity: f32,
    /// Ambience / Lex reverb slider (0.0..=10.0).
    pub ambience: f32,
    /// Surround / Mid-Side widener slider (0.0..=10.0).
    pub surround: f32,
    /// Dynamic Boost / Maximizer slider (0.0..=10.0).
    pub dynamic_boost: f32,
    /// Bass Boost (90Hz Q=2.5) slider (0.0..=10.0).
    pub bass_boost: f32,
}

impl Default for DspSettings {
    fn default() -> Self {
        Self {
            power: true,
            true_bypass_when_off: true,
            eq_enabled: true,
            num_bands: EqBandCount::Bands10,
            band_freqs_hz: default_band_freqs(10),
            band_gains_db: vec![0.0; 10],
            filter_q: 1.0,
            master_gain_db: 0.0,
            balance_db: 0.0,
            normalization_db: 0.0,
            volume_leveling: 0.0,
            clarity: 0.0,
            ambience: 0.0,
            surround: 0.0,
            dynamic_boost: 0.0,
            bass_boost: 0.0,
        }
    }
}

impl DspSettings {
    /// Switches EQ band count, preserving relative curve via FxSound gain remapping.
    pub fn set_num_bands(&mut self, bands: EqBandCount) {
        let new_n = bands.as_usize();
        self.num_bands = bands;
        self.band_gains_db = remap_gains(&self.band_gains_db, new_n);
        self.band_freqs_hz = default_band_freqs(new_n);
    }

    pub fn builtin_presets() -> Vec<(&'static str, DspSettings)> {
        let flat = DspSettings::default();

        let mut general = flat.clone();
        general.clarity = 3.9;
        general.surround = 1.6;
        general.dynamic_boost = 4.7;
        general.bass_boost = 4.7;
        general.band_gains_db = vec![0.0, 0.0, 1.0, 2.0, 0.0, -1.0, 0.0, -1.0, -2.0, 0.0];

        let mut music = flat.clone();
        music.clarity = 3.9;
        music.surround = 2.8;
        music.ambience = 2.8;
        music.dynamic_boost = 1.6;
        music.bass_boost = 4.7;
        music.band_gains_db = vec![0.0, 2.0, 2.0, 1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 2.0];

        let mut gaming = flat.clone();
        gaming.clarity = 5.5;
        gaming.surround = 5.0;
        gaming.ambience = 2.0;
        gaming.dynamic_boost = 6.0;
        gaming.bass_boost = 4.0;
        gaming.band_gains_db = vec![2.0, 1.0, -1.0, 0.0, 1.0, 2.0, 3.0, 3.0, 2.0, 1.0];

        let mut movies = flat.clone();
        movies.clarity = 4.5;
        movies.surround = 6.0;
        movies.ambience = 3.5;
        movies.dynamic_boost = 5.0;
        movies.bass_boost = 5.5;
        movies.volume_leveling = 1.5;
        movies.band_gains_db = vec![2.0, 2.0, 1.0, 0.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0];

        let mut voice = flat.clone();
        voice.clarity = 6.0;
        voice.dynamic_boost = 3.5;
        voice.volume_leveling = 2.0;
        voice.band_gains_db = vec![-4.0, -2.0, 0.0, 2.0, 3.0, 4.0, 3.0, 2.0, 0.0, -2.0];

        let mut bass = flat.clone();
        bass.clarity = 3.0;
        bass.dynamic_boost = 4.0;
        bass.bass_boost = 8.0;
        bass.band_gains_db = vec![5.0, 4.0, 2.0, 0.0, -1.0, 0.0, 0.0, 1.0, 1.0, 1.0];

        vec![
            ("Default", flat),
            ("General", general),
            ("Music", music),
            ("Gaming", gaming),
            ("Movies", movies),
            ("Voice", voice),
            ("Bass Boost", bass),
        ]
    }
}

pub struct FxDspPipeline {
    sample_rate: u32,
    channels: usize,
    settings: DspSettings,
    fixed: FixedParams,
    tables: StaticTables,
    bass_tbl: [BiquadCoeffs; 128],
    play_params: PlayParams,
    eq_stage: EqStage,
    play_front: PlayChain,
    play_center_sub: Option<PlayChain>,
    play_rear: Option<PlayChain>,
    play_side: Option<PlayChain>,
    scratch: Vec<f32>,
    spectrum: SpectrumAnalyzer,
}

impl FxDspPipeline {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = sample_rate.max(8000);
        let fs = sr as f32;
        let fixed = fixed_params(fs);
        let tables = StaticTables::new();
        let bass_tbl = bass_table(fs);
        let settings = DspSettings::default();
        let play_params = derive_play_params(EffectSliders::default(), &fixed, &tables, &bass_tbl);
        let mut eq_stage = EqStage::new(fs);
        eq_stage.configure(
            &settings.band_freqs_hz,
            &settings.band_gains_db,
            settings.filter_q,
            settings.master_gain_db,
            settings.balance_db,
            settings.normalization_db,
            settings.volume_leveling,
        );
        let play_front = PlayChain::new(fs, fixed.lex.roomsize);

        let mut pipe = Self {
            sample_rate: sr,
            channels: channels.clamp(1, 8),
            settings,
            fixed,
            tables,
            bass_tbl,
            play_params,
            eq_stage,
            play_front,
            play_center_sub: None,
            play_rear: None,
            play_side: None,
            scratch: vec![0.0_f32; 8192 * 2],
            spectrum: SpectrumAnalyzer::new(fs),
        };
        pipe.ensure_multichannel_chains();
        pipe
    }

    pub fn spectrum_snapshot(&self) -> SpectrumSnapshot {
        self.spectrum.snapshot_handle()
    }

    pub fn settings(&self) -> &DspSettings {
        &self.settings
    }

    pub fn current_eq_q(&self) -> f32 {
        self.eq_stage.current_q()
    }

    pub fn current_leveling_gain(&self) -> f32 {
        self.eq_stage.current_leveling_gain()
    }

    pub fn play_params(&self) -> &PlayParams {
        &self.play_params
    }

    pub fn lex_master_len(&self) -> usize {
        self.play_front.lex_master_len()
    }

    fn ensure_multichannel_chains(&mut self) {
        let fs = self.sample_rate as f32;
        let rs = self.fixed.lex.roomsize;
        if self.channels >= 4 && self.play_rear.is_none() {
            self.play_rear = Some(PlayChain::new(fs, rs));
        }
        if self.channels >= 6 && self.play_center_sub.is_none() {
            self.play_center_sub = Some(PlayChain::new(fs, rs));
        }
        if self.channels >= 8 && self.play_side.is_none() {
            self.play_side = Some(PlayChain::new(fs, rs));
        }
    }

    fn process_play_multichannel(&mut self, buf: &mut [f32]) {
        let ch = self.channels;
        let frames = buf.len() / ch;
        if frames == 0 {
            return;
        }
        let needed = frames * 2;
        if self.scratch.len() < needed {
            // Only happens if caller exceeds initial 8192-frame preallocation
            self.scratch.resize(needed, 0.0);
        }

        if ch == 1 {
            for i in 0..frames {
                let s = buf[i];
                self.scratch[2 * i] = s;
                self.scratch[2 * i + 1] = s;
            }
            self.play_front
                .process_stereo(&mut self.scratch[..needed], &self.play_params);
            for i in 0..frames {
                buf[i] = self.scratch[2 * i];
            }
            return;
        }

        // Front L/R (channels 0, 1) - always processed
        for i in 0..frames {
            self.scratch[2 * i] = buf[i * ch];
            self.scratch[2 * i + 1] = buf[i * ch + 1];
        }
        self.play_front
            .process_stereo(&mut self.scratch[..needed], &self.play_params);
        for i in 0..frames {
            buf[i * ch] = self.scratch[2 * i];
            buf[i * ch + 1] = self.scratch[2 * i + 1];
        }

        // Helper for optional surround pairs (skip silent groups per FxSound §4.2)
        let mut process_pair = |c0: usize, c1: usize, chain: &mut Option<PlayChain>| {
            let Some(ref mut play) = chain else {
                return;
            };
            let mut nonzero = false;
            for i in 0..frames {
                let a = buf[i * ch + c0];
                let b = buf[i * ch + c1];
                if a != 0.0 || b != 0.0 {
                    nonzero = true;
                }
                self.scratch[2 * i] = a;
                self.scratch[2 * i + 1] = b;
            }
            if !nonzero {
                return;
            }
            play.process_stereo(&mut self.scratch[..needed], &self.play_params);
            for i in 0..frames {
                buf[i * ch + c0] = self.scratch[2 * i];
                buf[i * ch + c1] = self.scratch[2 * i + 1];
            }
        };

        if ch == 4 {
            process_pair(2, 3, &mut self.play_rear);
        } else if ch >= 6 {
            process_pair(2, 3, &mut self.play_center_sub);
            process_pair(4, 5, &mut self.play_rear);
            if ch == 8 {
                process_pair(6, 7, &mut self.play_side);
            }
        }
    }
}

impl AudioDspEngine for FxDspPipeline {
    fn set_format(&mut self, sample_rate: u32, channels: usize) {
        let sr = sample_rate.max(8000);
        let ch = channels.clamp(1, 8);
        let sr_changed = sr != self.sample_rate;
        self.sample_rate = sr;
        self.channels = ch;
        if sr_changed {
            let fs = sr as f32;
            self.fixed = fixed_params(fs);
            self.bass_tbl = bass_table(fs);
            self.eq_stage.set_sample_rate(fs);
            self.play_front = PlayChain::new(fs, self.fixed.lex.roomsize);
            self.play_center_sub = None;
            self.play_rear = None;
            self.play_side = None;
            self.spectrum.set_sample_rate(fs);
            let s = self.settings.clone();
            self.apply_params(&s);
        }
        self.ensure_multichannel_chains();
    }

    fn apply_params(&mut self, settings: &DspSettings) {
        self.settings = settings.clone();
        self.eq_stage.configure(
            &settings.band_freqs_hz,
            &settings.band_gains_db,
            settings.filter_q,
            settings.master_gain_db,
            settings.balance_db,
            settings.normalization_db,
            settings.volume_leveling,
        );
        self.play_params = derive_play_params(
            EffectSliders {
                fidelity: settings.clarity,
                ambience: settings.ambience,
                surround: settings.surround,
                dynamic_boost: settings.dynamic_boost,
                bass: settings.bass_boost,
            },
            &self.fixed,
            &self.tables,
            &self.bass_tbl,
        );
    }

    fn process_interleaved(&mut self, buffer: &mut [f32]) {
        if buffer.is_empty() {
            return;
        }
        if self.settings.power {
            if self.settings.eq_enabled {
                self.eq_stage.process(buffer, self.channels);
            }
            if self.channels == 2 {
                self.play_front.process_stereo(buffer, &self.play_params);
            } else {
                self.process_play_multichannel(buffer);
            }
        } else if !self.settings.true_bypass_when_off && self.settings.eq_enabled {
            self.eq_stage.process_master_gain_only(buffer);
        }
        self.spectrum.analyze(buffer, self.channels);
    }

    fn read_spectrum(&self, out_bands: &mut [f32; 10]) {
        self.spectrum.read_bands(out_bands);
    }

    fn reset(&mut self) {
        self.eq_stage.reset_state();
        self.play_front.reset();
        if let Some(c) = &mut self.play_center_sub {
            c.reset();
        }
        if let Some(c) = &mut self.play_rear {
            c.reset();
        }
        if let Some(c) = &mut self.play_side {
            c.reset();
        }
        self.spectrum.reset();
    }
}
