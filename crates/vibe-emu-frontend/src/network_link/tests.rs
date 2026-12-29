use super::worker::{handle_packet, negotiate, resolve_socket_addr};
use super::*;
use std::sync::mpsc;
use vibe_emu_core::{Cartridge, gameboy::RunStop};

mod rooms;

fn pop_packet(tx_queue: &mut VecDeque<u8>) -> BgbPacket {
    let mut bytes = [0u8; RX_PACKET_SIZE];
    for byte in &mut bytes {
        *byte = tx_queue.pop_front().expect("missing queued packet byte");
    }
    BgbPacket::from_bytes(&bytes)
}

#[test]
fn network_settings_need_a_fixed_port_and_only_connect_needs_a_host() {
    assert!(Request::network(true, "", 0).is_none());
    assert!(Request::network(false, "", 1).is_none());
    assert!(Request::network(false, "a b", 1).is_none());
    assert!(Request::network(false, "localhost", 0).is_none());
    assert!(
        matches!(Request::network(true, "", 65535), Some(Request::Listen(addr)) if addr.port() == 65535)
    );
    assert!(
        matches!(Request::network(false, " localhost ", 123), Some(Request::Connect {host, port:123}) if host == "localhost")
    );
}

#[test]
fn sync1_packet_uses_bgb_control_value() {
    let packet = BgbPacket::sync1(0x42, 0x85, 0x1234_5678);
    assert_eq!(packet.b1, CMD_SYNC1);
    assert_eq!(packet.b2, 0x42);
    assert_eq!(packet.b3, 0x85);
    assert_eq!(packet.b4, 0);
    assert_eq!(packet.i1, 0x1234_5678);
}

#[test]
fn sync1_control_bits_map_to_expected_clock_rates() {
    assert_eq!(bgb_sync1_control_to_dot_cycles_per_bit(0x81), 512);
    assert_eq!(bgb_sync1_control_to_dot_cycles_per_bit(0x85), 256);
    assert_eq!(bgb_sync1_control_to_dot_cycles_per_bit(0x83), 16);
    assert_eq!(bgb_sync1_control_to_dot_cycles_per_bit(0x87), 8);
}

#[test]
fn sync1_ready_uses_control_bits_for_external_clock_pacing() {
    let mut state = LinkState {
        slave_outgoing: Some(0x34),
        ..Default::default()
    };
    let mut tx_queue = VecDeque::new();

    handle_packet(BgbPacket::sync1(0x12, 0x87, 99), &mut state, &mut tx_queue);
    assert!(state.external.is_some());
    assert_eq!(state.external.as_ref().unwrap().period, 8);
}

#[test]
fn sync1_not_ready_responds_with_sync3_ack() {
    let mut state = LinkState::default();
    let mut tx_queue = VecDeque::new();

    handle_packet(BgbPacket::sync1(0x12, 0x85, 99), &mut state, &mut tx_queue);
    let packet = pop_packet(&mut tx_queue);
    assert_eq!(packet.b1, CMD_SYNC3);
    assert_eq!(packet.b2, 1);
    assert_eq!(packet.i1, 0);
    assert!(
        state.external.is_none(),
        "external clock should not be armed when slave is not ready"
    );
}

#[test]
fn sync1_ready_responds_sync2_and_queues_incoming() {
    let mut state = LinkState {
        slave_outgoing: Some(0x34),
        ..Default::default()
    };
    let mut tx_queue = VecDeque::new();

    handle_packet(BgbPacket::sync1(0x12, 0x85, 99), &mut state, &mut tx_queue);
    let packet = pop_packet(&mut tx_queue);
    assert_eq!(packet.b1, CMD_SYNC2);
    assert_eq!(packet.b2, 0x34);
    assert_eq!(packet.b3, 0x80);
    assert_eq!(packet.b4, 1);
    assert_eq!(state.external.as_ref().map(|t| t.data), Some(0x12));
    assert!(state.external.is_some());
    assert_eq!(state.external.as_ref().unwrap().period, 256);
}

