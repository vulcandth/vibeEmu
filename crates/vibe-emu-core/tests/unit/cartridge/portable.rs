use super::*;
use std::{fs, time::UNIX_EPOCH};
use tempfile::tempdir;

// Synthetic, halted 10:17:23 with a latch taken four seconds earlier.
// Both BGB 1.6.7 and SameBoy 1.0.2 wrote these registers to an 8 KiB save.
// Use independent bytes so a matching mistake in both codecs can't pass.
const MBC3: [u8; 48] = [
    23, 0, 0, 0, 17, 0, 0, 0, 10, 0, 0, 0, 211, 0, 0, 0, 0xc1, 0, 0, 0, 19, 0, 0, 0, 17, 0, 0, 0,
    10, 0, 0, 0, 211, 0, 0, 0, 0xc1, 0, 0, 0, 0x9b, 0xd4, 0x26, 0x6b, 0, 0, 0, 0,
];
const TPP1: [u8; 20] = *b"TPP1\x01\0\0\0\x9b\xd4\x26\x6b\0\0\0\0\xe6\x8f\x18\x17";
const LIBRETRO: [u8; 32] = [
    23, 17, 10, 211, 0xc1, 19, 17, 10, 211, 0xc1, 0, 0, 0, 0, 0, 0, 0x9b, 0xd4, 0x26, 0x6b, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const LIBRETRO_TPP1: [u8; 32] = [
    23, 24, 0x8f, 0xe6, 0, 23, 24, 0x8f, 0xe6, 0, 0, 0, 0, 0, 0, 0, 0x9b, 0xd4, 0x26, 0x6b, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const BGB_LEGACY: [u8; 12] = [0x4f, 0x6f, 0x1e, 0x97, 0x8b, 0x2a, 0xe6, 0x40, 1, 0, 0, 0];

fn saved_at() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(0x6b26d49b)
}

fn rom(kind: u8) -> Vec<u8> {
    let mut rom = vec![0; 0x8000];
    rom[0x147] = kind;
    rom[0x149] = if kind == 0x0f { 0 } else { 2 };
    if kind == 0xbc {
        rom[0x149..0x14b].copy_from_slice(&[0xc1, 0x65]);
        rom[0x150..0x154].copy_from_slice(&[1, 0, 1, 0x0c]);
    }
    rom
}

#[test]
fn bgb_and_sameboy_mbc3_keep_live_and_latched_registers_separate() {
    for kind in [0x0f, 0x10] {
        for size in [44, 48] {
            let mut cart = Cartridge::from_bytes(rom(kind));
            let mut data = vec![0x79; cart.ram.len()];
            data.extend_from_slice(&MBC3[..size]);
            cart.import_sav(
                &data,
                BatteryClock::CatchUpTo(saved_at() + Duration::from_secs(90)),
            )
            .unwrap();
            data.resize(cart.ram.len() + 48, 0);
            assert_eq!(cart.export_sav(saved_at()).unwrap(), data);
            cart.write(0, 0x0a);
            for expected in [[19, 17, 10, 211, 0xc1], [23, 17, 10, 211, 0xc1]] {
                for (i, byte) in expected.into_iter().enumerate() {
                    cart.write(0x4000, 8 + i as u8);
                    assert_eq!(cart.read(0xa000), byte);
                }
                cart.write(0x6000, 0);
                cart.write(0x6000, 1);
            }
        }
    }
}

#[test]
fn catch_up_advances_only_live_time_and_respects_vba_timestamp_width() {
    let mut cart = Cartridge::from_bytes(rom(0x0f));
    for (len, timestamp, elapsed) in [
        (44, 0xf123_4567, 3),
        (48, 0x1_f123_4567, 3),
        (48, 0x1_f123_456b, 0),
        (48, 0x7fff_ffff_7fff_ffff, 0),
    ] {
        let mut data = MBC3;
        data[16] = 1;
        data[40..].copy_from_slice(&u64::to_le_bytes(timestamp));
        let now = UNIX_EPOCH + Duration::from_secs(timestamp.min(0x1_f123_4567) + 3);
        cart.import_sav(&data[..len], BatteryClock::CatchUpTo(now))
            .unwrap();
        let result = cart.export_sav(saved_at()).unwrap();
        assert_eq!(result[0], 23 + elapsed);
        assert_eq!(&result[20..40], &MBC3[20..40]);
    }
}

#[test]
fn sameboy_tpp1_uses_cartridge_byte_order_and_mr4_flags() {
    let mut cart = Cartridge::from_bytes(rom(0xbc));
    let mut data = vec![0xa1; 8192];
    data.extend_from_slice(&TPP1);
    let clock = BatteryClock::CatchUpTo(saved_at() + Duration::from_secs(2));
    cart.import_sav(&data, clock).unwrap();
    assert_eq!(cart.export_sav(saved_at()).unwrap(), data);
    data[8192 + 6] = 12;
    cart.import_sav(&data, clock).unwrap();
    data[8192 + 19] += 2;
    assert_eq!(cart.export_sav(saved_at()).unwrap(), data);
    // A TPP1 with a clock but no battery-backed SRAM saves the clock alone.
    let mut volatile = rom(0xbc);
    volatile[0x153] = 4;
    let mut cart = Cartridge::from_bytes(volatile);
    cart.import_sav(&TPP1, BatteryClock::Emulated).unwrap();
    assert_eq!(cart.export_sav(saved_at()).unwrap(), TPP1);
}

#[test]
fn libretro_and_detached_clocks_migrate_once_and_sidecars_remain_untouched() {
    for (kind, rtc, footer) in [
        (0x10, LIBRETRO.as_slice(), MBC3.as_slice()),
        (0x10, &MBC3, &MBC3),
        (0x10, &MBC3[..44], &MBC3),
        (0xbc, &LIBRETRO_TPP1, &TPP1),
        (0xbc, &TPP1, &TPP1),
    ] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("cart.gbc");
        let sidecar = path.with_extension("rtc");
        let save = path.with_extension("sav");
        fs::write(&path, rom(kind)).unwrap();
        fs::write(&sidecar, rtc).unwrap();
        fs::write(&save, [0x79; 8192]).unwrap();
        let mut cart = Cartridge::from_file(&path).unwrap();
        assert_eq!(cart.ram, [0x79; 8192]);
        assert_eq!(&cart.export_sav(saved_at()).unwrap()[8192..], footer);
        cart.ram[1] = 7;
        cart.save_ram().unwrap();
        assert_eq!(fs::read(&sidecar).unwrap(), rtc);
        fs::write(&sidecar, b"unknown").unwrap();
        let again = Cartridge::from_file(&path).unwrap();
        assert_eq!(again.export_sav(saved_at()), cart.export_sav(saved_at()));
        assert_eq!(fs::read(&sidecar).unwrap(), b"unknown");
    }
}

