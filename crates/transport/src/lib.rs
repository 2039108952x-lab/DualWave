//! DualWave LAN (UDP discovery/UDP audio/TCP control) and USB (ADB tunnel) transport layer.
//! Licensed under AGPL-3.0-or-later.

pub mod discovery;
pub mod session;
pub mod usb_adb;

pub use discovery::{detect_local_lan_ipv4, DiscoveredPeer, DiscoveryService, DISCOVERY_PORT};
pub use session::{
    AudioCallback, ConnectedCallback, ControlCallback, DisconnectedCallback, PeerLinkInfo,
    ReceivedAudioFrame, TransportError, TransportNode, TrustedPeer, DEFAULT_AUDIO_UDP_PORT,
    DEFAULT_CTRL_PORT, DEFAULT_USB_AUDIO_TCP_PORT,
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

    #[test]
    fn on_connected_pushes_state_sync_on_pair_and_resume_and_clears_on_disconnect() {
        use protocol::{ArbitrationPolicy, LatencyTier};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let host_id = DeviceIdentity::generate("XYZ-PC");
        let client_id = DeviceIdentity::generate("Android-Phone");

        let host = Arc::new(
            TransportNode::start(host_id.clone(), DevicePlatform::Windows, 0, 0, 0)
                .expect("start host"),
        );
        let client = TransportNode::start(client_id.clone(), DevicePlatform::Android, 0, 0, 0)
            .expect("start client");

        let connect_count = Arc::new(AtomicUsize::new(0));
        {
            let host_w = Arc::downgrade(&host);
            let cnt = Arc::clone(&connect_count);
            let pc_id = host_id.device_id;
            host.set_on_connected(Arc::new(move |_info| {
                let rev = cnt.fetch_add(1, Ordering::AcqRel) as u64 + 1;
                if let Some(h) = host_w.upgrade() {
                    let _ = h.send_control(&ControlMessage::StateSync {
                        revision: rev,
                        hub_device_id: pc_id,
                        mode: DualMode::SimultaneousMix,
                        arbitration: ArbitrationPolicy::LastActiveWins,
                        debounce_ms: 180,
                        release_ms: 600,
                        auto_pause_displaced: false,
                        ducking: DuckingConfig {
                            enabled: true,
                            duck_gain: 0.35,
                            ..DuckingConfig::default()
                        },
                        latency_tier: LatencyTier::HiFi,
                        pc_volume: 0.9,
                        pc_muted: false,
                        remote_volume: 1.15,
                        remote_muted: true,
                    });
                }
            }));
        }

        let client_msgs = Arc::new(Mutex::new(Vec::<ControlMessage>::new()));
        {
            let msgs_c = Arc::clone(&client_msgs);
            client.set_on_control(Arc::new(move |_peer_id, msg| {
                msgs_c.lock().unwrap().push(msg);
            }));
        }

        let host_addr: SocketAddr = format!("127.0.0.1:{}", host.ctrl_port()).parse().unwrap();
        let pin = host.pairing_pin();
        client
            .connect_and_pair(host_addr, &host_id.public_key_hex(), &pin, TransportKind::LanWifi)
            .expect("pair");

        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(connect_count.load(Ordering::Acquire), 1);
        {
            let msgs = client_msgs.lock().unwrap();
            assert!(
                msgs.iter().any(|m| matches!(
                    m,
                    ControlMessage::StateSync {
                        revision: 1,
                        mode: DualMode::SimultaneousMix,
                        latency_tier: LatencyTier::HiFi,
                        remote_muted: true,
                        ..
                    }
                )),
                "expected StateSync rev 1 after PairRequest, got {msgs:?}"
            );
        }

        // Disconnect client and confirm host clears active_peer automatically
        client.disconnect();
        std::thread::sleep(Duration::from_millis(320));
        assert!(
            host.active_peer_info().is_none(),
            "host should clear active_peer when client disconnects"
        );

        // Silent resume must trigger on_connected again with rev 2
        client_msgs.lock().unwrap().clear();
        client
            .reconnect_trusted(host_addr, TransportKind::UsbWired)
            .expect("resume");
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(connect_count.load(Ordering::Acquire), 2);
        {
            let msgs = client_msgs.lock().unwrap();
            assert!(
                msgs.iter().any(|m| matches!(
                    m,
                    ControlMessage::StateSync {
                        revision: 2,
                        latency_tier: LatencyTier::HiFi,
                        ..
                    }
                )),
                "expected StateSync rev 2 after AuthResume, got {msgs:?}"
            );
        }

        drop(client);
    }

    #[test]
    fn three_node_star_multi_peer_udp_and_pair_redirect() {
        use protocol::RedirectTarget;

        let hub_id = DeviceIdentity::generate("Hub-Node");
        let src_a_id = DeviceIdentity::generate("Phone-A");
        let src_b_id = DeviceIdentity::generate("Tablet-B");

        let hub = TransportNode::start(hub_id.clone(), DevicePlatform::Windows, 0, 0, 0)
            .expect("start hub");
        let src_a = TransportNode::start(src_a_id.clone(), DevicePlatform::Android, 0, 0, 0)
            .expect("start src_a");
        let src_b = TransportNode::start(src_b_id.clone(), DevicePlatform::AndroidTablet, 0, 0, 0)
            .expect("start src_b");

        let rx_ids = Arc::new(Mutex::new(Vec::<u32>::new()));
        {
            let rx_c = Arc::clone(&rx_ids);
            hub.set_on_audio(Arc::new(move |frame| {
                rx_c.lock().unwrap().push(frame.header.device_id);
            }));
        }

        let hub_addr: SocketAddr = format!("127.0.0.1:{}", hub.ctrl_port()).parse().unwrap();
        let hub_pin = hub.pairing_pin();

        // 1. Source A joins Hub directly
        src_a
            .connect_and_pair(
                hub_addr,
                &hub_id.public_key_hex(),
                &hub_pin,
                TransportKind::LanWifi,
            )
            .expect("src_a pair hub");

        // Configure Source A as non-Hub redirector pointing to Hub
        src_a.set_redirect_target(Some(RedirectTarget {
            hub_device_id: hub_id.device_id,
            hub_name: hub_id.device_name.clone(),
            hub_ip: "127.0.0.1".into(),
            hub_ctrl_port: hub.ctrl_port(),
            hub_pubkey_hex: hub_id.public_key_hex(),
            handoff_pin: hub_pin.clone(),
        }));

        // 2. Source B scans Source A (non-Hub!) -> must transparently PairRedirect to Hub!
        let src_a_addr: SocketAddr = format!("127.0.0.1:{}", src_a.ctrl_port()).parse().unwrap();
        let linked = src_b
            .connect_and_pair(
                src_a_addr,
                &src_a_id.public_key_hex(),
                &src_a.pairing_pin(),
                TransportKind::LanWifi,
            )
            .expect("src_b should auto-redirect to hub");
        assert_eq!(linked.peer_device_id, hub_id.device_id);
        assert_eq!(hub.peer_count(), 2);

        // 3. Both Source A and Source B stream encrypted UDP audio simultaneously to Hub!
        let pcm = vec![0x22u8; 960];
        src_a
            .send_audio_frame(CodecId::Pcm16, FLAG_VAD_ACTIVE, 2, 48_000, -18.0, &pcm)
            .expect("src_a audio");
        src_b
            .send_audio_frame(CodecId::Pcm16, FLAG_VAD_ACTIVE, 2, 48_000, -22.0, &pcm)
            .expect("src_b audio");
        std::thread::sleep(Duration::from_millis(120));

        let got = rx_ids.lock().unwrap();
        assert!(got.contains(&src_a_id.device_id), "hub missing src_a audio: {got:?}");
        assert!(got.contains(&src_b_id.device_id), "hub missing src_b audio: {got:?}");
        drop(got);

        // 4. Disconnecting Source A leaves Source B connected cleanly
        src_a.disconnect();
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(hub.peer_count(), 1);
        assert!(hub.peer_info(src_b_id.device_id).is_some());
    }
}
