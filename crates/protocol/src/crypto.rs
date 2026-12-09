//! Device identity (Ed25519), QR/PIN authenticated X25519 key exchange, and ChaCha20-Poly1305 AEAD.
//! Licensed under AGPL-3.0-or-later.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use x25519_dalek::{PublicKey as X25519Public, StaticSecret as X25519Secret};

use crate::frame::{AudioFrameHeader, AEAD_TAG_LEN, FRAME_HEADER_LEN};

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid key material: {0}")]
    InvalidKey(String),
    #[error("authentication / decryption failed")]
    AuthFailed,
    #[error("invalid signature")]
    BadSignature,
    #[error("frame error: {0}")]
    Frame(#[from] crate::frame::FrameError),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct StoredIdentity {
    pub secret_hex: String,
    pub device_name: String,
}

#[derive(Clone)]
pub struct DeviceIdentity {
    signing_key: SigningKey,
    pub device_id: u32,
    pub device_name: String,
}

impl DeviceIdentity {
    pub fn generate(device_name: impl Into<String>) -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        Self::from_signing_key(signing_key, device_name.into())
    }

    pub fn from_stored(stored: &StoredIdentity) -> Result<Self, CryptoError> {
        let bytes = hex::decode(&stored.secret_hex)
            .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
        let arr: [u8; 32] = bytes
            .try_into()
            .map_err(|_| CryptoError::InvalidKey("expected 32-byte Ed25519 secret".into()))?;
        Ok(Self::from_signing_key(
            SigningKey::from_bytes(&arr),
            stored.device_name.clone(),
        ))
    }

    pub fn to_stored(&self) -> StoredIdentity {
        StoredIdentity {
            secret_hex: hex::encode(self.signing_key.to_bytes()),
            device_name: self.device_name.clone(),
        }
    }

    fn from_signing_key(signing_key: SigningKey, device_name: String) -> Self {
        let pub_bytes = signing_key.verifying_key().to_bytes();
        let digest = Sha256::digest(pub_bytes);
        let device_id = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
        Self {
            signing_key,
            device_id,
            device_name,
        }
    }

    pub fn public_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn public_key_hex(&self) -> String {
        hex::encode(self.public_key_bytes())
    }

    pub fn short_fingerprint(&self) -> String {
        self.public_key_hex()[..12].to_uppercase()
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing_key.sign(message).to_bytes()
    }
}

pub fn verify_peer_signature(
    peer_pubkey_hex: &str,
    message: &[u8],
    sig_hex: &str,
) -> Result<(), CryptoError> {
    let pk_bytes: [u8; 32] = hex::decode(peer_pubkey_hex)
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?
        .try_into()
        .map_err(|_| CryptoError::InvalidKey("expected 32-byte pubkey".into()))?;
    let sig_bytes: [u8; 64] = hex::decode(sig_hex)
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?
        .try_into()
        .map_err(|_| CryptoError::InvalidKey("expected 64-byte signature".into()))?;
    let vk = VerifyingKey::from_bytes(&pk_bytes)
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    let sig = Signature::from_bytes(&sig_bytes);
    vk.verify(message, &sig).map_err(|_| CryptoError::BadSignature)
}

/// Generates a random 6-digit pairing PIN (000000..=999999).
pub fn generate_pairing_pin() -> String {
    let code: u32 = OsRng.gen_range(0..1_000_000);
    format!("{code:06}")
}

/// Computes PIN proof bound to both ephemeral public keys to thwart MitM during LAN pairing.
pub fn compute_pin_proof(pin: &str, client_ephemeral: &[u8; 32], host_pubkey: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"DualWave-Pair-v1:");
    hasher.update(pin.as_bytes());
    hasher.update(client_ephemeral);
    hasher.update(host_pubkey);
    hex::encode(hasher.finalize())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedPairingUri {
    pub ip: String,
    pub port: u16,
    pub pin: String,
    pub pubkey_hex: String,
    pub device_name: String,
    pub protocol_version: u8,
}

/// Builds a QR / copyable pairing URI consumable by both Desktop and Android clients.
pub fn build_qr_pairing_uri(
    host_ip: &str,
    ctrl_port: u16,
    pin: &str,
    identity: &DeviceIdentity,
) -> String {
    format!(
        "dualwave://pair?v={}&ip={}&port={}&pin={}&pk={}&name={}",
        crate::frame::PROTOCOL_VERSION,
        host_ip,
        ctrl_port,
        pin,
        identity.public_key_hex(),
        identity.device_name.replace(' ', "%20")
    )
}

