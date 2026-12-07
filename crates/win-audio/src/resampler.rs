//! Channel remapper (matching FxSound §3.3) and 4-point Catmull-Rom cubic stereo resampler.
//! Licensed under AGPL-3.0-or-later.

/// Remaps interleaved float32 PCM from `in_ch` to `out_ch` following FxSound §3.3 rules.
pub fn remap_channels(input: &[f32], in_ch: usize, out_ch: usize, output: &mut Vec<f32>) {
    if in_ch == 0 || out_ch == 0 {
        output.clear();
        return;
    }
    let frames = input.len() / in_ch;
    output.clear();
    output.reserve(frames * out_ch);

    if in_ch == out_ch {
        output.extend_from_slice(&input[..frames * in_ch]);
        return;
    }

    for f in 0..frames {
        let base = f * in_ch;
        match (in_ch, out_ch) {
            (1, 2) => {
                let s = input[base];
                output.push(s);
                output.push(s);
            }
            (c, 2) if c >= 2 => {
                output.push(input[base]);
                output.push(input[base + 1]);
            }
            (2, 4) => {
                let l = input[base];
                let r = input[base + 1];
                output.extend_from_slice(&[l, r, l, r]);
            }
            (2, 6) => {
                let l = input[base];
                let r = input[base + 1];
                output.extend_from_slice(&[l, r, 0.0, 0.0, l, r]);
            }
            (2, 8) => {
                let l = input[base];
                let r = input[base + 1];
                output.extend_from_slice(&[l, r, 0.0, 0.0, l, r, l, r]);
            }
            (6, 4) => {
                output.extend_from_slice(&[
                    input[base],
                    input[base + 1],
                    input[base + 4],
                    input[base + 5],
                ]);
            }
            (6, 8) => {
                output.extend_from_slice(&[
                    input[base],
                    input[base + 1],
                    input[base + 2],
                    input[base + 3],
                    input[base + 4],
                    input[base + 5],
                    input[base + 4],
                    input[base + 5],
                ]);
            }
            (_, 1) => {
                let mut sum = 0.0_f32;
                for c in 0..in_ch {
                    sum += input[base + c];
                }
                output.push(sum / (in_ch as f32));
            }
            _ => {
                for c in 0..out_ch {
                    output.push(if c < in_ch { input[base + c] } else { 0.0 });
                }
            }
        }
    }
}

/// 4-point Catmull-Rom cubic Hermite interpolation (much cleaner highs than linear interpolation).
#[inline]
fn catmull_rom(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * y1)
        + (-y0 + y2) * t
        + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
        + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
}

/// Stateful 4-point Catmull-Rom cubic stereo streaming resampler
/// (supports arbitrary ratios like 44.1k <-> 48k <-> 96k <-> 192k with zero boundary clicks).
#[derive(Clone, Debug)]
pub struct StereoResampler {
    in_rate: u32,
    out_rate: u32,
    frac: f64,
    /// Last 3 input stereo frames `[f-3, f-2, f-1]` for continuous 4-point cubic interpolation.
    hist: [(f32, f32); 3],
}

impl StereoResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            in_rate: in_rate.max(8000),
            out_rate: out_rate.max(8000),
            frac: 0.0,
            hist: [(0.0, 0.0); 3],
        }
    }

    pub fn set_rates(&mut self, in_rate: u32, out_rate: u32) {
        let ir = in_rate.max(8000);
        let or = out_rate.max(8000);
        if self.in_rate != ir || self.out_rate != or {
            self.in_rate = ir;
            self.out_rate = or;
            self.frac = 0.0;
            self.hist = [(0.0, 0.0); 3];
        }
    }

    #[inline]
    fn sample_at(&self, input_stereo: &[f32], in_frames: usize, idx: isize) -> (f32, f32) {
        if idx < 0 {
            let h = (idx + 3).clamp(0, 2) as usize;
            self.hist[h]
        } else {
            let i = (idx as usize).min(in_frames - 1);
            (input_stereo[2 * i], input_stereo[2 * i + 1])
        }
    }

    pub fn process(&mut self, input_stereo: &[f32], output_stereo: &mut Vec<f32>) {
        output_stereo.clear();
        let in_frames = input_stereo.len() / 2;
        if in_frames == 0 {
            return;
        }
        if self.in_rate == self.out_rate {
            output_stereo.extend_from_slice(&input_stereo[..in_frames * 2]);
            self.update_history(input_stereo, in_frames);
            return;
        }

        let step = (self.in_rate as f64) / (self.out_rate as f64);
        let est_out = (((in_frames as f64) / step).ceil() as usize) + 4;
        output_stereo.reserve(est_out * 2);

        let mut pos = self.frac;
        let max_pos = in_frames as f64;
        while pos < max_pos {
            let i2 = pos.floor() as isize;
            let t = (pos - (i2 as f64)) as f32;
            // Interpolate between frame (i2 - 1) and i2 with neighbors (i2 - 2) and (i2 + 1)
            let p0 = self.sample_at(input_stereo, in_frames, i2 - 2);
            let p1 = self.sample_at(input_stereo, in_frames, i2 - 1);
            let p2 = self.sample_at(input_stereo, in_frames, i2);
            let p3 = self.sample_at(input_stereo, in_frames, i2 + 1);

            output_stereo.push(catmull_rom(p0.0, p1.0, p2.0, p3.0, t));
            output_stereo.push(catmull_rom(p0.1, p1.1, p2.1, p3.1, t));
            pos += step;
        }

        self.frac = pos - max_pos;
        self.update_history(input_stereo, in_frames);
    }

    fn update_history(&mut self, input_stereo: &[f32], in_frames: usize) {
        for f in in_frames.saturating_sub(3)..in_frames {
            self.hist[0] = self.hist[1];
            self.hist[1] = self.hist[2];
            self.hist[2] = (input_stereo[2 * f], input_stereo[2 * f + 1]);
        }
    }
}
