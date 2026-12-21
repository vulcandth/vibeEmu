use super::*;
use vibe_emu_core::four_player::Reply;

impl Player {
    fn host() -> Self {
        let mut player = Player::new(0, 0);
        player
            .cable
            .start_room(Request::Listen("127.0.0.1:0".parse().unwrap()), false);
        player.wait_for(Status::connected);
        assert_eq!(player.room().number(), 1);
        player
    }

    fn join(port: u16, paused: bool) -> Self {
        let mut player = Player::new(0, 0);
        let request = Request::network(false, "127.0.0.1", port).unwrap();
        player.cable.start_room(request, paused);
        player.wait_for(|s| s.connected() || matches!(s, Status::Error(_)));
        player
    }

    fn room(&self) -> Room {
        let &Status::Room(room) = self.cable.status() else {
            panic!("No room: {:?}", self.cable.status());
        };
        room
    }

    // Drive SB/SC on each emulated console. Use the actual link clock
    // and port. Leave enough time between bytes to arm the next one.
    fn exchange(&mut self, reply: Reply) -> Vec<u8> {
        let clock = self.clock.as_mut().unwrap();
        assert!(clock.ready(Duration::from_secs(4)));
        let mut bytes = vec![];
        for _ in 0..4_000 {
            let Driver::Room(room) = &clock.0 else {
                unreachable!()
            };
            if room.needs_packet() {
                self.gb.edit().write(0xff02, 0).unwrap();
                return bytes;
            }
            if !self.gb.inspect().serial().active {
                self.gb
                    .edit()
                    .write(0xff01, reply.get(bytes.len()).copied().unwrap_or_default())
                    .unwrap();
                self.gb.edit().write(0xff02, 0x80).unwrap();
            }
            clock.advance(&mut self.gb, 64);
            if !self.gb.inspect().serial().active {
                bytes.push(self.gb.inspect().serial().data);
            }
        }
        panic!("Packet did not finish")
    }
}

#[test]
fn a_four_console_room_exchanges_bytes_and_returns_to_the_lobby() {
    let host = Player::host();
    let port = host.room().port;
    let mut group = vec![host];
    for seat in 2..=4 {
        let guest = Player::join(port, false);
        assert_eq!(guest.room().number(), seat);
        group.push(guest);
    }
    let extra = Player::join(port, false);
    assert!(matches!(extra.cable.status(),Status::Error(e) if e.contains("full")));
    assert!(extra.clock.is_none());
    for (i, gb) in group.iter_mut().enumerate() {
        let who = i as u8 + 1;
        assert_eq!(
            gb.exchange([0, 0x88, 0x88, 0x28, 0]),
            [0xfe, who, who, who | (0x10 << i)]
        );
        if i != 3 {
            assert!(!gb.clock.as_mut().unwrap().ready(Duration::ZERO));
        }
    }
    for (i, gb) in group.iter_mut().enumerate() {
        gb.wait_for(|s| matches!(s,Status::Room(r) if r.ready==15 && r.members==15));
        let cmd = if i == 3 {
            [2, 0xaa, 0xaa, 0xaa, 0]
        } else {
            [2, 0x88, 0x88, 0x28, 0]
        };
        let who = 0xf1 + i as u8;
        assert_eq!(gb.exchange(cmd), [0xfe, who, who, who]);
    }
    for (i, gb) in group.iter_mut().enumerate() {
        assert_eq!(
            gb.exchange(if i == 3 { [0xaa, 0, 0, 0, 0] } else { [0; 5] }),
            [0xcc; 4]
        );
    }
    let late = Player::join(port, false);
    assert!(matches!(late.cable.status(), Status::Error(e) if e.contains("in progress")));
    for (i, gb) in group.iter_mut().enumerate() {
        gb.wait_for(|s| matches!(s,Status::Room(r) if r.playing));
        assert_eq!(gb.exchange([0, i as u8, 10 + i as u8, 0, 0]).len(), 8);
    }
    for (i, gb) in group.iter_mut().enumerate() {
        let end = if i == 1 {
            [0, 0xff, 0xff, 0xff, 0xff]
        } else {
            [0; 5]
        };
        assert_eq!(gb.exchange(end), [0, 10, 1, 11, 2, 12, 3, 13]);
    }
    for gb in &mut group {
        assert_eq!(gb.exchange([0; 5]), [0xff; 8]);
    }
    for gb in &mut group {
        gb.wait_for(|s| matches!(s,Status::Room(r) if !r.playing && r.ready==0));
        let n = gb.room().number();
        assert_eq!(gb.exchange([0; 5]), [0xfe, n, n, n]);
    }
    for gb in group.iter_mut().rev() {
        gb.disconnect();
        assert!(gb.gb.save_state().is_ok());
    }
}

