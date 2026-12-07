//! DualWave cross-platform 1:1 FxSound-compatible DSP engine.
//!
//! Licensed under AGPL-3.0-or-later.

pub mod controls;
pub mod effects;
pub mod eq_stage;
pub mod pipeline;
pub mod preset_fac;
pub mod spectrum;

pub use eq_stage::{default_band_freqs, EqBandCount};
pub use pipeline::{AudioDspEngine, DspSettings, FxDspPipeline};
pub use preset_fac::{
    load_fac_file, parse_fac, sanitize_preset_name, serialize_fac, FacPreset,
    HeadphoneProfileStore, PresetError,
};
pub use spectrum::SpectrumSnapshot;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{derive_play_params, fixed_params, slider_to_midi, EffectSliders, StaticTables};
    use crate::eq_stage::{band_q, calc_parametric};

    fn assert_near(label: &str, actual: f32, expected: f32, tol: f32) {
        let diff = (actual - expected).abs();
        assert!(
            diff <= tol,
            "{label}: actual={actual}, expected={expected}, diff={diff} > tol={tol}"
        );
    }

    /// Mirrors `web/dsp-tutorial/tests/spot-values.js` verbatim.
    #[test]
    fn fxsound_spot_values_match_c_engine() {
        let fx = fixed_params(44100.0);
        assert_near("Aural tune gain", fx.aural.gain, 0.839410, 5e-6);
        assert_near("Aural tune a1", fx.aural.a1, 1.652862, 5e-6);
        assert_near("Aural tune a0", fx.aural.a0, -0.704777, 5e-6);
        assert_eq!(fx.maxi.max_delay, 33);
        assert_near("Maximizer release beta", fx.maxi.release_beta, 0.997776, 5e-6);
        assert_near("Lex roomsize", fx.lex.roomsize, 1.003937, 5e-6);

        let pipe = FxDspPipeline::new(44100, 2);
        assert_eq!(pipe.lex_master_len(), 38040);

        let tables = StaticTables::new();
        let bass_tbl = controls::bass_table(44100.0);
        let bass5 = derive_play_params(
            EffectSliders {
                bass: 5.0,
                ..Default::default()
            },
            &fx,
            &tables,
            &bass_tbl,
        )
        .bass;
        assert_near("Bass slider 5 boost dB", bass5.boost_db, 64.0 * 15.0 / 127.0, 1e-5);

        let bass68 = calc_parametric(44100.0, 90.0, 68.0_f32 * (15.0_f32 / 127.0_f32), 2.5);
        assert_near("Bass MIDI 68 b0", bass68.b0, 1.00322233, 5e-7);
        assert_near("Bass MIDI 68 b1", bass68.b1, -1.99559883, 5e-7);
        assert_near("Bass MIDI 68 b2", bass68.b2, 0.99254058, 5e-7);
        assert_near("Bass MIDI 68 a2", bass68.a2, 0.99576291, 5e-7);

        let expected_boost_db = [0.0, 1.6, 3.1, 4.7, 6.6, 10.0, 11.6, 11.6, 11.6, 11.6, 11.6];
        for (s, &exp_db) in expected_boost_db.iter().enumerate() {
            let p = derive_play_params(
                EffectSliders {
                    dynamic_boost: s as f32,
                    ..Default::default()
                },
                &fx,
                &tables,
                &bass_tbl,
            );
            let rounded = (p.maxi.gain_boost_db * 10.0).round() / 10.0;
            assert_near(&format!("Dynamic Boost slider {s}"), rounded, exp_db, 0.051);
        }

        assert_near("10-band base Q", band_q(10, 1.0), 1.5976, 1e-4);
        assert_eq!(slider_to_midi(3.0), 38);
    }

    #[test]
    fn true_bypass_vs_fxsound_neutral_behavior() {
        let mut input = vec![0.0_f32; 480 * 2];
        for i in 0..480 {
            let v = (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48000.0).sin() * 0.5;
            input[2 * i] = v;
            input[2 * i + 1] = v;
        }

        // True bypass when power=false & true_bypass_when_off=true
        let mut pipe = FxDspPipeline::new(48000, 2);
        let mut s = DspSettings::default();
        s.power = false;
        s.true_bypass_when_off = true;
        s.master_gain_db = 12.0;
        pipe.apply_params(&s);
        let mut buf = input.clone();
        pipe.process_interleaved(&mut buf);
        assert_eq!(buf, input);

        // Power on with all 0 sliders: Maximizer caps peak <= 0.966051 and introduces 0.75ms delay
        let mut pipe2 = FxDspPipeline::new(44100, 2);
        let mut hot = vec![1.5_f32; 441 * 2];
        pipe2.process_interleaved(&mut hot);
        // First 33 frames (0.75ms @ 44.1kHz) are lookahead delay zeros
        for i in 0..33 {
            assert_eq!(hot[2 * i], 0.0);
        }
        let max_peak = hot.iter().fold(0.0_f32, |m, &v| m.max(v.abs()));
        assert!(max_peak <= 0.966052, "max_peak={max_peak}");
    }

    #[test]
    fn fac_roundtrip_and_band_remapping() {
        let mut settings = DspSettings::default();
        settings.clarity = 5.0;
        settings.surround = 2.0;
        settings.ambience = 3.0;
        settings.dynamic_boost = 6.0;
        settings.bass_boost = 7.0;
        settings.band_gains_db = vec![2.0, 1.0, 0.0, -1.0, -2.0, 0.0, 1.0, 2.0, 3.0, 1.0];

        let serialized = serialize_fac("My:Test*Preset", &settings).unwrap();
        let parsed = parse_fac(&serialized).unwrap();
        assert_eq!(parsed.name, "MyTestPreset");
        assert_eq!(parsed.band_freqs_hz.len(), 10);
        assert_eq!(parsed.band_gains_db, settings.band_gains_db);

        // Apply 10-band preset to a 15-band target: frequency grid stays ISO 15-band, gains remap
        let mut target15 = DspSettings::default();
        target15.set_num_bands(EqBandCount::Bands15);
        let orig_freqs = target15.band_freqs_hz.clone();
        parsed.apply_to(&mut target15);
        assert_eq!(target15.band_freqs_hz, orig_freqs);
        assert_eq!(target15.band_gains_db.len(), 15);
    }

    #[test]
    fn real_installed_fac_files_parse_if_present() {
        let dir = std::path::Path::new(r"C:\Program Files\FxSound LLC\FxSound\Factsoft");
        if !dir.exists() {
            return;
        }
        let mut parsed_count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("fac") {
                let preset = load_fac_file(&path).expect("installed .fac should parse");
                assert!(!preset.name.is_empty());
                assert_eq!(preset.band_freqs_hz.len(), 10);
                parsed_count += 1;
            }
        }
        assert!(parsed_count >= 10, "expected >= 10 presets, got {parsed_count}");
    }

    #[test]
    fn spectrum_responds_to_sine_wave() {
        let mut pipe = FxDspPipeline::new(48000, 2);
        let snap = pipe.spectrum_snapshot();
        let mut buf = vec![0.0_f32; 4800 * 2];
        for i in 0..4800 {
            let v = (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 48000.0).sin() * 0.6;
            buf[2 * i] = v;
            buf[2 * i + 1] = v;
        }
        for chunk in buf.chunks_mut(480 * 2) {
            pipe.process_interleaved(chunk);
        }
        let mut bands = [0.0_f32; 10];
        snap.load(&mut bands);
        // Band 5 (~1360Hz) and Band 4 (~735Hz) should dominate over Band 0 (62.5Hz) and Band 9 (16kHz)
        let mid_max = bands[4].max(bands[5]);
        assert!(mid_max > 0.4, "mid_max={mid_max}, bands={bands:?}");
        assert!(mid_max > bands[0] + 0.2, "bands={bands:?}");
        assert!(mid_max > bands[9] + 0.2, "bands={bands:?}");
    }
}
