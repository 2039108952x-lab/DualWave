//! Track B (Driverless fallback): controls other Windows apps' audio sessions via
//! `IAudioSessionManager2` / `ISimpleAudioVolume` while strictly preserving and restoring
//! every process's original volume & mute state on release or Drop.
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
struct SavedSession {
    volume: f32,
    muted: bool,
}

/// Scales/mutes all Windows playback sessions except the current DualWave process.
pub struct SessionVolumeController {
    saved: HashMap<u32, SavedSession>,
    last_applied_scale: f32,
}

impl Default for SessionVolumeController {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionVolumeController {
    pub fn new() -> Self {
        Self {
            saved: HashMap::new(),
            last_applied_scale: 1.0,
        }
    }

    /// Applies a multiplier `0.0..=1.0` to all non-DualWave audio sessions on the default render device.
    /// When `scale >= 0.999`, restores all saved sessions to their exact original volumes.
    #[cfg(windows)]
    pub fn apply_external_scale(&mut self, scale: f32) {
        let scale = scale.clamp(0.0, 1.0);
        if (scale - self.last_applied_scale).abs() < 0.02 {
            return;
        }
        if scale >= 0.995 {
            self.restore_all();
            return;
        }

        use windows::core::Interface;
        use windows::Win32::Media::Audio::{
            eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        };
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
        use windows::Win32::System::Threading::GetCurrentProcessId;

        let my_pid = unsafe { GetCurrentProcessId() };
        let _com = crate::device_manager::ComGuard::init_mta();

        unsafe {
            let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return;
            };
            let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                return;
            };
            let Ok(sessions) = mgr.GetSessionEnumerator() else {
                return;
            };
            let count = sessions.GetCount().unwrap_or(0);

            for i in 0..count {
                let Ok(ctrl) = sessions.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if pid == 0 || pid == my_pid {
                    continue;
                }
                let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };

                let orig = *self.saved.entry(pid).or_insert_with(|| {
                    let v = vol.GetMasterVolume().unwrap_or(1.0);
                    let m = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    SavedSession {
                        volume: v,
                        muted: m,
                    }
                });

                if scale <= 0.005 {
                    let _ = vol.SetMute(true, std::ptr::null());
                } else {
                    let _ = vol.SetMute(orig.muted, std::ptr::null());
                    let _ = vol.SetMasterVolume((orig.volume * scale).clamp(0.0, 1.0), std::ptr::null());
                }
            }
        }
        self.last_applied_scale = scale;
    }

    #[cfg(not(windows))]
    pub fn apply_external_scale(&mut self, scale: f32) {
        self.last_applied_scale = scale.clamp(0.0, 1.0);
    }

    #[cfg(windows)]
    pub fn restore_all(&mut self) {
        if self.saved.is_empty() {
            self.last_applied_scale = 1.0;
            return;
        }
        use windows::core::Interface;
        use windows::Win32::Media::Audio::{
            eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        };
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

        let _com = crate::device_manager::ComGuard::init_mta();
        unsafe {
            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            {
                if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    if let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                        if let Ok(sessions) = mgr.GetSessionEnumerator() {
                            let count = sessions.GetCount().unwrap_or(0);
                            for i in 0..count {
                                let Ok(ctrl) = sessions.GetSession(i) else {
                                    continue;
                                };
                                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                                    continue;
                                };
                                let pid = ctrl2.GetProcessId().unwrap_or(0);
                                if let Some(orig) = self.saved.get(&pid) {
                                    if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                                        let _ = vol.SetMasterVolume(orig.volume, std::ptr::null());
                                        let _ = vol.SetMute(orig.muted, std::ptr::null());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        self.saved.clear();
        self.last_applied_scale = 1.0;
    }

    #[cfg(not(windows))]
    pub fn restore_all(&mut self) {
        self.saved.clear();
        self.last_applied_scale = 1.0;
    }
}

impl Drop for SessionVolumeController {
    fn drop(&mut self) {
        self.restore_all();
    }
}
