//! Persistent desktop preferences (Windows HKCU autostart, close button behavior,
//! color scheme, UI style presets, and extensible future option slots).
//!
//! Licensed under AGPL-3.0-or-later.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    MinimizeToTray,
    ExitApp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSchemePref {
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiStylePref {
    AcousticStudio,
    MinimalGlass,
    CyberConsole,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    /// Launch DualWave automatically on Windows sign-in (HKCU Run registry).
    pub autostart_enabled: bool,
    /// When launched with `--minimized` (e.g. via autostart), start quietly in system tray.
    pub start_minimized: bool,
    /// Preferred close button action (`minimize_to_tray` or `exit_app`).
    pub close_action: CloseAction,
    /// If true, clicking X immediately applies `close_action`; if false, asks every time.
    pub remember_close_choice: bool,
    /// Theme color scheme (`system`, `dark`, `light`).
    pub color_scheme: ColorSchemePref,
    /// Visual UI style preset (`acoustic_studio`, `minimal_glass`, `cyber_console`).
    pub ui_style: UiStylePref,
    /// Open in compact Lite bar by default instead of Pro studio panel.
    pub default_lite_view: bool,
    /// Whether the user has dismissed the one-time headphone multipoint (dual-link) reminder.
    pub dismissed_multipoint_notice: bool,
    /// Set true if the user explicitly declined the automatic first-launch UAC prompt for the built-in virtual speaker.
    pub auto_virtual_driver_declined: bool,
    /// Reserved key-value bag for future settings without breaking preference schema.
    pub extensions: BTreeMap<String, serde_json::Value>,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            autostart_enabled: false,
            start_minimized: true,
            close_action: CloseAction::MinimizeToTray,
            remember_close_choice: false,
            color_scheme: ColorSchemePref::System,
            ui_style: UiStylePref::AcousticStudio,
            default_lite_view: false,
            dismissed_multipoint_notice: false,
            auto_virtual_driver_declined: false,
            extensions: BTreeMap::new(),
        }
    }
}

impl AppPreferences {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("preferences.json");
        let mut prefs = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<AppPreferences>(&s).ok())
            .unwrap_or_default();
        // Sync autostart checkbox with live Windows registry truth
        prefs.autostart_enabled = query_windows_autostart();
        prefs
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = data_dir.join("preferences.json");
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
mod win_autostart {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
    };

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "DualWave";

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn query_windows_autostart() -> bool {
        let subkey = to_wide(RUN_SUBKEY);
        let val_name = to_wide(VALUE_NAME);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_QUERY_VALUE,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let exists = RegQueryValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                None,
                None,
                None,
                None,
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            exists
        }
    }

    pub fn set_windows_autostart(enabled: bool, start_minimized: bool) -> Result<(), String> {
        let subkey = to_wide(RUN_SUBKEY);
        let val_name = to_wide(VALUE_NAME);
        unsafe {
            let mut hkey = HKEY::default();
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
            .ok()
            .map_err(|e| format!("无法打开开机自启注册表项: {e}"))?;

            let res = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("无法获取程序路径: {e}"))?;
                let cmd = if start_minimized {
                    format!("\"{}\" --minimized", exe.display())
                } else {
                    format!("\"{}\"", exe.display())
                };
                let wide_val = to_wide(&cmd);
                let byte_slice = std::slice::from_raw_parts(
                    wide_val.as_ptr() as *const u8,
                    wide_val.len() * 2,
                );
                RegSetValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    0,
                    REG_SZ,
                    Some(byte_slice),
                )
                .ok()
                .map_err(|e| format!("写入开机自启失败: {e}"))
            } else {
                // Ignore ERROR_FILE_NOT_FOUND when deleting an already absent value
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
                Ok(())
            };
            let _ = RegCloseKey(hkey);
            res
        }
    }
}

#[cfg(windows)]
pub use win_autostart::{query_windows_autostart, set_windows_autostart};

#[cfg(not(windows))]
pub fn query_windows_autostart() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_windows_autostart(_enabled: bool, _start_minimized: bool) -> Result<(), String> {
    Ok(())
}
