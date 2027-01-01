//! Separate startup check. This example only runs the project's own
//! Cloudrise demo. Never substitute these images in hardware ROM tests.

use vibe_emu_core::{
    Cartridge, GameBoy,
    debug::Region,
    gameboy::{BankMatch, Breakpoint, Button, Buttons, FrameSource, Player, RunStop},
    hardware::{
        CgbRevision as C, DmgRevision as D,
        Model::{self, *},
    },
};
use vibe_emu_frontend::firmware::{BootFallback, built_in};

const CLOUDRISE: &[u8] = include_bytes!("../../../examples/cloudrise/Cloudrise.gb");
const FRAME: u64 = 70_224;

fn machine(model: Model, cart: &[u8], fallback: BootFallback) -> Box<GameBoy> {
    let boot = fallback.resolve(model, None).unwrap();
    Box::new(
        GameBoy::with_cartridge(
            model,
            Cartridge::try_from_bytes(cart.to_vec()).unwrap(),
            boot,
        )
        .unwrap(),
    )
}

fn handoff(gb: &mut GameBoy) {
    let entry = Breakpoint {
        address: 0x100,
        bank: BankMatch::Rom(0),
    };
    let mut remaining = 120 * FRAME;
    let mut seen_mark = false;
    loop {
        let result = gb.run_until(remaining, &[entry]);
        remaining -= result.dots;
        match result.stop {
            RunStop::Breakpoint(_) => break,
            RunStop::Frame => {
                let image = gb.inspect().lcd_pixels();
                // Count actual LCD pixels, independent of the host's SGB border.
                seen_mark |= image.iter().filter(|&&p| p != image[0]).count() >= 64;
            }
            other => panic!("{:?} failed to start: {other:?}", gb.model()),
        }
        assert!(remaining > 0, "firmware timeout for {:?}", gb.model());
    }
    assert!(seen_mark, "missing startup mark on {:?}", gb.model());
    assert_eq!(gb.inspect().cpu().pc, 0x100);
    assert_eq!(gb.inspect().peek(0), CLOUDRISE[0]);
}

fn check_entry(model: Model, cart: &[u8]) {
    let mut gb = machine(model, cart, BootFallback::BuiltIn);
    handoff(&mut gb);
    let skipped = machine(model, cart, BootFallback::Skip);
    let actual = gb.inspect();
    let expected = skipped.inspect();
    let mut cpu = actual.cpu();
    // Different animation lengths are intentional.
    cpu.dots = expected.cpu().dots;
    assert_eq!(cpu, expected.cpu(), "{model:?} CPU");
    for address in [
        0xff00, 0xff0f, 0xff11, 0xff12, 0xff24, 0xff25, 0xff26, 0xff40, 0xff42, 0xff47, 0xffff,
    ] {
        assert_eq!(
            actual.peek(address),
            expected.peek(address),
            "{model:?} IO {address:04x}"
        );
    }
    let (ly, dot) = actual.lcd_position().unwrap();
    let (line, phase) = expected.lcd_position().unwrap();
    assert_eq!(ly, line);
    // The reference SGB sender takes a different branch on each set
    // header bit. Our constant-time pulses can move the handoff inside
    // the last scanline by up to one polling iteration.
    let tolerance = if model.is_sgb() { 32 } else { 0 };
    assert!(
        dot.abs_diff(phase) <= tolerance,
        "{model:?} LCD {dot} vs {phase}"
    );
    assert!(
        actual.timer().div.abs_diff(expected.timer().div) <= tolerance,
        "{model:?} divider"
    );
    for bank in 0..=u8::from(model.is_cgb()) {
        let region = Region::VideoRam(bank);
        let actual = actual.region(region).unwrap();
        let expected = expected.region(region).unwrap();
        let first = actual.iter().zip(expected).position(|(a, b)| a != b);
        assert!(
            first.is_none(),
            "{model:?} VRAM bank {bank} differs at {first:x?}"
        );
    }
    if model.is_sgb() {
        let packet =
            |system: &GameBoy| system.inspect().region(Region::WorkRam(0)).unwrap()[..96].to_vec();
        assert_eq!(packet(&gb), packet(&skipped), "{model:?} SGB packets");
    }
    if model.is_cgb() {
        assert_eq!(actual.video().native_color, expected.video().native_color);
        for (object, index) in [(false, 0), (true, 0), (true, 1)] {
            assert_eq!(
                actual.color_palette(object, index),
                expected.color_palette(object, index),
                "{model:?} palette"
            );
        }
    }
}

