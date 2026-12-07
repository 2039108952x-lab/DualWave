//! Lex plate reverb ("Ambience") - 1:1 port of `lex.js` / `Lex32.c` (DFX build).
//! Licensed under AGPL-3.0-or-later.

use crate::controls::LexParams;

const DENORM_BIAS: f32 = 1.0e-36;

// c_lex.h lengths in seconds (double constants)
const L_PRE: f64 = 100.0 / 1000.0;
const L_LAT1: f64 = 4.77 / 1000.0;
const L_LAT2: f64 = 3.595 / 1000.0;
const L_LAT3: f64 = 12.73 / 1000.0;
const L_LAT4: f64 = 9.31 / 1000.0;
const L_LAT5: f64 = 22.6 / 1000.0;
const L_MOD: f64 = 2.0 / 1000.0;
const L_D1: [f64; 4] = [10.1 / 1000.0, 66.9 / 1000.0, 121.9 / 1000.0, 149.6 / 1000.0];
const L_LAT6: [f64; 3] = [6.28 / 1000.0, 41.26 / 1000.0, 60.5 / 1000.0];
const L_D2: [f64; 3] = [35.8 / 1000.0, 89.8 / 1000.0, 125.0 / 1000.0];
const L_LAT7: f64 = 30.5 / 1000.0;
const L_D3: [f64; 4] = [10.1 / 1000.0, 70.9 / 1000.0, 99.9 / 1000.0, 141.7 / 1000.0];
const L_LAT8: [f64; 3] = [11.25 / 1000.0, 64.3 / 1000.0, 89.2 / 1000.0];
const L_D4: [f64; 3] = [4.065 / 1000.0, 67.1 / 1000.0, 106.3 / 1000.0];

#[derive(Clone, Debug)]
pub struct Lex {
    pre: usize,
    lat1: usize,
    lat2: usize,
    lat3: usize,
    lat4: usize,
    lat5: usize,
    lat5max: usize,
    d1: [usize; 4],
    lat6t1: usize,
    lat6t2: usize,
    lat6: usize,
    d2: [usize; 3],
    lat7: usize,
    lat7max: usize,
    d3: [usize; 4],
    lat8t1: usize,
    lat8t2: usize,
    lat8: usize,
    d4: [usize; 3],
    len: usize,
    mem: Vec<f32>,
    ptr: usize,
    bw: f32,
    damp1: f32,
    damp2: f32,
    d4out: f32,
}

impl Lex {
    pub fn new(fs: f32, roomsize: f32) -> Self {
        let flt = |sec: f64| -> usize { (fs * (sec as f32)).trunc() as usize };
        let r = roomsize * fs;
        let dbl = |sec: f64| -> usize { (sec * (r as f64)).trunc() as usize };

        let pre = flt(L_PRE);
        let lat1 = flt(L_LAT1);
        let lat2 = flt(L_LAT2);
        let lat3 = flt(L_LAT3);
        let lat4 = flt(L_LAT4);
        let lat5 = dbl(L_LAT5);
        let lat5max = lat5 + flt(L_MOD) + 1;
        let d1 = [dbl(L_D1[0]), dbl(L_D1[1]), dbl(L_D1[2]), dbl(L_D1[3])];
        let lat6t1 = dbl(L_LAT6[0]);
        let lat6t2 = dbl(L_LAT6[1]);
        let lat6 = dbl(L_LAT6[2]);
        let d2 = [dbl(L_D2[0]), dbl(L_D2[1]), dbl(L_D2[2])];
        let lat7 = dbl(L_LAT7);
        let lat7max = lat7 + flt(L_MOD) + 1;
        let d3 = [dbl(L_D3[0]), dbl(L_D3[1]), dbl(L_D3[2]), dbl(L_D3[3])];
        let lat8t1 = dbl(L_LAT8[0]);
        let lat8t2 = dbl(L_LAT8[1]);
        let lat8 = dbl(L_LAT8[2]);
        let d4 = [dbl(L_D4[0]), dbl(L_D4[1]), dbl(L_D4[2])];

        let len = pre
            + lat1
            + lat2
            + lat3
            + lat4
            + lat5max
            + d1[3]
            + lat6
            + d2[2]
            + lat7max
            + d3[3]
            + lat8
            + d4[2];

        Self {
            pre,
            lat1,
            lat2,
            lat3,
            lat4,
            lat5,
            lat5max,
            d1,
            lat6t1,
            lat6t2,
            lat6,
            d2,
            lat7,
            lat7max,
            d3,
            lat8t1,
            lat8t2,
            lat8,
            d4,
            len,
            mem: vec![0.0_f32; len],
            ptr: 0,
            bw: 0.0,
            damp1: 0.0,
            damp2: 0.0,
            d4out: 0.0,
        }
    }

    pub fn master_len(&self) -> usize {
        self.len
    }

