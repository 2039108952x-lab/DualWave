//! Aural exciter ("Fidelity" / "Clarity") - 1:1 port of `aural.js` / `Auralp32.c`.
//! Licensed under AGPL-3.0-or-later.

use crate::controls::AuralParams;

const BIAS: f32 = 1.0e-30;

#[derive(Clone, Debug, Default)]
pub struct Aural {
    o1: f32,
    o2: f32,
    i1: f32,
    i2: f32,
    p1: f32,
    p2: f32,
    j1: f32,
    j2: f32,
}

impl Aural {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Processes interleaved stereo in place.
    pub fn process_stereo(&mut self, buf: &mut [f32], p: &AuralParams) {
        let frames = buf.len() / 2;
        let mut k = 0;
        for _ in 0..frames {
            let in1 = buf[k];
            let in2 = buf[k + 1];

            let mut h = (self.o1 * p.a1) + (self.o2 * p.a0);
            self.o2 = self.o1;
            h += (((in1 + BIAS) - (2.0_f32 * self.i1)) + self.i2) * p.gain;
            self.o1 = h;
            self.i2 = self.i1;
            self.i1 = in1;
            h *= p.drive;
            let odd1 = (h as f64).sin() as f32;
            let even1 = if h > 0.0_f32 { h } else { 0.0_f32 };
            let out1 = in1 + ((p.even * even1) + (p.odd * odd1));

            let mut h2 = (self.p1 * p.a1) + (self.p2 * p.a0);
            self.p2 = self.p1;
            h2 += (((in2 + BIAS) - (2.0_f32 * self.j1)) + self.j2) * p.gain;
            self.p1 = h2;
            self.j2 = self.j1;
            self.j1 = in2;
            h2 *= p.drive;
            let odd2 = (h2 as f64).sin() as f32;
            let even2 = if h2 > 0.0_f32 { h2 } else { 0.0_f32 };
            let out2 = in2 + ((p.even * even2) + (p.odd * odd2));

            buf[k] = (out1 * p.wet) + (p.dry * in1);
            buf[k + 1] = (out2 * p.wet) + (p.dry * in2);
            k += 2;
        }
    }
}