#[test]
fn idle_partner_completes_each_byte_with_the_last_data_bit_without_retries() {
    // A BGB 1.6.6 loopback probe with the same alternating replies
    // gave 5A 00 00 A5 FF FF 13 FF at all three transfer spacings.
    let mut state = LinkState::default();
    let mut tx = VecDeque::new();
    for (reply, expected) in [
        (None, 0),
        (Some(0x5a), 0x5a),
        (None, 0),
        (None, 0),
        (Some(0xa5), 0xa5),
        (None, 0xff),
        (None, 0xff),
        (Some(0x13), 0x13),
        (None, 0xff),
    ] {
        state.master = Master::Waiting(0x77);
        let packet = reply.map_or_else(BgbPacket::sync3_ack, |b| BgbPacket::sync2(b, true));
        handle_packet(packet, &mut state, &mut tx);
        assert_eq!(state.master, Master::Received(expected));
        assert!(tx.is_empty());
    }
}

#[test]
fn idle_sync_uses_the_local_time_even_after_the_partner_clock_wraps() {
    let state = Arc::new(Mutex::new(LinkState::default()));
    let mut port = NetworkLinkPort {
        state: state.clone(),
        dots: 0,
        clock_hz: 4_194_304,
    };
    port.advance_time(4095, 4194304);
    assert_eq!(state.lock().unwrap().sync_due, None);
    port.advance_time(1, 4194304);
    assert_eq!(state.lock().unwrap().sync_due, Some(2048));
    port.advance_time(4097, 4194304);
    let mut line = state.lock().unwrap();
    let mut tx = VecDeque::new();
    for tick in [0x7fff_ff00, 0, 2048, 2048] {
        handle_packet(BgbPacket::sync3_timestamp(tick), &mut line, &mut tx);
    }
    assert_eq!(line.sync_due, Some(4096));
    assert!(tx.is_empty(), "must not retransmit a remote timestamp");
}

#[test]
fn sync2_waiting_master_completes_transfer() {
    let mut state = LinkState {
        master: Master::Waiting(0x11),
        ..Default::default()
    };
    let mut tx_queue = VecDeque::new();

    handle_packet(BgbPacket::sync2(0x22, true), &mut state, &mut tx_queue);
    assert_eq!(state.master, Master::Received(0x22));
}

#[test]
fn sync2_not_waiting_master_is_ignored() {
    let mut state = LinkState {
        master: Master::Queued(0x11),
        ..Default::default()
    };
    let mut tx_queue = VecDeque::new();

    handle_packet(BgbPacket::sync2(0x22, true), &mut state, &mut tx_queue);
    assert_eq!(state.master, Master::Queued(0x11));
    assert!(state.external.is_none());
    assert!(tx_queue.is_empty());
}

#[test]
fn collision_followed_by_late_sync2_keeps_collision_response() {
    let mut state = LinkState {
        master: Master::Waiting(0xA1),
        ..Default::default()
    };
    let mut tx_queue = VecDeque::new();

    // First packet collides with our in-flight master transfer.
    handle_packet(BgbPacket::sync1(0xB2, 0x85, 123), &mut state, &mut tx_queue);
    let packet = pop_packet(&mut tx_queue);
    assert_eq!(packet.b1, CMD_SYNC2);
    assert_eq!(packet.b2, 0xA1);

    assert_eq!(state.master, Master::Collision(0xb2));
    // A late SYNC2 for the abandoned transfer must be ignored.
    handle_packet(BgbPacket::sync2(0xC3, true), &mut state, &mut tx_queue);
    assert_eq!(state.master, Master::Received(0xB2));
}

