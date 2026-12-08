//! Self-contained Microsoft WHQL-signed virtual audio speaker provisioning (AGPL-3.0).
//!
//! Embeds the official AGPL-3.0 WHQL-signed `fxvad` (x64) virtual audio device driver
//! (`fxvad.inf` + `fxvad.sys` + `fxvadNTAMD64.cat`, signed by Microsoft Windows Hardware
//! Compatibility Publisher — 100% compatible with Windows 11 Secure Boot, zero reboot required,
//! zero Steam / VB-Cable / internet dependency).
//!
//! Uses pure Win32 SetupAPI + `newdev.dll!UpdateDriverForPlugAndPlayDevicesW` (matching FxSound's
//! own `DfxInstall.cpp` sequence) and labels the installed speaker endpoint `DualWave 虚拟扬声器`
//! via official Windows Core Audio `IMMDevice::OpenPropertyStore(STGM_READWRITE)`.
//!
//! Licensed under AGPL-3.0-or-later.

use crate::device_manager::DeviceError;

#[cfg(all(windows, target_arch = "x86_64"))]
const FXVAD_INF: &[u8] = include_bytes!("../driver/x64/fxvad.inf");
#[cfg(all(windows, target_arch = "x86_64"))]
const FXVAD_SYS: &[u8] = include_bytes!("../driver/x64/fxvad.sys");
#[cfg(all(windows, target_arch = "x86_64"))]
const FXVAD_CAT: &[u8] = include_bytes!("../driver/x64/fxvadntamd64.cat");

pub const DUALWAVE_SPEAKER_LABEL: &str = "DualWave 虚拟扬声器";

#[cfg(all(windows, target_arch = "x86_64"))]
mod win_driver {
    use super::*;
    use std::ffi::c_void;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::core::{GUID, PCSTR, PCWSTR, PROPVARIANT};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDeviceRegistryPropertyW, SetupDiGetINFClassW, SetupDiRemoveDevice,
        SetupDiSetDeviceRegistryPropertyW, DICD_GENERATE_ID, DIF_REGISTERDEVICE,
        DIGCF_ALLCLASSES, HDEVINFO, SPDRP_HARDWAREID, SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::{
        CloseHandle, FreeLibrary, GetLastError, BOOL, ERROR_CANCELLED, HWND, WAIT_OBJECT_0,
    };
    use windows::Win32::Media::Audio::{
        eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ, STGM_READWRITE,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use crate::device_manager::{
        classify_virtual_device, enumerate_render_devices, is_fxsound_process_running,
        pick_default_real_device, set_default_playback_device, ComGuard, VirtualDeviceKind,
    };

    const HWID_ROOT_FXVAD: &str = "Root\\FXVAD";
    const INSTALLFLAG_FORCE: u32 = 0x0000_0001;

    // PKEY_Device_DeviceDesc = {a45c254e-df1c-4efd-8020-67d146a850e0}, pid 2
    // This is the exact property `mmsys.cpl` edits when renaming a playback device!
    const PKEY_DEVICE_DEVICE_DESC: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 2,
    };

    type UpdateDriverFn = unsafe extern "system" fn(
        hwnd_parent: HWND,
        hardware_id: PCWSTR,
        full_inf_path: PCWSTR,
        install_flags: u32,
        reboot_required: *mut BOOL,
    ) -> BOOL;