#[test]
fn paused_players_release_independently_and_a_departure_unblocks_the_packet() {
    let mut a = Player::host();
    let port = a.room().port;
    let mut b = Player::join(port, true);
    let mut c = Player::join(port, true);
    assert!(!b.room().peer_paused());
    a.wait_for(|s| matches!(s,Status::Room(r) if r.paused == 6));
    b.wait_for(Status::peer_paused);
    b.cable.set_paused(false);
    c.wait_for(|s| matches!(s,Status::Room(r) if r.paused==4));
    assert!(!c.cable.status().peer_paused());
    a.wait_for(|s| matches!(s,Status::Room(r) if r.paused==4));
    assert!(a.cable.status().peer_paused());
    c.disconnect();
    a.wait_for(|s| matches!(s,Status::Room(r) if r.members==3 && r.paused==0));
    assert_eq!(a.exchange([0; 5]).len(), 4);
    assert!(!a.clock.as_mut().unwrap().ready(Duration::ZERO));
    b.disconnect();
    assert_eq!(a.exchange([0; 5]), [0xfe, 1, 1, 1]);
    a.disconnect();
}

#[test]
fn vacant_numbers_are_reused_and_old_connections_cannot_replace_active_players() {
    let mut a = Player::host();
    let port = a.room().port;
    let mut b = Player::join(port, false);
    let mut c = Player::join(port, false);
    b.disconnect();
    c.wait_for(|s| matches!(s,Status::Room(r) if r.members==5));
    let mut d = Player::join(port, true);
    assert_eq!(d.room().number(), 2);
    c.wait_for(Status::peer_paused);
    assert_eq!(c.room().number(), 3);
    a.disconnect();
    for guest in [&mut c, &mut d] {
        guest.wait_for(|s| !s.in_use());
        assert!(guest.clock.is_none());
        assert!(guest.gb.save_state().is_ok());
    }
}

#[test]
fn a_silent_socket_cannot_claim_a_port_or_block_a_bgb_session() {
    let mut a = Player::host();
    let port = a.room().port;
    let mut silent = TcpStream::connect(("127.0.0.1", port)).unwrap();
    silent.write_all(b"V4").unwrap();
    let b = Player::join(port, false);
    assert_eq!(b.room().number(), 2);
    a.cable
        .start(Request::Listen("127.0.0.1:0".parse().unwrap()), false);
    assert_eq!(a.room().port, port);
    a.disconnect();
    assert_ne!(a.listen(), 0);
    a.cable
        .start_room(Request::Listen("127.0.0.1:0".parse().unwrap()), false);
    assert!(matches!(a.cable.status(), Status::Listening { .. }));
    a.disconnect();
}

#[test]
fn room_labels_distinguish_an_empty_slot_from_a_game_waiting_for_input() {
    let mut room = Room {
        player: vibe_emu_core::gameboy::Player::Four,
        port: 5001,
        members: 0b1011,
        ready: 0b1001,
        paused: 8,
        playing: false,
    };
    assert_eq!(room.seats(), ["Ready", "Connected", "Open", "Paused"]);
    assert!(!room.peer_paused());
    room.playing = true;
    room.paused = 1;
    assert!(room.peer_paused());
    assert_eq!(room.seats(), ["Paused", "Connected", "Empty", "Playing"]);
}
