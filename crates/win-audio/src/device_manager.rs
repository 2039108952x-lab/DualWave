//! Windows Core Audio device enumeration, virtual speaker discovery, FxSound.exe conflict check,
//! IPolicyConfig default-device switching with safe RAII restoration, and hotplug notifications.
//!
//! Licensed under AGPL-3.0-or-later.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("Windows COM/Audio error: {0}")]
    Win32(String),
    #[error("audio device not found: {0}")]
    NotFound(String),
    #[error("unsupported platform (Windows required)")]
    UnsupportedPlatform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirtualDeviceKind {
    DualWaveVirtual,
    VbCable,
    FxSoundVirtual,
    SteamStreaming,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub friendly_name: String,
    pub is_default: bool,
    pub virtual_kind: Option<VirtualDeviceKind>,
}

impl AudioDeviceInfo {
    pub fn is_virtual(&self) -> bool {
        self.virtual_kind.is_some()
    }
}

pub fn classify_virtual_device(friendly_name: &str) -> Option<VirtualDeviceKind> {
    let lower = friendly_name.to_ascii_lowercase();
    if lower.contains("dualwave") {
        Some(VirtualDeviceKind::DualWaveVirtual)
    } else if lower.contains("cable input") || lower.contains("vb-audio virtual cable") {
        Some(VirtualDeviceKind::VbCable)
    } else if lower.contains("fxsound audio enhancer")
        || lower.contains("fxsound speakers")
        || lower.contains("dfx audio enhancer")
    {
        Some(VirtualDeviceKind::FxSoundVirtual)
    } else if lower.contains("steam streaming") {
        Some(VirtualDeviceKind::SteamStreaming)
    } else {
        None
    }
}

