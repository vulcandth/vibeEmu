use super::*;

fn send(sgb: &mut Sgb, command: &[u8]) {
    for packet in command.as_chunks::<16>().0 {
        sgb.write_joyp(0);
        sgb.write_joyp(0x30);
        for byte in packet {
            for bit in 0..8 {
                sgb.write_joyp(if byte & (1 << bit) == 0 { 0x20 } else { 0x10 });
                sgb.write_joyp(0x30);
            }
        }
        sgb.write_joyp(0x20);
        sgb.write_joyp(0x30);
    }
}

fn command(sgb: &mut Sgb, id: u8, parameters: &[u8]) {
    let len = (parameters.len() + 1).div_ceil(16) * 16;
    let mut bytes = vec![0; len];
    bytes[0] = id << 3 | (len / 16) as u8;
    bytes[1..parameters.len() + 1].copy_from_slice(parameters);
    send(sgb, &bytes);
}

// Encode a transfer as the actual 20-column LCD tile stream, rather than
// copying data directly to host RAM. This catches row/tile ordering errors.
fn transfer(sgb: &mut Sgb, id: u8, parameter: u8, data: &[u8; 4096]) {
    command(sgb, id, &[parameter]);
    for tile in 0..256 {
        for y in 0..8 {
            for x in 0..8 {
                let bit = 7 - x;
                sgb.screen[(tile / 20 * 8 + y) * 160 + tile % 20 * 8 + x] =
                    (data[tile * 16 + y * 2] >> bit & 1)
                        | (data[tile * 16 + y * 2 + 1] >> bit & 1) << 1;
            }
        }
    }
    for _ in 0..3 {
        sgb.finish_frame(true);
    }
}

#[test]
fn palette_pairs_share_color_zero() {
    for (id, a, b) in [(0, 0, 1), (1, 2, 3), (2, 0, 3), (3, 1, 2)] {
        let mut sgb = Sgb::default();
        command(&mut sgb, id, &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0]);
        assert_eq!(sgb.palettes[a], [1, 2, 3, 4]);
        assert_eq!(sgb.palettes[b], [1, 5, 6, 7]);
        assert!(sgb.palettes.iter().all(|p| p[0] == 1));
    }
}

#[test]
fn restoring_a_legacy_packet_requires_a_new_data_strobe() {
    // The old receiver had already clocked the low pulse, or was waiting
    // with both lines high. Releasing either snapshot must preserve bit 1.
    for (joyp, pulse) in [(0x10, false), (0x30, true)] {
        let mut sgb = Sgb {
            bit: 1,
            joyp,
            data_pending: pulse,
            receiving: true,
            ..Sgb::default()
        };
        sgb.write_joyp(0x30);
        assert_eq!(sgb.bit, 1);
        sgb.write_joyp(0x10);
        sgb.write_joyp(0x30);
        assert_eq!(sgb.bit, 2);
        assert_eq!(sgb.command[0], 2);
    }
}

#[test]
fn a_full_restored_receiver_ignores_a_stray_bit() {
    let mut sgb = Sgb {
        receiving: true,
        ..Sgb::default()
    };
    sgb.bit = sgb.command.len() * 8;
    assert!(sgb.validate_state());
    sgb.write_joyp(0x10);
    sgb.write_joyp(0x30);
    assert_eq!(sgb.bit, sgb.command.len() * 8);
    assert!(sgb.command.iter().all(|&byte| byte == 0));
}

#[test]
fn multi_packet_attributes_and_interrupted_packet_recovery() {
    let mut sgb = Sgb::default();
    let mut bytes = [0; 32];
    bytes[0] = 7 << 3 | 2;
    bytes[3] = 80;
    bytes[6..].fill(0x1b);
    send(&mut sgb, &bytes[..16]);
    assert_eq!(sgb.attributes, [0; 360]); // no partial command execution
    send(&mut sgb, &bytes[16..]);
    assert_eq!(&sgb.attributes[..8], &[0, 1, 2, 3, 0, 1, 2, 3]);
    assert_eq!(sgb.attributes[79], 3);
    assert_eq!(sgb.attributes[80], 0);

    // Restart midway through the second packet. The first packet is retained.
    bytes[6..].fill(0xe4);
    send(&mut sgb, &bytes[..16]);
    sgb.write_joyp(0);
    sgb.write_joyp(0x30);
    sgb.write_joyp(0x10);
    sgb.write_joyp(0x30);
    send(&mut sgb, &bytes[16..]);
    assert_eq!(&sgb.attributes[..8], &[3, 2, 1, 0, 3, 2, 1, 0]);
    assert_eq!(sgb.attributes[79], 0);
    command(&mut sgb, 0x17, &[2]);
    assert_eq!(sgb.mask, 2);
    assert_eq!(sgb.unsupported_commands(), 0);
}

