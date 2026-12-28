use super::*;
use crate::{Cartridge, Model, debug::Region, hardware::CgbRevision, save_state::rom_identity};

fn game() -> GameBoy {
    let mut rom = vec![0; 0x10000];
    // LD A,$11 / LD [$C000],A / JR -2
    rom[0x100..0x107].copy_from_slice(&[0x3e, 0x11, 0xea, 0, 0xc0, 0x18, 0xfe]);
    rom[0x143] = 0x80;
    rom[0x147] = 0x1b; // MBC5 + RAM + battery
    rom[0x148] = 1;
    rom[0x149] = 3;
    rom[0x4000] = 0x11;
    rom[0x8000] = 0x22;
    GameBoy::with_cartridge(
        Model::Cgb(CgbRevision::default()),
        Cartridge::from_bytes(rom),
        None,
    )
    .unwrap()
}

fn enable(gb: &mut GameBoy, codes: &[&str]) {
    gb.set_cheats(&codes.iter().map(|s| s.parse().unwrap()).collect::<Vec<_>>());
}

#[test]
fn formats_preserve_leading_zeroes_and_compare_digits() {
    // Independent address and byte examples from Pan Docs and pret's GameShark format.
    for (text, normalized, addr, val, cmp, bank) in [
        (" 00100f ", "001-00F", 0x0100, 0, None, None),
        ("0f0-00b-afe", "0F0-00B-AFE", 0x4000, 15, Some(0x11), None),
        ("AAFFF8E0A", "AAF-FF8-E0A", 0x7fff, 170, Some(0), None),
        ("010238cd", "010238CD", 0xcd38, 2, None, None),
        ("97aa23c1", "97AA23C1", 0xc123, 0xaa, None, Some(0)),
        ("91003fd0", "91003FD0", 0xd03f, 0, None, Some(1)),
        ("90013fd0", "90013FD0", 0xd03f, 1, None, Some(1)),
        ("8f34ffbf", "8F34FFBF", 0xbfff, 0x34, None, Some(15)),
    ] {
        let code: CheatCode = text.parse().unwrap();
        assert_eq!(code.to_string(), normalized);
        assert_eq!(
            (code.address(), code.value(), code.compare(), code.bank()),
            (addr, val, cmp, bank)
        );
        assert_eq!(normalized.parse::<CheatCode>(), Ok(code));
    }
}

#[test]
fn formatting_reports_incomplete_output_including_the_compare_suffix() {
    use std::io::Write;

    for text in ["001-00F", "0F0-00B-AFE", "91003FD0"] {
        let code: CheatCode = text.parse().unwrap();
        for capacity in 0..=text.len() {
            let mut output = [0; 11];
            let result = write!(&mut output[..capacity], "{code}");
            assert_eq!(result.is_ok(), capacity == text.len());
            assert_eq!(&output[..capacity], &text.as_bytes()[..capacity]);
        }
    }
}

#[test]
fn misplaced_genie_separators_are_distinct_from_bad_digits() {
    for input in ["0F0000B-AFE", "0F0-00B0AFE"] {
        let error = input.parse::<CheatCode>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "Use groups of three digits for Game Genie."
        );
    }
    let error = "0F0-00B-AFG".parse::<CheatCode>().unwrap_err();
    assert_eq!(error.to_string(), "Use hexadecimal digits 0–9 and A–F.");
}

#[test]
fn malformed_codes_cannot_write_mapper_io_or_interrupt_registers() {
    for input in [
        "",
        "1",
        "ff0-00",
        "02--AA7",
        "ABC-DEF-12",
        "AB-CDEF",
        "ABCDEF-GHI",
        "abc--ef-gii",
        "00A-00G",
        "AA1-007",
        "00A-000",
        "1234567890",
        "01FF00FF",
        "0100FFFF",
        "0100F0FE",
        "01000080",
        "01000000",
        "010000e0",
        "810000c0",
        "910000b0",
        "980000D0",
        "710000D0",
        "01FF00🗲",
        "ABC-012-3453",
        "01AB12Ç",
    ] {
        assert!(input.parse::<CheatCode>().is_err(), "{input:?}");
    }
}

