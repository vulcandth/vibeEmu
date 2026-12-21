use super::*;
use crate::{Cartridge, Model};

fn announce(adapter: &mut Adapter, size: u8, rate: u8) {
    let mut replies = [[0, 0x88, 0x88, rate, 0]; 4];
    adapter.advance(replies);
    for row in &mut replies {
        row[0] = size;
    }
    replies[2] = [size, 0xaa, 0xaa, 0xaa, 0];
    adapter.advance(replies);
    assert_eq!(adapter.packet(Player::Four).bytes(), [0xcc; 4]);
    let mut confirmation = [[0; 5]; 4];
    confirmation[2][0] = 0xaa;
    adapter.advance(confirmation);
    assert_eq!(adapter.packet(Player::One).phase(), Phase::Data);
}

#[test]
fn status_shows_holes_and_bad_replies_remove_one_participant() {
    let mut adapter = Adapter::default();
    let mut replies = [[0; 5]; 4];
    replies[1] = [0, 0x88, 0x88, 0x28, 0];
    replies[2] = [0, 0x88, 0x88, 0, 0];
    adapter.advance(replies);
    assert_eq!(
        adapter.packet(Player::Two).bytes(),
        [0xfe, 0x62, 0x62, 0x62]
    );
    assert_eq!(adapter.packet(Player::One).rate(), 0x28);
    replies[1] = [0, 0x88, 1, 0, 0];
    adapter.advance(replies);
    assert_eq!(adapter.connected(), 4);
    assert_eq!(adapter.packet(Player::Four).rate(), 0x28);
    replies[2] = [2, 0xaa, 0xaa, 0xaa, 0];
    adapter.advance(replies);
    assert_eq!(adapter.packet(Player::One).phase(), Phase::Start);
    // A fourth $AA from the wrong console cannot finish the sequence.
    let mut wrong = [[0; 5]; 4];
    wrong[1][0] = 0xaa;
    adapter.advance(wrong);
    assert_eq!(adapter.packet(Player::One).phase(), Phase::Ping);
    adapter.advance([[0; 5]; 4]);
    assert_eq!(adapter.connected(), 0);
}

#[test]
fn packet_pipeline_and_restart_follow_reply_slots_for_all_widths() {
    for n in 1..=4 {
        let mut adapter = Adapter::default();
        announce(&mut adapter, n, 0x28);
        let len = n as usize * 4;
        let replies = [
            [0x10, 1, 2, 3, 4],
            [0x20, 5, 6, 7, 8],
            [0x30, 9, 10, 11, 12],
            [0x40, 13, 14, 15, 16],
        ];
        let first = adapter.packet(Player::One);
        adapter.advance(replies);
        let expected = replies
            .iter()
            .flat_map(|p| &p[1..=n as usize])
            .copied()
            .collect::<Vec<_>>();
        assert_ne!(first.bytes(), expected);
        for player in [Player::One, Player::Two, Player::Three, Player::Four] {
            let packet = adapter.packet(player);
            assert_eq!(packet.bytes(), expected);
            assert_eq!(
                Packet::from_bytes(Phase::Data, 0x28, &expected),
                Some(packet)
            );
        }
        let mut stop = [[0; 5]; 4];
        stop[3] = [0xff, 0xff, 0xff, 0, 0];
        adapter.advance(stop);
        assert_eq!(adapter.packet(Player::One).phase(), Phase::Data);
        stop[3] = [0, 0xff, 0xff, 0xff, 0xff];
        adapter.advance(stop);
        if n >= 3 {
            let final_data = adapter.packet(Player::One);
            assert_eq!(final_data.phase(), Phase::Data);
            assert_eq!(final_data.bytes()[len - 3..], [0xff; 3]);
            adapter.advance([[0; 5]; 4]);
        }
        let restart = adapter.packet(Player::Two);
        assert_eq!(restart.phase(), Phase::Restart);
        assert_eq!(restart.bytes(), vec![0xff; len]);
        adapter.advance([[0; 5]; 4]);
        assert_eq!(adapter.packet(Player::Two).bytes(), [0xfe, 2, 2, 2]);
    }
}

