//! Maximizer ("Dynamic Boost") - 1:1 port of `maximizer.js` / `Maxi32.c`.
//! Licensed under AGPL-3.0-or-later.

use crate::controls::MaxiParams;

const ENV_BIAS: f32 = 1.0e-24;
const MAXI_MAX_DELAY_LEN: usize = 96;

#[derive(Clone, Debug)]
struct MaxiChannel {
    dly: [f32; MAXI_MAX_DELAY_LEN],
    ptr: usize,
    max_abs: f32,
    delta: f32,
    env: f32,
    ramp: usize,
}

impl Default for MaxiChannel {
    fn default() -> Self {
        Self {
            dly: [0.0; MAXI_MAX_DELAY_LEN],
            ptr: 0,
            max_abs: 0.0,
            delta: 0.0,
            env: 0.0,
            ramp: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Maximizer {
    a0: f64,
    filt_gain: f64,
    level: f64,
    left: MaxiChannel,
    right: MaxiChannel,
}

impl Maximizer {
    pub fn new(fs: f32) -> Self {
        let omega = (6.283185_f64 * 0.1_f64) / (fs as f64);
        let c = omega.cos();
        let root2 = ((c * c) - (4.0_f64 * c) + 3.0_f64).sqrt();
        let d = 2.0_f64 - c - root2;
        Self {
            a0: (d as f32) as f64,
            filt_gain: ((1.0_f64 - d) as f32) as f64,
            level: 0.0,
            left: MaxiChannel::default(),
            right: MaxiChannel::default(),
        }
    }

    pub fn reset(&mut self) {
        self.level = 0.0;
        self.left = MaxiChannel::default();
        self.right = MaxiChannel::default();
    }

    #[inline]
    fn delay_line(ch: &mut MaxiChannel, value: f32, max_delay: usize) -> f32 {
        let out = ch.dly[ch.ptr];
        ch.dly[ch.ptr] = value;
        ch.ptr += 1;
        if ch.ptr >= max_delay {
            ch.ptr = 0;
        }
        out
    }

    #[inline]
    fn envelope(ch: &mut MaxiChannel, dly_out: f32, new_abs: f32, p: &MaxiParams) -> f32 {
        if ch.ramp > 0 {
            let abs_out = dly_out.abs();
            if abs_out > ch.env {
                ch.env = abs_out;
            }
            if new_abs > ch.max_abs {
                ch.max_abs = new_abs;
                ch.ramp = p.max_delay;
                let tmp = (new_abs - ch.env) / ((p.max_delay + 1) as f32);
                if tmp > ch.delta {
                    ch.delta = tmp;
                }
            } else {
                ch.ramp -= 1;
            }
            ch.env += ch.delta;
        } else {
            ch.env = (ch.env * p.release_beta) + ENV_BIAS;
            let abs_out = dly_out.abs();
            if abs_out > ch.env {
                ch.env = abs_out;
            }
            if new_abs > ch.env {
                ch.max_abs = new_abs;
                ch.delta = (new_abs - ch.env) / ((p.max_delay + 1) as f32);
                ch.env += ch.delta;
                ch.ramp = p.max_delay;
            }
        }
        if ch.env > p.max_output {
            (dly_out * p.max_output) / ch.env
        } else {
            dly_out
        }
    }

    pub fn process_stereo(&mut self, buf: &mut [f32], p: &MaxiParams) {
        let frames = buf.len() / 2;
        let max_delay = p.max_delay.clamp(1, MAXI_MAX_DELAY_LEN);
        let mut k = 0;
        for _ in 0..frames {
            let in1 = buf[k];
            let in2 = buf[k + 1];
            let in_sqr = in1 * in1;
            self.level = (self.level * self.a0) + ((in_sqr as f64) * self.filt_gain);
            let sqrt_level = self.level.sqrt() as f32;
            let result = p.gain_boost * sqrt_level;
            let gb = if result > p.target_level {
                let mut tmp = p.target_level / sqrt_level;
                if tmp < 1.06_f32 {
                    tmp = 1.06_f32;
                }
                tmp
            } else {
                p.gain_boost
            };

            let w1 = (gb * p.max_output) * in1;
            let d1 = Self::delay_line(&mut self.left, w1, max_delay);
            let out1 = Self::envelope(&mut self.left, d1, w1.abs(), p);

            let w2 = (gb * p.max_output) * in2;
            let d2 = Self::delay_line(&mut self.right, w2, max_delay);
            let out2 = Self::envelope(&mut self.right, d2, w2.abs(), p);

            buf[k] = out1;
            buf[k + 1] = out2;
            k += 2;
        }
    }
}