#[test]
fn nominal_libretro_ticks_are_scaled_to_the_local_oscillator() {
    let mut cart = Cartridge::from_bytes(rom(0x10));
    cart.set_mbc3_rtc_divisor_offset(200).unwrap();
    let mut image = cart.export_battery(saved_at()).unwrap();
    let mut bytes = LIBRETRO;
    bytes[24..28].copy_from_slice(&RTC_CYCLES_PER_SECOND.to_le_bytes());
    image.rtc = Some(bytes.to_vec());
    cart.import_battery(&image, BatteryClock::Emulated).unwrap();
    let rtc = cart.rtc_mut().unwrap();
    assert_eq!(rtc.subsecond_cycles, rtc.divisor() / 2);
}

#[test]
fn legacy_bgb_needs_the_writers_local_time() {
    let mut cart = Cartridge::from_bytes(rom(0x0f));
    let us_eastern = [0xc8, 0xbf, 0x81, 0xf4, 0x84, 0x2a, 0xe6, 0x40, 1, 0, 0, 0];
    for (sidecar, written, offset) in [
        (BGB_LEGACY, Duration::new(1797706736, 832_000_000), 0),
        (us_eastern, Duration::new(1797706821, 783_000_000), -18_000),
    ] {
        let at = UNIX_EPOCH + written;
        let image = BatteryImage::from_bgb_legacy(vec![], &sidecar, at, offset).unwrap();
        cart.import_battery(
            &image,
            BatteryClock::CatchUpTo(at + Duration::from_secs(100)),
        )
        .unwrap();
        assert_eq!(&cart.export_sav(at).unwrap()[..20], &MBC3[..20]);
    }
    let mut running = BGB_LEGACY;
    running[8] = 0;
    let at = UNIX_EPOCH + Duration::from_secs(1_797_706_737);
    let image = BatteryImage::from_bgb_legacy(vec![], &running, at, 0).unwrap();
    cart.import_battery(&image, BatteryClock::CatchUpTo(at + Duration::from_secs(1)))
        .unwrap();
    assert_eq!(cart.export_sav(at).unwrap()[0], 24);
    let invalid = |bytes: &[u8], at, offset| {
        assert!(BatteryImage::from_bgb_legacy(vec![], bytes, at, offset).is_err())
    };
    invalid(&running[..11], at, 0);
    invalid(&running, at, 86_400);
    invalid(&running, UNIX_EPOCH - Duration::from_secs(1), 0);
    invalid(&running, UNIX_EPOCH, 0);
    running[8] = 2;
    invalid(&running, at, 0);
    running[8] = 0;
    running[..8].copy_from_slice(&f64::NAN.to_le_bytes());
    invalid(&running, at, 0);
}

