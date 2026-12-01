//! Headless desktop peer using the same BGB worker as the desktop UI.
//! --rom PATH writes a self-authored test cartridge; otherwise runs it over TCP.
use std::{
    env, fs, thread,
    time::{Duration, Instant},
};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};
use vibe_emu_link::{LinkCommand, driver::Driver};

fn probe(master: bool, fast: bool, double_speed: bool) -> Vec<u8> {
    let mut rom = vec![0; 32768];
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x50, 1]);
    rom[0x134..0x13f].copy_from_slice(if master {
        b"VIBE LINK M"
    } else {
        b"VIBE LINK S"
    });
    rom[0x143] = 0x80;
    let mut code = vec![0xf3]; // DI; the polling test also checks the serial IRQ flag.
    if double_speed {
        code.extend([0x3e, 1, 0xe0, 0x4d, 0x10, 0]);
    }
    code.extend([
        0x21,
        0,
        0xc0,
        0x06,
        16,
        0x0e,
        if master { 0x20 } else { 0xa0 },
    ]);
    // Wait for A so both cores can establish the cable before exchanging data.
    code.extend([0x3e, 0x10, 0xe0, 0, 0xf0, 0, 0xcb, 0x47, 0x20, 0xfa]);
    let again = code.len();
    code.extend([
        0x79,
        0xe0,
        1,
        0x3e,
        if master {
            if fast { 0x83 } else { 0x81 }
        } else {
            0x80
        },
        0xe0,
        2,
    ]);
    code.extend([0xf0, 2, 0xcb, 0x7f, 0x20, 0xfa, 0xf0, 1, 0x22, 0x0c, 0x05]);
    let offset = again as isize - (code.len() + 2) as isize;
    code.extend([0x20, offset as i8 as u8]);
    code.extend([0x3e, 0x42, 0xea, 0x20, 0xc0, 0x18, 0xfe]);
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);
    rom[0x14d] = rom[0x134..0x14d]
        .iter()
        .fold(0u8, |x, b| x.wrapping_sub(*b).wrapping_sub(1));
    rom
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let value = |flag| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let master = args.iter().any(|a| a == "--master");
    let rom = probe(
        master,
        args.iter().any(|a| a == "--fast"),
        args.iter().any(|a| a == "--double"),
    );
    if let Some(path) = value("--rom") {
        fs::write(path, rom).unwrap();
        return;
    }
    let port = value("--port").map_or(5000, |s| s.parse().unwrap());
    let mut gb = Box::new(GameBoy::new(Model::from_cgb_flag(true)));
    gb.load_cart(Cartridge::from_bytes(rom));
    let mut link = Driver::new();
    link.command(if let Some(host) = value("--connect") {
        LinkCommand::Connect {
            host: host.clone(),
            port,
        }
    } else {
        LinkCommand::Listen { port }
    });
    let start = Instant::now();
    while !link.connected() {
        link.poll(&mut gb);
        assert!(start.elapsed() < Duration::from_secs(90), "{}", link.status);
        thread::sleep(Duration::from_millis(10));
    }
    link.poll(&mut gb);
    println!(
        "Connected; {}",
        if master {
            "internal clock master"
        } else {
            "external clock slave"
        }
    );
    gb.mmu.input.update_state(0xef, &mut gb.mmu.if_reg);
    let start = Instant::now();
    while gb.mmu.wram[0][32] != 0x42 {
        for _ in 0..256 {
            link.run_for_dots(&mut gb, 256);
            gb.mmu.ppu.clear_frame_flag();
        }
        link.poll(&mut gb);
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "exchange timeout: {:?}",
            &gb.mmu.wram[0][..33]
        );
        thread::sleep(Duration::from_millis(1));
    }
    let expected: Vec<u8> = (0..16)
        .map(|i| i + if master { 0xa0 } else { 0x20 })
        .collect();
    assert_eq!(&gb.mmu.wram[0][..16], &expected);
    assert_ne!(gb.mmu.if_reg & 8, 0);
    println!(
        "PASS: received {:02x?}; serial IRQ set; double_speed={}",
        expected, gb.cpu.double_speed
    );
    // Let the physical peer finish its external clock before closing the cable.
    thread::sleep(Duration::from_secs(3));
}
