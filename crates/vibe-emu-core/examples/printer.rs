use std::sync::mpsc;

use vibe_emu_core::{
    GameBoy, Model,
    printer::{Printer, Sheet},
    serial::{LinkPort, NullLinkPort},
};

fn main() {
    let (tx, rx) = mpsc::channel();
    let mut printer = Printer::new(move |sheet| {
        // Keep image encoding and disk access off the emulation thread.
        let _ = tx.send(sheet);
    });

    // A status request ends with two dummy writes for the printer's reply.
    let query = [0x88, 0x33, 15, 0, 0, 0, 15, 0, 0, 0];
    let reply = query.map(|byte| printer.transfer(byte));
    assert_eq!(&reply[8..], &[0x81, 0]);

    let mut game = GameBoy::new(Model::default());
    game.replace_link(Box::new(printer));
    // In a player, run the game and drain finished copies after each frame.
    for sheet in rx.try_iter() {
        assert_eq!(sheet.shades().len(), Sheet::WIDTH * sheet.height());
    }
    game.replace_link(Box::new(NullLinkPort::default()));
}