#[test]
fn receiver_keeps_split_packets_across_timeouts_and_stops_when_dropped() {
    struct Split(VecDeque<io::Result<u8>>);
    impl Read for Split {
        fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
            data[0] = self.0.pop_front().unwrap()?;
            Ok(1)
        }
    }
    let bytes = BgbPacket::sync1(0x5a, 0x87, 0x1234567).to_bytes();
    let mut input = Split(bytes.into_iter().map(Ok).collect());
    input.0.insert(2, Err(io::ErrorKind::WouldBlock.into()));
    input.0.insert(4, Err(io::ErrorKind::Interrupted.into()));
    input.0.insert(8, Err(io::ErrorKind::TimedOut.into()));
    let mut checks = 0;
    let result = worker::read_packet(&mut input, || {
        checks += 1;
        true
    });
    assert_eq!(result.unwrap().to_bytes(), bytes);
    assert_eq!(checks, 2);
    input.0.push_back(Err(io::ErrorKind::TimedOut.into()));
    assert!(worker::read_packet(&mut input, || false).is_err());
}

#[test]
fn server_handshake_succeeds_when_accepted_socket_is_nonblocking() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
    let addr = listener.local_addr().expect("listener address");
    let (result_tx, result_rx) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut accepted, _) = listener.accept().expect("accept client");
        accepted
            .set_nonblocking(true)
            .expect("set accepted socket non-blocking");
        let ok =
            negotiate(&mut accepted, true).is_ok_and(|(paused, reconnect)| !paused && reconnect);
        result_tx.send(ok).expect("send server result");
    });
    let mut client = TcpStream::connect(addr).expect("connect client");
    std::thread::sleep(Duration::from_millis(20));
    let client_ok =
        negotiate(&mut client, false).is_ok_and(|(paused, reconnect)| paused && reconnect);
    let server_ok = result_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("receive server result");
    server.join().expect("join server thread");
    assert!(client_ok, "client handshake should complete");
    assert!(server_ok, "server handshake should complete");
}

#[test]
fn resolve_socket_addr_accepts_numeric_host() {
    let addr = resolve_socket_addr("127.0.0.1", 5000).expect("numeric host should parse");
    assert_eq!(addr.port(), 5000);
    assert!(addr.ip().is_ipv4());
}

fn machine(code: &[u8]) -> Box<GameBoy> {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x100 + code.len()].copy_from_slice(code);
    rom[0x100 + code.len()..0x102 + code.len()].copy_from_slice(&[0x18, 0xfe]); // JR -2
    let mut gb = Box::new(GameBoy::default());
    gb.load_cart(Cartridge::from_bytes(rom));
    gb
}

fn clocked_machine() -> (Box<GameBoy>, BgbClock) {
    let mut gb = machine(&[]);
    let state = Arc::new(Mutex::new(LinkState {
        status: Status::Connected { peer_paused: false },
        ..Default::default()
    }));
    gb.replace_link(Box::new(NetworkLinkPort {
        state: Arc::clone(&state),
        dots: 0,
        clock_hz: 4_194_304,
    }));
    (gb, BgbClock { state })
}

#[test]
fn frame_pacing_waits_only_for_a_live_outgoing_request() {
    let (mut gb, mut clock) = clocked_machine();
    gb.edit().write(0xff02, 0x80).unwrap();
    clock.advance(&mut gb, 0);
    assert!(!clock.waiting_for_reply(), "the receiver must keep running");
    for master in [Master::Queued(1), Master::Waiting(1)] {
        clock.state.lock().unwrap().master = master;
        assert!(clock.waiting_for_reply());
    }
    for master in [
        Master::Received(2),
        Master::Collision(2),
        Master::Cancelled,
        Master::Idle,
    ] {
        clock.state.lock().unwrap().master = master;
        assert!(!clock.waiting_for_reply());
    }
    let mut line = clock.state.lock().unwrap();
    line.master = Master::Waiting(1);
    line.status = Status::Disconnected;
    drop(line);
    assert!(!clock.waiting_for_reply());
}

