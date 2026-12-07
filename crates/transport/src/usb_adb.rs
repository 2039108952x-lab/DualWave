//! Windows-side USB wired low-latency tunnel manager using Android ADB reverse port forwarding.
//! Licensed under AGPL-3.0-or-later.

use std::path::PathBuf;
use std::process::Command;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum UsbTunnelError {
    #[error("adb executable not found")]
    AdbNotFound,
    #[error("adb command failed: {0}")]
    CommandFailed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbDevice {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
}

pub struct UsbAdbManager {
    adb_path: Option<PathBuf>,
}

impl Default for UsbAdbManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UsbAdbManager {
    pub fn new() -> Self {
        Self {
            adb_path: Self::locate_adb(),
        }
    }

    pub fn adb_path(&self) -> Option<&PathBuf> {
        self.adb_path.as_ref()
    }

    pub fn locate_adb() -> Option<PathBuf> {
        // 1. ANDROID_HOME / ANDROID_SDK_ROOT
        for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
            if let Ok(root) = std::env::var(var) {
                let candidate = PathBuf::from(root)
                    .join("platform-tools")
                    .join(if cfg!(windows) { "adb.exe" } else { "adb" });
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        // 2. Known local D-drive SDK paths
        for known in [
            r"D:\Work\AndroidSDK\platform-tools\adb.exe",
            r"D:\AI\platform-tools\adb.exe",
        ] {
            let p = PathBuf::from(known);
            if p.is_file() {
                return Some(p);
            }
        }
        // 3. PATH lookup
        if let Ok(output) = Command::new(if cfg!(windows) { "where" } else { "which" })
            .arg("adb")
            .output()
        {
            if output.status.success() {
                let first = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .map(|l| PathBuf::from(l.trim()));
                if let Some(p) = first {
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    /// Lists USB-connected Android devices by querying the local ADB server socket (127.0.0.1:5037)
    /// directly (zero console flicker, ~1ms latency, never leaks inherited stdout pipes).
    pub fn list_usb_devices(&self) -> Result<Vec<UsbDevice>, UsbTunnelError> {
        use std::io::{Read, Write};
        use std::net::{SocketAddr, TcpStream};
        use std::time::Duration;

        let addr: SocketAddr = "127.0.0.1:5037".parse().unwrap();
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(80)) else {
            return Ok(Vec::new());
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(150)));

        // ADB smart-socket protocol: 4-hex-digit length prefix + command
        let cmd = b"host:devices-l";
        let req = format!("{:04x}{}", cmd.len(), "host:devices-l");
        if stream.write_all(req.as_bytes()).is_err() {
            return Ok(Vec::new());
        }
        let mut status = [0u8; 4];
        if stream.read_exact(&mut status).is_err() || &status != b"OKAY" {
            return Ok(Vec::new());
        }
        let mut len_hex = [0u8; 4];
        if stream.read_exact(&mut len_hex).is_err() {
            return Ok(Vec::new());
        }
        let Ok(body_len) = usize::from_str_radix(&String::from_utf8_lossy(&len_hex), 16) else {
            return Ok(Vec::new());
        };
        let mut body = vec![0u8; body_len.min(64 * 1024)];
        if stream.read_exact(&mut body).is_err() {
            return Ok(Vec::new());
        }
        let text = String::from_utf8_lossy(&body);
        let mut devices = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            let serial = parts[0].to_string();
            let state = parts[1].to_string();
            if serial.contains(':') {
                continue;
            }
            let model = parts
                .iter()
                .find_map(|p| p.strip_prefix("model:").map(ToString::to_string));
            devices.push(UsbDevice {
                serial,
                state,
                model,
            });
        }
        Ok(devices)
    }

    /// Sets up `adb reverse` so the Android app can reach the PC's control & USB-audio TCP ports
    /// on `127.0.0.1` over the USB cable with ~10ms latency.
    pub fn setup_reverse_tunnels(
        &self,
        serial: &str,
        ctrl_port: u16,
        usb_audio_port: u16,
    ) -> Result<(), UsbTunnelError> {
        let adb = self.adb_path.as_ref().ok_or(UsbTunnelError::AdbNotFound)?;
        for port in [ctrl_port, usb_audio_port] {
            let spec = format!("tcp:{port}");
            let mut cmd = Command::new(adb);
            cmd.args(["-s", serial, "reverse", &spec, &spec]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            let out = cmd.output()?;
            if !out.status.success() {
                return Err(UsbTunnelError::CommandFailed(
                    String::from_utf8_lossy(&out.stderr).trim().to_string(),
                ));
            }
        }
        Ok(())
    }

    pub fn remove_reverse_tunnels(
        &self,
        serial: &str,
        ctrl_port: u16,
        usb_audio_port: u16,
    ) -> Result<(), UsbTunnelError> {
        let adb = self.adb_path.as_ref().ok_or(UsbTunnelError::AdbNotFound)?;
        for port in [ctrl_port, usb_audio_port] {
            let spec = format!("tcp:{port}");
            let _ = Command::new(adb)
                .args(["-s", serial, "reverse", "--remove", &spec])
                .output();
        }
        Ok(())
    }
}