#[test]
fn every_rate_leaves_room_for_a_complete_packet() {
    for n in 1..=4 {
        for rate in 0..=255 {
            let mut adapter = Adapter::default();
            announce(&mut adapter, n, rate);
            let packet = adapter.packet(Player::Two);
            let end = packet.bytes().len() * 8;
            assert_eq!(packet.pulse_ns(0), Some(8_640));
            assert_eq!(packet.pulse_ns(7), Some(120_360));
            for j in 1..end {
                assert!(packet.pulse_ns(j).unwrap() > packet.pulse_ns(j - 1).unwrap());
            }
            assert!(packet.pulse_ns(end - 1).unwrap() < packet.period_ns());
            assert!(packet.pulse_ns(end - 1).unwrap() < packet.period_before(Phase::Restart));
            assert!(packet.pulse_ns(end).is_none());
            assert!(packet.pulse_ns(usize::MAX).is_none());
        }
    }
}

#[test]
fn measured_start_to_start_intervals_from_the_25_mhz_captures() {
    // Width, RATE and medians in ns. Gaps at the end of long packets
    // are dominated by the transfer time, even with a low RATE nibble.
    for (n, rate, byte, packet) in [
        (1, 0x01, 1_001_640, 17_989_240),
        (1, 0x05, 1_001_660, 21_979_700),
        (2, 0x10, 1_106_720, 16_992_000),
        (2, 0xb0, 2_157_600, 17_632_100),
        (3, 0xf1, 2_577_280, 31_303_860),
        (4, 0x00, 1_000_960, 16_991_840),
        (4, 0xf0, 2_577_200, 41_612_400),
    ] {
        let mut adapter = Adapter::default();
        announce(&mut adapter, n, rate);
        let p = adapter.packet(Player::One);
        let dt = p.pulse_ns(8).unwrap() - p.pulse_ns(0).unwrap();
        assert!(dt.abs_diff(byte) < 100);
        assert!(p.period_ns().abs_diff(packet) < 1_000);
    }
}

#[test]
fn reject_malformed_control_packets() {
    for n in 0..=18 {
        assert_eq!(
            Packet::from_bytes(Phase::Data, 0, &vec![0; n]).is_some(),
            matches!(n, 4 | 8 | 12 | 16)
        );
    }
    for data in [
        [0xfe, 0, 0, 0],
        [0xfe, 5, 5, 5],
        [0xfe, 1, 1, 2],
        [0, 1, 1, 1],
    ] {
        assert!(Packet::from_bytes(Phase::Ping, 0, &data).is_none());
    }
    assert!(Packet::from_bytes(Phase::Start, 0, &[0xaa; 4]).is_none());
    assert!(Packet::from_bytes(Phase::Restart, 0, &[0x00; 16]).is_none());
}

fn arm(gb: &mut GameBoy, data: u8) {
    gb.edit().write(0xff01, data).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
}

#[test]
fn adapter_clocks_the_eighth_bit_at_its_own_speed() {
    for model in [Model::default(), Model::Sgb, Model::from_cgb_flag(true)] {
        let mut gb = GameBoy::new(model);
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]);
        gb.load_cart(Cartridge::from_bytes(rom));
        let packet = Adapter::default().packet(Player::Three);
        let mut port = Port::attach(&mut gb);
        assert!(gb.save_state().is_err());
        assert!(port.needs_packet());
        assert!(port.begin(packet));
        assert!(!port.begin(packet));
        arm(&mut gb, 0);
        let mut received = Vec::new();
        let mut response = Vec::new();
        let mut elapsed = 0;
        let hz = u64::from(model.clock_hz());
        while !port.needs_packet() {
            let step = gb.run_for_dots(70_224);
            elapsed += step.dots;
            response.extend(port.advance(&mut gb, step.dots));
            if received.len() < 4 && !gb.inspect().serial().active {
                let edge = packet.pulse_ns(8 * received.len() + 7).unwrap();
                let time = u64::from(edge) * hz;
                assert!(elapsed * 1_000_000_000 >= time);
                assert!((elapsed - step.dots) * 1_000_000_000 < time);
                assert_ne!(gb.inspect().peek(0xff0f) & 8, 0);
                gb.edit().write(0xff0f, 0).unwrap();
                received.push(gb.inspect().serial().data);
                arm(&mut gb, if received.len() <= 2 { 0x88 } else { 0x10 });
            }
            assert!(elapsed < 80_000);
        }
        assert_eq!(received, [0xfe, 3, 3, 0x43]);
        assert_eq!(response, [[0, 0x88, 0x88, 0x10, 0]]);
        assert!(
            elapsed.abs_diff(u64::from(packet.period_before(Phase::Start)) * hz / 1_000_000_000)
                < 16
        );
        assert_eq!(port.advance(&mut gb, 123), None);
        gb.take_link();
        assert!(gb.save_state().is_ok());
    }
}

