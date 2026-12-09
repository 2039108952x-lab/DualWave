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

    use windows::core::{GUID, HRESULT, PCSTR, PCWSTR, PROPVARIANT};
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
        eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CLSCTX_ALL, STGM_READ, STGM_READWRITE,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE,
        REG_SZ,
    };
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use crate::device_manager::{
        classify_virtual_device_ex, enumerate_render_devices, is_fxsound_process_running,
        pick_default_real_device, propvariant_vt, read_endpoint_interface_name, read_prop_string,
        set_default_playback_device, ComGuard, VirtualDeviceKind, PKEY_DEVICE_DEVICE_DESC,
        VT_LPWSTR_RAW,
    };

    const HWID_ROOT_FXVAD: &str = "Root\\FXVAD";
    const INSTALLFLAG_FORCE: u32 = 0x0000_0001;

    #[link(name = "propsys")]
    extern "system" {
        fn PropVariantChangeType(
            ppropvar_dest: *mut PROPVARIANT,
            propvar_src: *const PROPVARIANT,
            flags: i32,
            vt: u16,
        ) -> HRESULT;
    }

    /// Constructs a `PROPVARIANT` strictly holding `VT_LPWSTR` (`vt = 31`), which Windows
    /// `MMDevice` `IPropertyStore::SetValue` persists as `REG_SZ`.
    /// Note: `windows_core::PROPVARIANT::from(&str)` produces `VT_BSTR` (`vt = 8`), which
    /// `MMDevApi` writes as `REG_BINARY` and causes `PKEY_Device_FriendlyName` to become blank `""`.
    pub(super) fn propvariant_from_lpwstr(s: &str) -> Result<PROPVARIANT, DeviceError> {
        let src = PROPVARIANT::from(s);
        let mut dst = PROPVARIANT::default();
        let hr = unsafe { PropVariantChangeType(&mut dst, &src, 0, VT_LPWSTR_RAW) };
        if hr.is_err() {
            return Err(DeviceError::Win32(format!(
                "PropVariantChangeType(VT_LPWSTR) 失败: {hr:?}"
            )));
        }
        if propvariant_vt(&dst) != VT_LPWSTR_RAW {
            return Err(DeviceError::Win32(format!(
                "PROPVARIANT 类型异常: expected VT_LPWSTR (31), got {}",
                propvariant_vt(&dst)
            )));
        }
        Ok(dst)
    }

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
        // Prefer a per-user cache dir so a standalone `.exe` dropped in Downloads / Desktop never
        // spawns a stray `driver` folder next to itself.
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let dir = PathBuf::from(local).join("DualWave").join("driver");
            if fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("driver")))
        {
            if fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
        let dir = std::env::temp_dir().join("DualWave").join("driver");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// The Microsoft catalog (`.cat`) stores the hash of `fxvad.inf` with CRLF line endings.
    /// Any LF-only copy (e.g. after a git `autocrlf` normalisation) fails SetupAPI verification
    /// with `0xE000024B` (ERROR_FILE_HASH_NOT_IN_CATALOG), so always stage a CRLF-exact INF.
    pub(super) fn normalize_inf_crlf(raw: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(raw.len() + raw.len() / 32);
        let mut prev = 0u8;
        for &b in raw {
            if b == b'\n' && prev != b'\r' {
                out.push(b'\r');
            }
            out.push(b);
            prev = b;
        }
        out
    }

    fn extract_embedded_driver_files(dir: &Path) -> Result<PathBuf, DeviceError> {
        fs::create_dir_all(dir)
            .map_err(|e| DeviceError::Win32(format!("无法创建驱动目录: {e}")))?;
        let inf_path = dir.join("fxvad.inf");
        let sys_path = dir.join("fxvad.sys");
        let cat_path = dir.join("fxvadNTAMD64.cat");

        fs::write(&inf_path, normalize_inf_crlf(FXVAD_INF))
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
                "UpdateDriverForPlugAndPlayDevicesW 失败 (0x{:08X}): {}",
                err.0,
                describe_setupapi_error(err.0)
            )))
        }
    }

    /// Human readable explanation for the most common SetupAPI / PnP install failures.
    pub(super) fn describe_setupapi_error(code: u32) -> &'static str {
        match code {
            0xE000_024B => "驱动文件校验与微软签名目录不一致（文件被改动或换行符被转换），请重新下载最新版",
            0xE000_0243 | 0xE000_0242 | 0xE000_0241 => "系统未信任驱动发布者，请在管理员授权弹窗中点「是」后重试",
            0xE000_0247 => "写入系统驱动库失败，请以管理员身份运行后重试",
            0xE000_0248 | 0xE000_0249 => "驱动安装被系统策略或安全软件拦截，请暂时放行后重试",
            0xE000_022D | 0xE000_022E => "该驱动不适用于当前 Windows 版本",
            0x0000_0005 => "权限不足，请以管理员身份运行",
            0x0000_0002 | 0x0000_0003 => "找不到驱动文件，请检查杀毒软件是否误删了 %LOCALAPPDATA%\\DualWave\\driver",
            0x0000_04C7 => "用户取消了管理员授权",
            _ => "请重启软件后重试，或在设置里点「安装 / 修复」",
        }
    }

    /// Overwrites `{a45c254e-df1c-4efd-8020-67d146a850e0},2` (`PKEY_Device_DeviceDesc`) as `REG_SZ`
    /// using only `KEY_SET_VALUE` (granted to `BUILTIN\Administrators` on `MMDevices\...\Properties`),
    /// healing legacy `REG_BINARY` (`VT_BSTR`) values if `IPropertyStore` keeps the old type.
    unsafe fn write_endpoint_desc_reg_sz(endpoint_id: &str, label: &str) -> bool {
        let Some(guid) = endpoint_id.split('.').last() else {
            return false;
        };
        if !(guid.starts_with('{') && guid.ends_with('}')) {
            return false;
        }
        let subkey = format!(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render\\{guid}\\Properties"
        );
        let subkey_w = to_wide_z(&subkey);
        let val_name_w = to_wide_z("{a45c254e-df1c-4efd-8020-67d146a850e0},2");
        let data_w = to_wide_z(label);
        let data_bytes =
            std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2);

        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = RegSetValueExW(
            hkey,
            PCWSTR(val_name_w.as_ptr()),
            0,
            REG_SZ,
            Some(data_bytes),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }

    unsafe fn verify_endpoint_label(dev: &windows::Win32::Media::Audio::IMMDevice) -> bool {
        let Ok(verify_store) = dev.OpenPropertyStore(STGM_READ) else {
            return false;
        };
        let new_friendly = read_prop_string(&verify_store, &PKEY_Device_FriendlyName);
        let new_vt = verify_store
            .GetValue(&PKEY_DEVICE_DEVICE_DESC)
            .map(|p| propvariant_vt(&p))
            .unwrap_or(0);
        new_vt == VT_LPWSTR_RAW && !new_friendly.trim().is_empty()
    }

    /// Renames (or repairs a corrupted blank) `FxSound Audio Enhancer` virtual speaker endpoint
    /// description to `DualWave 虚拟扬声器` using strict `VT_LPWSTR` (`REG_SZ`).
    /// Matches by BOTH `PKEY_Device_FriendlyName` and adapter interface name so previously
    /// blanked v1.2.2 endpoints are located and healed cleanly, then verifies via read-back.
    unsafe fn label_fxvad_endpoint_dualwave() -> bool {
        let Ok(val) = propvariant_from_lpwstr(DUALWAVE_SPEAKER_LABEL) else {
            return false;
        };
        let _com = ComGuard::init_mta();
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        // DEVICE_STATE_ACTIVE (1) | DEVICE_STATE_DISABLED (2) so even a disabled blank endpoint is repaired.
        let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE(0x0000_0003))
        else {
            return false;
        };
        let count = collection.GetCount().unwrap_or(0);
        let mut renamed = false;

        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let endpoint_id = dev
                .GetId()
                .ok()
                .map(|pw| {
                    let s = pw.to_string().unwrap_or_default();
                    windows::Win32::System::Com::CoTaskMemFree(Some(pw.0 as *const _));
                    s
                })
                .unwrap_or_default();
            let (friendly, iface, existing_desc_vt) = match dev.OpenPropertyStore(STGM_READ) {
                Ok(store) => {
                    let f = read_prop_string(&store, &PKEY_Device_FriendlyName);
                    let ifc = read_endpoint_interface_name(&store);
                    let vt = store
                        .GetValue(&PKEY_DEVICE_DEVICE_DESC)
                        .map(|p| propvariant_vt(&p))
                        .unwrap_or(0);
                    (f, ifc, vt)
                }
                Err(_) => continue,
            };
            let is_fxvad = matches!(
                classify_virtual_device_ex(&friendly, &iface),
                Some(VirtualDeviceKind::DualWaveVirtual | VirtualDeviceKind::FxSoundVirtual)
            );
            if !is_fxvad {
                continue;
            }
            if existing_desc_vt == VT_LPWSTR_RAW
                && !friendly.trim().is_empty()
                && friendly.to_ascii_lowercase().contains("dualwave")
            {
                renamed = true;
                continue;
            }
            // Primary path: direct `VT_LPWSTR` write via official Core Audio `IPropertyStore`.
            // Note: `BUILTIN\Administrators` has `SetValue` (not `Delete`) on `MMDevices\Properties`,
            // so write `VT_LPWSTR` directly first without requiring value deletion.
            if let Ok(rw_store) = dev.OpenPropertyStore(STGM_READWRITE) {
                let wrote = rw_store.SetValue(&PKEY_DEVICE_DEVICE_DESC, &val).is_ok()
                    && rw_store.Commit().is_ok();
                drop(rw_store);
                if wrote {
                    thread::sleep(Duration::from_millis(60));
                    if verify_endpoint_label(&dev) {
                        renamed = true;
                        continue;
                    }
                }
            }
            // Fallback path: write `REG_SZ` directly via `RegSetValueExW` (`KEY_SET_VALUE`) to
            // atomically replace any legacy `REG_BINARY` (`VT_BSTR`) value written by v1.2.2,
            // then trigger an `IPropertyStore::Commit()` so Audiosrv broadcasts the label update.
            if !endpoint_id.is_empty()
                && write_endpoint_desc_reg_sz(&endpoint_id, DUALWAVE_SPEAKER_LABEL)
            {
                if let Ok(rw_store) = dev.OpenPropertyStore(STGM_READWRITE) {
                    let _ = rw_store.SetValue(&PKEY_DEVICE_DEVICE_DESC, &val);
                    let _ = rw_store.Commit();
                }
                thread::sleep(Duration::from_millis(60));
                if verify_endpoint_label(&dev) {
                    renamed = true;
                }
            }
        }
        renamed
    }

    fn has_active_fxvad_endpoint() -> bool {
        enumerate_render_devices().is_ok_and(|devs| {
            devs.iter().any(|d| {
                matches!(
                    d.virtual_kind,
                    Some(VirtualDeviceKind::DualWaveVirtual | VirtualDeviceKind::FxSoundVirtual)
                )
            })
        })
    }

    /// Installs (or repairs the display label of) the embedded WHQL-signed virtual speaker driver
    /// directly (MUST be run elevated!).
    pub fn install_embedded_virtual_speaker_elevated() -> Result<String, DeviceError> {
        if is_fxsound_process_running() {
            return Err(DeviceError::Win32(
                "检测到原版 FxSound.exe 正在运行，请先退出原版 FxSound 再安装虚拟扬声器。".into(),
            ));
        }

        unsafe {
            // Fast-path repair: if the WHQL driver node & active endpoint already exist
            // (e.g. healing v1.2.2's blank VT_BSTR name), repair the endpoint label in <100ms
            // without bouncing the PnP driver.
            if has_fxvad_devnode() && has_active_fxvad_endpoint() && label_fxvad_endpoint_dualwave()
            {
                return Ok("已修复并锁定「DualWave 虚拟扬声器」（内置 WHQL 签名）！".into());
            }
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
                if has_active_fxvad_endpoint() {
                    endpoint_ready = true;
                    break;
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
                        let clean = err_msg
                            .trim()
                            .strip_prefix("Windows COM/Audio error:")
                            .map(str::trim)
                            .unwrap_or(err_msg.trim());
                        return Err(DeviceError::Win32(clean.to_string()));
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

#[cfg(all(test, windows, target_arch = "x86_64"))]
mod tests {
    use super::win_driver::{
        describe_setupapi_error, normalize_inf_crlf, propvariant_from_lpwstr,
    };
    use super::*;
    use crate::device_manager::{classify_virtual_device_ex, propvariant_vt, VirtualDeviceKind, VT_LPWSTR_RAW};

    #[test]
    fn label_propvariant_is_strictly_vt_lpwstr_not_bstr() {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;

        // Contrast: `PROPVARIANT::from(&str)` in windows-core 0.58 yields VT_BSTR (8),
        // which Windows MMDevices writes as REG_BINARY and renders as a blank speaker name!
        let bstr_pv = windows::core::PROPVARIANT::from(DUALWAVE_SPEAKER_LABEL);
        assert_eq!(propvariant_vt(&bstr_pv), 8);

        let pv = propvariant_from_lpwstr(DUALWAVE_SPEAKER_LABEL)
            .expect("propvariant_from_lpwstr must succeed");
        assert_eq!(propvariant_vt(&pv), VT_LPWSTR_RAW);

        let roundtrip = unsafe {
            let pw = PropVariantToStringAlloc(&pv).expect("PropVariantToStringAlloc");
            let s = pw.to_string().expect("utf16 decode");
            CoTaskMemFree(Some(pw.0 as *const _));
            s
        };
        assert_eq!(roundtrip, DUALWAVE_SPEAKER_LABEL);
    }

    #[test]
    fn blank_friendly_name_still_classifies_via_interface_name() {
        assert_eq!(
            classify_virtual_device_ex("", "FxSound Audio Enhancer"),
            Some(VirtualDeviceKind::FxSoundVirtual)
        );
        assert_eq!(
            classify_virtual_device_ex("   ", "VB-Audio Virtual Cable"),
            Some(VirtualDeviceKind::VbCable)
        );
        assert_eq!(
            classify_virtual_device_ex("DualWave 虚拟扬声器 (FxSound Audio Enhancer)", "FxSound Audio Enhancer"),
            Some(VirtualDeviceKind::DualWaveVirtual)
        );
        assert_eq!(
            classify_virtual_device_ex("", "Steam Streaming Speakers"),
            None
        );
    }

    #[test]
    fn staged_inf_is_always_crlf_exact_for_microsoft_catalog() {
        // Embedded INF must already be CRLF (catalog hash covers raw bytes incl. line endings).
        assert!(
            FXVAD_INF.windows(2).any(|w| w == b"\r\n"),
            "embedded fxvad.inf lost its CRLF line endings"
        );
        let bare_lf = FXVAD_INF
            .iter()
            .enumerate()
            .filter(|(i, &b)| b == b'\n' && (*i == 0 || FXVAD_INF[*i - 1] != b'\r'))
            .count();
        assert_eq!(bare_lf, 0, "embedded fxvad.inf contains bare LF");

        // Normalisation is idempotent and repairs LF-only copies byte-for-byte.
        let lf_only: Vec<u8> = FXVAD_INF
            .iter()
            .copied()
            .filter(|&b| b != b'\r')
            .collect();
        assert_ne!(lf_only.len(), FXVAD_INF.len());
        assert_eq!(normalize_inf_crlf(&lf_only), FXVAD_INF);
        assert_eq!(normalize_inf_crlf(FXVAD_INF), FXVAD_INF);
    }

    #[test]
    fn catalog_contains_crlf_inf_hash() {
        use std::collections::HashSet;
        // SHA-256 of fxvad.inf (CRLF) must appear verbatim inside the signed catalog.
        let cat_hex: String = FXVAD_CAT.iter().map(|b| format!("{b:02X}")).collect();
        let digest = sha256(&normalize_inf_crlf(FXVAD_INF));
        let hex: String = digest.iter().map(|b| format!("{b:02X}")).collect();
        assert!(cat_hex.contains(&hex), "catalog does not contain INF SHA-256");
        let _: HashSet<u8> = HashSet::new();
    }

    #[test]
    fn friendly_error_for_file_hash_not_in_catalog() {
        assert!(describe_setupapi_error(0xE000_024B).contains("签名目录"));
    }

    // Minimal dependency-free SHA-256 for the catalog regression test above.
    fn sha256(data: &[u8]) -> [u8; 32] {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let mut msg = data.to_vec();
        let bit_len = (data.len() as u64) * 8;
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let mut v = h;
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7]
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(maj);
                v[7] = v[6];
                v[6] = v[5];
                v[5] = v[4];
                v[4] = v[3].wrapping_add(t1);
                v[3] = v[2];
                v[2] = v[1];
                v[1] = v[0];
                v[0] = t1.wrapping_add(t2);
            }
            for i in 0..8 {
                h[i] = h[i].wrapping_add(v[i]);
            }
        }
        let mut out = [0u8; 32];
        for (i, word) in h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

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
