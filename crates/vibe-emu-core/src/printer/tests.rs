use super::*;
use std::sync::mpsc::{self, Receiver};

fn setup() -> (Printer, Receiver<Sheet>) {
    let (tx, rx) = mpsc::channel();
    (Printer::new(move |s| tx.send(s).unwrap()), rx)
}

fn send(p: &mut Printer, command: u8, flags: u8, data: &[u8], invalid: bool) -> u8 {
    let [lo, hi] = u16::try_from(data.len()).unwrap().to_le_bytes();
    let mut sum = u16::from(invalid);
    assert_eq!(p.transfer(0x88), 0);
    assert_eq!(p.transfer(0x33), 0);
    for b in [command, flags, lo, hi]
        .into_iter()
        .chain(data.iter().copied())
    {
        sum = sum.wrapping_add(u16::from(b));
        assert_eq!(p.transfer(b), 0);
    }
    for b in sum.to_le_bytes() {
        assert_eq!(p.transfer(b), 0);
    }
    assert_eq!(p.transfer(0), 0x81);
    p.transfer(0)
}

fn packet(p: &mut Printer, command: u8, data: &[u8]) -> u8 {
    send(p, command, 0, data, false)
}

fn status(p: &mut Printer) -> u8 {
    packet(p, 15, &[])
}

fn data(p: &mut Printer) -> u8 {
    packet(p, 4, &[0x55; STRIP])
}

fn print(p: &mut Printer, copies: u8) -> u8 {
    packet(p, 2, &[copies, 0x13, 0xe4, 0x40])
}

#[test]
fn real_camera_and_crystal_status_sequences() {
    // Control bytes only, omitting image payloads and duplicate polls.
    // Raphaël Boichot, Brian Khuu, GameboyPrinterSniffer/RealCapture,
    // Game Boy Camera.txt and Pokémon Crystal.txt.
    let (mut p, rx) = setup();
    assert_eq!(packet(&mut p, 1, &[]), 0);
    assert_eq!(data(&mut p), 0);
    assert_eq!(status(&mut p), 0);
    for i in 0..4 {
        assert_eq!(data(&mut p), 0);
        assert_eq!(data(&mut p), 8);
        if i != 3 {
            assert_eq!(status(&mut p), 0);
        }
    }
    assert_eq!(packet(&mut p, 4, &[]), 8);
    assert_eq!(packet(&mut p, 2, &[1, 0x13, 0xe4, 127]), 8);
    assert_eq!(status(&mut p), 6);
    assert!(rx.try_recv().is_err());
    for _ in 0..150 {
        p.advance_time(70_224, 4_194_304);
        if status(&mut p) == 4 {
            break;
        }
    }
    assert_eq!(status(&mut p), 4);
    let sheet = rx.try_recv().unwrap();
    assert_eq!((sheet.height(), sheet.density()), (144, 127));
    for (strips, feed) in [(7, 0x10), (4, 3)] {
        assert_eq!(packet(&mut p, 1, &[]), 0);
        for _ in 0..strips {
            assert_eq!(data(&mut p), 0);
            assert_eq!(status(&mut p), 0);
        }
        assert_eq!(packet(&mut p, 4, &[]), 0);
        assert_eq!(status(&mut p), 4);
        assert_eq!(packet(&mut p, 2, &[1, feed, 0xe4, 64]), 4);
        assert_eq!(status(&mut p), 6);
        for _ in 0..20 {
            p.advance_time(100, 1_000);
            if status(&mut p) == 4 {
                break;
            }
        }
        let sheet = rx.try_recv().unwrap();
        assert_eq!(sheet.height(), strips * 16);
        assert_eq!(sheet.margins(), (feed >> 4, feed & 15));
    }
}

#[test]
fn raw_fragments_compression_and_palette_preserve_rows() {
    let (mut p, rx) = setup();
    let mut tile = [0; STRIP];
    tile[0] = 0x50;
    tile[1] = 0x30;
    tile[16] = 0xff;
    tile[STRIP - 2] = 1;
    for part in tile.chunks(75) {
        packet(&mut p, 4, part);
    }
    // Max literal, max repeat, shortest repeat, shortest literal.
    let mut packed = vec![127];
    packed.extend_from_slice(&tile[..128]);
    packed.extend_from_slice(&[255, 0xff, 255, 0xff, 255, 0xff, 248, 0xff, 128, 1, 0, 0]);
    assert_eq!(send(&mut p, 4, 0x81, &packed, false), 8);
    packet(&mut p, 4, &[]);
    packet(&mut p, 2, &[1, 0, 0x1b, 128]);
    p.advance_time(500, 1000);
    let s = rx.try_recv().unwrap();
    assert_eq!((s.height(), s.margins(), s.density()), (32, (0, 0), 64));
    assert_eq!(&s.shades()[..4], &[3, 2, 1, 0]);
    assert_eq!(&s.shades()[8..16], &[2; 8]);
    assert_eq!(&s.shades()[16 * 160..16 * 160 + 4], &[3, 2, 1, 0]);
    assert_eq!(s.shades()[16 * 160 - 1], 2);
    assert_eq!(s.shades()[24 * 160], 0);
    assert_eq!(s.shades()[32 * 160 - 1], 2);
}

