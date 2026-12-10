use super::*;

fn mapping_test_cart(kind: u8, len: usize) -> Cartridge {
    let mut cart = Cartridge::from_bytes(vec![0; 0x8000]);
    cart.mbc_state = match kind {
        0 => MbcState::NoMbc,
        1 | 2 => MbcState::Mbc1 {
            rom_bank: 1,
            ram_bank: 0,
            mode: 0,
            ram_enable: false,
            multicart: kind == 2,
        },
        3 => MbcState::Mbc2 {
            rom_bank: 1,
            ram_enable: false,
        },
        4 => MbcState::Mbc3 {
            rom_bank: 1,
            ram_bank: 0,
            ram_enable: false,
            rtc: None,
        },
        5 => MbcState::Mbc30 {
            rom_bank: 1,
            ram_bank: 0,
            ram_enable: false,
            rtc: None,
        },
        6 => MbcState::Mbc5 {
            rom_bank: 1,
            ram_bank: 0,
            ram_enable: false,
        },
        7 => MbcState::Tpp1 {
            mr0: 1,
            mr1: 0,
            mr2: 0,
            mapping: Tpp1Mapping::ControlRegisters,
            rumble_speed: 0,
            has_rumble: false,
            has_multi_rumble: false,
            has_battery: false,
            rtc: None,
        },
        _ => MbcState::Unknown,
    };
    cart.rom = (0..len)
        .map(|i| (i ^ (i >> 8) ^ (i >> 14) ^ (i >> 19)) as u8)
        .collect();
    cart
}

fn compare_rom_windows(cart: &mut Cartridge) {
    for addr in 0..0x8000 {
        cart.cart_bus.set(0x35);
        let actual = cart.read_with_open_bus(addr, 0xA7);
        let latch = cart.cart_bus.get();
        cart.cart_bus.set(0x35);
        let expected = cart.read_rom_reference(addr);
        assert_eq!(
            (actual, latch),
            (expected, cart.cart_bus.get()),
            "address {addr:04x}"
        );
    }
}

#[test]
fn cached_rom_windows_match_original_mapper_reads() {
    for kind in 0..=8 {
        for len in [
            0,
            1,
            0x3FFF,
            0x4001,
            0x8000,
            3 * 0x4000 + 17,
            72 * 0x4000,
            512 * 0x4000,
        ] {
            let mut cart = mapping_test_cart(kind, len);
            compare_rom_windows(&mut cart);
            let mut seed = 0x7418_ABC1u32;
            for i in 0..16 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let value = [0, 1, 0x10, 0x1F, 0x80, 0xFF, seed as u8][i % 7];
                // Exercise every mapper's bank registers, including MBC2's
                // address-bit selector and TPP1's mirrored MR0/MR1 registers.
                for addr in [0x0000, 0x0001, 0x2100, 0x3000, 0x4000, 0x6000] {
                    cart.write(addr, value);
                }
                compare_rom_windows(&mut cart);
            }
        }
    }
}

#[test]
fn cached_rom_windows_follow_public_rom_edits() {
    for kind in 0..=8 {
        let mut cart = mapping_test_cart(kind, 5 * 0x4000);
        cart.write(0x2100, 3);
        compare_rom_windows(&mut cart);
        // Same-length replacements and byte edits must not cache stale data.
        cart.rom = vec![0xA7; cart.rom.len()];
        compare_rom_windows(&mut cart);
        cart.rom[0x4000] = 0xE1;
        compare_rom_windows(&mut cart);
        for len in [0x4001, 0, 1, 0x8000, 3 * 0x4000, 9 * 0x4000 + 3] {
            cart.rom.resize(len, 0xC9);
            compare_rom_windows(&mut cart);
        }
    }
}

fn ms_to_cycles(ms: u64) -> u32 {
    ((ms as u128).saturating_mul(RTC_CYCLES_PER_SECOND as u128) / 1000u128) as u32
}