fn arm_external(gb: &mut GameBoy, clock: &mut BgbClock, data: u8, control: u8) {
    gb.edit().write(0xff01, 0x39).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
    clock.advance(gb, 0);
    let mut tx = VecDeque::new();
    handle_packet(
        BgbPacket::sync1(data, control, 0),
        &mut clock.state.lock().unwrap(),
        &mut tx,
    );
    assert_eq!(pop_packet(&mut tx).b2, 0x39);
}

#[test]
fn a_second_byte_can_wait_for_the_next_slice_but_never_for_an_unbounded_queue() {
    let mut slot = worker::ReceiverSlot::default();
    let now = Instant::now();
    let (mut gb, mut clock) = clocked_machine();
    arm_external(&mut gb, &mut clock, 0x27, 0x81);
    let next = BgbPacket::sync1(0x81, 0x81, 0x1234);
    assert!(slot.accept(next, now).is_none());
    assert!(slot.ready(&clock.state.lock().unwrap(), now).is_none());
    // The network worker can run while the emulation thread is descheduled.
    // No dots elapsed on the receiving machine. Its previous byte is still shifting.
    let now = now + Duration::from_millis(90);
    assert!(slot.ready(&clock.state.lock().unwrap(), now).is_none());
    clock.advance(&mut gb, 4096);
    assert_eq!(gb.inspect().serial().data, 0x27);
    // The game needs time to respond to IF.3 and set SC for byte two.
    assert!(slot.ready(&clock.state.lock().unwrap(), now).is_none());
    gb.edit().write(0xff01, 0x71).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
    clock.advance(&mut gb, 8);
    let mut tx = VecDeque::new();
    {
        let mut line = clock.state.lock().unwrap();
        let packet = slot.ready(&line, now).expect("next byte");
        handle_packet(packet, &mut line, &mut tx);
    }
    assert_eq!(pop_packet(&mut tx).b2, 0x71);
    clock.advance(&mut gb, 4096);
    assert_eq!(gb.inspect().serial().data, 0x81);

    // Repeated requests cannot extend the timeout or evict the first.
    assert!(slot.accept(next, now).is_none());
    assert!(
        slot.accept(
            BgbPacket::sync1(0x55, 0x81, 0),
            now + Duration::from_millis(20)
        )
        .is_none()
    );
    let line = clock.state.lock().unwrap();
    let expired = now + Duration::from_millis(35);
    assert_eq!(slot.ready(&line, expired).unwrap().b2, 0x81);
    assert!(slot.ready(&line, expired).is_none());
}

#[test]
fn a_stalled_external_shift_cannot_hold_the_sender_indefinitely() {
    let mut slot = worker::ReceiverSlot::default();
    let (mut gb, mut clock) = clocked_machine();
    arm_external(&mut gb, &mut clock, 0x27, 0x81);
    let now = Instant::now();
    let next = BgbPacket::sync1(0xa5, 0x81, 0);
    let mut line = clock.state.lock().unwrap();
    slot.accept(next, now);
    assert!(slot.ready(&line, now).is_none());
    let late = now + LINK_TRANSFER_TIMEOUT * 3 / 4;
    slot.accept(next, late);
    let expired = slot.ready(&line, late).expect("reply before peer timeout");
    let mut tx = VecDeque::new();
    handle_packet(expired, &mut line, &mut tx);
    assert_eq!(pop_packet(&mut tx).b1, CMD_SYNC3);
    assert!(slot.ready(&line, late).is_none());
    drop(line);
    clock.advance(&mut gb, 4096);
    assert_eq!(gb.inspect().serial().data, 0x27);
}