/// Checks if original `FxSound.exe` is currently running so DualWave never contends for `fxvad.sys`.
#[cfg(windows)]
pub fn is_fxsound_process_running() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if exe.eq_ignore_ascii_case("FxSound.exe") {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

#[cfg(not(windows))]
pub fn is_fxsound_process_running() -> bool {
    false
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use windows::core::{implement, GUID, HRESULT, PCWSTR, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
        IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
        DEVICE_STATE, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

    pub struct ComGuard {
        should_uninit: bool,
    }

    impl ComGuard {
        pub fn init_mta() -> Self {
            unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                // S_OK (0) or S_FALSE (1) means we own a balanced CoUninitialize call
                Self {
                    should_uninit: hr.is_ok(),
                }
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    fn pwstr_to_string(ptr: PWSTR) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe {
            let s = ptr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(ptr.0 as *const _));
            s
        }
    }

    pub fn get_device_info(device: &IMMDevice, default_id: &str) -> Result<AudioDeviceInfo, DeviceError> {
        unsafe {
            let id_ptr = device
                .GetId()
                .map_err(|e| DeviceError::Win32(e.to_string()))?;
            let id = pwstr_to_string(id_ptr);

            let friendly_name = match device.OpenPropertyStore(STGM_READ) {
                Ok(store) => match store.GetValue(&PKEY_Device_FriendlyName) {
                    Ok(prop) => match PropVariantToStringAlloc(&prop) {
                        Ok(s) => pwstr_to_string(s),
                        Err(_) => id.clone(),
                    },
                    Err(_) => id.clone(),
                },
                Err(_) => id.clone(),
            };

            let virtual_kind = classify_virtual_device(&friendly_name);
            Ok(AudioDeviceInfo {
                is_default: id == default_id,
                id,
                friendly_name,
                virtual_kind,
            })
        }
    }

    pub fn enumerate_render_devices() -> Result<Vec<AudioDeviceInfo>, DeviceError> {
        let _com = ComGuard::init_mta();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| DeviceError::Win32(e.to_string()))?;

            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()
                .and_then(|d| d.GetId().ok())
                .map(pwstr_to_string)
                .unwrap_or_default();

            let collection = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| DeviceError::Win32(e.to_string()))?;
            let count = collection
                .GetCount()
                .map_err(|e| DeviceError::Win32(e.to_string()))?;

            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count {
                if let Ok(dev) = collection.Item(i) {
                    if let Ok(info) = get_device_info(&dev, &default_id) {
                        out.push(info);
                    }
                }
            }
            Ok(out)
        }
    }

    // Undocumented but universal Windows Vista..11 IPolicyConfig COM interface for switching default endpoint.
    const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct IPolicyConfigVtbl {
        query_interface: unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        _reserved: [usize; 10],
        set_default_endpoint: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
    }

    /// Switches the Windows default playback endpoint for Console, Multimedia, and Communications roles.
    pub fn set_default_playback_device(device_id: &str) -> Result<(), DeviceError> {
        let _com = ComGuard::init_mta();
        let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut raw_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let hr = windows::Win32::System::Com::CoCreateInstance::<_, windows::core::IUnknown>(
                &CLSID_POLICY_CONFIG_CLIENT,
                None,
                CLSCTX_ALL,
            )
            .map_err(|e| DeviceError::Win32(e.to_string()))?;
            let qi_hr = windows::core::Interface::query(&hr, &IID_POLICY_CONFIG, &mut raw_ptr);
            if qi_hr.is_err() || raw_ptr.is_null() {
                return Err(DeviceError::Win32(format!("IPolicyConfig QI failed: {qi_hr:?}")));
            }
            let vtbl = *(raw_ptr as *const *const IPolicyConfigVtbl);
            let roles = [eConsole, eMultimedia, eCommunications];
            let mut last_err = None;
            for role in roles {
                let res = ((*vtbl).set_default_endpoint)(raw_ptr, PCWSTR(wide.as_ptr()), role);
                if res.is_err() {
                    last_err = Some(format!("SetDefaultEndpoint({role:?}) failed: {res:?}"));
                }
            }
            ((*vtbl).release)(raw_ptr);
            if let Some(err) = last_err {
                Err(DeviceError::Win32(err))
            } else {
                Ok(())
            }
        }
    }

    /// COM hotplug notification listener that flips an atomic flag on audio device changes
    /// (prevents 100ms COM polling leaks per FxSound §3.1).
    #[implement(IMMNotificationClient)]
    pub struct DeviceChangeNotifier {
        dirty: Arc<AtomicBool>,
        ignore_changes: Arc<AtomicBool>,
    }

    impl DeviceChangeNotifier {
        pub fn new(dirty: Arc<AtomicBool>, ignore_changes: Arc<AtomicBool>) -> Self {
            Self {
                dirty,
                ignore_changes,
            }
        }
    }

    impl IMMNotificationClient_Impl for DeviceChangeNotifier_Impl {
        fn OnDeviceStateChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _dwnewstate: DEVICE_STATE,
        ) -> windows::core::Result<()> {
            if !self.ignore_changes.load(Ordering::Relaxed) {
                self.dirty.store(true, Ordering::Release);
            }
            Ok(())
        }

        fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            if !self.ignore_changes.load(Ordering::Relaxed) {
                self.dirty.store(true, Ordering::Release);
            }
            Ok(())
        }

        fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            if !self.ignore_changes.load(Ordering::Relaxed) {
                self.dirty.store(true, Ordering::Release);
            }
            Ok(())
        }

        fn OnDefaultDeviceChanged(
            &self,
            flow: EDataFlow,
            role: ERole,
            _pwstrdefaultdeviceid: &PCWSTR,
        ) -> windows::core::Result<()> {
            if flow == eRender && role == eMultimedia && !self.ignore_changes.load(Ordering::Relaxed)
            {
                self.dirty.store(true, Ordering::Release);
            }
            Ok(())
        }

        fn OnPropertyValueChanged(
            &self,
            _pwstrdeviceid: &PCWSTR,
            _key: &PROPERTYKEY,
        ) -> windows::core::Result<()> {
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use win_impl::{
    enumerate_render_devices, set_default_playback_device, ComGuard, DeviceChangeNotifier,
};

#[cfg(not(windows))]
pub fn enumerate_render_devices() -> Result<Vec<AudioDeviceInfo>, DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn set_default_playback_device(_device_id: &str) -> Result<(), DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}

