//! Real TCP BGB exchanges through two emulated serial controllers.
use std::{
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};
use vibe_emu_link::{LinkCommand, driver::Driver};

fn machine() -> Box<GameBoy> {
    let mut rom = vec![0; 32768];
    rom[0x143] = 0x80;
    rom[0x100..0x103].copy_from_slice(&[0xc3, 0x00, 0x01]);
    let mut gb = Box::new(GameBoy::new(Model::from_cgb_flag(true)));
    gb.load_cart(Cartridge::from_bytes(rom));
    gb
}
fn tick(gb: &mut GameBoy, driver: &mut Driver) {
    driver.run_for_dots(gb, 256);
    gb.mmu.ppu.clear_frame_flag();
}
#[test]
fn tcp_cores_exchange_both_roles_reconnect_and_pause() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (mut a, mut b) = (machine(), machine());
    let (mut da, mut db) = (Driver::new(), Driver::new());
    for reverse in [false, true] {
        let (host, client) = if reverse { (&db, &da) } else { (&da, &db) };
        host.command(LinkCommand::Listen { port });
        client.command(LinkCommand::Connect {
            host: "127.0.0.1".into(),
            port,
        });
        let start = Instant::now();
        while !da.connected() || !db.connected() {
            da.poll(&mut a);
            db.poll(&mut b);
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{} / {}",
                da.status,
                db.status
            );
            thread::sleep(Duration::from_millis(1));
        }
        da.poll(&mut a);
        db.poll(&mut b);
        for reverse_serial in [false, true] {
            let (master, slave, dm, ds) = if reverse_serial {
                (&mut b, &mut a, &mut db, &mut da)
            } else {
                (&mut a, &mut b, &mut da, &mut db)
            };
            for fast in [false, true] {
                for double_speed in [false, true] {
                    master.cpu.double_speed = double_speed;
                    master.mmu.key1 = if double_speed { 0x80 } else { 0 };
                    for index in 0..64u8 {
                        let byte = index.wrapping_mul(73);
                        master.mmu.if_reg &= !8;
                        slave.mmu.if_reg &= !8;
                        slave.mmu.serial.write(0xff01, byte ^ 0xff);
                        slave.mmu.serial.write(0xff02, 0x80);
                        tick(slave, ds);
                        master.mmu.serial.write(0xff01, byte);
                        master
                            .mmu
                            .serial
                            .write(0xff02, if fast { 0x83 } else { 0x81 });
                        let start = Instant::now();
                        while master.mmu.serial.read(0xff02) & 0x80 != 0
                            || slave.mmu.serial.read(0xff02) & 0x80 != 0
                        {
                            for _ in 0..128 {
                                tick(master, dm);
                                tick(slave, ds);
                            }
                            assert!(start.elapsed() < Duration::from_secs(3));
                            thread::sleep(Duration::from_millis(1));
                        }
                        assert_eq!(master.mmu.serial.read(0xff01), byte ^ 0xff);
                        assert_eq!(slave.mmu.serial.read(0xff01), byte);
                        assert_ne!(master.mmu.if_reg & 8, 0);
                        assert_ne!(slave.mmu.if_reg & 8, 0);
                    }
                }
            }
        }
        da.command(LinkCommand::NotifyPause);
        let start = Instant::now();
        while !db.remote_paused() {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(1));
        }
        da.command(LinkCommand::NotifyResume);
        let start = Instant::now();
        while db.remote_paused() {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(1));
        }
        da.command(LinkCommand::Disconnect);
        let start = Instant::now();
        while da.connected() || db.connected() {
            da.poll(&mut a);
            db.poll(&mut b);
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(1));
        }
        da.poll(&mut a);
        db.poll(&mut b);
    }
}