/// Parses a `dualwave://pair?...` URI (v1 or v2) for QR scanning or copy/paste desktop pairing.
pub fn parse_qr_pairing_uri(uri: &str) -> Option<ParsedPairingUri> {
    let trimmed = uri.trim();
    if !trimmed.starts_with("dualwave://pair?") {
        return None;
    }
    let query = trimmed.split_once('?')?.1;
    let mut ip = None;
    let mut port = None;
    let mut pin = None;
    let mut pk = None;
    let mut name = String::from("DualWave Device");
    let mut proto_ver = 1u8;

    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match k {
            "ip" if !v.is_empty() => ip = Some(v.to_string()),
            "port" => port = v.parse::<u16>().ok(),
            "pin" if v.len() == 6 => pin = Some(v.to_string()),
            "pk" if v.len() >= 64 => pk = Some(v.to_string()),
            "name" if !v.is_empty() => name = v.replace("%20", " "),
            "v" => {
                if let Ok(parsed) = v.parse::<u8>() {
                    proto_ver = parsed;
                }
            }
            _ => {}
        }
    }

    Some(ParsedPairingUri {
        ip: ip?,
        port: port?,
        pin: pin?,
        pubkey_hex: pk?,
        device_name: name,
        protocol_version: proto_ver,
    })
}

pub struct EphemeralKeyPair {
    secret: X25519Secret,
    pub public: X25519Public,
}

impl EphemeralKeyPair {
    pub fn generate() -> Self {
        let secret = X25519Secret::random_from_rng(OsRng);
        let public = X25519Public::from(&secret);
        Self { secret, public }
    }

    pub fn public_hex(&self) -> String {
        hex::encode(self.public.as_bytes())
    }

    /// Derives a symmetric 256-bit `SessionCipher` from X25519 shared secret + salt.
    pub fn derive_session(
        &self,
        peer_ephemeral_hex: &str,
        salt: &[u8],
    ) -> Result<SessionCipher, CryptoError> {
        let peer_bytes: [u8; 32] = hex::decode(peer_ephemeral_hex)
            .map_err(|e| CryptoError::InvalidKey(e.to_string()))?
            .try_into()
            .map_err(|_| CryptoError::InvalidKey("expected 32-byte X25519 pubkey".into()))?;
        let peer_pub = X25519Public::from(peer_bytes);
        let shared = self.secret.diffie_hellman(&peer_pub);

        let mut hasher = Sha256::new();
        hasher.update(b"DualWave-AudioKey-v1:");
        hasher.update(shared.as_bytes());
        hasher.update(salt);
        let key_bytes: [u8; 32] = hasher.finalize().into();
        Ok(SessionCipher::from_key(key_bytes))
    }
}

/// Symmetric ChaCha20-Poly1305 AEAD cipher for real-time audio frame encryption.
#[derive(Clone)]
pub struct SessionCipher {
    key_bytes: [u8; 32],
}

impl SessionCipher {
    pub fn from_key(key_bytes: [u8; 32]) -> Self {
        Self { key_bytes }
    }

    pub fn key_bytes(&self) -> &[u8; 32] {
        &self.key_bytes
    }

    fn make_nonce(device_id: u32, seq: u32, flags: u8) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[0..4].copy_from_slice(&device_id.to_be_bytes());
        nonce[4..8].copy_from_slice(&seq.to_be_bytes());
        nonce[8] = flags;
        nonce
    }

    /// Seals a complete packet: `[30-byte header][ciphertext + 16-byte Poly1305 tag]`.
    /// Header bytes are authenticated as AAD so tampering with seq/device_id/rms fails auth.
    pub fn seal_frame(
        &self,
        mut header: AudioFrameHeader,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        header.payload_len = plaintext.len() as u16;
        let hdr_bytes = header.encode();
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.key_bytes));
        let nonce_bytes = Self::make_nonce(header.device_id, header.seq, header.flags);
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad: &hdr_bytes,
                },
            )
            .map_err(|_| CryptoError::AuthFailed)?;

        let mut packet = Vec::with_capacity(FRAME_HEADER_LEN + ciphertext.len());
        packet.extend_from_slice(&hdr_bytes);
        packet.extend_from_slice(&ciphertext);
        Ok(packet)
    }

    /// Verifies AAD + Poly1305 tag and decrypts an incoming packet.
    pub fn open_frame(&self, packet: &[u8]) -> Result<(AudioFrameHeader, Vec<u8>), CryptoError> {
        let header = AudioFrameHeader::decode(packet)?;
        let expected_ct_len = (header.payload_len as usize) + AEAD_TAG_LEN;
        let ct = &packet[FRAME_HEADER_LEN..];
        if ct.len() != expected_ct_len {
            return Err(CryptoError::Frame(crate::frame::FrameError::LengthMismatch {
                header: expected_ct_len,
                actual: ct.len(),
            }));
        }
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.key_bytes));
        let nonce_bytes = Self::make_nonce(header.device_id, header.seq, header.flags);
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: ct,
                    aad: &packet[..FRAME_HEADER_LEN],
                },
            )
            .map_err(|_| CryptoError::AuthFailed)?;
        Ok((header, plaintext))
    }
}