/// Selects the best available virtual rendering endpoint (excluding FxSound virtual speaker
/// if `FxSound.exe` is currently active). Honors an explicit `preferred_id` if active & safe.
pub fn pick_best_virtual_device_with_pref(
    devices: &[AudioDeviceInfo],
    preferred_id: Option<&str>,
) -> Option<AudioDeviceInfo> {
    let fxsound_busy = is_fxsound_process_running();
    if let Some(pref_id) = preferred_id {
        if let Some(dev) = devices.iter().find(|d| d.id == pref_id && d.is_virtual()) {
            if !(dev.virtual_kind == Some(VirtualDeviceKind::FxSoundVirtual) && fxsound_busy) {
                return Some(dev.clone());
            }
        }
    }
    let priority = [
        VirtualDeviceKind::DualWaveVirtual,
        VirtualDeviceKind::VbCable,
        VirtualDeviceKind::FxSoundVirtual,
        VirtualDeviceKind::SteamStreaming,
    ];
    for kind in priority {
        if kind == VirtualDeviceKind::FxSoundVirtual && fxsound_busy {
            continue;
        }
        if let Some(dev) = devices.iter().find(|d| d.virtual_kind == Some(kind)) {
            return Some(dev.clone());
        }
    }
    None
}

/// Selects the best available virtual rendering endpoint using default priority.
pub fn pick_best_virtual_device(devices: &[AudioDeviceInfo]) -> Option<AudioDeviceInfo> {
    pick_best_virtual_device_with_pref(devices, None)
}

/// Picks the active real (non-virtual) playback device, preferring current default if non-virtual.
pub fn pick_default_real_device(devices: &[AudioDeviceInfo]) -> Option<AudioDeviceInfo> {
    let is_real_hardware = |d: &AudioDeviceInfo| -> bool {
        if d.is_virtual() {
            return false;
        }
        let lower = d.friendly_name.to_ascii_lowercase();
        !lower.contains("steam streaming")
            && !lower.contains("virtual audio")
            && !lower.contains("vb-audio")
    };
    devices
        .iter()
        .find(|d| d.is_default && is_real_hardware(d))
        .or_else(|| devices.iter().find(|d| is_real_hardware(d)))
        .or_else(|| devices.iter().find(|d| !d.is_virtual()))
        .cloned()
}

/// RAII guard that switches default playback to a virtual speaker on `takeover()` / `ensure_locked()`
/// and ALWAYS restores a valid physical speaker/headphone on `restore()` or `Drop`.
pub struct DefaultDeviceGuard {
    original_real_id: Option<String>,
    locked_virtual_id: Option<String>,
    taken_over: bool,
}

impl Default for DefaultDeviceGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultDeviceGuard {
    pub fn new() -> Self {
        Self {
            original_real_id: None,
            locked_virtual_id: None,
            taken_over: false,
        }
    }

    pub fn is_taken_over(&self) -> bool {
        self.taken_over
    }

    pub fn locked_virtual_id(&self) -> Option<&str> {
        if self.taken_over {
            self.locked_virtual_id.as_deref()
        } else {
            None
        }
    }

    pub fn takeover(
        &mut self,
        virtual_device_id: &str,
        real_device_id: &str,
    ) -> Result<(), DeviceError> {
        if self.original_real_id.is_none() && !real_device_id.is_empty() {
            self.original_real_id = Some(real_device_id.to_string());
        }
        set_default_playback_device(virtual_device_id)?;
        self.locked_virtual_id = Some(virtual_device_id.to_string());
        self.taken_over = true;
        Ok(())
    }

