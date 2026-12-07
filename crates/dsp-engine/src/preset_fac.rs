//! FxSound `.fac` (Version 9.0 vals text) preset parser/writer and per-headphone preset registry.
//!
//! Matches `DfxDspPreset.cpp` and `Factsoft/*.fac` layout.
//! Licensed under AGPL-3.0-or-later.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::controls::{midi_to_slider, slider_to_midi};
use crate::eq_stage::{default_band_freqs, remap_gains};
use crate::DspSettings;

pub const FAC_FILE_VERSION: u32 = 9;
pub const MAX_USER_PRESETS: usize = 120;

#[derive(Debug, Error)]
pub enum PresetError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid .fac preset format: {0}")]
    InvalidFormat(String),
    #[error("Empty preset name")]
    EmptyName,
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FacPreset {
    pub name: String,
    pub version: f32,
    pub clarity: f32,
    pub clarity_on: bool,
    pub surround: f32,
    pub surround_on: bool,
    pub ambience: f32,
    pub ambience_on: bool,
    pub dynamic_boost: f32,
    pub dynamic_boost_on: bool,
    pub bass_boost: f32,
    pub bass_boost_on: bool,
    pub headphone_on: bool,
    pub eq_on: bool,
    pub band_freqs_hz: Vec<f32>,
    pub band_gains_db: Vec<f32>,
}

/// Sanitizes preset name (removes Windows invalid filename chars, truncates to 64 chars).
pub fn sanitize_preset_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .take(64)
        .collect();
    cleaned.trim().to_string()
}

fn parse_leading_number<T: std::str::FromStr>(line: &str) -> Option<T> {
    let before_colon = line.split(':').next()?.trim();
    before_colon.parse::<T>().ok()
}

/// Parses an FxSound `.fac` text file into a structured `FacPreset`.
pub fn parse_fac(content: &str) -> Result<FacPreset, PresetError> {
    let lines: Vec<&str> = content.lines().map(|l| l.trim()).collect();
    if lines.len() < 20 {
        return Err(PresetError::InvalidFormat("file too short".into()));
    }

    let version: f32 = lines
        .get(1)
        .and_then(|l| parse_leading_number::<f32>(l))
        .ok_or_else(|| PresetError::InvalidFormat("missing Version".into()))?;
    let name = lines
        .get(2)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if name.is_empty() {
        return Err(PresetError::EmptyName);
    }

    let mut mains = [0i32; 6];
    let mut app_ints = [0i32; 7];
    let mut eq_on = true;
    let mut band_freqs_hz = Vec::new();
    let mut band_gains_db = Vec::new();

    let mut i = 3;
    while i < lines.len() {
        let line = lines[i];
        if let Some((val_part, label_part)) = line.split_once(':') {
            let label = label_part.trim();
            let val_str = val_part.trim();
            if let Some(idx_str) = label.strip_prefix("Main ") {
                if let (Ok(idx), Ok(val)) = (idx_str.trim().parse::<usize>(), val_str.parse::<i32>())
                {
                    if idx < mains.len() {
                        mains[idx] = val;
                    }
                }
            } else if let Some(rest) = label.strip_prefix("Integer[") {
                if let Some(idx_str) = rest.strip_suffix(']') {
                    if let (Ok(idx), Ok(val)) =
                        (idx_str.trim().parse::<usize>(), val_str.parse::<i32>())
                    {
                        if idx < app_ints.len() {
                            app_ints[idx] = val;
                        }
                    }
                }
            } else if label.eq_ignore_ascii_case("On/Off Flag") {
                if let Ok(v) = val_str.parse::<i32>() {
                    eq_on = v != 0;
                }
            } else if label.eq_ignore_ascii_case("CF") {
                if let Ok(cf) = val_str.parse::<f32>() {
                    band_freqs_hz.push(cf);
                }
            } else if label.eq_ignore_ascii_case("Boost/Cut") {
                if let Ok(gain) = val_str.parse::<f32>() {
                    band_gains_db.push(gain);
                }
            }
        }
        i += 1;
    }

    if band_freqs_hz.is_empty() || band_freqs_hz.len() != band_gains_db.len() {
        band_freqs_hz = default_band_freqs(10);
        band_gains_db = vec![0.0; 10];
        eq_on = true;
    }

    let clarity_on = app_ints[0] != 0;
    let surround_on = app_ints[1] != 0;
    let ambience_on = app_ints[2] != 0;
    let dynamic_boost_on = app_ints[3] != 0;
    let (bass_boost_on, bass_midi) = if version < 3.0 {
        (true, 0)
    } else {
        (app_ints[4] != 0, mains[5])
    };
    let headphone_on = if version < 4.0 {
        false
    } else {
        app_ints[5] != 0
    };

    Ok(FacPreset {
        name,
        version,
        clarity: if clarity_on { midi_to_slider(mains[0]) } else { 0.0 },
        clarity_on,
        surround: if surround_on { midi_to_slider(mains[1]) } else { 0.0 },
        surround_on,
        ambience: if ambience_on { midi_to_slider(mains[3]) } else { 0.0 },
        ambience_on,
        dynamic_boost: if dynamic_boost_on {
            midi_to_slider(mains[4])
        } else {
            0.0
        },
        dynamic_boost_on,
        bass_boost: if bass_boost_on {
            midi_to_slider(bass_midi)
        } else {
            0.0
        },
        bass_boost_on,
        headphone_on,
        eq_on,
        band_freqs_hz,
        band_gains_db,
    })
}