#[test]
fn boot_packets_zero_length_and_disabled_commands_do_not_execute() {
    let mut sgb = Sgb::default();
    for header in [0xf1, 0xf3, 0xf5, 0xf7, 0xf9, 0xfb, 0x88] {
        let mut packet = [0; 16];
        packet[0] = header;
        packet[1] = 3;
        send(&mut sgb, &packet);
    }
    assert_eq!(sgb.player_count(), 1);
    assert_eq!(sgb.unsupported_commands(), 0);
    command(&mut sgb, 0x11, &[3]);
    assert_eq!(sgb.player_count(), 4);
    command(&mut sgb, 0x0e, &[4]);
    command(&mut sgb, 0x11, &[0]);
    assert_eq!(sgb.player_count(), 4);
}

#[test]
fn ignored_commands_leave_the_host_enabled_and_unknown_ids_are_reported() {
    let mut sgb = Sgb::default();
    for id in [0x0c, 0x0e, 0x0f, 0x19] {
        command(&mut sgb, id, &[0]);
    }
    assert_eq!(sgb.unsupported_commands(), 0);
    command(&mut sgb, 0x08, &[]);
    command(&mut sgb, 0x09, &[]);
    assert_eq!(sgb.unsupported_commands(), 0x300);
    command(&mut sgb, 0x11, &[1]);
    assert_eq!(sgb.player_count(), 2);
}

#[test]
fn block_edges_follow_the_only_selected_region_and_leave_the_other_untouched() {
    let mut sgb = Sgb::default();
    // ATTR_BLK with no explicit edge palette uses the inside or outside color.
    for (control, inside, edge, outside) in [(1, 1, 1, 0), (4, 0, 3, 3)] {
        sgb.attributes.fill(0);
        command(&mut sgb, 4, &[1, control, 0b11_10_01, 2, 3, 5, 6]);
        assert_eq!(sgb.attributes[4 * 20 + 3], inside);
        assert_eq!(sgb.attributes[3 * 20 + 2], edge);
        assert_eq!(sgb.attributes[0], outside);
    }
}

#[test]
fn character_attributes_stop_at_the_last_visible_cell_in_both_orders() {
    for direction in [0, 1] {
        let mut sgb = Sgb::default();
        command(&mut sgb, 7, &[19, 17, 4, 0, direction, 0b11_10_01_00]);
        assert_eq!(sgb.attributes[359], 3);
        assert_eq!(&sgb.attributes[..359], &[0; 359]);
    }
}

#[test]
fn block_line_division_and_vertical_character_attributes() {
    let mut sgb = Sgb::default();
    command(&mut sgb, 4, &[1, 7, 0b11_10_01, 2, 3, 5, 6]);
    assert_eq!(sgb.attributes[0], 3);
    assert_eq!(sgb.attributes[3 * 20 + 2], 2);
    assert_eq!(sgb.attributes[4 * 20 + 3], 1);
    command(
        &mut sgb,
        5,
        &[4, 0x80 | (1 << 5) | 10, (2 << 5) | 12, 0xff, 0x7f],
    );
    assert_eq!(sgb.attributes[10 * 20], 1);
    assert_eq!(sgb.attributes[10 * 20 + 12], 2);
    command(&mut sgb, 6, &[0x40 | 0b11_10_01, 9]);
    assert_eq!(sgb.attributes[8 * 20], 2);
    assert_eq!(sgb.attributes[9 * 20], 3);
    assert_eq!(sgb.attributes[10 * 20], 1);
    command(&mut sgb, 7, &[0, 17, 3, 0, 1, 0b00_01_10_00]);
    assert_eq!(sgb.attributes[17 * 20], 0);
    assert_eq!(sgb.attributes[1], 1);
    assert_eq!(sgb.attributes[21], 2);
}