#[test]
fn idle_ports_and_internal_clocks_cannot_hold_up_the_other_seats() {
    let mut gb = GameBoy::default();
    let mut port = Port::attach(&mut gb);
    let packet = Packet::from_bytes(Phase::Data, 0xf0, &[0x5a; 16]).unwrap();
    assert!(port.begin(packet));
    gb.edit().write(0xff02, 0x81).unwrap();
    assert_eq!(port.advance(&mut gb, 60_000), Some([0; 5]));
    assert!(gb.inspect().serial().active);
    assert_eq!(port.advance(&mut gb, 120_000), None);
    assert!(port.needs_packet());
    assert_eq!(gb.take_link().transfer(42), 0xff);
}

#[test]
fn command_transitions_match_measured_start_times() {
    for (n, rate, ping, start, data, restart) in [
        (1, 0x05, 21_957_120, 22_046_920, 21_824_720, 22_090_040),
        (2, 0xf0, 16_969_240, 17_059_040, 20_927_760, 20_983_600),
        (3, 0xf0, 16_969_040, 17_058_840, 31_236_680, 31_377_600),
        (4, 0xf0, 16_968_840, 17_058_600, 41_545_240, 41_771_280),
    ] {
        let mut adapter = Adapter::default();
        adapter.advance([[0, 0x88, 0x88, rate, 0]; 4]);
        let p = adapter.packet(Player::One);
        assert!(p.period_before(Phase::Start).abs_diff(ping) < 1_000);
        adapter.advance([[n, 0xaa, 0xaa, 0xaa, 0]; 4]);
        let p = adapter.packet(Player::One);
        assert!(p.period_before(Phase::Data).abs_diff(start) < 1_000);
        adapter.advance([[0xaa, 0, 0, 0, 0]; 4]);
        let p = adapter.packet(Player::One);
        assert!(p.period_before(Phase::Restart).abs_diff(data) < 1_000);
        adapter.advance([[0, 0xff, 0xff, 0xff, 0xff]; 4]);
        if n > 2 {
            adapter.advance([[0; 5]; 4]);
        }
        let p = adapter.packet(Player::One);
        assert_eq!(p.phase(), Phase::Restart);
        assert!(p.period_before(Phase::Ping).abs_diff(restart) < 1_000);
    }
}

#[test]
fn a_remote_command_moves_the_next_clock_without_losing_fractional_dots() {
    let mut hub = Adapter::default();
    let mut packets = Vec::new();
    announce(&mut hub, 4, 0xf0);
    for replies in [
        [[0; 5]; 4],
        [[0, 0xff, 0xff, 0xff, 0xff]; 4],
        [[0; 5]; 4],
        [[0; 5]; 4],
        [[0; 5]; 4],
        [[0; 5]; 4],
    ] {
        packets.push(hub.packet(Player::One));
        hub.advance(replies);
    }

    for model in [Model::default(), Model::Sgb] {
        let mut gb = GameBoy::new(model);
        let mut port = Port::attach(&mut gb);
        let hz = u64::from(model.clock_hz());
        let mut elapsed = 0;
        let mut origin = 0;
        for i in 0..300 {
            let packet = packets[i % packets.len()];
            assert!(port.begin(packet));
            arm(&mut gb, 0);
            let last_bit = origin + u64::from(packet.pulse_ns(7).unwrap());
            let due = (last_bit * hz).div_ceil(1_000_000_000);
            assert_eq!(port.advance(&mut gb, due - elapsed - 1), None);
            assert!(gb.inspect().serial().active);
            assert_eq!(port.advance(&mut gb, 1), None);
            assert!(!gb.inspect().serial().active);
            assert_eq!(gb.inspect().serial().data, packet.bytes()[0]);
            let boundary = (origin + u64::from(packet.earliest_boundary_ns())) * hz;
            // Finish a few dots late as a CPU instruction might.
            elapsed = boundary.div_ceil(1_000_000_000) + i as u64 % 12;
            assert_eq!(port.advance(&mut gb, elapsed - due), Some([0; 5]));
            assert!(port.needs_packet());
            let next = packets[(i + 1) % packets.len()].phase();
            origin += u64::from(packet.period_before(next));
        }
    }
}
