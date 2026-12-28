//! Play the assembled sample cartridge. All input goes through the Game Boy
//! joypad. Read RGBDS symbols so moving routines cannot silently retarget tests.
use super::*;
use vibe_emu_core::{gameboy::Button, printer::Printer};

struct Flight {
    gb: Box<GameBoy>,
    symbols: ui::debugger::RgbdsSymbols,
}

impl Flight {
    fn start(model: EmulationMode) -> Self {
        Self::start_with(model, &[])
    }

    fn start_with(model: EmulationMode, codes: &[vibe_emu_core::cheats::CheatCode]) -> Self {
        let mut s = Self {
            gb: cloudrise(model).0,
            symbols: ui::debugger::RgbdsSymbols::parse(include_str!(
                "../../../../examples/cloudrise/Cloudrise.sym"
            ))
            .unwrap(),
        };
        s.gb.set_cheats(codes);
        // The debugger fixtures start in free flight. B returns to the title.
        s.tap(Button::B);
        s.tap(Button::Start);
        s.tap(Button::Start);
        assert_eq!(s.read("wLeg"), 1);
        s
    }

    fn read(&self, name: &str) -> u8 {
        self.gb
            .inspect()
            .peek(self.symbols.lookup_name(name).unwrap().1)
    }

    fn play(&mut self, buttons: Buttons, count: usize) {
        self.gb.set_buttons(Player::One, buttons);
        for _ in 0..count {
            run_headless_frame(&mut self.gb).unwrap();
        }
    }

    fn tap(&mut self, button: Button) {
        self.play(Buttons::default().with(button, true), 1);
        self.play(Buttons::default(), 1);
    }

    fn steer(&self) -> Buttons {
        let boat = self.read("wBoat") as i16;
        let leg = self.read("wLeg") as i16;
        let ahead = if self.read("wSail") == 0 { 1 } else { -1 };
        let pickup = self.read("wPickup") as i16;
        let x = self.read("wX") as i16 + 12;
        let y = self.read("wY");
        let target = if pickup > 0 {
            pickup
        } else {
            (boat + (leg * 2 + 2) * ahead).clamp(20, 132)
        };
        let altitude = if pickup > 0 && self.read("wAltitude") < 40 {
            24
        } else {
            49
        };
        let drop = pickup == 0
            && (x - target).abs() < 4
            && y >= 44
            && self.read("wDelay") == 0
            && self.read("wMailY") == 0;
        Buttons::default()
            .with(Button::Right, x < target)
            .with(Button::Left, x > target)
            .with(Button::Down, y < altitude)
            .with(Button::Up, y > altitude)
            .with(Button::A, drop)
            .with(Button::B, drop || self.read("wMailY") > 0)
    }
}

// Keep the examples in the cheat help playable if Air Mail moves in ROM.
#[test]
fn cloudrise_cheat_examples() {
    for model in [
        EmulationMode::ForceDmg,
        EmulationMode::ForceCgb,
        EmulationMode::ForceSgb,
    ] {
        let mut game = Flight::start_with(model, &["99E-3BE-2AA".parse().unwrap()]);
        assert_eq!(game.read("wTime"), 0x99);
        game.gb.set_cheats(&["01596DD8".parse().unwrap()]);
        game.play(Buttons::default(), 65);
        assert_eq!(game.read("wTime"), 0x59);
        game.gb.set_cheats(&[]);
        game.play(Buttons::default(), 60);
        assert_eq!(game.read("wTime"), 0x58);
    }
}

#[test]
fn cloudrise_routes_and_printed_award() {
    let mut scores = Vec::new();
    for model in [
        EmulationMode::ForceDmg,
        EmulationMode::ForceCgb,
        EmulationMode::AutoPreferSgb,
    ] {
        let mut s = Flight::start(model);
        for leg in 1..=3 {
            assert_eq!(s.read("wLeg"), leg);
            assert_eq!(s.read("wLeft"), leg + 2);
            for _ in 0..1000 {
                if s.read("wLeft") == 0 {
                    break;
                }
                s.play(s.steer(), 1);
            }
            assert_eq!(
                s.read("wLeft"),
                0,
                "missed a boat on route {leg} ({model:?})"
            );
            s.play(Buttons::default(), 50);
            if leg < 3 {
                s.tap(Button::Start);
            }
        }
        let score = s.read("wScore");
        assert!(
            (0x34..0x45).contains(&score),
            "expected silver, got {score:02x}0"
        );
        scores.push(score);
        if model == EmulationMode::ForceCgb {
            let (tx, rx) = mpsc::channel();
            s.gb.replace_link(Box::new(Printer::new(move |sheet| tx.send(sheet).unwrap())));
            s.play(Buttons::default().with(Button::A, true), 750);
            let sheet = rx.try_recv().unwrap();
            assert_eq!(sheet.height(), 144);
            // The bottom two rows now carry the exact medal and score from
            // the result card. Check the printer pixels against the font.
            let font = s.symbols.lookup_name("TypeCase").unwrap().1;
            let panel = s.symbols.lookup_name("wPanel").unwrap().1;
            let view = s.gb.inspect();
            for (row, source) in [0, 40].into_iter().enumerate() {
                for x in 0..160 {
                    let tile = view.peek(panel + source + (x / 8) as u16);
                    for y in 0..8 {
                        let bits = view.peek(font + (tile - 60) as u16 * 16 + y * 2);
                        let shade = if bits & (0x80 >> (x % 8)) == 0 { 0 } else { 3 };
                        assert_eq!(
                            sheet.shades()[(128 + row * 8 + y as usize) * 160 + x],
                            shade
                        );
                    }
                }
            }
            assert!(
                rx.try_recv().is_err(),
                "holding A must not duplicate a print"
            );
        }
        s.tap(Button::Start);
        assert_eq!(s.read("wBest"), score);
        assert_eq!(s.read("wScore"), 0);
    }
    assert!(scores.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn cloudrise_pause_miss_and_retry() {
    let mut s = Flight::start(EmulationMode::ForceCgb);
    s.tap(Button::A);
    s.tap(Button::Start);
    let before = ["wSecond", "wMailY", "wBoat"].map(|k| s.read(k));
    s.play(Buttons::default().with(Button::Right, true), 90);
    assert_eq!(before, ["wSecond", "wMailY", "wBoat"].map(|k| s.read(k)));
    s.tap(Button::Start);
    s.play(Buttons::default(), 65);
    assert_eq!(s.read("wLeft"), 3);
    assert_ne!(s.read("wPickup"), 0);
    s.play(Buttons::default(), 1800);
    assert_eq!(s.read("wTime"), 0);
    s.tap(Button::A);
    assert_eq!(s.read("wTime"), 0x30);
    assert_eq!(s.read("wPickup"), 0);
}
