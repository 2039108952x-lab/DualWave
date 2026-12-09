//! DualWave peer-to-peer control plane, encrypted audio framing, and pairing protocol.
//! Licensed under AGPL-3.0-or-later.

pub mod control;
pub mod crypto;
pub mod frame;

pub use control::{
    decode_control_body, encode_control_frame, ArbitrationPolicy, ControlMessage, DevicePlatform,
    DeviceRole, DiscoveryBeacon, DualMode, DuckingConfig, LatencyTier, MediaAction,
    RedirectTarget, RoomMemberState, TransportKind,
};
pub use crypto::{
    build_qr_pairing_uri, compute_pin_proof, generate_pairing_pin, parse_qr_pairing_uri,
    verify_peer_signature, CryptoError, DeviceIdentity, EphemeralKeyPair, ParsedPairingUri,
    SessionCipher, StoredIdentity,
};
pub use frame::{
    AudioFrameHeader, CodecId, FrameError, AEAD_TAG_LEN, FLAG_SILENT_HEARTBEAT, FLAG_UPLINK_MIC,
    FLAG_VAD_ACTIVE, FRAME_HEADER_LEN, FRAME_MAGIC, MAX_ROOM_MEMBERS, PROTOCOL_VERSION,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_frame_encrypt_decrypt_and_tamper_rejection() {
        let host_id = DeviceIdentity::generate("XYZ-PC");
        let client_id = DeviceIdentity::generate("iQOO-13");
        let host_eph = EphemeralKeyPair::generate();
        let client_eph = EphemeralKeyPair::generate();
        let pin = generate_pairing_pin();

        let proof = compute_pin_proof(
            &pin,
            client_eph.public.as_bytes(),
            &host_id.public_key_bytes(),
        );
        let expected_proof = compute_pin_proof(
            &pin,
            client_eph.public.as_bytes(),
            &host_id.public_key_bytes(),
        );
        assert_eq!(proof, expected_proof);

        let salt = b"session-salt-001";
        let host_cipher = host_eph.derive_session(&client_eph.public_hex(), salt).unwrap();
        let client_cipher = client_eph.derive_session(&host_eph.public_hex(), salt).unwrap();
        assert_eq!(host_cipher.key_bytes(), client_cipher.key_bytes());

        let hdr = AudioFrameHeader {
            magic: FRAME_MAGIC,
            version: PROTOCOL_VERSION,
            codec: CodecId::Pcm16,
            flags: FLAG_VAD_ACTIVE,
            channels: 2,
            device_id: client_id.device_id,
            seq: 42,
            timestamp_us: 123_456_789,
            sample_rate_hz: 48_000,
            rms_db_x10: -185,
            payload_len: 0,
        };
        let payload = vec![0xAAu8; 960];
        let mut packet = client_cipher.seal_frame(hdr, &payload).unwrap();
        assert_eq!(packet.len(), FRAME_HEADER_LEN + 960 + AEAD_TAG_LEN);

        let (dec_hdr, dec_payload) = host_cipher.open_frame(&packet).unwrap();
        assert_eq!(dec_hdr.seq, 42);
        assert_eq!(dec_hdr.device_id, client_id.device_id);
        assert!((dec_hdr.rms_db() - (-18.5)).abs() < 1e-4);
        assert_eq!(dec_payload, payload);

        // Tamper with AAD header (rms_db) -> must reject!
        packet[26] ^= 0x01;
        assert!(host_cipher.open_frame(&packet).is_err());
    }

    #[test]
    fn ed25519_resume_signature_and_control_roundtrip() {
        let id = DeviceIdentity::generate("MatePad");
        let msg = b"resume-challenge-12345";
        let sig_hex = hex::encode(id.sign(msg));
        verify_peer_signature(&id.public_key_hex(), msg, &sig_hex).unwrap();
        assert!(verify_peer_signature(&id.public_key_hex(), b"wrong", &sig_hex).is_err());

        let ctrl = ControlMessage::ModeUpdate {
            mode: DualMode::Exclusive,
            arbitration: ArbitrationPolicy::LastActiveWins,
            debounce_ms: 350,
            release_ms: 1800,
            auto_pause_displaced: true,
            ducking: DuckingConfig::default(),
        };
        let framed = encode_control_frame(&ctrl).unwrap();
        let decoded = decode_control_body(&framed[4..]).unwrap();
        assert_eq!(decoded, ctrl);
    }
}
