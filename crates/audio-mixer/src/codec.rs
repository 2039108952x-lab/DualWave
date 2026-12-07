//! Low-latency lossless PCM16 and packet-independent stereo IMA-ADPCM codecs.
//! Licensed under AGPL-3.0-or-later.

use protocol::CodecId;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("unsupported codec: {0:?}")]
    Unsupported(CodecId),
    #[error("corrupt payload: {0}")]
    Corrupt(&'static str),
}

/// Computes RMS in dBFS for interleaved float32 PCM (`-100.0` for silence).
pub fn compute_rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -100.0;
    }
    let mut sum = 0.0_f64;
    for &s in samples {
        let d = s as f64;
        sum += d * d;
    }
    let rms = (sum / (samples.len() as f64)).sqrt();
    if rms < 1e-5 {
        -100.0
    } else {
        (20.0 * rms.log10()).clamp(-100.0, 0.0) as f32
    }
}

#[inline]
fn f32_to_i16(s: f32) -> i16 {
    let clamped = s.clamp(-1.0, 1.0);
    (clamped * 32767.0).round() as i16
}

#[inline]
fn i16_to_f32(s: i16) -> f32 {
    (s as f32) / 32768.0
}

pub fn encode_pcm16(samples: &[f32], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(samples.len() * 2);
    for &s in samples {
        out.extend_from_slice(&f32_to_i16(s).to_le_bytes());
    }
}

pub fn decode_pcm16(payload: &[u8], out: &mut Vec<f32>) -> Result<(), CodecError> {
    if payload.len() % 2 != 0 {
        return Err(CodecError::Corrupt("odd byte count in PCM16"));
    }
    out.clear();
    out.reserve(payload.len() / 2);
    for chunk in payload.chunks_exact(2) {
        let v = i16::from_le_bytes([chunk[0], chunk[1]]);
        out.push(i16_to_f32(v));
    }
    Ok(())
}

/// Encodes interleaved float32 PCM to packed 24-bit signed little-endian PCM (3 bytes/sample).
pub fn encode_pcm24(samples: &[f32], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(samples.len() * 3);
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let v = (clamped * 8_388_607.0).round() as i32;
        let b = v.to_le_bytes();
        out.extend_from_slice(&b[0..3]);
    }
}

/// Decodes packed 24-bit signed little-endian PCM to interleaved float32 PCM.
pub fn decode_pcm24(payload: &[u8], out: &mut Vec<f32>) -> Result<(), CodecError> {
    if payload.len() % 3 != 0 {
        return Err(CodecError::Corrupt("byte count not divisible by 3 in PCM24"));
    }
    out.clear();
    out.reserve(payload.len() / 3);
    for chunk in payload.chunks_exact(3) {
        // Sign-extend 24-bit two's complement into i32
        let sign = if (chunk[2] & 0x80) != 0 { 0xFF } else { 0x00 };
        let v = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], sign]);
        out.push((v as f32) / 8_388_608.0);
    }
    Ok(())
}

// Standard IMA-ADPCM step and index adjustment tables
const IMA_INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
const IMA_STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

#[derive(Clone, Copy, Default)]
struct ImaState {
    predictor: i32,
    index: i32,
}

impl ImaState {
    #[inline]
    fn encode_nibble(&mut self, sample: i16) -> u8 {
        let step = IMA_STEP_TABLE[self.index as usize];
        let mut diff = (sample as i32) - self.predictor;
        let mut nibble: u8 = 0;
        if diff < 0 {
            nibble = 8;
            diff = -diff;
        }
        let mut vpdiff = step >> 3;
        if diff >= step {
            nibble |= 4;
            diff -= step;
            vpdiff += step;
        }
        if diff >= (step >> 1) {
            nibble |= 2;
            diff -= step >> 1;
            vpdiff += step >> 1;
        }
        if diff >= (step >> 2) {
            nibble |= 1;
            vpdiff += step >> 2;
        }
        if (nibble & 8) != 0 {
            self.predictor -= vpdiff;
        } else {
            self.predictor += vpdiff;
        }
        self.predictor = self.predictor.clamp(-32768, 32767);
        self.index = (self.index + IMA_INDEX_TABLE[nibble as usize]).clamp(0, 88);
        nibble
    }

    #[inline]
    fn decode_nibble(&mut self, nibble: u8) -> i16 {
        let step = IMA_STEP_TABLE[self.index as usize];
        let mut vpdiff = step >> 3;
        if (nibble & 4) != 0 {
            vpdiff += step;
        }
        if (nibble & 2) != 0 {
            vpdiff += step >> 1;
        }
        if (nibble & 1) != 0 {
            vpdiff += step >> 2;
        }
        if (nibble & 8) != 0 {
            self.predictor -= vpdiff;
        } else {
            self.predictor += vpdiff;
        }
        self.predictor = self.predictor.clamp(-32768, 32767);
        self.index = (self.index + IMA_INDEX_TABLE[(nibble & 0x0F) as usize]).clamp(0, 88);
        self.predictor as i16
    }
}