#[test]
fn rtc_ticks_through_invalid_values() {
    let now = SystemTime::UNIX_EPOCH;
    let mut rtc = Mbc3Rtc::new(now);

    rtc.regs.seconds = 59;
    rtc.regs.minutes = 60;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds, 0);
    assert_eq!(rtc.regs.minutes, 61);

    rtc.regs.seconds = 63;
    rtc.regs.minutes = 5;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds, 0);
    assert_eq!(rtc.regs.minutes, 5);

    rtc.regs.seconds = 59;
    rtc.regs.minutes = 59;
    rtc.regs.hours = 24;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds, 0);
    assert_eq!(rtc.regs.minutes, 0);
    assert_eq!(rtc.regs.hours, 25);
}

#[test]
fn rtc_halt_preserves_subseconds() {
    let start = SystemTime::UNIX_EPOCH;
    let mut rtc = Mbc3Rtc::new(start);
    rtc.subsecond_cycles = RTC_CYCLES_PER_SECOND - 10_000;

    rtc.write_register(0x0C, 0x40);
    rtc.step(RTC_CYCLES_PER_SECOND * 2, RTC_CYCLES_PER_SECOND);
    assert_eq!(rtc.regs.seconds, 0);

    rtc.write_register(0x0C, 0x00);
    rtc.step(9_999, RTC_CYCLES_PER_SECOND);
    assert_eq!(rtc.regs.seconds, 0);
    rtc.step(1, RTC_CYCLES_PER_SECOND);
    assert_eq!(rtc.regs.seconds, 1);
}

#[test]
fn rtc_seconds_write_resets_phase() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let mut rtc = Mbc3Rtc::new(now);
    rtc.subsecond_cycles = ms_to_cycles(750);

    rtc.step(ms_to_cycles(10), RTC_CYCLES_PER_SECOND);

    rtc.write_register(0x09, 0x01);
    assert_eq!(rtc.subsecond_cycles, ms_to_cycles(760));

    rtc.write_register(0x08, 0x02);
    assert_eq!(rtc.subsecond_cycles, 0);
}

#[test]
fn rtc_day_overflow_sets_carry() {
    let mut rtc = Mbc3Rtc::new(SystemTime::UNIX_EPOCH);
    rtc.regs.seconds = 59;
    rtc.regs.minutes = 59;
    rtc.regs.hours = 23;
    rtc.regs.days = 0x01FF;

    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.days, 0);
    assert!(rtc.regs.carry);
}

#[test]
fn cart_ram_initializes_to_ff() {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x03; // MBC1 + RAM + BAT
    rom[0x0149] = 0x02; // 8KB RAM

    let cart = Cartridge::from_bytes(rom);
    assert!(!cart.ram.is_empty());
    assert!(cart.ram.iter().all(|&b| b == 0xFF));
}

#[test]
fn no_mbc_small_ram_mirrors() {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x00; // No MBC
    rom[0x0149] = 0x01; // 2KB RAM

    let mut cart = Cartridge::from_bytes(rom);
    // Writes to $A800 should mirror to $A000 for 2KB RAM.
    cart.write(0xA800, 0x12);
    assert_eq!(cart.read(0xA000), 0x12);
}

#[test]
fn mbc3_rom_bank_wraps() {
    // 2 ROM banks: bank0 is 0x00 bytes, bank1 is 0x11 bytes.
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x11; // MBC3
    rom[0x0149] = 0x00;
    for b in &mut rom[0x4000..0x8000] {
        *b = 0x11;
    }

    let mut cart = Cartridge::from_bytes(rom);
    // Select an out-of-range bank; should wrap to bank 1.
    cart.write(0x2000, 5);
    assert_eq!(cart.read(0x4000), 0x11);
}

fn make_tpp1_rom(ram_shift: u8, features: u8) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0xBC;
    rom[0x0148] = 0x01; // 2 << 1 = 4 banks ROM, but we only have 2 in the vec
    rom[0x0149] = 0xC1;
    rom[0x014A] = 0x65;
    rom[0x0150] = 0x01; // major version
    rom[0x0151] = 0x00; // minor version
    rom[0x0152] = ram_shift;
    rom[0x0153] = features;
    for b in &mut rom[0x4000..0x8000] {
        *b = 0xAA;
    }
    rom
}

#[test]
fn tpp1_header_detected() {
    let rom = make_tpp1_rom(1, 0x0C);
    let header = Header::parse(&rom);
    assert!(header.is_tpp1());
    assert_eq!(header.mbc_type(), MbcType::Tpp1);
}

