//! Maciek Muszkowski's MIT-licensed gbprinter. The upstream issue documents
//! a successful print on real hardware. Only the ROM is downloaded, on demand.
//! https://github.com/mmuszkow/gbprinter/issues/1

use std::sync::mpsc;

use crate::common;
use sha2::{Digest, Sha256};
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    gameboy::{Button, Buttons, Player, RunStop},
    printer::{Printer, Sheet},
};

fn run(gb: &mut GameBoy, frames: u64, input: Option<Button>) {
    let keys = input.map_or_else(Buttons::default, |b| Buttons::default().with(b, true));
    gb.set_buttons(Player::One, keys);
    let mut left = 70_224 * frames;
    while left > 0 {
        let result = gb.run_for_dots(left);
        assert!(matches!(
            result.stop,
            RunStop::Frame | RunStop::Serial | RunStop::Budget
        ));
        assert_ne!(result.dots, 0);
        left = left.saturating_sub(result.dots);
    }
}

fn press(gb: &mut GameBoy, key: Button) {
    run(gb, 2, Some(key));
    run(gb, 2, None);
}

// The PAT chart has a black frame, six alternating checkerboard bands
// on the left and a four-step wedge on the right. This is a spatial
// description of the published pattern, independent of tile encoding.
// https://github.com/mmuszkow/gbprinter/blob/8309ce701628d679bdaf53734171c8cb942a53c7/screenshots/test_pattern.png
fn chart(x: usize, y: usize) -> u8 {
    if !(8..104).contains(&y) || !(16..144).contains(&x) {
        return 3;
    }
    if x >= 80 {
        return 3 - ((x - 80) / 16) as u8;
    }
    let band = (y - 8) / 16;
    if (x / 8 + y / 8) % 2 == 1 || (band < 3 && (x + y).is_multiple_of(2)) {
        0
    } else {
        (band % 3 + 1) as u8
    }
}

#[test]
fn gbprinter_test_pattern() {
    let path = common::rom_path("gbprinter/print-8309ce7.gb");
    if !path.is_file() {
        common::download_file(
            "https://raw.githubusercontent.com/mmuszkow/gbprinter/8309ce701628d679bdaf53734171c8cb942a53c7/print.gb",
            &path,
        );
    }
    let rom = std::fs::read(path).unwrap();
    assert_eq!(
        common::hex_digest(&Sha256::digest(&rom)),
        "e847cb137602b82522b979e64bb25ae88444d7f0068aea8cf080a37fac6a01b6"
    );
    let mut game = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    let (tx, rx) = mpsc::channel();
    game.replace_link(Box::new(Printer::new(move |sheet| tx.send(sheet).unwrap())));
    run(&mut game, 60, None);

    // Enter PAT with the on-screen keyboard and start the real print routine.
    for (key, repeats) in [
        (Button::Down, 1),
        (Button::Right, 9),
        (Button::A, 1),
        (Button::Down, 1),
        (Button::Left, 9),
        (Button::A, 1),
        (Button::Up, 1),
        (Button::Right, 4),
        (Button::A, 1),
        (Button::Start, 1),
    ] {
        for _ in 0..repeats {
            press(&mut game, key);
        }
    }
    for _ in 0..15 {
        run(&mut game, 60, None);
        if let Ok(sheet) = rx.try_recv() {
            assert_eq!(sheet.margins(), (1, 3));
            assert_eq!(sheet.density(), 64);
            assert_eq!(sheet.height(), 112);
            for (i, &ink) in sheet.shades().iter().enumerate() {
                let (x, y) = (i % Sheet::WIDTH, i / Sheet::WIDTH);
                assert_eq!(ink, chart(x, y), "test chart at ({x}, {y})");
            }
            // The ROM clears its input and progress indicator on success.
            run(&mut game, 20, None);
            assert_eq!(game.inspect().peek(0x9800), b' ');
            assert_eq!(game.inspect().peek(0x99c0), b' ');
            assert!(rx.try_recv().is_err());
            return;
        }
    }
    panic!(
        "no print, first character {:#04x}, status {:#04x} {:#04x}",
        game.inspect().peek(0x9800),
        game.inspect().peek(0x99c0),
        game.inspect().peek(0x99c1)
    );
}