#[test]
fn a_pause_does_not_consume_the_receivers_two_frames() {
    let now = Instant::now();
    for local in [true, false] {
        let mut slot = worker::ReceiverSlot::default();
        let mut line = LinkState {
            paused: local,
            status: Status::Connected {
                peer_paused: !local,
            },
            ..Default::default()
        };
        slot.accept(BgbPacket::sync1(0x42, 0x81, 0), now);
        let later = now + Duration::from_secs(15);
        assert!(slot.ready(&line, later).is_none(), "local pause = {local}");
        line.paused = false;
        line.status = Status::Connected { peer_paused: false };
        assert!(slot.ready(&line, later).is_none());
        line.slave_outgoing = Some(0x31);
        assert_eq!(slot.ready(&line, later).unwrap().b2, 0x42);
        assert!(slot.ready(&line, later).is_none());
    }
}

#[test]
fn the_next_internal_request_cannot_consume_a_cancelled_bytes_response() {
    let (mut gb, mut clock) = clocked_machine();
    gb.edit().write(0xff01, 0x31).unwrap();
    gb.edit().write(0xff02, 0x81).unwrap();
    let slice = gb.run_until_frame(70224);
    clock.advance(&mut gb, slice.dots);
    {
        let mut line = clock.state.lock().unwrap();
        assert_eq!(line.master, Master::Queued(0x31));
        line.master = Master::Waiting(0x31);
    }
    gb.edit().write(0xff02, 0).unwrap();
    clock.advance(&mut gb, 4);
    gb.edit().write(0xff01, 0x42).unwrap();
    gb.edit().write(0xff02, 0x81).unwrap();
    let slice = gb.run_until_frame(70224);
    clock.advance(&mut gb, slice.dots);
    {
        let mut line = clock.state.lock().unwrap();
        assert_eq!(line.master, Master::Cancelled);
        handle_packet(
            BgbPacket::sync2(0xab, true),
            &mut line,
            &mut VecDeque::new(),
        );
        assert_eq!(line.master, Master::Idle);
    }
    let slice = gb.run_until_frame(70224);
    clock.advance(&mut gb, slice.dots);
    assert_eq!(clock.state.lock().unwrap().master, Master::Queued(0x42));
}

#[test]
fn sgb_and_handhelds_publish_the_same_link_time_per_second() {
    use vibe_emu_core::hardware::Model;
    for model in [Model::Sgb, Model::Sgb2, Model::from_cgb_flag(false)] {
        let hz = model.clock_hz();
        let mut port = NetworkLinkPort {
            state: Shared::default(),
            dots: 0,
            clock_hz: hz,
        };
        port.advance_time(hz - 1, hz);
        assert_eq!(port.timestamp(), (1 << 21) - 1);
        port.advance_time(1, hz);
        assert_eq!(port.timestamp(), 1 << 21);
        port.dots = u64::from(hz) * 1024;
        assert_eq!(port.timestamp(), 0);
    }
}

#[test]
fn standalone_playback_preserves_network_cable_service_points() {
    let (mut gb, mut clock) = clocked_machine();
    gb.edit().write(0xff0f, 0).unwrap();
    arm_external(&mut gb, &mut clock, 0xa5, 0x81);
    let mut elapsed = 0;
    while gb.inspect().serial().active {
        let result = gb.run_unlinked(70_224);
        assert_eq!(result.stop, RunStop::Serial);
        elapsed += result.dots;
        assert!(elapsed < 4108);
        clock.advance(&mut gb, result.dots);
    }
    assert!(elapsed >= 4096);
    assert_eq!(gb.inspect().serial().data, 0xa5);
    assert_ne!(gb.inspect().peek(0xff0f) & 8, 0);
}

