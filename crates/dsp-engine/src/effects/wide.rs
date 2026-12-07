//! Mid/Side stereo widener ("Surround") - 1:1 port of `wide.js` / `Wide32.c`.
//! Licensed under AGPL-3.0-or-later.

use crate::controls::WideParams;

#[derive(Clone, Debug, Default)]
pub struct Wide;

impl Wide {
    pub fn process_stereo(buf: &mut [f32], p: &WideParams) {
        let side = (1.0_f64 + 3.0_f64 * (p.intensity as f64)) as f32;
        let comp = (1.0_f64 - 0.3_f64 * (p.intensity as f64)) as f32;
        let frames = buf.len() / 2;
        let mut k = 0;
        for _ in 0..frames {
            let in1 = buf[k];
            let in2 = buf[k + 1];
            let mut mono = (in1 + in2) * 0.5_f32;
            let l = in1 - mono;
            let r = in2 - mono;
            mono *= comp;
            buf[k] = mono + (side * l);
            buf[k + 1] = mono + (side * r);
            k += 2;
        }
    }
}
