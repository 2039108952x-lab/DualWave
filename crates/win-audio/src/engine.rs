//! DualWave Windows real-time WASAPI audio engine supporting:
//! - Hub / Track A (`VirtualFull`): Loopback virtual speaker -> AudioMixer + FxSound DSP -> real headphone
//!   (uses FxSound §3.2 half-buffer pacing, TIME_CRITICAL thread, idle Stop() for sleep safety)
//! - Hub / Track B (`DriverlessFallback`): Loopback RMS monitor + per-session volume/mute + render remote audio
//! - Source Role: Loopback capture -> 48kHz stereo resample -> PCM16/IMA-ADPCM encode -> TransportNode
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use audio_mixer::{
    compute_rms_db, encode_audio, ArbiterConfig, ArbiterEvent, AudioMixer,
};
use dsp_engine::{DspSettings, SpectrumSnapshot};
use parking_lot::{Mutex, RwLock};
use protocol::{
    CodecId, ControlMessage, DeviceRole, DualMode, LatencyTier, MediaAction, FLAG_SILENT_HEARTBEAT,
    FLAG_VAD_ACTIVE,
};
use serde::{Deserialize, Serialize};
use transport::TransportNode;

use crate::device_manager::{
    enumerate_render_devices, is_fxsound_process_running, pick_best_virtual_device_with_pref,
    pick_default_real_device, AudioDeviceInfo, DefaultDeviceGuard, DeviceError,
};
use crate::media_control::send_media_play_pause_key;
use crate::resampler::{remap_channels, StereoResampler};
use crate::session_control::SessionVolumeController;