#[test]
fn tpp1_ram_size_parsing() {
    let rom0 = make_tpp1_rom(0, 0);
    let header0 = Header::parse(&rom0);
    assert_eq!(header0.ram_size(), 0);

    let rom1 = make_tpp1_rom(1, 0);
    let header1 = Header::parse(&rom1);
    assert_eq!(header1.ram_size(), 0x2000);

    let rom3 = make_tpp1_rom(3, 0);
    let header3 = Header::parse(&rom3);
    assert_eq!(header3.ram_size(), 4 * 0x2000);
}

#[test]
fn tpp1_features_battery_and_rtc() {
    let rom = make_tpp1_rom(1, 0x0C);
    let cart = Cartridge::from_bytes(rom);
    assert!(cart.has_battery());
    assert!(cart.has_rtc());
}

#[test]
fn tpp1_initial_state() {
    let rom = make_tpp1_rom(1, 0x08);
    let mut cart = Cartridge::from_bytes(rom);
    assert_eq!(cart.current_rom_bank(), 1);
    assert_eq!(cart.current_ram_bank(), 0);
    // Initial mapping is control registers; reading A000 returns MR0 = 1
    assert_eq!(cart.read(0xA000), 1);
    // MR1 = 0
    assert_eq!(cart.read(0xA001), 0);
}

#[test]
fn tpp1_rom_banking() {
    let rom = make_tpp1_rom(0, 0);
    let mut cart = Cartridge::from_bytes(rom);
    // Bank 0 home area reads from 0x0000
    assert_eq!(cart.read(0x0000), 0x00);
    // Bank 1 initially mapped to 0x4000-0x7FFF
    assert_eq!(cart.read(0x4000), 0xAA);
    // Switch to bank 0
    cart.write(0x0000, 0); // MR0 = 0
    cart.write(0x0001, 0); // MR1 = 0
    assert_eq!(cart.read(0x4000), 0x00);
}

#[test]
fn tpp1_sram_read_write() {
    let rom = make_tpp1_rom(1, 0x08);
    let mut cart = Cartridge::from_bytes(rom);
    // Enable SRAM read/write
    cart.write(0x0003, 0x03);
    assert!(cart.ram_enabled());
    // Write to SRAM
    cart.write(0xA000, 0x42);
    assert_eq!(cart.read(0xA000), 0x42);
    // Switch to read-only; writes should be ignored
    cart.write(0x0003, 0x02);
    cart.write(0xA000, 0x99);
    assert_eq!(cart.read(0xA000), 0x42);
}

#[test]
fn tpp1_control_register_readback() {
    let rom = make_tpp1_rom(1, 0);
    let mut cart = Cartridge::from_bytes(rom);
    // Map control registers
    cart.write(0x0003, 0x00);
    // Write MR0 = 0x05, MR1 = 0x02, MR2 = 0x03
    cart.write(0x0000, 0x05);
    cart.write(0x0001, 0x02);
    cart.write(0x0002, 0x03);
    // Read them back via A000-BFFF
    assert_eq!(cart.read(0xA000), 0x05);
    assert_eq!(cart.read(0xA001), 0x02);
    assert_eq!(cart.read(0xA002), 0x03);
    // MR4 should have rumble=0, no RTC bits
    let mr4 = cart.read(0xA003);
    assert_eq!(mr4 & 0x0F, 0x00);
}

#[test]
fn tpp1_rtc_latch_and_readback() {
    let rom = make_tpp1_rom(0, 0x04);
    let mut cart = Cartridge::from_bytes(rom);
    // Start the RTC
    cart.write(0x0003, 0x19);
    // Map RTC latched registers
    cart.write(0x0003, 0x05);
    // Write latch registers directly
    cart.write(0xA000, 10); // RTCW = 10
    cart.write(0xA001, 0x45); // RTCDH = day2 hour5
    cart.write(0xA002, 30); // RTCM = 30
    cart.write(0xA003, 15); // RTCS = 15
    // Set RTC from latch
    cart.write(0x0003, 0x11);
    // Latch RTC back
    cart.write(0x0003, 0x10);
    // Map RTC and read back
    cart.write(0x0003, 0x05);
    assert_eq!(cart.read(0xA000), 10);
    assert_eq!(cart.read(0xA001), 0x45);
    assert_eq!(cart.read(0xA002), 30);
    assert_eq!(cart.read(0xA003), 15);
}