/// Self-contained per-packet stereo IMA-ADPCM encoder (packet loss never desynchronizes future frames).
/// Wire format: `[pred_l: i16 LE][idx_l: u8][reserved: u8][pred_r: i16 LE][idx_r: u8][reserved: u8]`
/// followed by 1 byte per remaining stereo frame (`low nibble = L`, `high nibble = R`).
pub fn encode_ima_adpcm_stereo(samples: &[f32], out: &mut Vec<u8>) -> Result<(), CodecError> {
    if samples.len() < 2 || samples.len() % 2 != 0 {
        return Err(CodecError::Corrupt("stereo IMA-ADPCM requires >=1 stereo frame"));
    }
    let frames = samples.len() / 2;
    let first_l = f32_to_i16(samples[0]);
    let first_r = f32_to_i16(samples[1]);

    // Estimate initial step index from first delta to avoid transient distortion
    let init_idx = |first: i16, next: i16| -> i32 {
        let d = ((next as i32) - (first as i32)).abs();
        IMA_STEP_TABLE
            .iter()
            .position(|&s| s >= d)
            .unwrap_or(0)
            .min(88) as i32
    };
    let idx_l = if frames > 1 {
        init_idx(first_l, f32_to_i16(samples[2]))
    } else {
        0
    };
    let idx_r = if frames > 1 {
        init_idx(first_r, f32_to_i16(samples[3]))
    } else {
        0
    };

    let mut st_l = ImaState {
        predictor: first_l as i32,
        index: idx_l,
    };
    let mut st_r = ImaState {
        predictor: first_r as i32,
        index: idx_r,
    };

    out.clear();
    out.reserve(8 + frames.saturating_sub(1));
    out.extend_from_slice(&first_l.to_le_bytes());
    out.push(idx_l as u8);
    out.push(0);
    out.extend_from_slice(&first_r.to_le_bytes());
    out.push(idx_r as u8);
    out.push(0);

    for f in 1..frames {
        let nl = st_l.encode_nibble(f32_to_i16(samples[2 * f]));
        let nr = st_r.encode_nibble(f32_to_i16(samples[2 * f + 1]));
        out.push((nl & 0x0F) | ((nr & 0x0F) << 4));
    }
    Ok(())
}

pub fn decode_ima_adpcm_stereo(payload: &[u8], out: &mut Vec<f32>) -> Result<(), CodecError> {
    if payload.len() < 8 {
        return Err(CodecError::Corrupt("IMA-ADPCM header truncated"));
    }
    let first_l = i16::from_le_bytes([payload[0], payload[1]]);
    let idx_l = (payload[2] as i32).min(88);
    let first_r = i16::from_le_bytes([payload[4], payload[5]]);
    let idx_r = (payload[6] as i32).min(88);

    let mut st_l = ImaState {
        predictor: first_l as i32,
        index: idx_l,
    };
    let mut st_r = ImaState {
        predictor: first_r as i32,
        index: idx_r,
    };

    let rem = payload.len() - 8;
    out.clear();
    out.reserve((rem + 1) * 2);
    out.push(i16_to_f32(first_l));
    out.push(i16_to_f32(first_r));

    for &byte in &payload[8..] {
        let l = st_l.decode_nibble(byte & 0x0F);
        let r = st_r.decode_nibble((byte >> 4) & 0x0F);
        out.push(i16_to_f32(l));
        out.push(i16_to_f32(r));
    }
    Ok(())
}

pub fn encode_audio(codec: CodecId, pcm: &[f32], out: &mut Vec<u8>) -> Result<(), CodecError> {
    match codec {
        CodecId::Pcm16 => {
            encode_pcm16(pcm, out);
            Ok(())
        }
        CodecId::Pcm24 => {
            encode_pcm24(pcm, out);
            Ok(())
        }
        CodecId::ImaAdpcm => encode_ima_adpcm_stereo(pcm, out),
        CodecId::Opus => Err(CodecError::Unsupported(codec)),
    }
}

pub fn decode_audio(codec: CodecId, payload: &[u8], out: &mut Vec<f32>) -> Result<(), CodecError> {
    match codec {
        CodecId::Pcm16 => decode_pcm16(payload, out),
        CodecId::Pcm24 => decode_pcm24(payload, out),
        CodecId::ImaAdpcm => decode_ima_adpcm_stereo(payload, out),
        CodecId::Opus => Err(CodecError::Unsupported(codec)),
    }
}