#[test]
fn cpu_peek_and_bus_see_genie_but_rom_and_identity_are_clean() {
    let mut gb = game();
    let identity = rom_identity(&gb).unwrap();
    assert_eq!(gb.mmu.read_byte(0x101), 0x11);
    enable(&mut gb, &["aa1-01f"]);
    assert_eq!(gb.inspect().peek(0x101), 0xaa);
    assert_eq!(gb.inspect().region(Region::Rom(0)).unwrap()[0x101], 0x11);
    assert_eq!(gb.mmu.cart.as_mut().unwrap().read(0x101), 0xaa);
    assert_eq!(rom_identity(&gb).unwrap(), identity);
    gb.step();
    gb.step();
    assert_eq!(gb.inspect().peek(0xc000), 0xaa);
    gb.set_cheats(&[]);
    assert_eq!(gb.inspect().peek(0x101), 0x11);
    assert_eq!(gb.mmu.read_byte(0x101), 0x11);
}

#[test]
fn oam_dma_reads_the_same_cartridge_bytes_as_the_cpu() {
    let mut gb = game();
    for (codes, expected) in [(&["AA1-01F"][..], 0xaa), (&[][..], 0x11)] {
        enable(&mut gb, codes);
        gb.mmu.write_byte(0xff46, 1);
        for _ in 0..168 {
            gb.mmu.dma_step(4);
        }
        assert!(!gb.mmu.dma_active());
        assert_eq!(gb.inspect().peek(0xfe01), expected);
    }
}

#[test]
fn original_byte_and_cpu_window_select_the_last_matching_rule() {
    let mut gb = game();
    enable(
        &mut gb,
        &["550-00B", "660-00B-AFE", "770-00B-A1E", "880-00B-60F"],
    );
    assert_eq!(gb.inspect().peek(0x4000), 0x77);
    let cart = gb.mmu.cart.as_mut().unwrap();
    cart.write_mapped(0x2000, 2);
    assert_eq!(cart.read(0x4000), 0x55);
    cart.write_mapped(0x2000, 0);
    assert_eq!(cart.read(0x4000), 0x55);
    assert_eq!(cart.read(0), 0);
    cart.write_mapped(0x2000, 1);
    gb.edit().write(0x4000, 9).unwrap();
    assert_eq!(gb.inspect().peek(0x4000), 0x55);
    gb.set_cheats(&[]);
    assert_eq!(gb.inspect().peek(0x4000), 9);
}

#[test]
fn empty_slot_does_not_defer_a_one_frame_write_to_the_next_game() {
    let mut gb = GameBoy::default();
    gb.mmu.write_byte(0xff40, 0x91);
    assert!(gb.mmu.ppu.lcd_enabled());
    assert!(gb.cartridge().is_none());
    gb.set_cheats_with_limits(&[("01AA23C1".parse().unwrap(), NonZeroU32::new(1))]);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.cheat_frames_elapsed(), 0);
    gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    gb.mmu.write_byte(0xc123, 0x42);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.inspect().peek(0xc123), 0x42);
}

#[test]
fn boot_rom_wins_and_cartridge_replacement_clears_rules() {
    let mut gb = GameBoy::default();
    enable(&mut gb, &["AA0-00F"]);
    gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    assert_eq!(gb.inspect().peek(0), 0);
    gb.mmu.load_boot_rom(vec![0x51; 0x100]);
    enable(&mut gb, &["AA0-00F", "010103c0"]);
    assert_eq!(gb.inspect().peek(0), 0x51);
    gb.mmu.wram[0][3] = 0;
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.mmu.wram[0][3], 0);
    gb.reset();
    assert_eq!(gb.inspect().peek(0), 0xaa);
    gb.restart_game();
    assert_eq!(gb.inspect().peek(0), 0x51);
    gb.reset();
    gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    assert_eq!(gb.inspect().peek(0), 0);
}

#[test]
fn snapshot_contains_ram_but_never_installs_cheats_or_changes_the_list() {
    let mut gb = game();
    let when = std::time::UNIX_EPOCH;
    let original = gb.save_state_at(when).unwrap();
    enable(&mut gb, &["331-01F", "019901c0"]);
    assert_eq!(gb.save_state_at(when).unwrap(), original);
    gb.mmu.apply_vblank_cheats();
    let state = gb.save_state_at(when).unwrap();
    let standalone = gb.prepare_state(&state).unwrap();
    assert_eq!(standalone.inspect().peek(0xc001), 0x99);
    assert_eq!(standalone.inspect().peek(0x101), 0x11);
    enable(&mut gb, &["441-01F", "018801c0"]);
    gb.load_state(&state).unwrap();
    assert_eq!(gb.inspect().peek(0xc001), 0x99);
    assert_eq!(gb.inspect().peek(0x101), 0x44);
    assert_eq!(gb.mmu.read_byte(0x101), 0x44);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.inspect().peek(0xc001), 0x88);
    gb.set_cheats(&[]);
    gb.load_state(&state).unwrap();
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.inspect().peek(0xc001), 0x99);
}