#[test]
fn tpp1_rtc_ticks_seconds() {
    let now = SystemTime::UNIX_EPOCH;
    let mut rtc = Tpp1Rtc::new(now);
    rtc.running = true;
    rtc.regs.rtcs = 58;
    rtc.regs.rtcm = 0;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds(), 59);
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds(), 0);
    assert_eq!(rtc.regs.minutes(), 1);
}

#[test]
fn tpp1_rtc_full_rollover() {
    let now = SystemTime::UNIX_EPOCH;
    let mut rtc = Tpp1Rtc::new(now);
    rtc.running = true;
    rtc.regs.rtcs = 59;
    rtc.regs.rtcm = 59;
    // Day 6, hour 23
    rtc.regs.rtcdh = (6 << 5) | 23;
    rtc.regs.rtcw = 0xFF;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.seconds(), 0);
    assert_eq!(rtc.regs.minutes(), 0);
    assert_eq!(rtc.regs.hours(), 0);
    assert_eq!(rtc.regs.day_of_week(), 0);
    assert_eq!(rtc.regs.rtcw, 0);
    assert!(rtc.overflow);
}

#[test]
fn tpp1_rtc_serialize_roundtrip() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let mut rtc = Tpp1Rtc::new(now);
    rtc.running = true;
    rtc.overflow = true;
    rtc.regs.rtcw = 42;
    rtc.regs.rtcdh = (3 << 5) | 12;
    rtc.regs.rtcm = 30;
    rtc.regs.rtcs = 45;
    let data = rtc.serialize(rtc.last_update);
    let mut rtc2 = Tpp1Rtc::new(SystemTime::UNIX_EPOCH);
    assert!(rtc2.load_from_bytes(&data));
    assert_eq!(rtc2.regs.rtcw, 42);
    assert_eq!(rtc2.regs.rtcdh, (3 << 5) | 12);
    assert_eq!(rtc2.regs.rtcm, 30);
    assert_eq!(rtc2.regs.rtcs, 45);
    assert!(rtc2.running);
    assert!(rtc2.overflow);
}

#[test]
fn tpp1_rumble_speed_clamped() {
    // has_rumble=true, has_multi_rumble=false
    let rom = make_tpp1_rom(0, 0x01);
    let mut cart = Cartridge::from_bytes(rom);
    // Map control registers
    cart.write(0x0003, 0x00);
    // Request speed 3
    cart.write(0x0003, 0x23);
    // Should clamp to speed 1
    let mr4 = cart.read(0xA003);
    assert_eq!(mr4 & 0x03, 1);
}

#[test]
fn mbc1_multicart_uses_headers_at_game_slot_boundaries() {
    for (banks, extra_headers, multicart) in [
        (32, &[16][..], true),
        (64, &[32, 48][..], true),
        (64, &[1, 2][..], false),
        (64, &[][..], false),
        (128, &[16][..], false),
    ] {
        let mut rom = vec![0; banks * 0x4000];
        for bank in 0..banks {
            rom[bank * 0x4000 + 0x200] = bank as u8;
        }
        rom[0x147] = 1;
        rom[0x148] = banks.ilog2() as u8 - 1;
        for bank in std::iter::once(&0).chain(extra_headers) {
            let start = bank * 0x4000 + 0x104;
            for (i, byte) in rom[start..start + 48].iter_mut().enumerate() {
                *byte = i as u8;
            }
        }
        let mut cart = Cartridge::from_bytes(rom);
        cart.write(0x4000, 1);
        assert_eq!(cart.read(0x4200), if multicart { 17 } else { 33 });
    }
}