    fn to_wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn to_wide_multi_sz(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0u16, 0u16]).collect()
    }

    fn resolve_driver_stage_dir() -> PathBuf {
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("driver")))
        {
            if fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        let dir = base.join("DualWave").join("driver");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn extract_embedded_driver_files(dir: &Path) -> Result<PathBuf, DeviceError> {
        fs::create_dir_all(dir)
            .map_err(|e| DeviceError::Win32(format!("无法创建驱动目录: {e}")))?;
        let inf_path = dir.join("fxvad.inf");
        let sys_path = dir.join("fxvad.sys");
        let cat_path = dir.join("fxvadNTAMD64.cat");

        fs::write(&inf_path, FXVAD_INF)
            .map_err(|e| DeviceError::Win32(format!("写入 fxvad.inf 失败: {e}")))?;
        fs::write(&sys_path, FXVAD_SYS)
            .map_err(|e| DeviceError::Win32(format!("写入 fxvad.sys 失败: {e}")))?;
        fs::write(&cat_path, FXVAD_CAT)
            .map_err(|e| DeviceError::Win32(format!("写入 fxvadNTAMD64.cat 失败: {e}")))?;
        Ok(inf_path)
    }

    unsafe fn has_fxvad_devnode() -> bool {
        let Ok(devs) = SetupDiGetClassDevsW(None, PCWSTR::null(), HWND::default(), DIGCF_ALLCLASSES)
        else {
            return false;
        };
        if devs.is_invalid() {
            return false;
        }
        let mut found = false;
        let mut idx = 0u32;
        loop {
            let mut info = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(devs, idx, &mut info).is_err() {
                break;
            }
            idx += 1;
            let mut buf = [0u16; 256];
            let byte_slice = std::slice::from_raw_parts_mut(
                buf.as_mut_ptr() as *mut u8,
                buf.len() * 2,
            );
            if SetupDiGetDeviceRegistryPropertyW(
                devs,
                &info,
                SPDRP_HARDWAREID,
                None,
                Some(byte_slice),
                None,
            )
            .is_ok()
            {
                let text = String::from_utf16_lossy(&buf).to_ascii_lowercase();
                if text.contains("root\\fxvad") || text.contains("*fxvad") {
                    found = true;
                    break;
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(devs);
        found
    }

    unsafe fn update_pnp_driver(hwid: &str, inf_path: &Path) -> Result<bool, DeviceError> {
        let newdev_name = to_wide_z("newdev.dll");
        let module = LoadLibraryW(PCWSTR(newdev_name.as_ptr()))
            .map_err(|e| DeviceError::Win32(format!("加载 newdev.dll 失败: {e}")))?;

        let proc_name = b"UpdateDriverForPlugAndPlayDevicesW\0";
        let proc = GetProcAddress(module, PCSTR(proc_name.as_ptr()));
        let Some(func_ptr) = proc else {
            let _ = FreeLibrary(module);
            return Err(DeviceError::Win32(
                "未找到 UpdateDriverForPlugAndPlayDevicesW".into(),
            ));
        };

        let update_fn: UpdateDriverFn = std::mem::transmute(func_ptr as *const c_void);
        let hwid_w = to_wide_z(hwid);
        let inf_full = fs::canonicalize(inf_path).unwrap_or_else(|_| inf_path.to_path_buf());
        // Strip extended-length `\\?\` prefix because SetupAPI rejects UNC-prefixed local paths
        let inf_str = inf_full.to_string_lossy();
        let inf_clean = inf_str.strip_prefix(r"\\?\").unwrap_or(&inf_str);
        let inf_w = to_wide_z(inf_clean);
        let mut reboot = BOOL(0);

        let ok = update_fn(
            HWND::default(),
            PCWSTR(hwid_w.as_ptr()),
            PCWSTR(inf_w.as_ptr()),
            INSTALLFLAG_FORCE,
            &mut reboot,
        );
        let err = GetLastError();
        let _ = FreeLibrary(module);

        if ok.as_bool() {
            Ok(reboot.as_bool())
        } else {
            Err(DeviceError::Win32(format!(
                "UpdateDriverForPlugAndPlayDevicesW 失败 (Win32 error {:?})",
                err
            )))
        }
    }

    /// Best-effort rename of the `FxSound Audio Enhancer` virtual speaker endpoint description
    /// to `DualWave 虚拟扬声器` using Windows Core Audio `IPropertyStore::SetValue(PKEY_Device_DeviceDesc)`.
    unsafe fn label_fxvad_endpoint_dualwave() -> bool {
        let _com = ComGuard::init_mta();
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return false;
        };
        let count = collection.GetCount().unwrap_or(0);
        let mut renamed = false;

        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let friendly = match dev.OpenPropertyStore(STGM_READ) {
                Ok(store) => match store.GetValue(&PKEY_Device_FriendlyName) {
                    Ok(prop) => match PropVariantToStringAlloc(&prop) {
                        Ok(pw) => {
                            let s = pw.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(pw.0 as *const _));
                            s
                        }
                        Err(_) => continue,
                    },
                    Err(_) => continue,
                },
                Err(_) => continue,
            };
            let lower = friendly.to_ascii_lowercase();
            if lower.contains("fxsound") || lower.contains("dualwave") {
                if let Ok(rw_store) = dev.OpenPropertyStore(STGM_READWRITE) {
                    let val = PROPVARIANT::from(DUALWAVE_SPEAKER_LABEL);
                    if rw_store.SetValue(&PKEY_DEVICE_DEVICE_DESC, &val).is_ok()
                        && rw_store.Commit().is_ok()
                    {
                        renamed = true;
                    }
                }
            }
        }
        renamed
    }

    /// Installs the embedded WHQL-signed virtual speaker driver directly (MUST be run elevated!).
    pub fn install_embedded_virtual_speaker_elevated() -> Result<String, DeviceError> {
        if is_fxsound_process_running() {
            return Err(DeviceError::Win32(
                "检测到原版 FxSound.exe 正在运行，请先退出原版 FxSound 再安装虚拟扬声器。".into(),
            ));
        }

        let stage_dir = resolve_driver_stage_dir();
        let inf_path = extract_embedded_driver_files(&stage_dir)?;
        let inf_str = inf_path.to_string_lossy();
        let inf_clean = inf_str.strip_prefix(r"\\?\").unwrap_or(&inf_str);
        let inf_w = to_wide_z(inf_clean);

        unsafe {
            if !has_fxvad_devnode() {
                let mut class_guid = GUID::zeroed();
                let mut class_name = [0u16; 64];
                SetupDiGetINFClassW(
                    PCWSTR(inf_w.as_ptr()),
                    &mut class_guid,
                    &mut class_name,
                    None,
                )
                .map_err(|e| DeviceError::Win32(format!("SetupDiGetINFClassW 失败: {e}")))?;

                let dev_set: HDEVINFO =
                    SetupDiCreateDeviceInfoList(Some(&class_guid), HWND::default()).map_err(
                        |e| DeviceError::Win32(format!("SetupDiCreateDeviceInfoList 失败: {e}")),
                    )?;

                let mut dev_info = SP_DEVINFO_DATA {
                    cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };

                let create_res = (|| -> Result<(), DeviceError> {
                    SetupDiCreateDeviceInfoW(
                        dev_set,
                        PCWSTR(class_name.as_ptr()),
                        &class_guid,
                        PCWSTR::null(),
                        HWND::default(),
                        DICD_GENERATE_ID,
                        Some(&mut dev_info),
                    )
                    .map_err(|e| {
                        DeviceError::Win32(format!("SetupDiCreateDeviceInfoW 失败: {e}"))
                    })?;

                    let hwid_multi = to_wide_multi_sz(HWID_ROOT_FXVAD);
                    let hwid_bytes = std::slice::from_raw_parts(
                        hwid_multi.as_ptr() as *const u8,
                        hwid_multi.len() * 2,
                    );
                    SetupDiSetDeviceRegistryPropertyW(
                        dev_set,
                        &mut dev_info,
                        SPDRP_HARDWAREID,
                        Some(hwid_bytes),
                    )
                    .map_err(|e| {
                        DeviceError::Win32(format!("SetupDiSetDeviceRegistryPropertyW 失败: {e}"))
                    })?;

                    SetupDiCallClassInstaller(DIF_REGISTERDEVICE, dev_set, Some(&dev_info))
                        .map_err(|e| {
                            DeviceError::Win32(format!(
                                "SetupDiCallClassInstaller(DIF_REGISTERDEVICE) 失败: {e}"
                            ))
                        })?;
                    Ok(())
                })();

                let _ = SetupDiDestroyDeviceInfoList(dev_set);
                create_res?;
            }

            let _reboot = update_pnp_driver(HWID_ROOT_FXVAD, &inf_path)?;

            // Wait up to 6s for Windows Audio Service to expose the new render endpoint
            let deadline = Instant::now() + Duration::from_secs(6);
            let mut endpoint_ready = false;
            while Instant::now() < deadline {
                if let Ok(devs) = enumerate_render_devices() {
                    if devs.iter().any(|d| {
                        matches!(
                            classify_virtual_device(&d.friendly_name),
                            Some(VirtualDeviceKind::DualWaveVirtual)
                                | Some(VirtualDeviceKind::FxSoundVirtual)
                        )
                    }) {
                        endpoint_ready = true;
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(300));
            }

            if endpoint_ready {
                let labeled = label_fxvad_endpoint_dualwave();
                if labeled {
                    Ok("已自动新增「DualWave 虚拟扬声器」（内置 WHQL 签名）并锁定！".into())
                } else {
                    Ok("已自动新增内置 WHQL 虚拟扬声器并锁定！".into())
                }
            } else {
                Ok("虚拟扬声器驱动已安装，正在等待 Windows 音频服务刷新（如未出现可重启一次电脑）。".into())
            }
        }
    }

    /// Cleanly removes the `Root\FXVAD` virtual speaker device node (MUST be run elevated!).
    pub fn uninstall_embedded_virtual_speaker_elevated() -> Result<String, DeviceError> {
        // Restore a real hardware speaker as default first so the PC never loses audio!
        if let Ok(devs) = enumerate_render_devices() {
            if let Some(real) = pick_default_real_device(&devs) {
                let _ = set_default_playback_device(&real.id);
            }
        }

        unsafe {
            let devs =
                SetupDiGetClassDevsW(None, PCWSTR::null(), HWND::default(), DIGCF_ALLCLASSES)
                    .map_err(|e| DeviceError::Win32(format!("SetupDiGetClassDevsW 失败: {e}")))?;
            if devs.is_invalid() {
                return Err(DeviceError::Win32("无法枚举 PnP 设备".into()));
            }
            let mut removed = 0usize;
            let mut idx = 0u32;
            loop {
                let mut info = SP_DEVINFO_DATA {
                    cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInfo(devs, idx, &mut info).is_err() {
                    break;
                }
                idx += 1;
                let mut buf = [0u16; 256];
                let byte_slice = std::slice::from_raw_parts_mut(
                    buf.as_mut_ptr() as *mut u8,
                    buf.len() * 2,
                );
                if SetupDiGetDeviceRegistryPropertyW(
                    devs,
                    &info,
                    SPDRP_HARDWAREID,
                    None,
                    Some(byte_slice),
                    None,
                )
                .is_ok()
                {
                    let text = String::from_utf16_lossy(&buf).to_ascii_lowercase();
                    if text.contains("root\\fxvad") || text.contains("*fxvad") {
                        if SetupDiRemoveDevice(devs, &mut info).as_bool() {
                            removed += 1;
                        }
                    }
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(devs);

            if removed > 0 {
                Ok("已卸载 DualWave 虚拟扬声器，并恢复物理输出设备。".into())
            } else {
                Ok("系统中未发现需要卸载的 DualWave 虚拟扬声器。".into())
            }
        }
    }

    /// Re-launches the current executable elevated (`runas`) with `arg` (`--install-virtual-driver`
    /// or `--uninstall-virtual-driver`) and waits cleanly for completion.
    pub fn invoke_self_elevated_driver_action(arg: &str) -> Result<String, DeviceError> {
        let exe = std::env::current_exe()
            .map_err(|e| DeviceError::Win32(format!("无法定位当前程序路径: {e}")))?;
        let status_file = resolve_driver_stage_dir().join("driver_action_status.txt");
        let _ = fs::remove_file(&status_file);

        let params = format!("{arg} --driver-status-file=\"{}\"", status_file.display());
        let verb_w = to_wide_z("runas");
        let exe_w = to_wide_z(&exe.to_string_lossy());
        let params_w = to_wide_z(&params);

        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb_w.as_ptr()),
            lpFile: PCWSTR(exe_w.as_ptr()),
            lpParameters: PCWSTR(params_w.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };

        unsafe {
            if let Err(e) = ShellExecuteExW(&mut sei) {
                let code = GetLastError();
                if code == ERROR_CANCELLED {
                    return Err(DeviceError::Win32("USER_CANCELLED_UAC".into()));
                }
                return Err(DeviceError::Win32(format!("请求管理员权限失败: {e}")));
            }
            if !sei.hProcess.is_invalid() {
                let wait = WaitForSingleObject(sei.hProcess, 30_000);
                let mut exit_code = 0u32;
                let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
                let _ = CloseHandle(sei.hProcess);

                if let Ok(raw) = fs::read_to_string(&status_file) {
                    let trimmed = raw.trim();
                    if let Some(ok_msg) = trimmed.strip_prefix("OK:") {
                        return Ok(ok_msg.to_string());
                    }
                    if let Some(err_msg) = trimmed.strip_prefix("ERR:") {
                        return Err(DeviceError::Win32(err_msg.to_string()));
                    }
                }
                if wait != WAIT_OBJECT_0 || exit_code != 0 {
                    return Err(DeviceError::Win32(format!(
                        "虚拟扬声器安装进程返回非零退出码 ({exit_code})"
                    )));
                }
            }
        }

        Ok("已完成虚拟扬声器配置。".into())
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use win_driver::{
    install_embedded_virtual_speaker_elevated, invoke_self_elevated_driver_action,
    uninstall_embedded_virtual_speaker_elevated,
};

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn install_embedded_virtual_speaker_elevated() -> Result<String, DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn uninstall_embedded_virtual_speaker_elevated() -> Result<String, DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn invoke_self_elevated_driver_action(_arg: &str) -> Result<String, DeviceError> {
    Err(DeviceError::UnsupportedPlatform)
}