pub const INTERNAL_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WinEngineTrack {
    /// Captures virtual speaker (e.g. VB-Cable / FxSound Audio Enhancer when FxSound.exe closed),
    /// mixes with remote audio, applies 1:1 FxSound DSP to BOTH PC & Android, outputs to headphone.
    VirtualFull,
    /// Zero-driver fallback: controls PC apps via IAudioSessionManager2 while playing remote audio.
    DriverlessFallback,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WinAudioStatus {
    pub running: bool,
    pub role: DeviceRole,
    pub track: WinEngineTrack,
    pub virtual_locked: bool,
    pub virtual_device: Option<AudioDeviceInfo>,
    pub target_real_device: Option<AudioDeviceInfo>,
    pub fxsound_conflict: bool,
    pub local_rms_db: f32,
    pub remote_rms_db: f32,
    pub active_exclusive_device: Option<u32>,
    pub latency_tier: LatencyTier,
    pub last_error: Option<String>,
}

impl Default for WinAudioStatus {
    fn default() -> Self {
        Self {
            running: false,
            role: DeviceRole::Hub,
            track: WinEngineTrack::DriverlessFallback,
            virtual_locked: false,
            virtual_device: None,
            target_real_device: None,
            fxsound_conflict: false,
            local_rms_db: -100.0,
            remote_rms_db: -100.0,
            active_exclusive_device: None,
            latency_tier: LatencyTier::Balanced,
            last_error: None,
        }
    }
}

struct SharedState {
    mixer: Mutex<AudioMixer>,
    role: RwLock<DeviceRole>,
    prefer_virtual: AtomicBool,
    selected_virtual_device_id: RwLock<Option<String>>,
    selected_real_device_id: RwLock<Option<String>>,
    latency_tier: RwLock<LatencyTier>,
    status: RwLock<WinAudioStatus>,
    device_dirty: Arc<AtomicBool>,
    ignore_device_changes: Arc<AtomicBool>,
    stop: AtomicBool,
}

pub struct WinAudioEngine {
    local_device_id: u32,
    shared: Arc<SharedState>,
    transport: Arc<TransportNode>,
    spectrum: SpectrumSnapshot,
    worker: Option<JoinHandle<()>>,
}

impl WinAudioEngine {
    pub fn new(
        local_device_id: u32,
        arbiter_config: ArbiterConfig,
        transport: Arc<TransportNode>,
    ) -> Self {
        let mixer = AudioMixer::new(INTERNAL_SAMPLE_RATE, local_device_id, arbiter_config);
        let spectrum = mixer.spectrum_snapshot();

        let shared = Arc::new(SharedState {
            mixer: Mutex::new(mixer),
            role: RwLock::new(DeviceRole::Hub),
            prefer_virtual: AtomicBool::new(true),
            selected_virtual_device_id: RwLock::new(None),
            selected_real_device_id: RwLock::new(None),
            latency_tier: RwLock::new(LatencyTier::Balanced),
            status: RwLock::new(WinAudioStatus::default()),
            device_dirty: Arc::new(AtomicBool::new(false)),
            ignore_device_changes: Arc::new(AtomicBool::new(false)),
            stop: AtomicBool::new(false),
        });

        // Wire incoming encrypted remote frames directly into AudioMixer
        let shared_rx = Arc::clone(&shared);
        transport.set_on_audio(Arc::new(move |frame| {
            let mut mixer = shared_rx.mixer.lock();
            mixer.ingest_remote_packet(
                frame.header.device_id,
                frame.header.seq,
                frame.header.codec,
                frame.header.rms_db(),
                frame.header.is_silent_heartbeat(),
                &frame.payload,
            );
            drop(mixer);
            shared_rx.status.write().remote_rms_db = frame.header.rms_db();
        }));

        Self {
            local_device_id,
            shared,
            transport,
            spectrum,
            worker: None,
        }
    }

    pub fn spectrum_snapshot(&self) -> SpectrumSnapshot {
        self.spectrum.clone()
    }

    pub fn status(&self) -> WinAudioStatus {
        self.shared.status.read().clone()
    }

    pub fn dsp_settings(&self) -> DspSettings {
        self.shared.mixer.lock().dsp_settings().clone()
    }

    pub fn apply_dsp_settings(&self, settings: &DspSettings) {
        self.shared.mixer.lock().apply_dsp_settings(settings);
    }

    pub fn set_mode(&self, mode: DualMode) {
        self.shared.mixer.lock().set_mode(mode);
    }

    pub fn set_arbiter_config(&self, cfg: ArbiterConfig) {
        self.shared.mixer.lock().set_arbiter_config(cfg);
    }

    pub fn set_channel_volume(&self, device_id: u32, gain: f32, muted: bool) {
        self.shared
            .mixer
            .lock()
            .set_channel_volume(device_id, gain, muted);
    }

    pub fn remove_remote_device(&self, device_id: u32) {
        self.shared.mixer.lock().remove_remote(device_id);
    }

    pub fn all_rms_db(&self) -> std::collections::HashMap<u32, f32> {
        let mut map = self.shared.mixer.lock().all_rms_db();
        let local_rms = self.shared.status.read().local_rms_db;
        map.insert(self.local_device_id, local_rms);
        map
    }

    pub fn force_active_device(&self, device_id: u32) {
        let events = self.shared.mixer.lock().force_active_device(device_id);
        self.dispatch_arbiter_events(&events);
    }

    pub fn set_role(&self, role: DeviceRole) {
        *self.shared.role.write() = role;
        self.shared.device_dirty.store(true, Ordering::Release);
    }

    pub fn set_prefer_virtual(&self, prefer: bool) {
        self.shared.prefer_virtual.store(prefer, Ordering::Relaxed);
        self.shared.device_dirty.store(true, Ordering::Release);
    }

    pub fn set_preferred_virtual_device(&self, device_id: Option<String>) {
        *self.shared.selected_virtual_device_id.write() = device_id;
        self.shared.device_dirty.store(true, Ordering::Release);
    }

    pub fn trigger_rescan(&self) {
        self.shared.device_dirty.store(true, Ordering::Release);
    }

    pub fn set_target_real_device(&self, device_id: Option<String>) {
        *self.shared.selected_real_device_id.write() = device_id;
        self.shared.device_dirty.store(true, Ordering::Release);
    }

    pub fn set_latency_tier(&self, tier: LatencyTier) {
        *self.shared.latency_tier.write() = tier;
        self.shared.mixer.lock().set_latency_tier(tier);
        self.shared.status.write().latency_tier = tier;
    }

    pub fn list_devices(&self) -> Result<Vec<AudioDeviceInfo>, DeviceError> {
        enumerate_render_devices()
    }

    fn dispatch_arbiter_events(&self, events: &[ArbiterEvent]) {
        for ev in events {
            if let ArbiterEvent::PauseDisplaced { device_id } = ev {
                if *device_id == self.local_device_id {
                    send_media_play_pause_key();
                } else {
                    let _ = self.transport.send_control(&ControlMessage::RemoteMediaControl {
                        target_device_id: *device_id,
                        action: MediaAction::Pause,
                    });
                }
            }
        }
    }

    pub fn start(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.shared.stop.store(false, Ordering::Release);
        let shared = Arc::clone(&self.shared);
        let transport = Arc::clone(&self.transport);
        let local_id = self.local_device_id;

        let handle = thread::Builder::new()
            .name("dw-win-audio".into())
            .spawn(move || {
                #[cfg(windows)]
                win_worker::run_audio_supervisor(local_id, shared, transport);
                #[cfg(not(windows))]
                {
                    let _ = (local_id, transport);
                    shared.status.write().last_error = Some("Windows WASAPI unavailable".into());
                }
            })
            .expect("spawn dw-win-audio");
        self.worker = Some(handle);
    }

    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        self.shared.status.write().running = false;
    }
}