#[test]
fn invalid_packets_never_pollute_the_image_or_desynchronize_the_link() {
    let (mut p, rx) = setup();
    assert_eq!(p.try_external_transfer(0x88), None);
    assert!(!p.requires_instruction_polling());
    assert_eq!(p.save_state_stub(), None);
    for b in [1, 0x88, 2, 0x88] {
        p.transfer(b);
    }
    assert_eq!(status(&mut p), 0);
    assert_eq!(send(&mut p, 4, 0, &[0xff; STRIP], true), SUM_ERROR);
    assert_eq!(status(&mut p), 0);
    assert_eq!(packet(&mut p, 0xf0, &[9]), 0);
    assert_eq!(data(&mut p), 0);
    assert_eq!(send(&mut p, 4, 0, &[], true), 9);
    assert!(!p.ready);
    let tiles = p.tiles.clone();
    for (flags, bytes) in [
        (0, vec![0; STRIP + 1]),
        (0, vec![0xff; 65535]),
        (2, vec![9]),
        (1, vec![255]),
        (1, vec![127, 1]),
        (1, vec![255, 1]),
        (1, [255, 1].repeat(5)),
    ] {
        assert_ne!(send(&mut p, 4, flags, &bytes, false) & PACKET_ERROR, 0);
        assert_eq!(p.tiles, tiles);
        assert!(p.packet.data.len() <= STRIP + 1);
    }
    assert_ne!(print(&mut p, 1) & PACKET_ERROR, 0);
    assert_eq!(packet(&mut p, 1, &[]), 0);
    assert_eq!(packet(&mut p, 1, &[0]), 16);
    assert_eq!(packet(&mut p, 1, &[]), 0);
    for _ in 0..9 {
        data(&mut p);
    }
    assert_ne!(data(&mut p) & PACKET_ERROR, 0);
    assert_eq!(p.tiles.len(), MAX_DATA);
    packet(&mut p, 1, &[]);
    packet(&mut p, 4, &[]);
    assert_eq!(packet(&mut p, 4, &[]), 16);
    assert_eq!(data(&mut p), 16);
    assert_eq!(packet(&mut p, 1, &[]), 0);
    assert!(rx.try_recv().is_err());
}

#[test]
fn motor_waits_for_emulated_time_honors_break_and_never_prints_feeds() {
    let (mut p, rx) = setup();
    data(&mut p);
    packet(&mut p, 4, &[]);
    packet(&mut p, 2, &[3, 0, 0xe4, 0]);
    for _ in 0..179 {
        p.advance_time(1, 1000);
        assert_eq!(status(&mut p), 6);
    }
    assert_eq!(packet(&mut p, 1, &[]), 6);
    assert_eq!(data(&mut p), 6);
    assert!(rx.try_recv().is_err());
    p.advance_time(182, 1000);
    assert_eq!(rx.try_iter().count(), 2);
    assert_eq!(packet(&mut p, 8, &[]), 6);
    p.advance_time(179, 1000);
    assert!(rx.try_recv().is_err());
    assert!(p.job.is_none());
    for has_data in [false, true] {
        packet(&mut p, 1, &[]);
        if has_data {
            data(&mut p);
        }
        packet(&mut p, 4, &[]);
        print(&mut p, if has_data { 0 } else { 1 });
        assert_eq!(status(&mut p), 6);
        p.advance_time(1_000, 1_000);
        assert!(p.job.is_none());
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn idle_and_stopped_clocks_do_not_age_paper_or_move_the_motor() {
    let (mut p, rx) = setup();
    p.advance_time(u32::MAX, 4_194_304);
    assert_eq!(status(&mut p), 0);
    assert_eq!(data(&mut p), 0);
    p.advance_time(0, 1_000);
    p.advance_time(1_000, 0);
    assert_eq!(packet(&mut p, 4, &[]), UNPROCESSED);
    assert_eq!(packet(&mut p, 2, &[1, 0, 0xe4, 64]), UNPROCESSED);
    p.advance_time(179, 1_000);
    p.advance_time(1_000, 0);
    p.advance_time(0, 1_000);
    assert_eq!(status(&mut p), FULL | BUSY);
    assert!(rx.try_recv().is_err());
    p.advance_time(1, 1_000);
    assert_eq!(status(&mut p), FULL);
    assert_eq!(rx.try_recv().unwrap().height(), 16);
}

#[test]
fn delays_drop_incomplete_packets_then_reset_idle_image_buffers() {
    let (mut p, rx) = setup();
    data(&mut p);
    for b in [0x88, 0x33, 4, 0, 12, 0, 0, 0] {
        p.transfer(b);
    }
    p.advance_time(7, 1_000);
    assert_eq!(status(&mut p), 0);
    assert_eq!(p.tiles.len(), STRIP);
    p.advance_time(118_000, 1_000_000);
    assert_eq!(p.tiles.len(), STRIP);
    p.advance_time(1, 1_000_000);
    assert!(p.tiles.is_empty());
    packet(&mut p, 1, &[]);
    packet(&mut p, 4, &[255, 255]);
    packet(&mut p, 4, &[]);
    print(&mut p, 1);
    p.advance_time(2_000, 1_000);
    let s = rx.try_recv().unwrap();
    assert_eq!(&s.shades()[..8], &[3; 8]);
    assert!(s.shades()[8..].iter().all(|&x| x == 0));
}