#[test]
#[should_panic(expected = "validated GameShark address")]
fn invalid_internal_rule_cannot_reach_an_io_register() {
    let mut gb = game();
    // A parser regression must never turn a RAM write into a write to LCDC.
    let mut code: CheatCode = "010000C0".parse().unwrap();
    code.address = 0xff40;
    gb.set_cheats(&[code]);
    gb.mmu.apply_vblank_cheats();
}

#[test]
fn shark_writes_once_per_vblank_without_an_interrupt_or_a_frame_consumer() {
    let mut gb = game();
    gb.mmu.ie_reg = 0;
    gb.mmu.if_reg |= 1;
    gb.edit().write(0xc002, 3).unwrap();
    enable(&mut gb, &["010402c0", "010502c0"]);
    assert_eq!(gb.inspect().peek(0xc002), 3);
    assert_eq!(gb.run_until_frame(80000).frames, 1);
    assert_eq!(gb.inspect().peek(0xc002), 5);
    gb.edit().write(0xc002, 7).unwrap();
    gb.run_unlinked(256);
    assert_eq!(gb.inspect().peek(0xc002), 7);
    assert_eq!(gb.run_unlinked(80000).frames, 1);
    assert_eq!(gb.inspect().peek(0xc002), 5);
    gb.edit().write(0xff40, 0).unwrap();
    gb.edit().write(0xc002, 9).unwrap();
    assert_eq!(gb.run_until_frame(80000).frames, 1);
    assert_eq!(gb.inspect().peek(0xc002), 9);
    gb.set_cheats(&[]);
    gb.edit().write(0xff40, 0x91).unwrap();
    gb.run_until_frame(80000);
    assert_eq!(gb.inspect().peek(0xc002), 9);
}

#[test]
fn one_frame_shark_write_leaves_the_game_in_control_on_the_next_frame() {
    let mut gb = game();
    gb.edit().write(0xd86d, 0x30).unwrap();
    gb.set_cheats_with_limits(&[("01596DD8".parse().unwrap(), NonZeroU32::new(1))]);
    assert_eq!(gb.inspect().peek(0xd86d), 0x30);
    assert_eq!(gb.run_until_frame(80_000).frames, 1);
    assert_eq!(gb.inspect().peek(0xd86d), 0x59);
    gb.edit().write(0xd86d, 0x58).unwrap();
    assert_eq!(gb.run_until_frame(80_000).frames, 1);
    assert_eq!(gb.inspect().peek(0xd86d), 0x58);
    assert_eq!(gb.cheat_frames_elapsed(), 1);
}

#[test]
fn temporary_codes_expire_in_order_without_host_polling() {
    let mut gb = game();
    let once = NonZeroU32::new(1);
    let three = NonZeroU32::new(3);
    gb.set_cheats_with_limits(&[
        ("001-01F".parse().unwrap(), None),
        ("221-01F".parse().unwrap(), three),
        ("331-01F".parse().unwrap(), once),
        ("014402C0".parse().unwrap(), None),
        ("015502C0".parse().unwrap(), three),
        ("016602C0".parse().unwrap(), once),
        ("017703C0".parse().unwrap(), once),
    ]);
    assert_eq!(gb.mmu.read_byte(0x101), 0x33);
    assert_eq!(gb.cheat_frames_elapsed(), 0);
    let before = gb.save_state().unwrap();
    gb.run_until_frame(80_000);
    assert_eq!(gb.inspect().peek(0xc002), 0x66);
    assert_eq!(gb.inspect().peek(0xc003), 0x77);
    assert_eq!(gb.mmu.read_byte(0x101), 0x22);
    gb.load_state(&before).unwrap();
    assert_eq!(gb.cheat_frames_elapsed(), 1);
    assert_eq!(gb.mmu.read_byte(0x101), 0x22);
    gb.edit().write(0xc003, 0x99).unwrap();
    // Each run ends at a presentation frame. Neither consuming the image
    // nor checking the cheat clock between these runs is necessary.
    for _ in 0..2 {
        assert_eq!(gb.run_unlinked(80_000).frames, 1);
    }
    assert_eq!(gb.cheat_frames_elapsed(), 3);
    assert_eq!(gb.mmu.read_byte(0x101), 0);
    assert_eq!(gb.inspect().peek(0xc002), 0x55);
    assert_eq!(gb.inspect().peek(0xc003), 0x99);
    gb.run_unlinked(80_000);
    assert_eq!(gb.inspect().peek(0xc002), 0x44);
    assert_eq!(gb.inspect().peek(0xc003), 0x99);
    assert_eq!(gb.cheat_frames_elapsed(), 3);
    gb.set_cheats(&[]);
    assert_eq!(gb.cheat_frames_elapsed(), 0);
    assert_eq!(gb.mmu.read_byte(0x101), 0x11);
}

