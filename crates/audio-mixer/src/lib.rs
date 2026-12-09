//! DualWave dual-mode arbitration state machine, equal-power mixer, jitter buffer, and codec pipeline.
//! Licensed under AGPL-3.0-or-later.

pub mod arbiter;
pub mod codec;
pub mod jitter;
pub mod mixer;

pub use arbiter::{ActivityPhase, ArbiterConfig, ArbiterEvent, ArbiterOutput, DualModeArbiter};
pub use codec::{
    compute_rms_db, decode_audio, decode_ima_adpcm_stereo, decode_pcm16, decode_pcm24,
    encode_audio, encode_ima_adpcm_stereo, encode_pcm16, encode_pcm24, CodecError,
};
pub use jitter::{AdaptiveJitterBuffer, JitterStats};
pub use mixer::AudioMixer;

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{ArbitrationPolicy, CodecId, DualMode, DuckingConfig};

    #[test]
    fn mode1_filters_short_beep_and_preempts_sustained_audio() {
        let mut cfg = ArbiterConfig::default();
        cfg.debounce_ms = 350;
        cfg.release_ms = 1800;
        cfg.auto_pause_displaced = true;
        let mut arb = DualModeArbiter::new(cfg);

        const PC: u32 = 1;
        const PHONE: u32 = 2;

        // PC plays continuously for 500ms -> becomes active
        let mut out = arb.tick(0, &[(PC, -20.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, None);
        out = arb.tick(400, &[(PC, -20.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, Some(PC));

        // Phone plays a 200ms notification beep -> must NOT preempt PC!
        out = arb.tick(500, &[(PC, -20.0), (PHONE, -18.0)]);
        assert_eq!(out.active_device_id, Some(PC));
        out = arb.tick(700, &[(PC, -20.0), (PHONE, -18.0)]);
        assert_eq!(out.active_device_id, Some(PC));
        out = arb.tick(750, &[(PC, -20.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, Some(PC));

        // Phone plays a Bilibili video for 400ms -> MUST preempt PC & emit PauseDisplaced(PC)!
        arb.tick(1000, &[(PC, -20.0), (PHONE, -18.0)]);
        out = arb.tick(1400, &[(PC, -20.0), (PHONE, -18.0)]);
        assert_eq!(out.active_device_id, Some(PHONE));
        assert!(out.events.contains(&ArbiterEvent::PauseDisplaced { device_id: PC }));
        assert_eq!(out.target_gains[&PHONE], 1.0);
        assert_eq!(out.target_gains[&PC], 0.0);

        // Phone stops playing; stays in cooldown for 1000ms, releases after 1800ms
        out = arb.tick(2000, &[(PC, -90.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, Some(PHONE));
        out = arb.tick(3900, &[(PC, -90.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, None);
    }

    #[test]
    fn mode1_first_hold_and_primary_priority_policies() {
        const PC: u32 = 1;
        const PHONE: u32 = 2;

        // FirstHold: Phone cannot interrupt active PC until PC stops for release_ms
        let mut cfg = ArbiterConfig {
            mode: DualMode::Exclusive,
            policy: ArbitrationPolicy::FirstHold,
            debounce_ms: 100,
            release_ms: 500,
            ..Default::default()
        };
        let mut arb = DualModeArbiter::new(cfg.clone());
        arb.tick(0, &[(PC, -20.0), (PHONE, -90.0)]);
        let out = arb.tick(150, &[(PC, -20.0), (PHONE, -90.0)]);
        assert_eq!(out.active_device_id, Some(PC));

        arb.tick(200, &[(PC, -20.0), (PHONE, -15.0)]);
        let out = arb.tick(500, &[(PC, -20.0), (PHONE, -15.0)]);
        assert_eq!(out.active_device_id, Some(PC));

        // PrimaryPriority(PC): PC always wins over active Phone
        cfg.policy = ArbitrationPolicy::PrimaryPriority(PC);
        let mut arb2 = DualModeArbiter::new(cfg);
        arb2.tick(0, &[(PC, -90.0), (PHONE, -20.0)]);
        let out = arb2.tick(150, &[(PC, -90.0), (PHONE, -20.0)]);
        assert_eq!(out.active_device_id, Some(PHONE));

        arb2.tick(300, &[(PC, -20.0), (PHONE, -20.0)]);
        let out = arb2.tick(450, &[(PC, -20.0), (PHONE, -20.0)]);
        assert_eq!(out.active_device_id, Some(PC));
    }

    #[test]
    fn mode2_simultaneous_mix_with_auto_ducking() {
        const PC: u32 = 1;
        const PHONE: u32 = 2;
        let cfg = ArbiterConfig {
            mode: DualMode::SimultaneousMix,
            debounce_ms: 100,
            ducking: DuckingConfig {
                enabled: true,
                trigger_device_id: Some(PHONE),
                duck_gain: 0.30,
                attack_ms: 50,
                hold_ms: 200,
                release_ms: 100,
            },
            ..Default::default()
        };
        let mut arb = DualModeArbiter::new(cfg);
        arb.set_channel_volume(PC, 1.0, false);
        arb.set_channel_volume(PHONE, 0.8, false);

        // Phone becomes active -> PC ducks down to 0.30
        arb.tick(0, &[(PC, -20.0), (PHONE, -20.0)]);
        arb.tick(120, &[(PC, -20.0), (PHONE, -20.0)]);
        let out = arb.tick(220, &[(PC, -20.0), (PHONE, -20.0)]);
        assert!((out.target_gains[&PHONE] - 0.8).abs() < 1e-4);
        assert!((out.target_gains[&PC] - 0.30).abs() < 1e-4);

        // Phone stops; after hold_ms + release_ms PC recovers to 1.0
        arb.tick(300, &[(PC, -20.0), (PHONE, -90.0)]);
        let out = arb.tick(700, &[(PC, -20.0), (PHONE, -90.0)]);
        assert!((out.target_gains[&PC] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn mode2_multi_device_any_remote_and_priority_ducking() {
        const HUB: u32 = 1;
        const DEV_B: u32 = 2;
        const DEV_C: u32 = 3;

        // Default `trigger_device_id: None`: any remote source ducks ONLY Hub local audio
        let cfg = ArbiterConfig {
            mode: DualMode::SimultaneousMix,
            debounce_ms: 80,
            ducking: DuckingConfig {
                enabled: true,
                trigger_device_id: None,
                duck_gain: 0.30,
                attack_ms: 40,
                hold_ms: 150,
                release_ms: 80,
            },
            ..Default::default()
        };
        let mut arb = DualModeArbiter::new_with_local(HUB, cfg);
        arb.set_channel_volume(HUB, 1.0, false);
        arb.set_channel_volume(DEV_B, 1.0, false);
        arb.set_channel_volume(DEV_C, 0.9, false);

        arb.tick(0, &[(HUB, -18.0), (DEV_B, -90.0), (DEV_C, -20.0)]);
        arb.tick(100, &[(HUB, -18.0), (DEV_B, -90.0), (DEV_C, -20.0)]);
        let out = arb.tick(180, &[(HUB, -18.0), (DEV_B, -90.0), (DEV_C, -20.0)]);
        assert!((out.target_gains[&HUB] - 0.30).abs() < 1e-4, "Hub should duck when DEV_C speaks");
        assert!((out.target_gains[&DEV_C] - 0.9).abs() < 1e-4);
        assert!((out.target_gains[&DEV_B] - 1.0).abs() < 1e-4);

        // Priority mode (`trigger_device_id: Some(DEV_B)`): DEV_B ducks BOTH Hub and DEV_C
        let mut cfg2 = arb.config().clone();
        cfg2.ducking.trigger_device_id = Some(DEV_B);
        arb.set_config(cfg2);
        arb.tick(200, &[(HUB, -18.0), (DEV_B, -16.0), (DEV_C, -20.0)]);
        arb.tick(320, &[(HUB, -18.0), (DEV_B, -16.0), (DEV_C, -20.0)]);
        let out2 = arb.tick(400, &[(HUB, -18.0), (DEV_B, -16.0), (DEV_C, -20.0)]);
        assert!((out2.target_gains[&DEV_B] - 1.0).abs() < 1e-4);
        assert!((out2.target_gains[&HUB] - 0.30).abs() < 1e-4);
        assert!((out2.target_gains[&DEV_C] - 0.27).abs() < 1e-4);
    }

    #[test]
    fn ima_adpcm_and_jitter_plc_roundtrip() {
        let frames = 480; // 10ms @ 48kHz
        let mut sine = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            let t = (i as f32) / 48000.0;
            sine[2 * i] = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5;
            sine[2 * i + 1] = (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.4;
        }

        let mut encoded = Vec::new();
        encode_audio(CodecId::ImaAdpcm, &sine, &mut encoded).unwrap();
        assert_eq!(encoded.len(), 8 + frames - 1); // ~4x compression vs 1920B PCM16

        let mut decoded = Vec::new();
        decode_audio(CodecId::ImaAdpcm, &encoded, &mut decoded).unwrap();
        assert_eq!(decoded.len(), sine.len());

        // Compute SNR > 25 dB
        let mut sig_pow = 0.0_f64;
        let mut err_pow = 0.0_f64;
        for (&a, &b) in sine.iter().zip(decoded.iter()) {
            sig_pow += (a as f64).powi(2);
            err_pow += ((a - b) as f64).powi(2);
        }
        let snr_db = 10.0 * (sig_pow / err_pow.max(1e-12)).log10();
        assert!(snr_db > 25.0, "IMA-ADPCM SNR too low: {snr_db:.2} dB");

        // Jitter buffer real-time simulation with 5% packet loss -> continuous output via PLC
        let mut jb = AdaptiveJitterBuffer::new(2, 6, frames * 2);
        let mut out = Vec::new();
        let mut non_empty = 0;
        // Prime 2 packets first
        jb.push(0, decoded.clone());
        jb.push(1, decoded.clone());
        for seq in 2..42u32 {
            if seq != 10 && seq != 25 {
                jb.push(seq, decoded.clone());
            }
            if jb.pop_into(&mut out) {
                non_empty += 1;
            }
        }
        assert!(non_empty >= 39, "non_empty={non_empty}");
        assert!(jb.stats().lost >= 2);
    }

    #[test]
    fn mixer_end_to_end_mix_and_dsp_limits_peaks() {
        let mut cfg = ArbiterConfig::default();
        cfg.mode = DualMode::SimultaneousMix;
        let mut mixer = AudioMixer::new(48000, 1, cfg);
        let mut pcm = vec![0.8_f32; 480 * 2];
        let mut enc = Vec::new();
        encode_audio(CodecId::Pcm16, &pcm, &mut enc).unwrap();
        for seq in 0..4u32 {
            mixer.ingest_remote_packet(2, seq, CodecId::Pcm16, -2.0, false, &enc);
        }
        for _ in 0..4 {
            pcm.fill(0.8_f32);
            mixer.process_mix_block(&mut pcm);
            let peak = pcm.iter().fold(0.0_f32, |m, &v| m.max(v.abs()));
            assert!(peak <= 0.966052, "Maximizer must cap summed mix peak <= -0.3dBFS, got {peak}");
        }
    }

    #[test]
    fn pcm24_studio_lossless_roundtrip_and_mismatched_fifo_continuity() {
        // 1. Verify 24-bit PCM achieves > 135 dB SNR (studio lossless)
        let frames = 192; // 4ms @ 48kHz -> 1152B payload (< 1200B MTU)
        let mut sine = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            let t = (i as f32) / 48000.0;
            sine[2 * i] = (2.0 * std::f32::consts::PI * 997.0 * t).sin() * 0.7;
            sine[2 * i + 1] = (2.0 * std::f32::consts::PI * 1480.0 * t).sin() * 0.6;
        }
        let mut enc = Vec::new();
        encode_audio(CodecId::Pcm24, &sine, &mut enc).unwrap();
        assert_eq!(enc.len(), frames * 2 * 3); // 1152 bytes

        let mut dec = Vec::new();
        decode_audio(CodecId::Pcm24, &enc, &mut dec).unwrap();
        let mut sig_pow = 0.0_f64;
        let mut err_pow = 0.0_f64;
        for (&a, &b) in sine.iter().zip(dec.iter()) {
            sig_pow += (a as f64).powi(2);
            err_pow += ((a - b) as f64).powi(2);
        }
        let snr_db = 10.0 * (sig_pow / err_pow.max(1e-18)).log10();
        assert!(snr_db > 130.0, "PCM24 SNR unexpectedly low: {snr_db:.2} dB");

        // 2. Verify mismatched packet size (192 frames) -> render block size (512 frames)
        // produces continuous audio with ZERO zero-padding gaps!
        let mut cfg = ArbiterConfig::default();
        cfg.mode = DualMode::SimultaneousMix;
        let mut mixer = AudioMixer::new(48000, 1, cfg);
        let mut flat = dsp_engine::DspSettings::default();
        flat.power = false;
        mixer.apply_dsp_settings(&flat);
        mixer.set_latency_tier(protocol::LatencyTier::EsportsLowLatency);

        // Push 16 packets of 192 frames (3072 frames total = 64ms) with continuous 440Hz tone
        let mut sample_idx = 0usize;
        for seq in 1..=16u32 {
            let mut pkt = vec![0.0_f32; 192 * 2];
            for f in 0..192 {
                let t = (sample_idx as f32) / 48000.0;
                let v = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5;
                pkt[2 * f] = v;
                pkt[2 * f + 1] = v;
                sample_idx += 1;
            }
            encode_audio(CodecId::Pcm24, &pkt, &mut enc).unwrap();
            mixer.ingest_remote_packet(2, seq, CodecId::Pcm24, -6.0, false, &enc);
        }

        // Render 4 blocks of 512 frames (2048 frames) — mismatching 192-frame packets!
        let mut rendered = Vec::new();
        for _ in 0..4 {
            let mut blk = vec![0.0_f32; 512 * 2];
            mixer.process_mix_block(&mut blk);
            rendered.extend_from_slice(&blk);
        }

        // After 20ms ramp (~960 frames), verify ZERO sudden discontinuity jumps (> 0.08/sample)
        let mut max_step = 0.0_f32;
        let mut min_rms_window = f32::MAX;
        for f in 1000..(2048 - 1) {
            let d = (rendered[2 * (f + 1)] - rendered[2 * f]).abs();
            if d > max_step {
                max_step = d;
            }
        }
        for w in (1000..1900).step_by(64) {
            let rms = compute_rms_db(&rendered[w * 2..(w + 64) * 2]);
            min_rms_window = min_rms_window.min(rms);
        }
        assert!(max_step < 0.06, "Click/discontinuity detected in mismatched FIFO: max_step={max_step}");
        assert!(min_rms_window > -15.0, "Zero-gap dropout detected in FIFO: min_rms={min_rms_window} dB");
    }
}