#[test]
fn mbc3_calibration_preserves_phase_and_independent_battery_time_policy() {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x0f;
    let mut cart = Cartridge::from_bytes(rom);
    let nominal = RTC_CYCLES_PER_SECOND;
    cart.step_rtc_dots(nominal / 2, nominal);
    let image = cart.export_battery(UNIX_EPOCH).unwrap();
    for offset in [-69, 69, i32::MAX] {
        cart.set_mbc3_rtc_divisor_offset(offset).unwrap();
        cart.import_battery(&image, BatteryClock::Emulated).unwrap();
        let divisor = nominal.checked_add_signed(offset).unwrap();
        let half = divisor / 2;
        assert_eq!(cart.rtc_mut().unwrap().subsecond_cycles, half);
        assert_eq!(cart.export_battery(UNIX_EPOCH).unwrap().rtc.unwrap()[17], 0);
        cart.step_rtc_dots(divisor - half - 1, nominal);
        assert_eq!(cart.rtc_mut().unwrap().regs.seconds, 0);
        cart.step_rtc_dots(1, nominal);
        assert_eq!(cart.rtc_mut().unwrap().regs.seconds, 1);
        cart.import_battery(
            &image,
            BatteryClock::CatchUpTo(UNIX_EPOCH + Duration::from_secs(1)),
        )
        .unwrap();
        let phase = u64::from(half) + u64::from(nominal);
        let rtc = cart.rtc_mut().unwrap();
        assert_eq!(u64::from(rtc.regs.seconds), phase / u64::from(divisor));
        assert_eq!(u64::from(rtc.subsecond_cycles), phase % u64::from(divisor));
    }
    cart.set_mbc3_rtc_divisor_offset(0).unwrap();
    cart.import_battery(&image, BatteryClock::Emulated).unwrap();
    cart.set_mbc3_rtc_divisor_offset(64).unwrap();
    assert_eq!(cart.rtc_mut().unwrap().subsecond_cycles, (nominal + 64) / 2);
    let rtc = cart.rtc_mut().unwrap();
    rtc.write_register(0x0c, 0x40);
    rtc.step(nominal, nominal);
    assert_eq!(rtc.subsecond_cycles, (nominal + 64) / 2);
    rtc.write_register(0x0c, 0);
    rtc.write_register(0x08, 0);
    cart.set_mbc3_rtc_divisor_offset(1 - nominal as i32)
        .unwrap();
    cart.step_rtc_dots(513 * 86_400 + 42, nominal);
    let regs = cart.rtc_mut().unwrap().regs;
    assert_eq!((regs.days, regs.seconds, regs.carry), (1, 42, true));
}

#[test]
fn mbc30_calibration_validates_checkpoints_and_preserves_unchanged_phase() {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 5; // 64 KiB of SRAM selects MBC30.
    let current = Cartridge::from_bytes(rom.clone());
    let mut cart = Cartridge::from_bytes(rom);
    assert_eq!(cart.mbc, MbcType::Mbc30);
    let model = crate::hardware::Model::Sgb;
    cart.set_mbc3_rtc_divisor_offset(128).unwrap();
    cart.step_rtc_dots(1, model.clock_hz());
    let remainder = cart.rtc_mut().unwrap().dot_remainder;
    assert_ne!(remainder, 0);
    cart.set_mbc3_rtc_divisor_offset(128).unwrap();
    assert_eq!(cart.rtc_mut().unwrap().dot_remainder, remainder);
    assert_eq!(cart.mbc3_rtc_divisor_offset(), Some(128));
    cart.rtc_mut().unwrap().subsecond_cycles = RTC_CYCLES_PER_SECOND + 127;
    assert!(cart.validate_state(&current, model));
    cart.rtc_mut().unwrap().subsecond_cycles += 1;
    assert!(!cart.validate_state(&current, model));
    cart.rtc_mut().unwrap().divisor_offset = i32::MIN;
    assert!(!cart.validate_state(&current, model));

    let mut old = serde_json::to_value(Mbc3Rtc::new(UNIX_EPOCH)).unwrap();
    old.as_object_mut().unwrap().remove("divisor_offset");
    assert_eq!(
        serde_json::from_value::<Mbc3Rtc>(old).unwrap().divisor(),
        RTC_CYCLES_PER_SECOND
    );
}

