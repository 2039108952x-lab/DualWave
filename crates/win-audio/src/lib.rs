//! DualWave Windows dual-track WASAPI audio engine (virtual device + driverless session control).
//! Licensed under AGPL-3.0-or-later.

pub mod device_manager;
pub mod engine;
pub mod media_control;
pub mod resampler;
pub mod session_control;

pub use device_manager::{
    classify_virtual_device, enumerate_render_devices, install_dualwave_virtual_speaker,
    is_fxsound_process_running, pick_best_virtual_device, pick_best_virtual_device_with_pref,
    pick_default_real_device, set_default_playback_device, AudioDeviceInfo, DefaultDeviceGuard,
    DeviceError, VirtualDeviceKind,
};
pub use engine::{WinAudioEngine, WinAudioStatus, WinEngineTrack, INTERNAL_SAMPLE_RATE};
pub use media_control::send_media_play_pause_key;
pub use resampler::{remap_channels, StereoResampler};
pub use session_control::SessionVolumeController;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_device_classification_and_channel_remap() {
        assert_eq!(
            classify_virtual_device("FxSound Speakers (FxSound Audio Enhancer)"),
            Some(VirtualDeviceKind::FxSoundVirtual)
        );
        assert_eq!(
            classify_virtual_device("CABLE Input (VB-Audio Virtual Cable)"),
            Some(VirtualDeviceKind::VbCable)
        );
        assert_eq!(
            classify_virtual_device("DualWave 虚拟扬声器 (VB-Audio Virtual Cable)"),
            Some(VirtualDeviceKind::DualWaveVirtual)
        );
        assert_eq!(
            classify_virtual_device("扬声器 (Steam Streaming Speakers)"),
            Some(VirtualDeviceKind::SteamStreaming)
        );
        assert_eq!(classify_virtual_device("Realtek(R) Audio"), None);

        // Priority ordering: DualWaveVirtual > VbCable > SteamStreaming
        let devs = vec![
            AudioDeviceInfo {
                id: "steam".into(),
                friendly_name: "扬声器 (Steam Streaming Speakers)".into(),
                is_default: false,
                virtual_kind: Some(VirtualDeviceKind::SteamStreaming),
            },
            AudioDeviceInfo {
                id: "real".into(),
                friendly_name: "XG27UCGR (NVIDIA High Definition Audio)".into(),
                is_default: true,
                virtual_kind: None,
            },
        ];
        assert_eq!(
            pick_best_virtual_device(&devs).map(|d| d.id),
            Some("steam".to_string())
        );
        assert_eq!(
            pick_default_real_device(&devs).map(|d| d.id),
            Some("real".to_string())
        );

        // 6ch -> 2ch takes FL, FR per FxSound §3.3
        let ch6 = vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        let mut out = Vec::new();
        remap_channels(&ch6, 6, 2, &mut out);
        assert_eq!(out, vec![0.1, 0.2]);

        // 44.1kHz -> 48kHz resampler produces expected length ratio
        let mut rs = StereoResampler::new(44_100, 48_000);
        let input = vec![0.5_f32; 441 * 2];
        let mut resampled = Vec::new();
        rs.process(&input, &mut resampled);
        let out_frames = resampled.len() / 2;
        assert!((478..=482).contains(&out_frames), "out_frames={out_frames}");
    }

    #[cfg(windows)]
    #[test]
    fn live_windows_render_device_enumeration_smoke() {
        let devices = enumerate_render_devices().expect("WASAPI enumeration must succeed on Win11");
        assert!(
            !devices.is_empty(),
            "expected at least one active playback endpoint on Windows"
        );
        for d in &devices {
            println!(
                "  [{}] default={} virtual={:?} name={}",
                d.id, d.is_default, d.virtual_kind, d.friendly_name
            );
        }
        println!("FxSound.exe running: {}", is_fxsound_process_running());
    }
}