    /// Ensures Windows Default Playback is actively locked onto `virtual_device_id`.
    /// Returns `Ok(true)` if an actual `SetDefaultEndpoint` switch occurred, or `Ok(false)` if already locked.
    pub fn ensure_locked(
        &mut self,
        virtual_device_id: &str,
        virtual_currently_default: bool,
        fallback_real_id: Option<&str>,
    ) -> Result<bool, DeviceError> {
        if self.original_real_id.is_none() {
            if let Some(rid) = fallback_real_id {
                if !rid.is_empty() && rid != virtual_device_id {
                    self.original_real_id = Some(rid.to_string());
                }
            }
        }
        if self.taken_over
            && self.locked_virtual_id.as_deref() == Some(virtual_device_id)
            && virtual_currently_default
        {
            return Ok(false);
        }
        set_default_playback_device(virtual_device_id)?;
        self.locked_virtual_id = Some(virtual_device_id.to_string());
        self.taken_over = true;
        Ok(true)
    }

    pub fn restore(&mut self) {
        if !self.taken_over {
            return;
        }
        let mut restored = false;
        if let Some(real_id) = &self.original_real_id {
            if set_default_playback_device(real_id).is_ok() {
                restored = true;
            }
        }
        if !restored {
            if let Ok(devices) = enumerate_render_devices() {
                if let Some(real_dev) = pick_default_real_device(&devices) {
                    let _ = set_default_playback_device(&real_dev.id);
                }
            }
        }
        self.taken_over = false;
        self.locked_virtual_id = None;
    }
}

impl Drop for DefaultDeviceGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Installs the official Microsoft WHQL-signed VB-Audio Virtual Cable driver via elevated UAC prompt
/// and attempts to label its playback endpoint `DualWave 虚拟扬声器` (never modifying Steam/hardware speakers).
#[cfg(windows)]
pub fn install_dualwave_virtual_speaker() -> Result<String, DeviceError> {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    // Pick a clean writable staging folder (prefer non-C exe folder if writable, else %LOCALAPPDATA%)
    let stage_dir: PathBuf = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("driver-setup")))
        .filter(|d| fs::create_dir_all(d).is_ok())
        .unwrap_or_else(|| {
            let base = std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir());
            let d = base.join("DualWave").join("driver-setup");
            let _ = fs::create_dir_all(&d);
            d
        });

    let script_path = stage_dir.join("install_dualwave_virtual_speaker.ps1");
    let status_path = stage_dir.join("install_result.txt");
    let _ = fs::remove_file(&status_path);

    let ps_script = r#"param([string]$WorkDir, [string]$StatusFile)
$ErrorActionPreference = 'Stop'
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
function Write-Status([string]$msg) {
    [System.IO.File]::WriteAllText($StatusFile, $msg, $utf8NoBom)
}