#[test]
fn unknown_files_do_not_silently_reset_the_clock_or_replace_the_save() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("timer.gb");
    let save = path.with_extension("sav");
    let sidecar = path.with_extension("rtc");
    fs::write(&path, rom(0x10)).unwrap();
    for (size, rtc) in [
        (8192, BGB_LEGACY.as_slice()),
        (8192, &[1; 49]),
        (8192 + 3, &MBC3),
        (8192 + 49, &MBC3),
        (48, &MBC3),
    ] {
        let bytes = vec![0x79; size];
        fs::write(&save, &bytes).unwrap();
        fs::write(&sidecar, rtc).unwrap();
        let error = Cartridge::from_file(&path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        if rtc.len() == 12 {
            assert!(error.to_string().contains("BGB"));
        }
        assert_eq!(fs::read(&save).unwrap(), bytes);
        assert_eq!(fs::read(&sidecar).unwrap(), rtc);
    }
    fs::write(&save, rom(0x10)).unwrap();
    assert!(Cartridge::from_file(save).is_err());
}

#[test]
#[cfg(unix)]
fn an_unreadable_save_is_never_treated_as_a_first_launch() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("game.gb");
    fs::write(&path, rom(0x10)).unwrap();
    // A loop fails at open even for users who can ignore permission bits.
    let save = path.with_extension("sav");
    std::os::unix::fs::symlink("game.sav", &save).unwrap();
    let expected = fs::File::open(&save).unwrap_err();
    let actual = Cartridge::from_file(&path).unwrap_err();
    assert_eq!(actual.raw_os_error(), expected.raw_os_error());
    assert!(save.is_symlink());
}

#[test]
fn bad_footers_do_not_install_ram_or_partly_decoded_registers() {
    let mut cart = Cartridge::from_bytes(rom(0x0f));
    cart.import_sav(&MBC3, BatteryClock::Emulated).unwrap();
    for (index, bad) in [
        (0, 64),
        (4, 64),
        (8, 32),
        (16, 2),
        (20, 64),
        (39, 1),
        (47, 255),
    ] {
        let mut bytes = MBC3;
        bytes[0] = 1;
        bytes[index] = bad;
        assert!(cart.import_sav(&bytes, BatteryClock::Emulated).is_err());
        assert_eq!(cart.export_sav(saved_at()).unwrap(), MBC3);
    }
    for size in [0, 12, 23, 32, 43, 45, 47, 49] {
        assert!(
            cart.import_sav(&vec![0; size], BatteryClock::Emulated)
                .is_err()
        );
    }
    let mut cart = Cartridge::from_bytes(rom(0xbc));
    let before = cart.export_sav(saved_at());
    for index in [0, 4, 5, 6, 7, 15] {
        let mut bytes = vec![9; 8192];
        bytes.extend_from_slice(&TPP1);
        bytes[8192 + index] = 0xff;
        assert!(cart.import_sav(&bytes, BatteryClock::Emulated).is_err());
        assert_eq!(cart.export_sav(saved_at()), before);
    }
}

