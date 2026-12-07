//! DualWave LAN (UDP discovery/UDP audio/TCP control) and USB (ADB tunnel) transport layer.
//! Licensed under AGPL-3.0-or-later.

pub mod discovery;
pub mod session;
pub mod usb_adb;

pub use discovery::{detect_local_lan_ipv4, DiscoveredPeer, DiscoveryService, DISCOVERY_PORT};
pub use session::{
    AudioCallback, ControlCallback, PeerLinkInfo, ReceivedAudioFrame, TransportError,
    TransportNode, TrustedPeer, DEFAULT_AUDIO_UDP_PORT, DEFAULT_CTRL_PORT,
    DEFAULT_USB_AUDIO_TCP_PORT,
};
pub use usb_adb::{UsbAdbManager, UsbDevice, UsbTunnelError};

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{
        CodecId, ControlMessage, DeviceIdentity, DevicePlatform, DualMode, DuckingConfig,
        MediaAction, TransportKind, FLAG_VAD_ACTIVE,
    };
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn two_nodes_pair_encrypt_stream_udp_and_resume() {
        let host_id = DeviceIdentity::generate("XYZ-PC");
        let client_id = DeviceIdentity::generate("iQOO-13");

        let mut host = TransportNode::start(host_id.clone(), DevicePlatform::Windows, 0, 0, 0)
            .expect("start host");
        let mut client = TransportNode::start(client_id.clone(), DevicePlatform::Android, 0, 0, 0)
            .expect("start client");

        let received_frames = Arc::new(Mutex::new(Vec::<ReceivedAudioFrame>::new()));
        let recv_c = Arc::clone(&received_frames);
        host.set_on_audio(Arc::new(move |frame| {
            recv_c.lock().unwrap().push(frame);
        }));

        let received_ctrl = Arc::new(Mutex::new(Vec::<ControlMessage>::new()));
        let ctrl_c = Arc::clone(&received_ctrl);
        client.set_on_control(Arc::new(move |_peer_id, msg| {
            ctrl_c.lock().unwrap().push(msg);
        }));

        let host_addr: SocketAddr = format!("127.0.0.1:{}", host.ctrl_port()).parse().unwrap();

        // Wrong PIN must fail
        assert!(client
            .connect_and_pair(host_addr, &host_id.public_key_hex(), "000000", TransportKind::LanWifi)
            .is_err());

        // Correct PIN must pair cleanly
        let pin = host.pairing_pin();
        let link = client
            .connect_and_pair(host_addr, &host_id.public_key_hex(), &pin, TransportKind::LanWifi)
            .expect("pairing should succeed");
        assert_eq!(link.peer_device_id, host_id.device_id);

        // Wait briefly for host to finish setting active_peer
        std::thread::sleep(Duration::from_millis(80));

        // Stream 20 encrypted audio frames over UDP from Android client -> PC host
        let payload = vec![0x42u8; 480];
        for _ in 0..20 {
            client
                .send_audio_frame(CodecId::ImaAdpcm, FLAG_VAD_ACTIVE, 2, 48_000, -16.5, &payload)
                .expect("send udp audio");
            std::thread::sleep(Duration::from_millis(2));
        }

        // Send control message from PC host -> Android client (remote pause)
        host.send_control(&ControlMessage::RemoteMediaControl {
            target_device_id: client_id.device_id,
            action: MediaAction::Pause,
        })
        .expect("send control");

        std::thread::sleep(Duration::from_millis(120));

        let frames = received_frames.lock().unwrap();
        assert!(
            frames.len() >= 18,
            "expected >=18 encrypted UDP frames received, got {}",
            frames.len()
        );
        assert_eq!(frames[0].payload, payload);
        assert_eq!(frames[0].header.device_id, client_id.device_id);

        let ctrls = received_ctrl.lock().unwrap();
        assert!(ctrls.iter().any(|m| matches!(
            m,
            ControlMessage::RemoteMediaControl {
                action: MediaAction::Pause,
                ..
            }
        )));

        // Disconnect and test silent Ed25519 trusted reconnect + USB TCP audio tunnel!
        client.disconnect();
        std::thread::sleep(Duration::from_millis(50));
        let resumed = client
            .reconnect_trusted(host_addr, TransportKind::UsbWired)
            .expect("trusted Ed25519 resume should succeed");
        assert_eq!(resumed.peer_device_id, host_id.device_id);

        let usb_addr: SocketAddr = format!("127.0.0.1:{}", host.usb_audio_tcp_port())
            .parse()
            .unwrap();
        client
            .attach_usb_audio_stream(usb_addr)
            .expect("attach USB TCP audio stream");

        drop(frames);
        received_frames.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(50));

        for _ in 0..5 {
            client
                .send_audio_frame(CodecId::Pcm16, FLAG_VAD_ACTIVE, 2, 48_000, -12.0, &payload)
                .expect("send usb tcp audio");
        }
        std::thread::sleep(Duration::from_millis(120));
        let usb_frames = received_frames.lock().unwrap();
        assert_eq!(usb_frames.len(), 5);
        assert_eq!(usb_frames[0].transport, TransportKind::UsbWired);

        // Keep compiler happy about imports used for smoke check
        let _ = (DualMode::Exclusive, DuckingConfig::default());

        client.stop();
        host.stop();
    }
}
