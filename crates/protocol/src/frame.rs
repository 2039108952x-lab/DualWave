//! Wire framing for encrypted low-latency UDP/USB audio packets.
//! Licensed under AGPL-3.0-or-later.

use thiserror::Error;

pub const FRAME_MAGIC: u16 = 0x4457; // "DW"
pub const PROTOCOL_VERSION: u8 = 2;
pub const MAX_ROOM_MEMBERS: usize = 6;
pub const FRAME_HEADER_LEN: usize = 30;
pub const AEAD_TAG_LEN: usize = 16;

pub const FLAG_VAD_ACTIVE: u8 = 0x01;
pub const FLAG_SILENT_HEARTBEAT: u8 = 0x02;
/// Reserved for Phase 2 bidirectional microphone uplink.
pub const FLAG_UPLINK_MIC: u8 = 0x04;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CodecId {
    /// Lossless 16-bit interleaved PCM (0ms codec latency; 5ms = 960B, MTU-safe).
    Pcm16 = 1,
    /// Legacy 4-bit stereo IMA-ADPCM (retained for backward compatibility).
    ImaAdpcm = 2,
    /// Reserved for optional Opus backend.
    Opus = 3,
    /// Studio lossless 24-bit interleaved PCM (4ms = 1152B, MTU-safe, 144dB dynamic range).
    Pcm24 = 4,
}

impl CodecId {
    pub fn from_u8(v: u8) -> Result<Self, FrameError> {
        match v {
            1 => Ok(Self::Pcm16),
            2 => Ok(Self::ImaAdpcm),
            3 => Ok(Self::Opus),
            4 => Ok(Self::Pcm24),
            other => Err(FrameError::UnknownCodec(other)),
        }
    }
}

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("packet too short: {0} bytes")]
    TooShort(usize),
    #[error("invalid frame magic: 0x{0:04x}")]
    BadMagic(u16),
    #[error("unsupported protocol version: {0}")]
    UnsupportedVersion(u8),
    #[error("unknown codec id: {0}")]
    UnknownCodec(u8),
    #[error("payload length mismatch: header={header}, actual={actual}")]
    LengthMismatch { header: usize, actual: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioFrameHeader {
    pub magic: u16,
    pub version: u8,
    pub codec: CodecId,
    pub flags: u8,
    pub channels: u8,
    pub device_id: u32,
    pub seq: u32,
    pub timestamp_us: u64,
    pub sample_rate_hz: u32,
    /// Frame RMS level in tenths of dBFS (e.g. -245 => -24.5 dBFS; -1000 => silence).
    pub rms_db_x10: i16,
    /// Plaintext payload byte length (ciphertext is `payload_len + 16` bytes).
    pub payload_len: u16,
}

impl AudioFrameHeader {
    pub fn encode(&self) -> [u8; FRAME_HEADER_LEN] {
        let mut out = [0u8; FRAME_HEADER_LEN];
        out[0..2].copy_from_slice(&self.magic.to_be_bytes());
        out[2] = self.version;
        out[3] = self.codec as u8;
        out[4] = self.flags;
        out[5] = self.channels;
        out[6..10].copy_from_slice(&self.device_id.to_be_bytes());
        out[10..14].copy_from_slice(&self.seq.to_be_bytes());
        out[14..22].copy_from_slice(&self.timestamp_us.to_be_bytes());
        out[22..26].copy_from_slice(&self.sample_rate_hz.to_be_bytes());
        out[26..28].copy_from_slice(&self.rms_db_x10.to_be_bytes());
        out[28..30].copy_from_slice(&self.payload_len.to_be_bytes());
        out
    }

    pub fn decode(buf: &[u8]) -> Result<Self, FrameError> {
        if buf.len() < FRAME_HEADER_LEN {
            return Err(FrameError::TooShort(buf.len()));
        }
        let magic = u16::from_be_bytes([buf[0], buf[1]]);
        if magic != FRAME_MAGIC {
            return Err(FrameError::BadMagic(magic));
        }
        let version = buf[2];
        if version != PROTOCOL_VERSION {
            return Err(FrameError::UnsupportedVersion(version));
        }
        let codec = CodecId::from_u8(buf[3])?;
        Ok(Self {
            magic,
            version,
            codec,
            flags: buf[4],
            channels: buf[5],
            device_id: u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]),
            seq: u32::from_be_bytes([buf[10], buf[11], buf[12], buf[13]]),
            timestamp_us: u64::from_be_bytes([
                buf[14], buf[15], buf[16], buf[17], buf[18], buf[19], buf[20], buf[21],
            ]),
            sample_rate_hz: u32::from_be_bytes([buf[22], buf[23], buf[24], buf[25]]),
            rms_db_x10: i16::from_be_bytes([buf[26], buf[27]]),
            payload_len: u16::from_be_bytes([buf[28], buf[29]]),
        })
    }

    #[inline]
    pub fn rms_db(&self) -> f32 {
        (self.rms_db_x10 as f32) * 0.1
    }

    #[inline]
    pub fn is_vad_active(&self) -> bool {
        (self.flags & FLAG_VAD_ACTIVE) != 0
    }

    #[inline]
    pub fn is_silent_heartbeat(&self) -> bool {
        (self.flags & FLAG_SILENT_HEARTBEAT) != 0
    }

    #[inline]
    pub fn is_uplink_mic(&self) -> bool {
        (self.flags & FLAG_UPLINK_MIC) != 0
    }
}