#[test]
fn reject_impossible_or_malformed_sidecars_before_installing_ram() {
    for (kind, raw) in [(0x10, LIBRETRO), (0xbc, LIBRETRO_TPP1)] {
        let mut cart = Cartridge::from_bytes(rom(kind));
        let before = cart.export_battery(saved_at()).unwrap();
        let mut image = BatteryImage {
            ram: vec![0x79; 8192],
            rtc: None,
        };
        assert!(cart.import_battery(&image, BatteryClock::Emulated).is_err());
        let mut reject = |bytes: Vec<u8>| {
            image.rtc = Some(bytes);
            assert!(cart.import_battery(&image, BatteryClock::Emulated).is_err());
            assert_eq!(cart.export_battery(saved_at()).unwrap(), before);
        };
        reject(vec![0; 32]);
        for i in [4, 9, 10, 23, 27, 28, 29] {
            let mut bytes = raw;
            bytes[i] = 0xff;
            reject(bytes.to_vec());
        }
        let native = before.rtc.as_ref().unwrap();
        for i in [0, 4, 16, native.len() - 1] {
            let mut bytes = native.clone();
            bytes[i] = 0xff;
            reject(bytes);
        }
        if kind == 0x10 {
            let mut bytes = native.clone();
            bytes[21] = 2;
            reject(bytes);
        }
    }
}

#[test]
fn native_clock_preserves_the_last_tick_and_migrates_on_flush() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("timer.gb");
    fs::write(&path, rom(0x0f)).unwrap();
    let mut cart = Cartridge::from_bytes(rom(0x0f));
    let rtc = cart.rtc_mut().unwrap();
    rtc.subsecond_cycles = RTC_CYCLES_PER_SECOND - 1;
    rtc.regs.halt = true;
    rtc.regs.seconds = 39;
    let bytes = cart.export_battery(saved_at()).unwrap().rtc.unwrap();
    fs::write(path.with_extension("rtc"), &bytes).unwrap();
    let mut cart = Cartridge::from_file(&path).unwrap();
    let rtc = cart.rtc_mut().unwrap();
    assert_eq!(rtc.subsecond_cycles, RTC_CYCLES_PER_SECOND - 1);
    assert_eq!(rtc.regs.seconds, 39);
    rtc.regs.halt = false;
    rtc.step(1, RTC_CYCLES_PER_SECOND);
    assert_eq!(rtc.regs.seconds, 40);
    cart.save_ram().unwrap();
    assert_eq!(fs::read(path.with_extension("rtc")).unwrap(), bytes);
    let data = fs::read(path.with_extension("sav")).unwrap();
    assert_eq!(data.len(), 48);
    assert_eq!((data[0], data[20]), (40, 39));
}

#[test]
fn raw_battery_ram_and_cartridges_without_persistence() {
    let mut volatile = Cartridge::from_bytes(rom(0));
    assert_eq!(volatile.export_sav(saved_at()), None);
    assert!(volatile.import_sav(&[], BatteryClock::Emulated).is_err());
    let mut cart = Cartridge::from_bytes(rom(3));
    let bytes = vec![0x79; 8192];
    cart.import_sav(&bytes, BatteryClock::Emulated).unwrap();
    assert!(
        cart.import_sav(&bytes[..8191], BatteryClock::Emulated)
            .is_err()
    );
    assert!(cart.import_sav(&[0; 8193], BatteryClock::Emulated).is_err());
    let image = BatteryImage {
        ram: vec![1; 8192],
        rtc: Some(MBC3.to_vec()),
    };
    assert!(cart.import_battery(&image, BatteryClock::Emulated).is_err());
    assert_eq!(cart.export_sav(saved_at()).unwrap(), bytes);
}