    pub fn reset(&mut self) {
        self.mem.fill(0.0);
        self.ptr = 0;
        self.bw = 0.0;
        self.damp1 = 0.0;
        self.damp2 = 0.0;
        self.d4out = 0.0;
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], p: &LexParams) {
        let len = self.len;
        let end = len - 1;
        let mut ptr = self.ptr;
        let m = self.mem.as_mut_slice();

        #[inline(always)]
        fn adv(ptr: &mut usize, step: usize, len: usize, end: usize) {
            *ptr += step;
            if *ptr > end {
                *ptr -= len;
            }
        }

        #[inline(always)]
        fn tap(m: &[f32], ptr: usize, back: usize, len: usize) -> f32 {
            let q = if ptr >= back { ptr - back } else { ptr + len - back };
            m[q]
        }

        let frames = buf.len() / 2;
        let mut k = 0;
        let scale_out = (0.6_f64 * 0.5_f64) as f32;

        for _ in 0..frames {
            let in1 = buf[k] + DENORM_BIAS;
            let in2 = buf[k + 1] + DENORM_BIAS;

            adv(&mut ptr, self.pre + 1, len, end);
            let mut tb = tap(m, ptr, p.pre_delay, len);
            let mut next = m[ptr];
            m[ptr] = in1 + in2;

            let mut ta = (tb * p.one_minus_bandwidth) + (p.bandwidth * self.bw);
            self.bw = ta;

            adv(&mut ptr, self.lat1, len, end);
            let mut dout = next;
            let mut din = ta - (p.lat1 * dout);
            next = m[ptr];
            m[ptr] = din;
            tb = dout + (p.lat1 * din);

            adv(&mut ptr, self.lat2, len, end);
            dout = next;
            din = tb - (p.lat1 * dout);
            next = m[ptr];
            m[ptr] = din;
            ta = dout + (p.lat1 * din);

            adv(&mut ptr, self.lat3, len, end);
            dout = next;
            din = ta - (p.lat3 * dout);
            next = m[ptr];
            m[ptr] = din;
            tb = dout + (p.lat3 * din);

            adv(&mut ptr, self.lat4, len, end);
            dout = next;
            din = tb - (p.lat3 * dout);
            m[ptr] = din;
            let ido = dout + (p.lat3 * din);

            // Lattice 5
            tb = ido + (p.decay * self.d4out);
            adv(&mut ptr, self.lat5max, len, end);
            dout = tap(m, ptr, self.lat5, len);
            din = tb + (p.lat5 * dout);
            next = m[ptr];
            m[ptr] = din;
            ta = dout - (p.lat5 * din);

            // D1: 4 taps
            adv(&mut ptr, self.d1[3], len, end);
            let mut t4 = next;
            next = m[ptr];
            m[ptr] = ta;
            let mut t1 = tap(m, ptr, self.d1[0], len);
            let mut t2 = tap(m, ptr, self.d1[1], len);
            let mut t3 = tap(m, ptr, self.d1[2], len);
            let mut out1 = -t2;
            let mut out2 = t1 + t3;

            ta = (t4 * p.one_minus_damping) + (p.damping * self.damp1);
            self.damp1 = ta;
            ta *= p.decay;

            // Lattice 6
            adv(&mut ptr, self.lat6, len, end);
            dout = next;
            din = ta - (p.lat6 * dout);
            next = m[ptr];
            m[ptr] = din;
            tb = dout + (p.lat6 * din);
            t1 = tap(m, ptr, self.lat6t1, len);
            t2 = tap(m, ptr, self.lat6t2, len);
            out1 -= t1;
            out2 -= t2;

            // D2: 3 taps
            adv(&mut ptr, self.d2[2], len, end);
            t3 = next;
            m[ptr] = tb;
            t1 = tap(m, ptr, self.d2[0], len);
            t2 = tap(m, ptr, self.d2[1], len);
            out1 -= t1;
            out2 += t2;

            // Lattice 7
            tb = ido + (p.decay * t3);
            adv(&mut ptr, self.lat7max, len, end);
            dout = tap(m, ptr, self.lat7, len);
            din = tb + (p.lat5 * dout);
            next = m[ptr];
            m[ptr] = din;
            ta = dout - (p.lat5 * din);

            // D3: 4 taps
            adv(&mut ptr, self.d3[3], len, end);
            t4 = next;
            next = m[ptr];
            m[ptr] = ta;
            t1 = tap(m, ptr, self.d3[0], len);
            t2 = tap(m, ptr, self.d3[1], len);
            t3 = tap(m, ptr, self.d3[2], len);
            out1 += t1 + t3;
            out2 -= t2;

            ta = (t4 * p.one_minus_damping) + (p.damping * self.damp2);
            self.damp2 = ta;
            ta *= p.decay;

            // Lattice 8
            adv(&mut ptr, self.lat8, len, end);
            dout = next;
            din = ta - (p.lat6 * dout);
            next = m[ptr];
            m[ptr] = din;
            tb = dout + (p.lat6 * din);
            t1 = tap(m, ptr, self.lat8t1, len);
            t2 = tap(m, ptr, self.lat8t2, len);
            out1 -= t2;
            out2 -= t1;

            // D4: 3 taps
            adv(&mut ptr, self.d4[2], len, end);
            t3 = next;
            m[ptr] = tb;
            t1 = tap(m, ptr, self.d4[0], len);
            t2 = tap(m, ptr, self.d4[1], len);
            out1 += t2;
            out2 -= t1;
            self.d4out = t3;

            out1 *= scale_out;
            out2 *= scale_out;
            buf[k] = (out1 * p.wet) + (p.dry * in1);
            buf[k + 1] = (out2 * p.wet) + (p.dry * in2);
            k += 2;
        }
        self.ptr = ptr;
    }
}
