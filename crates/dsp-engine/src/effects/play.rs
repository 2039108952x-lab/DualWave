//! Play effect chain: Aural (Clarity) -> Lex (Ambience) -> Wide (Surround) -> Bass -> Maximizer.
//! 1:1 port of `play.js` / `Play32.c`.
//! Licensed under AGPL-3.0-or-later.

use crate::controls::{BassParams, PlayParams};
use crate::effects::{aural::Aural, lex::Lex, maximizer::Maximizer, wide::Wide};

const BIAS: f32 = 1.0e-30;

#[derive(Clone, Debug)]
pub struct PlayChain {
    aural: Aural,
    lex: Lex,
    maxi: Maximizer,
    // Bass biquad TDF2 state (L: w1,w2; R: v1,v2)
    w1: f32,
    w2: f32,
    v1: f32,
    v2: f32,
}

impl PlayChain {
    pub fn new(fs: f32, roomsize: f32) -> Self {
        Self {
            aural: Aural::new(),
            lex: Lex::new(fs, roomsize),
            maxi: Maximizer::new(fs),
            w1: 0.0,
            w2: 0.0,
            v1: 0.0,
            v2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.aural.reset();
        self.lex.reset();
        self.maxi.reset();
        self.w1 = 0.0;
        self.w2 = 0.0;
        self.v1 = 0.0;
        self.v2 = 0.0;
    }

    pub fn lex_master_len(&self) -> usize {
        self.lex.master_len()
    }

    fn process_bass_stereo(&mut self, buf: &mut [f32], p: &BassParams) {
        let frames = buf.len() / 2;
        let mut k = 0;
        for _ in 0..frames {
            let in1 = buf[k];
            let in2 = buf[k + 1];

            let out1 = self.w1 + (p.b0 * (in1 + BIAS));
            self.w1 = ((in1 - out1) * p.b1) + self.w2;
            self.w2 = (p.b2 * in1) - (p.a2 * out1);

            let out2 = self.v1 + (p.b0 * (in2 + BIAS));
            self.v1 = ((in2 - out2) * p.b1) + self.v2;
            self.v2 = (p.b2 * in2) - (p.a2 * out2);

            buf[k] = out1;
            buf[k + 1] = out2;
            k += 2;
        }
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], params: &PlayParams) {
        if params.aural.on {
            self.aural.process_stereo(buf, &params.aural);
        }
        if params.lex.on {
            self.lex.process_stereo(buf, &params.lex);
        }
        if params.wide.on {
            Wide::process_stereo(buf, &params.wide);
        }
        if params.bass.on {
            self.process_bass_stereo(buf, &params.bass);
        }
        // Maximizer always runs when power is on in FxSound
        self.maxi.process_stereo(buf, &params.maxi);
    }
}