pub fn load_fac_file(path: impl AsRef<Path>) -> Result<FacPreset, PresetError> {
    let text = fs::read_to_string(path)?;
    parse_fac(&text)
}

/// Serializes a `DspSettings` + name into FxSound Version 9.0 `.fac` format.
pub fn serialize_fac(name: &str, settings: &DspSettings) -> Result<String, PresetError> {
    let clean_name = sanitize_preset_name(name);
    if clean_name.is_empty() {
        return Err(PresetError::EmptyName);
    }

    let m_fid = slider_to_midi(settings.clarity);
    let m_sur = slider_to_midi(settings.surround);
    let m_amb = slider_to_midi(settings.ambience);
    let m_dyn = slider_to_midi(settings.dynamic_boost);
    let m_bass = slider_to_midi(settings.bass_boost);

    let int_flag = |v: f32| -> i32 { if v != 0.0 { 1 } else { 0 } };
    let num_bands = settings.band_freqs_hz.len().min(settings.band_gains_db.len());

    let mut out = String::with_capacity(1024);
    out.push_str("CLASS1 : Effect Type\r\n");
    out.push_str(&format!("{FAC_FILE_VERSION}: Version\r\n"));
    out.push_str(&format!("{clean_name}\r\n"));
    out.push_str("0: Double Params Flag\r\n");
    out.push_str("1: Total number of elements\r\n");
    out.push_str(&format!("{m_fid}: Main 0\r\n"));
    out.push_str(&format!("{m_sur}: Main 1\r\n"));
    out.push_str("0: Main 2\r\n");
    out.push_str(&format!("{m_amb}: Main 3\r\n"));
    out.push_str(&format!("{m_dyn}: Main 4\r\n"));
    out.push_str(&format!("{m_bass}: Main 5\r\n"));
    out.push_str("0: Element Number\r\n");
    for p in 0..7 {
        out.push_str(&format!("   0: Param {p}\r\n"));
    }
    out.push_str("7: Number of Application Dependent Integers\r\n");
    out.push_str("0: Number of Application Dependent Reals\r\n");
    out.push_str("0: Number of Application Dependent Strings\r\n");
    out.push_str(&format!("{}: Integer[0]\r\n", int_flag(settings.clarity)));
    out.push_str(&format!("{}: Integer[1]\r\n", int_flag(settings.surround)));
    out.push_str(&format!("{}: Integer[2]\r\n", int_flag(settings.ambience)));
    out.push_str(&format!("{}: Integer[3]\r\n", int_flag(settings.dynamic_boost)));
    out.push_str(&format!("{}: Integer[4]\r\n", int_flag(settings.bass_boost)));
    out.push_str("0: Integer[5]\r\n");
    out.push_str("2: Integer[6]\r\n");
    out.push_str(&format!("{num_bands}: Number of EQ Bands\r\n"));
    out.push_str(&format!(
        "{}: On/Off Flag\r\n",
        if settings.eq_enabled { 1 } else { 0 }
    ));
    for idx in 0..num_bands {
        out.push_str(&format!("Band {}\r\n", idx + 1));
        out.push_str(&format!("   {}: CF\r\n", settings.band_freqs_hz[idx]));
        out.push_str(&format!("   {}: Boost/Cut\r\n", settings.band_gains_db[idx]));
    }
    Ok(out)
}

impl FacPreset {
    /// Applies this preset onto existing `DspSettings`.
    /// Per FxSound §5: if band counts match, apply both CF & Boost/Cut;
    /// if they differ, interpolate gains only and keep current frequency grid.
    pub fn apply_to(&self, target: &mut DspSettings) {
        target.clarity = self.clarity;
        target.surround = self.surround;
        target.ambience = self.ambience;
        target.dynamic_boost = self.dynamic_boost;
        target.bass_boost = self.bass_boost;
        target.eq_enabled = self.eq_on;

        let cur_n = target.band_freqs_hz.len();
        if self.band_freqs_hz.len() == cur_n {
            target.band_freqs_hz = self.band_freqs_hz.clone();
            target.band_gains_db = self.band_gains_db.clone();
        } else {
            target.band_gains_db = remap_gains(&self.band_gains_db, cur_n);
        }
    }
}

/// Per-headphone preset binding store (remembers preferred preset per connected audio device ID).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HeadphoneProfileStore {
    pub bindings: HashMap<String, String>,
    pub custom_presets: HashMap<String, DspSettings>,
}

impl HeadphoneProfileStore {
    pub fn bind_headphone(&mut self, device_id: impl Into<String>, preset_name: impl Into<String>) {
        self.bindings.insert(device_id.into(), preset_name.into());
    }

    pub fn preset_for_headphone(&self, device_id: &str) -> Option<&str> {
        self.bindings.get(device_id).map(String::as_str)
    }

    pub fn save_custom_preset(
        &mut self,
        name: &str,
        settings: DspSettings,
    ) -> Result<String, PresetError> {
        let clean = sanitize_preset_name(name);
        if clean.is_empty() {
            return Err(PresetError::EmptyName);
        }
        if !self.custom_presets.contains_key(&clean) && self.custom_presets.len() >= MAX_USER_PRESETS
        {
            return Err(PresetError::InvalidFormat(format!(
                "maximum user presets ({MAX_USER_PRESETS}) reached"
            )));
        }
        self.custom_presets.insert(clean.clone(), settings);
        Ok(clean)
    }

    pub fn to_json(&self) -> Result<String, PresetError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(data: &str) -> Result<Self, PresetError> {
        Ok(serde_json::from_str(data)?)
    }
}
