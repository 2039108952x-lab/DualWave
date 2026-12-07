//! Offline CLI runner for golden sample-by-sample parity tests against FxSound's reference engine.
//! Usage: golden_runner <input.f32> <output.f32> <sample_rate> <block_frames> <settings_json>

use std::env;
use std::fs;
use std::process;

use dsp_engine::{AudioDspEngine, DspSettings, FxDspPipeline};
use serde::Deserialize;

#[derive(Deserialize, Default)]
struct GoldenArgs {
    power: Option<bool>,
    eq: Option<bool>,
    gains: Option<Vec<f32>>,
    #[serde(rename = "qMultiplier")]
    q_multiplier: Option<f32>,
    #[serde(rename = "masterGainDb")]
    master_gain_db: Option<f32>,
    #[serde(rename = "balanceDb")]
    balance_db: Option<f32>,
    #[serde(rename = "normalizationDb")]
    normalization_db: Option<f32>,
    #[serde(rename = "volumeLeveling")]
    volume_leveling: Option<f32>,
    fidelity: Option<f32>,
    ambience: Option<f32>,
    surround: Option<f32>,
    #[serde(rename = "dynamicBoost")]
    dynamic_boost: Option<f32>,
    bass: Option<f32>,
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 6 {
        eprintln!("Usage: golden_runner <in.f32> <out.f32> <fs> <block_frames> <settings_json>");
        process::exit(2);
    }

    let in_path = &args[1];
    let out_path = &args[2];
    let fs: u32 = args[3].parse().expect("valid sample rate");
    let block_frames: usize = args[4].parse().expect("valid block_frames");
    let parsed: GoldenArgs = serde_json::from_str(&args[5]).expect("valid settings json");

    let raw = fs::read(in_path).expect("read input f32");
    assert_eq!(raw.len() % 4, 0, "input bytes must be multiple of 4");
    let mut samples: Vec<f32> = raw
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();

    let mut settings = DspSettings::default();
    settings.true_bypass_when_off = false; // strict FxSound power-off semantics
    if let Some(v) = parsed.power {
        settings.power = v;
    }
    if let Some(v) = parsed.eq {
        settings.eq_enabled = v;
    }
    if let Some(g) = parsed.gains {
        settings.band_gains_db = g;
    }
    if let Some(v) = parsed.q_multiplier {
        settings.filter_q = v;
    }
    if let Some(v) = parsed.master_gain_db {
        settings.master_gain_db = v;
    }
    if let Some(v) = parsed.balance_db {
        settings.balance_db = v;
    }
    if let Some(v) = parsed.normalization_db {
        settings.normalization_db = v;
    }
    if let Some(v) = parsed.volume_leveling {
        settings.volume_leveling = v;
    }
    if let Some(v) = parsed.fidelity {
        settings.clarity = v;
    }
    if let Some(v) = parsed.ambience {
        settings.ambience = v;
    }
    if let Some(v) = parsed.surround {
        settings.surround = v;
    }
    if let Some(v) = parsed.dynamic_boost {
        settings.dynamic_boost = v;
    }
    if let Some(v) = parsed.bass {
        settings.bass_boost = v;
    }

    let mut pipe = FxDspPipeline::new(fs, 2);
    pipe.apply_params(&settings);

    let chunk_samples = block_frames * 2;
    for chunk in samples.chunks_mut(chunk_samples) {
        pipe.process_interleaved(chunk);
    }

    let mut out_bytes = Vec::with_capacity(samples.len() * 4);
    for s in samples {
        out_bytes.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(out_path, out_bytes).expect("write output f32");
}