#[test]
fn mbc2_ram_is_nibble_wide_mirrored_and_gated() {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x05;
    let mut cart = Cartridge::from_bytes(rom);
    assert_eq!(cart.mbc, MbcType::Mbc2);
    cart.write(0xa123, 0x56);
    assert_eq!(cart.read(0xa123), 0xff);
    cart.write(0x0000, 0x0a);
    assert_eq!(cart.read(0xa123), 0xff);
    cart.write(0xa123, 0x56);
    assert_eq!(cart.read(0xa323), 0xf6);
    assert_eq!(cart.read(0xb123), 0xf6);
    cart.write(0x0000, 0);
    assert_eq!(cart.read(0xa123), 0xff);
    cart.write(0xa123, 0x01);
    cart.write(0x0000, 0x0a);
    assert_eq!(cart.read(0xa123), 0xf6);
    cart.write(0x2100, 0);
    assert_eq!(cart.current_rom_bank(), 1);
}

#[test]
fn mbc3_without_ram_or_rtc_exposes_open_bus_only_for_ram_banks() {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x11;
    let mut cart = Cartridge::from_bytes(rom);
    assert_eq!(cart.mbc, MbcType::Mbc3);
    assert!(!cart.has_rtc());
    assert_eq!(cart.read_with_open_bus(0xa000, 0xa7), 0xff);
    cart.write(0, 0x0a);
    for bank in 0..=15 {
        cart.write(0x4000, bank);
        cart.write(0xa000, 0x5a);
        assert_eq!(
            cart.read_with_open_bus(0xa000, 0xa7),
            if bank <= 3 { 0xa7 } else { 0xff },
            "bank {bank}"
        );
    }
    cart.write(0x6000, 1);
    assert!(!cart.has_rtc());
}

#[test]
fn tpp1_wall_clock_catchup_preserves_fractional_time_and_stopped_clock() {
    let epoch = SystemTime::UNIX_EPOCH;
    let mut rtc = Tpp1Rtc::new(epoch);
    rtc.running = true;
    rtc.regs.rtcs = 59;
    rtc.regs.rtcm = 59;
    rtc.regs.rtcdh = (2 << 5) | 23;
    rtc.regs.rtcw = 9;
    rtc.sync_wall(epoch + Duration::from_millis(750));
    assert_eq!(rtc.regs.seconds(), 59);
    rtc.sync_wall(epoch + Duration::from_millis(1250));
    assert_eq!(rtc.regs.seconds(), 0);
    assert_eq!(rtc.regs.minutes(), 0);
    assert_eq!(rtc.regs.hours(), 0);
    assert_eq!(rtc.regs.day_of_week(), 3);
    assert_eq!(rtc.regs.rtcw, 9);
    assert_eq!(rtc.subsecond_cycles, RTC_CYCLES_PER_SECOND / 4);
    assert_eq!(rtc.mr4_bits(), 4);
    rtc.running = false;
    rtc.sync_wall(epoch + Duration::from_secs(60));
    assert_eq!(rtc.regs.seconds(), 0);
    assert_eq!(rtc.subsecond_cycles, RTC_CYCLES_PER_SECOND / 4);
    assert_eq!(rtc.mr4_bits(), 0);
    rtc.running = true;
    rtc.sync_wall(epoch + Duration::from_millis(60750));
    assert_eq!(rtc.regs.seconds(), 1);
    assert_eq!(rtc.subsecond_cycles, 0);
}

#[test]
fn tpp1_week_rollover_exposes_overflow_and_running_status_independently() {
    let mut rtc = Tpp1Rtc::new(SystemTime::UNIX_EPOCH);
    rtc.running = true;
    rtc.regs.rtcs = 59;
    rtc.regs.rtcm = 59;
    rtc.regs.rtcdh = (6 << 5) | 23;
    rtc.regs.rtcw = 254;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.rtcw, 255);
    assert_eq!(rtc.mr4_bits(), 4);
    rtc.regs.rtcs = 59;
    rtc.regs.rtcm = 59;
    rtc.regs.rtcdh = (6 << 5) | 23;
    rtc.advance_seconds(1);
    assert_eq!(rtc.regs.rtcw, 0);
    assert_eq!(rtc.mr4_bits(), 12);
    rtc.running = false;
    assert_eq!(rtc.mr4_bits(), 8);
}