fn check_controls(mono: &[u8]) {
    // Shade 2 distinguishes all twelve backgrounds. Values are the colors
    // observed at cartridge entry with a verified CGB boot ROM and Cloudrise.
    for (direction, shades) in [
        (Button::Right, [0xff4200, 0x0063c6, 0xffde00]),
        (Button::Left, [0x0000ff, 0x52528c, 0x525252]),
        (Button::Up, [0x843100, 0x943939, 0x846b29]),
        (Button::Down, [0x9494ff, 0xff0000, 0x7b4a00]),
    ] {
        for (modifier, shade) in [None, Some(Button::A), Some(Button::B)]
            .into_iter()
            .zip(shades)
        {
            let mut gb = machine(Cgb(C::RevE), mono, BootFallback::BuiltIn);
            let mut pad = Buttons::default().with(direction, true);
            if let Some(button) = modifier {
                pad = pad.with(button, true);
            }
            gb.set_buttons(Player::One, pad);
            for _ in 0..30 {
                assert!(matches!(gb.run_until_frame(2 * FRAME).stop, RunStop::Frame));
            }
            // Let go during the animation. The last valid selection must stick.
            gb.set_buttons(Player::One, Buttons::default());
            handoff(&mut gb);
            assert_eq!(
                gb.inspect().color_palette(false, 0).unwrap()[2],
                shade,
                "{direction:?} + {modifier:?}"
            );
        }
    }
    println!("All twelve CGB palette choices OK");
}

fn play(model: Model, rom: &[u8], donor: bool) {
    let mut gb = machine(model, rom, BootFallback::BuiltIn);
    if donor {
        assert!(gb.borrow_sgb_border(Some(built_in(Sgb)), 600));
    }
    handoff(&mut gb);
    let frame =
        |gb: &mut GameBoy| assert!(matches!(gb.run_until_frame(2 * FRAME).stop, RunStop::Frame));
    for _ in 0..180 {
        frame(&mut gb);
    }
    let expected = if model.is_sgb() || donor {
        (256, 224)
    } else {
        (160, 144)
    };
    assert_eq!(gb.frame(FrameSource::Display).dimensions(), expected);
    // Cloudrise stores the balloon's X position at wX.
    let before = gb.inspect().peek(0xc0a3);
    gb.set_buttons(Player::One, Buttons::default().with(Button::Right, true));
    for _ in 0..5 {
        frame(&mut gb);
    }
    assert!(
        gb.inspect().peek(0xc0a3) > before,
        "steering failed on {model:?}"
    );
}

fn check() {
    let mut mono = CLOUDRISE.to_vec();
    mono[0x143] = 0;
    mono[0x14d] = mono[0x14d].wrapping_add(0x80);
    for model in [
        Dmg(D::Rev0),
        Dmg(D::RevA),
        Dmg(D::RevB),
        Dmg(D::RevC),
        Mgb,
        Sgb,
        Sgb2,
        Cgb(C::Rev0),
        Cgb(C::RevA),
        Cgb(C::RevB),
        Cgb(C::RevC),
        Cgb(C::RevD),
        Cgb(C::RevE),
        Agb0,
        Agb,
    ] {
        check_entry(model, CLOUDRISE);
        if model.is_cgb() {
            check_entry(model, &mono);
        }
        println!("Startup OK for {model:?}");
    }
    check_controls(&mono);
    for model in [Dmg(D::RevC), Mgb, Sgb, Sgb2, Cgb(C::RevE), Agb] {
        play(model, CLOUDRISE, false);
    }
    play(Cgb(C::RevE), CLOUDRISE, true);
    play(Cgb(C::RevE), &mono, true);
    println!("Cloudrise steering and initial SGB border OK");
}

fn main() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(check)
        .unwrap()
        .join()
        .unwrap();
}
