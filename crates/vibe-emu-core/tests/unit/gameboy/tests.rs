use super::*;
use crate::hardware::{CgbRevision, DmgRevision};

#[test]
fn resets_preserve_the_external_serial_device_but_clear_transfers() {
    let mut gb = GameBoy::new(Model::Sgb);
    gb.mmu
        .ppu
        .set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    gb.mmu
        .serial
        .connect(Box::new(crate::serial::NullLinkPort::new(true)));
    for power_on in [false, true] {
        gb.mmu.serial.write(0xff01, 0x12);
        gb.mmu.serial.write(0xff02, 0x81);
        if power_on {
            gb.reset_power_on();
        } else {
            gb.reset();
        }
        assert_eq!(gb.mmu.serial.read(0xff02) & 0x80, 0);
        assert_eq!(gb.mmu.ppu.dmg_palette(), [0xffffff, 0xaaaaaa, 0x555555, 0]);
        gb.mmu.serial.write(0xff01, 0x42);
        gb.mmu.serial.write(0xff02, 0x81);
        gb.mmu.serial.step(0, 4096, false, &mut gb.mmu.if_reg);
        assert_eq!(gb.mmu.serial.read(0xff01), 0x42);
    }
}

fn dummy_rom(cgb: bool) -> Vec<u8> {
    let mut rom = vec![0; 0x8000];
    rom[0x0147] = 0x00;
    rom[0x0148] = 0x00;
    rom[0x0149] = 0x00;
    rom[0x0143] = if cgb { 0x80 } else { 0x00 };
    rom
}

#[test]
fn reset_preserves_cart_and_boot_rom() {
    let mut gb = GameBoy::new(Model::Cgb(CgbRevision::RevC));
    gb.mmu
        .load_cart(Cartridge::from_bytes_with_ram(dummy_rom(true), 0));
    gb.mmu.load_boot_rom(vec![0xEA; 0x900]);

    gb.reset();

    assert!(gb.mmu.cart.is_some());
    assert!(gb.mmu.boot_rom.is_some());
    assert!(!gb.mmu.boot_mapped);
    assert_eq!(gb.cpu.pc, 0x0100);
    assert!(gb.mmu.is_cgb());
}

#[test]
fn reset_power_on_preserves_cart_and_boot_rom() {
    let mut gb = GameBoy::new(Model::Dmg(DmgRevision::RevA));
    gb.mmu
        .load_cart(Cartridge::from_bytes_with_ram(dummy_rom(false), 0));
    gb.mmu.load_boot_rom(vec![0x00; 0x100]);

    gb.reset_power_on();

    assert!(gb.mmu.cart.is_some());
    assert!(gb.mmu.boot_rom.is_some());
    assert_eq!(gb.cpu.pc, 0x0000);
    assert!(!gb.mmu.is_cgb());
}