#[test]
fn firmware_and_lcd_off_do_not_use_up_a_one_frame_code() {
    let mut gb = game();
    gb.set_cheats_with_limits(&[("AA1-01F".parse().unwrap(), NonZeroU32::new(1))]);
    gb.mmu.load_boot_rom(vec![0x00; 0x100]);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.cheat_frames_elapsed(), 0);
    gb.reset();
    gb.edit().write(0xff40, 0).unwrap();
    gb.run_until_frame(80_000);
    assert_eq!(gb.cheat_frames_elapsed(), 0);
    assert_eq!(gb.mmu.read_byte(0x101), 0xaa);
    gb.edit().write(0xff40, 0x91).unwrap();
    gb.run_until_frame(80_000);
    assert_eq!(gb.cheat_frames_elapsed(), 1);
    assert_eq!(gb.mmu.read_byte(0x101), 0x11);
}

#[test]
fn banked_writes_leave_mappings_and_unrelated_save_banks_alone() {
    let mut gb = game();
    gb.mmu.wram_bank = 3;
    gb.mmu.cart.as_mut().unwrap().write_mapped(0x4000, 2);
    enable(
        &mut gb,
        &[
            "01AB23D1", "95CD23D1", "90ED23D1", "97AA23C1", "017880FF", "81AB55A0", "01CD55A0",
            "8FEE55A0",
        ],
    );
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.mmu.wram_bank, 3);
    assert_eq!(gb.inspect().peek(0xd123), 0xab);
    assert_eq!(gb.mmu.wram[5][0x123], 0xcd);
    assert_eq!(gb.mmu.wram[1][0x123], 0xed);
    assert_eq!(gb.mmu.wram[0][0x123], 0xaa);
    assert_eq!(gb.inspect().peek(0xff80), 0x78);
    let cart = gb.cartridge().unwrap();
    assert_eq!(cart.current_ram_bank(), 2);
    assert!(!cart.ram_enabled());
    assert_eq!(cart.ram()[0x2055], 0xab);
    assert_eq!(cart.ram()[0x4055], 0xcd);
    assert_eq!(cart.ram()[0x6055], 0xff);
    assert_eq!(cart.ram()[0x55], 0xff);
    gb.set_cheats(&[]);
    assert_eq!(gb.cartridge().unwrap().ram()[0x2055], 0xab);
}

#[test]
fn color_only_codes_never_alias_bank_one_in_monochrome_games() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        let mut gb =
            GameBoy::with_cartridge(model, Cartridge::from_bytes(vec![0; 0x8000]), None).unwrap();
        assert!(!gb.mmu.ppu.is_cgb_native_mode());
        gb.mmu.wram[2][0x12] = 0x56;
        enable(&mut gb, &["91AA12D0", "92FF12D0", "010100A0", "800100A0"]);
        gb.mmu.apply_vblank_cheats();
        assert_eq!(gb.inspect().peek(0xd012), 0xaa);
        assert_eq!(gb.mmu.wram[2][0x12], 0x56);
        assert!(gb.cartridge().unwrap().ram().is_empty());
    }
}

#[test]
fn mbc2_nibbles_and_rtc_registers_are_not_ordinary_sram() {
    let mut gb = game();
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 6;
    gb.load_cart(Cartridge::from_bytes(rom.clone()));
    enable(&mut gb, &["01abffbf", "8111ffbf"]);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(gb.cartridge().unwrap().ram()[0x1ff], 0xb);
    rom[0x147] = 0x10;
    rom[0x149] = 3;
    gb.load_cart(Cartridge::from_bytes(rom));
    let cart = gb.mmu.cart.as_mut().unwrap();
    cart.write_mapped(0, 0x0a);
    cart.write_mapped(0x4000, 8);
    let before = cart.export_sav(std::time::UNIX_EPOCH);
    enable(&mut gb, &["012c00a0"]);
    gb.mmu.apply_vblank_cheats();
    assert_eq!(
        gb.cartridge().unwrap().export_sav(std::time::UNIX_EPOCH),
        before
    );
}
