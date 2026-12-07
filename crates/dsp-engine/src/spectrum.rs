//! Real-time 10-band spectrum analyzer (lock-free, zero allocation on audio thread).
//! Licensed under AGPL-3.0-or-later.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::eq_stage::BANDS_10;

/// Lock-free spectrum snapshot shared between audio callback and UI thread.
#[derive(Clone, Debug)]
pub struct SpectrumSnapshot {
    bands: Arc<[AtomicU32; 10]>,
}

impl Default for SpectrumSnapshot {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumSnapshot {
    pub fn new() -> Self {
        Self {
            bands: Arc::new(std::array::from_fn(|_| AtomicU32::new(0))),
        }
    }

    pub fn store(&self, values: &[f32; 10]) {
        for (slot, &val) in self.bands.iter().zip(values.iter()) {
            slot.store(val.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn load(&self, out: &mut [f32; 10]) {
        for (slot, dst) in self.bands.iter().zip(out.iter_mut()) {
            *dst = f32::from_bits(slot.load(Ordering::Relaxed));
        }
    }
}

/// Lightweight 10-band constant-Q biquad bandpass bank for 60fps spectrum visualization.
#[derive(Clone, Debug)]
pub struct SpectrumAnalyzer {
    fs: f32,
    // Biquad bandpass coefficients per band
    b0: [f32; 10],
    a1: [f32; 10],
    a2: [f32; 10],
    // State per band
    z1: [f32; 10],
    z2: [f32; 10],
    smoothed: [f32; 10],
    snapshot: SpectrumSnapshot,
}

impl SpectrumAnalyzer {
    pub fn new(fs: f32) -> Self {
        let mut s = Self {
            fs,
            b0: [0.0; 10],
            a1: [0.0; 10],
            a2: [0.0; 10],
            z1: [0.0; 10],
            z2: [0.0; 10],
            smoothed: [0.0; 10],
            snapshot: SpectrumSnapshot::new(),
        };
        s.recalc(fs);
        s
    }

    pub fn snapshot_handle(&self) -> SpectrumSnapshot {
        self.snapshot.clone()
    }

    pub fn set_sample_rate(&mut self, fs: f32) {
        if (self.fs - fs).abs() > 0.5 {
            self.recalc(fs);
        }
    }

    pub fn reset(&mut self) {
        self.z1 = [0.0; 10];
        self.z2 = [0.0; 10];
        self.smoothed = [0.0; 10];
        self.snapshot.store(&self.smoothed);
    }

    fn recalc(&mut self, fs: f32) {
        self.fs = fs.max(8000.0);
        let q = 2.2_f32;
        for (i, &fc) in BANDS_10.iter().enumerate() {
            let clamped_fc = fc.min(self.fs * 0.45);
            let w0 = 2.0 * std::f32::consts::PI * clamped_fc / self.fs;
            let sin_w = w0.sin();
            let cos_w = w0.cos();
            let alpha = sin_w / (2.0 * q);
            let a0 = 1.0 + alpha;
            self.b0[i] = alpha / a0;
            self.a1[i] = (-2.0 * cos_w) / a0;
            self.a2[i] = (1.0 - alpha) / a0;
        }
        self.reset();
    }

    /// Analyzes first 2 channels (or mono) of an interleaved buffer and publishes smoothed bars.
    pub fn analyze(&mut self, buf: &[f32], channels: usize) {
        if channels == 0 || buf.is_empty() {
            return;
        }
        let frames = buf.len() / channels;
        if frames == 0 {
            return;
        }
        let mut energy = [0.0_f32; 10];
        let mut k = 0;
        for _ in 0..frames {
            let mono = if channels >= 2 {
                0.5 * (buf[k] + buf[k + 1])
            } else {
                buf[k]
            };
            for i in 0..10 {
                // TDF2 bandpass (b1 = 0, b2 = -b0)
                let b0 = self.b0[i];
                let y = b0 * mono + self.z1[i];
                self.z1[i] = -self.a1[i] * y + self.z2[i];
                self.z2[i] = -b0 * mono - self.a2[i] * y;
                energy[i] += y * y;
            }
            k += channels;
        }

        let inv_n = 1.0 / (frames as f32);
        for i in 0..10 {
            let rms = (energy[i] * inv_n).sqrt();
            let db = 20.0 * (rms.max(1e-6)).log10();
            // Map [-60 dBFS .. 0 dBFS] -> [0.0 .. 1.0]
            let norm = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            let prev = self.smoothed[i];
            self.smoothed[i] = if norm > prev {
                prev + (norm - prev) * 0.55
            } else {
                prev * 0.85 + norm * 0.15
            };
        }
        self.snapshot.store(&self.smoothed);
    }

    pub fn read_bands(&self, out: &mut [f32; 10]) {
        *out = self.smoothed;
    }
}