#[test]
fn palette_and_attribute_file_transfers() {
    let mut sgb = Sgb::default();
    let mut data = [0; 4096];
    for n in 0..2048 {
        data[n * 2..n * 2 + 2].copy_from_slice(&(n as u16).to_le_bytes());
    }
    transfer(&mut sgb, 0x0b, 0, &data);
    command(&mut sgb, 0x0a, &[0, 0, 1, 0, 0, 1, 0xff, 1, 0]);
    assert_eq!(
        sgb.palettes,
        [
            [0, 1, 2, 3],
            [0, 5, 6, 7],
            [0, 1025, 1026, 1027],
            [0, 2045, 2046, 2047]
        ]
    );
    data.fill(0);
    data[44 * 90..45 * 90].fill(0x1b);
    transfer(&mut sgb, 0x15, 0, &data);
    command(&mut sgb, 0x17, &[1]);
    command(&mut sgb, 0x16, &[44 | 0x40]);
    assert_eq!(sgb.mask, 0);
    assert_eq!(&sgb.attributes[356..], &[0, 1, 2, 3]);
    command(&mut sgb, 0x16, &[63]);
    assert_eq!(&sgb.attributes[356..], &[0, 1, 2, 3]);

    // PAL_SET can load an attribute file and cancel masking in one packet.
    command(&mut sgb, 0x17, &[2]);
    command(&mut sgb, 0x0a, &[0, 0, 0, 0, 0, 0, 0, 0, 0xc0]);
    assert_eq!(sgb.mask, 0);
    assert_eq!(sgb.attributes, [0; 360]);
}

#[test]
fn masks_lcd_off_and_transfer_delay() {
    let mut sgb = Sgb::default();
    sgb.screen.fill(1);
    sgb.finish_frame(true);
    let color = sgb.output[40 * WIDTH + 48];
    command(&mut sgb, 0x17, &[1]);
    sgb.screen.fill(3);
    sgb.finish_frame(true);
    assert_eq!(sgb.output[40 * WIDTH + 48], color);
    command(&mut sgb, 0x17, &[0]);
    sgb.finish_frame(false);
    assert_eq!(sgb.output[40 * WIDTH + 48], color);
    sgb.finish_frame(true);
    assert_eq!(sgb.output[40 * WIDTH + 48], rgb(sgb.palettes[0][3]));
    for (mask, expected) in [(2, 0), (3, rgb(sgb.palettes[0][0]))] {
        command(&mut sgb, 0x17, &[mask]);
        sgb.finish_frame(true);
        assert_eq!(sgb.output[40 * WIDTH + 48], expected);
    }
    command(&mut sgb, 0x0b, &[]);
    sgb.finish_frame(true);
    sgb.finish_frame(false); // stopped LCD cannot supply a transfer frame
    sgb.finish_frame(true);
    assert_eq!(sgb.palette_ram[0], 0);
    sgb.finish_frame(true);
    assert_eq!(sgb.palette_ram[0], 255);
}

#[test]
fn border_planes_banks_flips_and_window_overlay() {
    let mut sgb = Sgb::default();
    let mut tiles = [0; 4096];
    tiles[0] = 0x80; // top left: color 1
    tiles[17] = 0x80; // top left: color 9
    transfer(&mut sgb, 0x13, 1, &tiles);
    let mut map = [0; 4096];
    for (n, entry) in [(0, 0x1080u16), (1, 0xd080), (5 * 32 + 6, 0x1080)] {
        map[n * 2..n * 2 + 2].copy_from_slice(&entry.to_le_bytes());
    }
    map[2048 + 9 * 2] = 0x1f; // red
    transfer(&mut sgb, 0x14, 0, &map);
    for _ in 0..105 {
        sgb.finish_frame(false);
    }
    assert_eq!(sgb.output[0], 0xff0000);
    assert_eq!(sgb.output[7 * WIDTH + 15], 0xff0000);
    assert_eq!(sgb.output[40 * WIDTH + 48], 0xff0000); // priority bit is zero
    assert_ne!(sgb.output[40 * WIDTH + 49], 0xff0000); // transparent color zero
}