#[test]
fn a_frame_boundary_and_div_reset_preserve_the_fractional_external_bit() {
    let (mut gb, mut clock) = clocked_machine();
    // Even with the link attached, idle code runs to a frame in one call.
    assert_eq!(gb.run_until_frame(140448).stop, RunStop::Frame);
    assert_eq!(gb.run_for_dots(70224 - 1892).stop, RunStop::Budget);
    gb.edit().write(0xff0f, 0).unwrap();
    arm_external(&mut gb, &mut clock, 0xa5, 0x81);
    let start = gb.elapsed_dots();
    let mut frames = 0;
    while gb.inspect().serial().active {
        let result = gb.run_until_frame(70224);
        assert!(matches!(result.stop, RunStop::Serial | RunStop::Frame));
        if result.stop == RunStop::Frame {
            frames += 1;
            gb.edit().write(0xff04, 0).unwrap();
        }
        clock.advance(&mut gb, result.dots);
        assert!(gb.elapsed_dots() - start < 4108);
    }
    assert_eq!(frames, 1);
    assert!((4096..4108).contains(&(gb.elapsed_dots() - start)));
    assert_eq!(gb.inspect().serial().data, 0xa5);
    assert_ne!(gb.inspect().peek(0xff0f) & 8, 0);
    let line = clock.state.lock().unwrap();
    assert!(line.external.is_none() && line.slave_outgoing.is_none());
}

#[test]
fn cancelled_external_byte_does_not_block_the_next_request() {
    let (mut gb, mut clock) = clocked_machine();
    arm_external(&mut gb, &mut clock, 0x41, 0x81);
    clock.advance(&mut gb, 511);
    gb.edit().write(0xff02, 0).unwrap();
    clock.advance(&mut gb, 1);
    arm_external(&mut gb, &mut clock, 0x53, 0x87);
    clock.advance(&mut gb, 63);
    assert!(gb.inspect().serial().active);
    clock.advance(&mut gb, 1);
    assert_eq!(gb.inspect().serial().data, 0x53);
    assert!(!gb.inspect().serial().active);
}

#[test]
fn timestamps_count_elapsed_dots_with_31_bit_wrap() {
    let state = Arc::new(Mutex::new(LinkState {
        status: Status::Connected { peer_paused: false },
        ..Default::default()
    }));
    let mut port = NetworkLinkPort {
        state: state.clone(),
        dots: 0,
        clock_hz: 4_194_304,
    };
    port.advance_time(u32::MAX, 4194304);
    assert_eq!(port.try_transfer(9), None);
    assert_eq!(state.lock().unwrap().timestamp, 0x7fff_ffff);
    port.advance_time(3, 4194304);
    assert_eq!(port.try_transfer(9), None);
    assert_eq!(state.lock().unwrap().timestamp, 1);
}

struct Player {
    gb: Box<GameBoy>,
    cable: Cable,
    clock: Option<Clock>,
}

impl Player {
    fn new(data: u8, control: u8) -> Self {
        // LD A,data / LDH [SB],A / LD A,control / LDH [SC],A
        let gb = machine(&[0x3e, data, 0xe0, 0x01, 0x3e, control, 0xe0, 0x02]);
        Self {
            gb,
            cable: Cable::default(),
            clock: None,
        }
    }