impl Drop for WinAudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
mod win_worker {
    use super::*;
    use crate::device_manager::{ComGuard, DeviceChangeNotifier};
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDevice,
        IMMDeviceEnumerator, IMMNotificationClient, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
    };
    use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;

    const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
        GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
    use windows::Win32::System::Threading::{
        CreateEventW, GetCurrentThread, SetThreadPriority, WaitForSingleObject,
        THREAD_PRIORITY_TIME_CRITICAL,
    };

    /// RAII guard raising Windows multimedia timer resolution to 1ms (prevents 15.6ms sleep underruns).
    struct HighResTimerGuard;
    impl HighResTimerGuard {
        fn new() -> Self {
            unsafe {
                let _ = timeBeginPeriod(1);
            }
            Self
        }
    }
    impl Drop for HighResTimerGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = timeEndPeriod(1);
            }
        }
    }

    struct WinEventGuard(HANDLE);
    impl WinEventGuard {
        fn new() -> Result<Self, String> {
            let h = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
                .map_err(|e| format!("CreateEventW failed: {e}"))?;
            Ok(Self(h))
        }
    }
    impl Drop for WinEventGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
    const REFTIMES_PER_MS: i64 = 10_000;

    #[derive(Clone, Copy, Debug)]
    struct MixFormatInfo {
        sample_rate: u32,
        channels: usize,
        is_float: bool,
        bits_per_sample: u16,
    }

    unsafe fn inspect_wave_format(fmt: *const WAVEFORMATEX) -> MixFormatInfo {
        let wf = &*fmt;
        let mut is_float = wf.wFormatTag == WAVE_FORMAT_IEEE_FLOAT as u16;
        if wf.wFormatTag == WAVE_FORMAT_EXTENSIBLE_TAG && wf.cbSize >= 22 {
            let ext = &*(fmt as *const WAVEFORMATEXTENSIBLE);
            let sub = std::ptr::addr_of!(ext.SubFormat).read_unaligned();
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                is_float = true;
            }
        }
        MixFormatInfo {
            sample_rate: wf.nSamplesPerSec,
            channels: wf.nChannels as usize,
            is_float,
            bits_per_sample: wf.wBitsPerSample,
        }
    }

    unsafe fn decode_wasapi_buffer_to_f32(
        ptr: *const u8,
        frames: usize,
        fmt: MixFormatInfo,
        silent: bool,
        out: &mut Vec<f32>,
    ) {
        let samples = frames * fmt.channels;
        out.clear();
        if silent || ptr.is_null() {
            out.resize(samples, 0.0);
            return;
        }
        out.reserve(samples);
        if fmt.is_float && fmt.bits_per_sample == 32 {
            let slice = std::slice::from_raw_parts(ptr as *const f32, samples);
            out.extend_from_slice(slice);
        } else if !fmt.is_float && fmt.bits_per_sample == 32 {
            let slice = std::slice::from_raw_parts(ptr as *const i32, samples);
            for &s in slice {
                out.push((s as f32) / 2_147_483_648.0);
            }
        } else if !fmt.is_float && fmt.bits_per_sample == 24 {
            let bytes = std::slice::from_raw_parts(ptr, samples * 3);
            for c in bytes.chunks_exact(3) {
                let sign = if (c[2] & 0x80) != 0 { 0xFF } else { 0x00 };
                let v = i32::from_le_bytes([c[0], c[1], c[2], sign]);
                out.push((v as f32) / 8_388_608.0);
            }
        } else if fmt.bits_per_sample == 16 {
            let slice = std::slice::from_raw_parts(ptr as *const i16, samples);
            for &s in slice {
                out.push((s as f32) / 32768.0);
            }
        } else {
            out.resize(samples, 0.0);
        }
    }

    unsafe fn encode_f32_to_wasapi_buffer(src: &[f32], dst: *mut u8, fmt: MixFormatInfo) {
        if fmt.is_float && fmt.bits_per_sample == 32 {
            let out = std::slice::from_raw_parts_mut(dst as *mut f32, src.len());
            for (o, &s) in out.iter_mut().zip(src.iter()) {
                *o = s.clamp(-1.0, 1.0);
            }
        } else if !fmt.is_float && fmt.bits_per_sample == 32 {
            let out = std::slice::from_raw_parts_mut(dst as *mut i32, src.len());
            for (o, &s) in out.iter_mut().zip(src.iter()) {
                *o = (s.clamp(-1.0, 1.0) * 2_147_483_647.0).round() as i32;
            }
        } else if !fmt.is_float && fmt.bits_per_sample == 24 {
            let out = std::slice::from_raw_parts_mut(dst, src.len() * 3);
            for (chunk, &s) in out.chunks_exact_mut(3).zip(src.iter()) {
                let v = (s.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
                let b = v.to_le_bytes();
                chunk.copy_from_slice(&b[0..3]);
            }
        } else if fmt.bits_per_sample == 16 {
            let out = std::slice::from_raw_parts_mut(dst as *mut i16, src.len());
            for (o, &s) in out.iter_mut().zip(src.iter()) {
                *o = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            }
        }
    }

    unsafe fn open_device_by_id(
        enumerator: &IMMDeviceEnumerator,
        id: &str,
    ) -> Result<IMMDevice, String> {
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        enumerator
            .GetDevice(PCWSTR(wide.as_ptr()))
            .map_err(|e| format!("GetDevice failed: {e}"))
    }

    fn dispatch_events(local_id: u32, transport: &TransportNode, events: &[ArbiterEvent]) {
        for ev in events {
            if let ArbiterEvent::PauseDisplaced { device_id } = ev {
                if *device_id == local_id {
                    send_media_play_pause_key();
                } else {
                    let _ = transport.send_control(&ControlMessage::RemoteMediaControl {
                        target_device_id: *device_id,
                        action: MediaAction::Pause,
                    });
                }
            }
        }
    }

    pub fn run_audio_supervisor(
        local_id: u32,
        shared: Arc<SharedState>,
        transport: Arc<TransportNode>,
    ) {
        let _com = ComGuard::init_mta();
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        }

        // Register IMMNotificationClient to wake cleanly on audio device changes (zero COM polling leak)
        let enumerator: Option<IMMDeviceEnumerator> =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
        let notifier_client: Option<IMMNotificationClient> = enumerator.as_ref().and_then(|en| {
            let client: IMMNotificationClient = DeviceChangeNotifier::new(
                Arc::clone(&shared.device_dirty),
                Arc::clone(&shared.ignore_device_changes),
            )
            .into();
            unsafe { en.RegisterEndpointNotificationCallback(&client).ok() }.map(|()| client)
        });

        let mut unavailable_wait = false;
        // Persistent FxSound-style virtual speaker lock held continuously across Hub <-> Source switches
        // and Windows hotplug events; automatically restores the user's real speaker on unlock or exit!
        let mut default_guard = DefaultDeviceGuard::new();

        while !shared.stop.load(Ordering::Acquire) {
            if unavailable_wait {
                if shared.device_dirty.swap(false, Ordering::AcqRel) {
                    unavailable_wait = false;
                } else {
                    thread::sleep(Duration::from_millis(120));
                    continue;
                }
            }
            shared.device_dirty.store(false, Ordering::Release);

            let role = *shared.role.read();
            let devices = match enumerate_render_devices() {
                Ok(d) => d,
                Err(e) => {
                    shared.status.write().last_error = Some(e.to_string());
                    unavailable_wait = true;
                    continue;
                }
            };

            let fxsound_conflict = is_fxsound_process_running();
            let prefer_virtual = shared.prefer_virtual.load(Ordering::Relaxed);
            let preferred_v_id = shared.selected_virtual_device_id.read().clone();
            let virtual_dev = if prefer_virtual {
                pick_best_virtual_device_with_pref(&devices, preferred_v_id.as_deref())
            } else {
                None
            };
            let selected_real = {
                let wanted = shared.selected_real_device_id.read().clone();
                wanted
                    .and_then(|id| devices.iter().find(|d| d.id == id && !d.is_virtual()).cloned())
                    .or_else(|| pick_default_real_device(&devices))
            };

            // Lock Windows Default Playback to the chosen virtual speaker in BOTH Hub and Source roles!
            // - Hub role: Windows -> Virtual Speaker -> DualWave Mixer/DSP -> ONLY Target Headphone
            // - Source role: Windows -> Virtual Speaker (PC physical speakers 100% SILENT!) -> Phone Headphones
            let mut virtual_locked = false;
            let mut lock_error: Option<String> = None;
            if let Some(ref vdev) = virtual_dev {
                let fallback_real = selected_real.as_ref().map(|d| d.id.as_str());
                shared.ignore_device_changes.store(true, Ordering::Release);
                match default_guard.ensure_locked(&vdev.id, vdev.is_default, fallback_real) {
                    Ok(switched) => {
                        virtual_locked = true;
                        if switched {
                            thread::sleep(Duration::from_millis(80));
                        }
                    }
                    Err(e) => {
                        lock_error = Some(format!("锁定虚拟扬声器失败：{e}"));
                    }
                }
                shared.device_dirty.store(false, Ordering::Release);
                shared.ignore_device_changes.store(false, Ordering::Release);
            } else if default_guard.is_taken_over() {
                shared.ignore_device_changes.store(true, Ordering::Release);
                default_guard.restore();
                thread::sleep(Duration::from_millis(80));
                shared.device_dirty.store(false, Ordering::Release);
                shared.ignore_device_changes.store(false, Ordering::Release);
            }

            let track = if virtual_locked && (role == DeviceRole::Source || selected_real.is_some())
            {
                WinEngineTrack::VirtualFull
            } else {
                WinEngineTrack::DriverlessFallback
            };

            {
                let mut st = shared.status.write();
                st.running = true;
                st.role = role;
                st.track = track;
                st.virtual_locked = virtual_locked;
                st.virtual_device = virtual_dev.clone();
                st.target_real_device = selected_real.clone();
                st.fxsound_conflict = fxsound_conflict;
                st.last_error = lock_error;
            }

            let res = match role {
                DeviceRole::Hub => match (virtual_locked, virtual_dev.as_ref(), selected_real.as_ref()) {
                    (true, Some(vdev), Some(rdev)) => {
                        run_hub_virtual_loop(local_id, &shared, &transport, vdev, rdev)
                    }
                    (_, _, Some(rdev)) => {
                        run_hub_driverless_loop(local_id, &shared, &transport, rdev)
                    }
                    _ => Err("No real playback audio device available".into()),
                },
                DeviceRole::Source => {
                    let cap_dev = if virtual_locked {
                        virtual_dev.as_ref()
                    } else {
                        None
                    };
                    run_source_loop(local_id, &shared, &transport, cap_dev)
                }
            };

            if let Err(err) = res {
                shared.status.write().last_error = Some(err);
                // Suspend re-init until hotplug callback or 3s HDMI failover timer
                let deadline = Instant::now() + Duration::from_secs(3);
                while !shared.stop.load(Ordering::Acquire)
                    && !shared.device_dirty.load(Ordering::Acquire)
                    && Instant::now() < deadline
                {
                    thread::sleep(Duration::from_millis(100));
                }
                if !shared.device_dirty.load(Ordering::Acquire) {
                    unavailable_wait = false;
                }
            }
        }

        // Always restore the user's real physical speaker/headphone when DualWave exits!
        shared.ignore_device_changes.store(true, Ordering::Release);
        default_guard.restore();
        shared.ignore_device_changes.store(false, Ordering::Release);

        if let (Some(en), Some(client)) = (enumerator, notifier_client) {
            unsafe {
                let _ = en.UnregisterEndpointNotificationCallback(&client);
            }
        }
        {
            let mut st = shared.status.write();
            st.running = false;
            st.virtual_locked = false;
        }
    }

    /// Track A (VirtualFull): FxSound §3.2 Loopback + continuous FIFO pacing + idle Stop().
    /// Note: Windows default endpoint lock is managed persistently by `run_audio_supervisor`.
    fn run_hub_virtual_loop(
        local_id: u32,
        shared: &Arc<SharedState>,
        transport: &Arc<TransportNode>,
        virtual_dev: &AudioDeviceInfo,
        real_dev: &AudioDeviceInfo,
    ) -> Result<(), String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("enumerator: {e}"))?;

            let cap_dev = open_device_by_id(&enumerator, &virtual_dev.id)?;
            let out_dev = open_device_by_id(&enumerator, &real_dev.id)?;

            let cap_client: IAudioClient = cap_dev
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("cap Activate: {e}"))?;
            let cap_fmt_ptr = cap_client
                .GetMixFormat()
                .map_err(|e| format!("cap GetMixFormat: {e}"))?;
            let cap_fmt = inspect_wave_format(cap_fmt_ptr);
            cap_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    40 * REFTIMES_PER_MS,
                    0,
                    cap_fmt_ptr,
                    None,
                )
                .map_err(|e| {
                    CoTaskMemFree(Some(cap_fmt_ptr as *const _));
                    format!("cap Initialize: {e}")
                })?;
            CoTaskMemFree(Some(cap_fmt_ptr as *const _));
            let capture: IAudioCaptureClient = cap_client
                .GetService()
                .map_err(|e| format!("IAudioCaptureClient: {e}"))?;

            let out_client: IAudioClient = out_dev
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("out Activate: {e}"))?;
            let out_fmt_ptr = out_client
                .GetMixFormat()
                .map_err(|e| format!("out GetMixFormat: {e}"))?;
            let out_fmt = inspect_wave_format(out_fmt_ptr);
            out_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    0,
                    40 * REFTIMES_PER_MS,
                    0,
                    out_fmt_ptr,
                    None,
                )
                .map_err(|e| {
                    CoTaskMemFree(Some(out_fmt_ptr as *const _));
                    format!("out Initialize: {e}")
                })?;
            CoTaskMemFree(Some(out_fmt_ptr as *const _));
            let render: IAudioRenderClient = out_client
                .GetService()
                .map_err(|e| format!("IAudioRenderClient: {e}"))?;
            let out_buf_frames = out_client
                .GetBufferSize()
                .map_err(|e| format!("GetBufferSize: {e}"))?;

            cap_client.Start().map_err(|e| format!("cap Start: {e}"))?;
            let _timer = HighResTimerGuard::new();
            let mut render_started = false;
            let mut silent_ticks: u32 = 0;

            let mut in_resampler = StereoResampler::new(cap_fmt.sample_rate, INTERNAL_SAMPLE_RATE);
            let mut out_resampler = StereoResampler::new(INTERNAL_SAMPLE_RATE, out_fmt.sample_rate);
            let mut raw_f32 = Vec::with_capacity(4096);
            let mut stereo_in = Vec::with_capacity(4096);
            let mut mix_48k = Vec::with_capacity(4096);
            let mut stereo_out = Vec::with_capacity(4096);
            let mut mapped_out = Vec::with_capacity(4096);
            let mut out_fifo: VecDeque<f32> = VecDeque::with_capacity(16384);
            let mut write_scratch = Vec::with_capacity(4096);
            let target_padding_frames = ((out_fmt.sample_rate as u32) / 50).min(out_buf_frames / 2).max(240);
            let max_fifo_samples = (out_buf_frames as usize) * out_fmt.channels * 2;

            let loop_res: Result<(), String> = (|| {
                while !shared.stop.load(Ordering::Acquire)
                    && !shared.device_dirty.load(Ordering::Acquire)
                {
                    let mut got_audio = false;
                    let mut pkt_frames = capture
                        .GetNextPacketSize()
                        .map_err(|e| format!("GetNextPacketSize: {e}"))?;

                    while pkt_frames > 0 {
                        let mut data_ptr = std::ptr::null_mut();
                        let mut num_frames = 0u32;
                        let mut flags = 0u32;
                        capture
                            .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                            .map_err(|e| format!("cap GetBuffer: {e}"))?;
                        let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                        decode_wasapi_buffer_to_f32(
                            data_ptr,
                            num_frames as usize,
                            cap_fmt,
                            is_silent,
                            &mut raw_f32,
                        );
                        let _ = capture.ReleaseBuffer(num_frames);

                        if num_frames > 0 {
                            got_audio = true;
                            remap_channels(&raw_f32, cap_fmt.channels, 2, &mut stereo_in);
                            in_resampler.process(&stereo_in, &mut mix_48k);

                            let events = {
                                let mut mixer = shared.mixer.lock();
                                let ev = mixer.process_mix_block(&mut mix_48k);
                                shared.status.write().local_rms_db = mixer.local_rms_db();
                                shared.status.write().active_exclusive_device =
                                    mixer.active_exclusive_device();
                                ev
                            };
                            dispatch_events(local_id, transport, &events);

                            let rms = compute_rms_db(&mix_48k);
                            if rms <= -95.0 {
                                silent_ticks = silent_ticks.saturating_add(1);
                                if render_started && silent_ticks > 200 {
                                    let _ = out_client.Stop();
                                    let _ = out_client.Reset();
                                    out_fifo.clear();
                                    render_started = false;
                                }
                            } else {
                                silent_ticks = 0;
                                out_resampler.process(&mix_48k, &mut stereo_out);
                                remap_channels(&stereo_out, 2, out_fmt.channels, &mut mapped_out);
                                out_fifo.extend(mapped_out.iter().copied());
                            }
                        }

                        pkt_frames = capture.GetNextPacketSize().unwrap_or(0);
                    }

                    if !got_audio {
                        // When PC virtual speaker is idle, pace remote playback against hardware WASAPI padding!
                        let padding = out_client.GetCurrentPadding().unwrap_or(0);
                        let queued_frames = (out_fifo.len() / out_fmt.channels) as u32;
                        if padding + queued_frames < target_padding_frames {
                            mix_48k.clear();
                            mix_48k.resize(240 * 2, 0.0); // 5ms exact increment
                            let events = {
                                let mut mixer = shared.mixer.lock();
                                let ev = mixer.process_mix_block(&mut mix_48k);
                                shared.status.write().local_rms_db = mixer.local_rms_db();
                                shared.status.write().active_exclusive_device =
                                    mixer.active_exclusive_device();
                                ev
                            };
                            dispatch_events(local_id, transport, &events);

                            let rms = compute_rms_db(&mix_48k);
                            if rms > -95.0 {
                                silent_ticks = 0;
                                out_resampler.process(&mix_48k, &mut stereo_out);
                                remap_channels(&stereo_out, 2, out_fmt.channels, &mut mapped_out);
                                out_fifo.extend(mapped_out.iter().copied());
                            } else {
                                silent_ticks = silent_ticks.saturating_add(1);
                                if render_started {
                                    if silent_ticks > 400 {
                                        let _ = out_client.Stop();
                                        let _ = out_client.Reset();
                                        out_fifo.clear();
                                        render_started = false;
                                    } else {
                                        // Keep silent samples flowing while stream is active to avoid underrun pops
                                        out_resampler.process(&mix_48k, &mut stereo_out);
                                        remap_channels(&stereo_out, 2, out_fmt.channels, &mut mapped_out);
                                        out_fifo.extend(mapped_out.iter().copied());
                                    }
                                }
                            }
                        }
                    }

                    // Drain queued frames into WASAPI render buffer without truncating leftovers
                    if out_fifo.len() > max_fifo_samples {
                        let excess = out_fifo.len() - max_fifo_samples;
                        let drop_samples = excess - (excess % out_fmt.channels);
                        out_fifo.drain(..drop_samples);
                    }
                    let ready_frames = (out_fifo.len() / out_fmt.channels) as u32;
                    if ready_frames > 0 {
                        let padding = out_client.GetCurrentPadding().unwrap_or(0);
                        let avail = out_buf_frames.saturating_sub(padding);
                        let to_write = ready_frames.min(avail);
                        if to_write > 0 {
                            let sample_count = (to_write as usize) * out_fmt.channels;
                            write_scratch.clear();
                            write_scratch.extend(out_fifo.drain(..sample_count));
                            if let Ok(dst) = render.GetBuffer(to_write) {
                                encode_f32_to_wasapi_buffer(&write_scratch, dst, out_fmt);
                                let _ = render.ReleaseBuffer(to_write, 0);
                                if !render_started {
                                    let _ = out_client.Start();
                                    render_started = true;
                                }
                            }
                        }
                    }

                    thread::sleep(Duration::from_millis(if got_audio { 1 } else { 2 }));
                }
                Ok(())
            })();

            let _ = cap_client.Stop();
            let _ = out_client.Stop();
            loop_res
        }
    }

    /// Track B (DriverlessFallback): Hardware-clocked Event-Driven WASAPI renderer!
    /// Eliminates Windows 15.6ms sleep underruns completely while controlling other apps via
    /// IAudioSessionManager2 and feeding exact sample-locked remote audio through FxSound DSP.
    fn run_hub_driverless_loop(
        local_id: u32,
        shared: &Arc<SharedState>,
        transport: &Arc<TransportNode>,
        real_dev: &AudioDeviceInfo,
    ) -> Result<(), String> {
        let mut sessions = SessionVolumeController::new();
        let _timer = HighResTimerGuard::new();
        let res = unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("enumerator: {e}"))?;
            let dev = open_device_by_id(&enumerator, &real_dev.id)?;

            let out_client: IAudioClient = dev
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("out Activate: {e}"))?;
            let out_fmt_ptr = out_client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat: {e}"))?;
            let out_fmt = inspect_wave_format(out_fmt_ptr);

            // Prefer true hardware Event-Driven WASAPI (`AUDCLNT_STREAMFLAGS_EVENTCALLBACK`)
            let event_guard = WinEventGuard::new().ok();
            let mut event_driven = false;
            if let Some(ref ev) = event_guard {
                if out_client
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        0,
                        0,
                        out_fmt_ptr,
                        None,
                    )
                    .is_ok()
                {
                    if out_client.SetEventHandle(ev.0).is_ok() {
                        event_driven = true;
                    }
                }
            }
            if !event_driven {
                out_client
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        0,
                        30 * REFTIMES_PER_MS,
                        0,
                        out_fmt_ptr,
                        None,
                    )
                    .map_err(|e| {
                        CoTaskMemFree(Some(out_fmt_ptr as *const _));
                        format!("out Initialize: {e}")
                    })?;
            }
            CoTaskMemFree(Some(out_fmt_ptr as *const _));

            let render: IAudioRenderClient = out_client
                .GetService()
                .map_err(|e| format!("IAudioRenderClient: {e}"))?;
            let out_buf_frames = out_client.GetBufferSize().unwrap_or(1920);

            // Pre-fill initial buffer with clean silence before Start() to avoid startup pop/underrun
            if out_buf_frames > 0 {
                if let Ok(_dst) = render.GetBuffer(out_buf_frames) {
                    let _ = render.ReleaseBuffer(out_buf_frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
                }
            }
            out_client.Start().map_err(|e| format!("out Start: {e}"))?;

            let mut out_resampler = StereoResampler::new(INTERNAL_SAMPLE_RATE, out_fmt.sample_rate);
            let mut remote_mix = vec![0.0_f32; 240 * 2]; // 5ms exact 48kHz generation step
            let mut stereo_out = Vec::with_capacity(2048);
            let mut out_fifo: VecDeque<f32> = VecDeque::with_capacity(8192);
            let mut drain_stereo = Vec::with_capacity(4096);
            let mut mapped_out = Vec::with_capacity(8192);

            while !shared.stop.load(Ordering::Acquire)
                && !shared.device_dirty.load(Ordering::Acquire)
            {
                if event_driven {
                    if let Some(ref ev) = event_guard {
                        let _ = WaitForSingleObject(ev.0, 25);
                    }
                } else {
                    thread::sleep(Duration::from_millis(2));
                }

                let padding = out_client.GetCurrentPadding().unwrap_or(0);
                let avail = out_buf_frames.saturating_sub(padding);
                if avail == 0 {
                    continue;
                }

                let needed_stereo_samples = (avail as usize) * 2;
                let mut latest_active_dev = None;
                while out_fifo.len() < needed_stereo_samples {
                    remote_mix.fill(0.0);
                    let (events, active_dev) = {
                        let mut mixer = shared.mixer.lock();
                        let ev = mixer.process_mix_block(&mut remote_mix);
                        let act = mixer.active_exclusive_device();
                        shared.status.write().active_exclusive_device = act;
                        (ev, act)
                    };
                    latest_active_dev = active_dev;
                    dispatch_events(local_id, transport, &events);

                    out_resampler.process(&remote_mix, &mut stereo_out);
                    out_fifo.extend(stereo_out.iter().copied());
                }

                // In driverless Mode 1, mute other Windows apps when remote device holds focus
                let ext_scale = match latest_active_dev {
                    Some(id) if id != local_id => 0.0,
                    _ => 1.0,
                };
                sessions.apply_external_scale(ext_scale);

                drain_stereo.clear();
                drain_stereo.extend(out_fifo.drain(..needed_stereo_samples));
                remap_channels(&drain_stereo, 2, out_fmt.channels, &mut mapped_out);

                if let Ok(dst) = render.GetBuffer(avail) {
                    encode_f32_to_wasapi_buffer(&mapped_out, dst, out_fmt);
                    let _ = render.ReleaseBuffer(avail, 0);
                }
            }

            let _ = out_client.Stop();
            Ok(())
        };
        sessions.restore_all();
        res
    }

    /// Source Role (PC -> Android): WASAPI Loopback captures PC audio (from the locked silent
    /// virtual speaker when available so PC physical speakers emit ZERO sound!), resamples to
    /// 48kHz stereo, encodes as MTU-safe lossless PCM16/PCM24, and streams via TransportNode.
    fn run_source_loop(
        _local_id: u32,
        shared: &Arc<SharedState>,
        transport: &Arc<TransportNode>,
        virtual_capture_dev: Option<&AudioDeviceInfo>,
    ) -> Result<(), String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("enumerator: {e}"))?;
            let dev = if let Some(vdev) = virtual_capture_dev {
                open_device_by_id(&enumerator, &vdev.id)?
            } else {
                enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?
            };
            let cap_client: IAudioClient = dev
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("cap Activate: {e}"))?;
            let fmt_ptr = cap_client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat: {e}"))?;
            let cap_fmt = inspect_wave_format(fmt_ptr);
            cap_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    40 * REFTIMES_PER_MS,
                    0,
                    fmt_ptr,
                    None,
                )
                .map_err(|e| {
                    CoTaskMemFree(Some(fmt_ptr as *const _));
                    format!("cap Initialize: {e}")
                })?;
            CoTaskMemFree(Some(fmt_ptr as *const _));

            let capture: IAudioCaptureClient = cap_client
                .GetService()
                .map_err(|e| format!("IAudioCaptureClient: {e}"))?;
            cap_client.Start().map_err(|e| format!("cap Start: {e}"))?;
            let _timer = HighResTimerGuard::new();

            let mut resampler = StereoResampler::new(cap_fmt.sample_rate, INTERNAL_SAMPLE_RATE);
            let mut raw_f32 = Vec::with_capacity(4096);
            let mut stereo_in = Vec::with_capacity(4096);
            let mut resampled = Vec::with_capacity(4096);
            let mut accum_48k: Vec<f32> = Vec::with_capacity(4096);
            let mut encoded = Vec::with_capacity(2048);
            let mut last_heartbeat = Instant::now();
            let mut last_voice_at = Instant::now() - Duration::from_secs(1);

            while !shared.stop.load(Ordering::Acquire)
                && !shared.device_dirty.load(Ordering::Acquire)
            {
                let tier = *shared.latency_tier.read();
                // All tiers strictly < 1200B UDP MTU (zero IP fragmentation) & 100% lossless PCM!
                let (codec, frame_samples) = match tier {
                    LatencyTier::EsportsLowLatency => (CodecId::Pcm16, 240 * 2), // 5ms = 960B
                    LatencyTier::Balanced => (CodecId::Pcm16, 240 * 2),          // 5ms = 960B lossless
                    LatencyTier::HiFi => (CodecId::Pcm24, 192 * 2),              // 4ms = 1152B 24-bit studio
                };

                let mut pkt = capture.GetNextPacketSize().unwrap_or(0);
                while pkt > 0 {
                    let mut ptr = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    if capture
                        .GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    decode_wasapi_buffer_to_f32(ptr, frames as usize, cap_fmt, silent, &mut raw_f32);
                    let _ = capture.ReleaseBuffer(frames);

                    if frames > 0 {
                        remap_channels(&raw_f32, cap_fmt.channels, 2, &mut stereo_in);
                        resampler.process(&stereo_in, &mut resampled);
                        accum_48k.extend_from_slice(&resampled);

                        while accum_48k.len() >= frame_samples {
                            let rms = compute_rms_db(&accum_48k[..frame_samples]);
                            shared.status.write().local_rms_db = rms;
                            let active = if rms > -82.0 {
                                last_voice_at = Instant::now();
                                true
                            } else {
                                last_voice_at.elapsed() < Duration::from_millis(400)
                            };
                            if active {
                                if encode_audio(codec, &accum_48k[..frame_samples], &mut encoded)
                                    .is_ok()
                                {
                                    let _ = transport.send_audio_frame(
                                        codec,
                                        FLAG_VAD_ACTIVE,
                                        2,
                                        INTERNAL_SAMPLE_RATE,
                                        rms,
                                        &encoded,
                                    );
                                }
                                last_heartbeat = Instant::now();
                            } else if last_heartbeat.elapsed() >= Duration::from_millis(120) {
                                let _ = transport.send_audio_frame(
                                    codec,
                                    FLAG_SILENT_HEARTBEAT,
                                    2,
                                    INTERNAL_SAMPLE_RATE,
                                    -100.0,
                                    &[],
                                );
                                last_heartbeat = Instant::now();
                            }
                            accum_48k.drain(..frame_samples);
                        }
                    }
                    pkt = capture.GetNextPacketSize().unwrap_or(0);
                }

                // Periodic silent heartbeat if Windows loopback produced no packets (idle)
                if last_heartbeat.elapsed() >= Duration::from_millis(150) {
                    shared.status.write().local_rms_db = -100.0;
                    let _ = transport.send_audio_frame(
                        codec,
                        FLAG_SILENT_HEARTBEAT,
                        2,
                        INTERNAL_SAMPLE_RATE,
                        -100.0,
                        &[],
                    );
                    last_heartbeat = Instant::now();
                }
                thread::sleep(Duration::from_millis(2));
            }

            let _ = cap_client.Stop();
            Ok(())
        }
    }
}