try {
    New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
    $renderKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'

    function Find-VbCableRenderKeys {
        $found = @()
        if (Test-Path $renderKey) {
            Get-ChildItem $renderKey -ErrorAction SilentlyContinue | ForEach-Object {
                $props = Join-Path $_.PSPath 'Properties'
                if (Test-Path $props) {
                    $p = Get-ItemProperty $props -ErrorAction SilentlyContinue
                    $iface = [string]($p.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6')
                    $desc  = [string]($p.'{a45c254e-df1c-4efd-8020-67d146a850e0},2')
                    $state = (Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue).DeviceState
                    if ($state -eq 1 -and ($iface -like '*VB-Audio Virtual Cable*' -or $desc -like '*CABLE Input*' -or $desc -like '*DualWave*')) {
                        $found += $_.PSPath
                    }
                }
            }
        }
        return $found
    }

    $existing = @(Find-VbCableRenderKeys)
    if ($existing.Count -eq 0) {
        $zipFile = Join-Path $WorkDir 'VBCABLE_Driver_Pack45.zip'
        $extractDir = Join-Path $WorkDir 'vbcable'
        if (-not (Test-Path $zipFile)) {
            [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
            Invoke-WebRequest -Uri 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip' -OutFile $zipFile -UseBasicParsing -TimeoutSec 45
        }
        if (Test-Path $extractDir) { Remove-Item -Recurse -Force $extractDir }
        Expand-Archive -Path $zipFile -DestinationPath $extractDir -Force

        $setupExe = Join-Path $extractDir 'VBCABLE_Setup_x64.exe'
        if (-not (Test-Path $setupExe)) {
            $setupExe = (Get-ChildItem -Recurse -Path $extractDir -Filter 'VBCABLE_Setup_x64.exe' | Select-Object -First 1).FullName
        }
        if (-not $setupExe -or -not (Test-Path $setupExe)) {
            throw '未在驱动包中找到 VBCABLE_Setup_x64.exe'
        }

        $proc = Start-Process -FilePath $setupExe -ArgumentList '-i','-h' -WorkingDirectory (Split-Path $setupExe) -PassThru -Wait
        Start-Sleep -Seconds 2

        # Wait up to 8 seconds for Windows Audio Service to expose the new endpoint
        for ($i = 0; $i -lt 8; $i++) {
            $existing = @(Find-VbCableRenderKeys)
            if ($existing.Count -gt 0) { break }
            Start-Sleep -Seconds 1
        }
    }

    # Try labeling VB-Cable playback endpoint cleanly as "DualWave 虚拟扬声器" (safe best-effort)
    $renamed = $false
    foreach ($epKey in $existing) {
        try {
            $props = Join-Path $epKey 'Properties'
            Set-ItemProperty -Path $props -Name '{a45c254e-df1c-4efd-8020-67d146a850e0},2' -Value 'DualWave 虚拟扬声器' -ErrorAction Stop
            $renamed = $true
        } catch {
            # TrustedInstaller ACL may guard direct registry rename on some Win11 builds; VB-Cable still works natively!
        }
    }

    if ($existing.Count -gt 0) {
        if ($renamed) {
            Write-Status 'OK:已成功新增「DualWave 虚拟扬声器」（官方 WHQL 签名）并自动锁定！'
        } else {
            Write-Status 'OK:已成功安装官方 WHQL 虚拟扬声器（CABLE Input）并自动锁定！'
        }
    } else {
        Write-Status 'REBOOT:官方 WHQL 虚拟扬声器驱动已安装，请重启一次电脑后即可在声音输出中看到并自动锁定。'
    }
} catch {
    Write-Status ('ERR:' + $_.Exception.Message)
    exit 1
}
"#;

    fs::write(&script_path, ps_script)
        .map_err(|e| DeviceError::Win32(format!("无法写入驱动安装脚本: {e}")))?;

    // Launch elevated via UAC (`Start-Process -Verb RunAs -Wait`)
    let launcher_cmd = format!(
        "$p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File','{}','-WorkDir','{}','-StatusFile','{}'); exit $p.ExitCode",
        script_path.display().to_string().replace('\'', "''"),
        stage_dir.display().to_string().replace('\'', "''"),
        status_path.display().to_string().replace('\'', "''"),
    );

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &launcher_cmd])
        .output()
        .map_err(|e| DeviceError::Win32(format!("启动管理员安装程序失败: {e}")))?;

    if let Ok(raw) = fs::read_to_string(&status_path) {
        let trimmed = raw.trim();
        if let Some(msg) = trimmed.strip_prefix("OK:") {
            return Ok(msg.to_string());
        }
        if let Some(msg) = trimmed.strip_prefix("REBOOT:") {
            return Ok(msg.to_string());
        }
        if let Some(err) = trimmed.strip_prefix("ERR:") {
            return Err(DeviceError::Win32(format!("安装虚拟扬声器失败：{err}")));
        }
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            return Err(DeviceError::Win32(
                "已取消管理员授权或安装未完成，请重试并在 UAC 弹窗点击「是」。".into(),
            ));
        }
        return Err(DeviceError::Win32(format!("安装虚拟扬声器失败：{stderr}")));
    }

    Ok("官方 WHQL 虚拟扬声器安装流程已执行，正在重新扫描音频设备。".into())
}

#[cfg(not(windows))]
pub fn install_dualwave_virtual_speaker() -> Result<String, DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}