    fn wait_for(&mut self, ready: impl Fn(&Status) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.cable.poll(&mut self.gb, &mut self.clock);
            let status = self.cable.status();
            if ready(status) {
                return;
            }
            assert!(Instant::now() < deadline, "Timed out in {status:?}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn listen(&mut self) -> u16 {
        let address = "127.0.0.1:0".parse().unwrap();
        self.cable.start(Request::Listen(address), false);
        self.wait_for(|status| matches!(status, Status::Listening { .. }));
        let Status::Listening { port } = self.cable.status() else {
            unreachable!()
        };
        assert_ne!(*port, 0);
        *port
    }

    fn run(&mut self) {
        let result = self.gb.run_until_frame(256);
        assert!(matches!(
            result.stop,
            RunStop::Serial | RunStop::Frame | RunStop::Budget
        ));
        self.clock
            .as_mut()
            .unwrap()
            .advance(&mut self.gb, result.dots);
    }

    /// Run one transfer, optionally clocking the second cartridge too.
    /// Active serial ports yield after each instruction. Sleeping at each
    /// yield ties a single byte to hundreds of host scheduler time slices.
    fn finish_byte(&mut self, mut partner: Option<&mut Self>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            for _ in 0..64 {
                if let Some(peer) = partner.as_deref_mut() {
                    peer.run();
                }
                self.run();
                if !self.gb.inspect().serial().active
                    && partner
                        .as_ref()
                        .is_none_or(|p| !p.gb.inspect().serial().active)
                {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "Serial transfer did not finish");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn disconnect(&mut self) {
        self.cable.disconnect(&mut self.gb, &mut self.clock);
        assert!(self.clock.is_none());
        assert_eq!(self.cable.status(), &Status::Disconnected);
    }
}

#[test]
fn two_cartridges_exchange_bytes_and_release_pending_peer_pause() {
    let mut server = Player::new(0x42, 0x81);
    let mut client = Player::new(0xb7, 0x80);
    let port = server.listen();
    server
        .cable
        .start(Request::Listen("127.0.0.1:0".parse().unwrap()), false);
    assert_eq!(server.cable.status(), &Status::Listening { port });
    client.cable.start(
        Request::Connect {
            host: "127.0.0.1".into(),
            port,
        },
        true,
    );
    client.wait_for(Status::connected);
    server.wait_for(Status::peer_paused);
    client.cable.set_paused(false);
    server.wait_for(|s| s.connected() && !s.peer_paused());
    client.wait_for(|s| s.connected() && !s.peer_paused());
    server.finish_byte(Some(&mut client));
    assert_eq!(server.gb.inspect().serial().data, 0xb7);
    assert_eq!(client.gb.inspect().serial().data, 0x42);
    for gb in [&server.gb, &client.gb] {
        assert_ne!(gb.inspect().peek(0xff0f) & 8, 0);
    }
    server.cable.set_paused(true);
    client.wait_for(Status::peer_paused);
    server.disconnect();
    client.wait_for(|s| !s.in_use());
    assert!(client.clock.is_none());
    assert!(!client.cable.status().peer_paused());
}

#[test]
fn an_unarmed_peer_finishes_the_internal_byte_without_creating_a_later_ghost_transfer() {
    let mut sender = Player::new(0x3d, 0x81);
    let mut receiver = Player::new(0x4c, 0x80);
    let port = receiver.listen();
    sender
        .cable
        .start(Request::network(false, "127.0.0.1", port).unwrap(), false);
    sender.wait_for(Status::connected);
    receiver.wait_for(Status::connected);
    // Do not execute the receiving program until after the first transfer.
    sender.finish_byte(None);
    assert_ne!(sender.gb.inspect().peek(0xff0f) & 8, 0);
    assert_eq!(sender.gb.inspect().serial().data, 0);
    receiver.run();
    assert_eq!(receiver.gb.pending_external_byte(), Some(0x4c));
    for (addr, byte) in [(0xff01, 0x42), (0xff02, 0x81)] {
        sender.gb.edit().write(addr, byte).unwrap();
    }
    sender.finish_byte(Some(&mut receiver));
    assert_eq!(sender.gb.inspect().serial().data, 0x4c);
    assert_eq!(receiver.gb.inspect().serial().data, 0x42);
}

#[test]
fn an_outgoing_byte_waits_for_both_players_to_resume() {
    let mut player = Player::new(0x3d, 0x81);
    let mut peer = TcpStream::connect(("127.0.0.1", player.listen())).unwrap();
    negotiate(&mut peer, true).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    player.wait_for(Status::peer_paused);
    // The last slice before a UI stop can already have started a byte.
    player.run();
    player.cable.set_paused(true);
    let stopped = worker::read_packet(&mut peer, || false).unwrap();
    assert_eq!(stopped.b1, CMD_STATUS);
    assert_ne!(stopped.b2 & STATUS_PAUSED, 0);

    peer.write_all(&BgbPacket::status(false).to_bytes())
        .unwrap();
    player.wait_for(|s| s.connected() && !s.peer_paused());
    player.cable.set_paused(false);
    let resumed = worker::read_packet(&mut peer, || false).unwrap();
    assert_eq!(resumed.b1, CMD_STATUS);
    assert_eq!(resumed.b2 & STATUS_PAUSED, 0);
    let transfer = worker::read_packet(&mut peer, || false).unwrap();
    assert_eq!((transfer.b1, transfer.b2), (CMD_SYNC1, 0x3d));
}

#[test]
fn a_byte_crossing_a_pause_reaches_the_game_after_the_ui_resumes() {
    let mut player = Player::new(0x4c, 0x80);
    let mut peer = TcpStream::connect(("127.0.0.1", player.listen())).unwrap();
    negotiate(&mut peer, true).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    player.wait_for(Status::peer_paused);

    // TCP can deliver an in-flight request and resume notification before
    // the foreground thread has polled the new state. Android checks at 75 ms.
    peer.write_all(&BgbPacket::sync1(0x3d, 0x81, 0).to_bytes())
        .unwrap();
    peer.write_all(&BgbPacket::status(false).to_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !player.cable.changed() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(100));
    player.wait_for(|s| s.connected() && !s.peer_paused());
    player.run();
    let reply = worker::read_packet(&mut peer, || false).unwrap();
    assert_eq!((reply.b1, reply.b2), (CMD_SYNC2, 0x4c));
    while player.gb.inspect().serial().active {
        player.run();
        assert!(Instant::now() < deadline);
    }
    assert_eq!(player.gb.inspect().serial().data, 0x3d);
}

#[test]
fn a_connected_peer_that_stops_replying_releases_the_cartridge() {
    let mut player = Player::new(0x5a, 0x81);
    let mut peer = TcpStream::connect(("127.0.0.1", player.listen())).unwrap();
    assert_eq!(negotiate(&mut peer, false).unwrap(), (false, true));
    player.wait_for(Status::connected);
    player.run();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = [0; 8];
    peer.read_exact(&mut buf).unwrap();
    assert_eq!(buf[0..2], [CMD_SYNC1, 0x5a]);
    player.wait_for(|s| matches!(s, Status::Error(_)));
    assert!(player.clock.is_none());
    assert!(!player.cable.status().in_use());
}

#[test]
fn cancelling_a_stalled_handshake_closes_it_and_cannot_replace_a_new_session() {
    let mut player = Player::new(0, 0x80);
    let port = player.listen();
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut version = [0; RX_PACKET_SIZE];
    socket.read_exact(&mut version).unwrap();
    assert_eq!(version, BgbPacket::version().to_bytes());
    player.disconnect();
    let next = player.listen();
    let mut byte = [0];
    match socket.read(&mut byte) {
        Ok(n) => assert_eq!(n, 0),
        Err(err) => assert!(
            matches!(
                err.kind(),
                io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
            ),
            "{err}"
        ),
    }
    assert!(!player.cable.changed());
    assert_eq!(player.cable.status(), &Status::Listening { port: next });
    player.disconnect();
}

#[test]
fn invalid_address_or_protocol_failure_keeps_the_machine_detached() {
    let mut player = Player::new(0, 0x80);
    player.cable.start(
        Request::Connect {
            host: "  ".into(),
            port: 5000,
        },
        false,
    );
    assert!(matches!(player.cable.status(), Status::Error(_)));
    player.cable.start(
        Request::Connect {
            host: "localhost".into(),
            port: 0,
        },
        false,
    );
    assert!(matches!(player.cable.status(), Status::Error(_)));
    let port = player.listen();
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket.write_all(&[0; 8]).unwrap();
    player.wait_for(|s| matches!(s, Status::Error(_)));
    assert!(player.clock.is_none());
    assert!(!player.cable.status().in_use());
    assert!(resolve_socket_addr("[::1]", 5000).unwrap().is_ipv6());
    player.disconnect();
}
