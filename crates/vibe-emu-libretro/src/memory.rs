//! The host may cache addresses until unload. Reset and state restore can
//! replace the entire machine, so never hand out pointers into its storage.
//! The host synchronizes reads and edits with libretro entry points.

use crate::abi::*;
use std::{cell::Cell, ffi::c_void, ptr, time::SystemTime};
use vibe_emu_core::{GameBoy, cartridge::BatteryClock, debug::Region};
use vibe_emu_frontend::achievement_memory::{EXTRA_SAVE, EXTRA_WORK, read};

/// Interior mutability keeps the frontend pointer valid across updates.
/// A separate copy lets us distinguish external edits from in-game changes.
struct Block {
    data: Vec<Cell<u8>>,
    last: Vec<u8>,
}

impl Block {
    fn new(len: usize) -> Self {
        Self {
            data: vec![Cell::new(0); len],
            last: vec![0; len],
        }
    }

    fn ptr(&self) -> *mut c_void {
        if self.data.is_empty() {
            ptr::null_mut()
        } else {
            self.data.as_ptr().cast_mut().cast()
        }
    }

    fn publish(&self) {
        for (cell, byte) in self.data.iter().zip(&self.last) {
            cell.set(*byte);
        }
    }

    fn capture(&mut self, gb: &GameBoy, address: usize) {
        let n = read(gb, address, &mut self.last);
        self.last[n..].fill(0xff);
        self.publish();
    }

    fn changed(&self) -> bool {
        self.data
            .iter()
            .map(Cell::get)
            .ne(self.last.iter().copied())
    }

    fn apply(&mut self, gb: &mut GameBoy, size: usize, len: usize, region: fn(u8) -> Region) {
        for (index, (data, previous)) in self.data[..len]
            .chunks(size)
            .zip(self.last[..len].chunks_mut(size))
            .enumerate()
        {
            if data.iter().map(Cell::get).eq(previous.iter().copied()) {
                continue;
            }
            for (byte, cell) in previous.iter_mut().zip(data) {
                *byte = cell.get();
            }
            // The buffers are allocated from the actual physical region sizes.
            // A bank hidden by the current mapper must still accept a save.
            gb.edit()
                .write_region(region(index as u8), 0, previous)
                .expect("same physical bank");
        }
    }

    fn describe(
        &self,
        out: &mut Vec<Descriptor>,
        flags: u64,
        offset: usize,
        start: usize,
        len: usize,
    ) {
        debug_assert!(offset + len <= self.last.len());
        // select == 0 asks the frontend to infer a mask from an aligned,
        // power-of-two extent. Split all other regions on these boundaries.
        let mut used = 0;
        while used < len {
            let addr = start + used;
            let n = (len - used).ilog2().min(addr.trailing_zeros());
            let size = 1 << n;
            out.push(Descriptor {
                flags,
                ptr: self.ptr(),
                offset: offset + used,
                start: addr,
                len: size,
                ..Descriptor::default()
            });
            used += size;
        }
    }
}

pub struct Memory {
    rom: Block,
    work: Block,
    video: Block,
    save: Block,
    ram_len: usize,
    battery: bool,
    clock: Block,
    upper: Block,
}

impl Memory {
    pub fn new(gb: &GameBoy) -> Self {
        let cart = gb.cartridge().expect("loaded game");
        let color = gb.inspect().region(Region::WorkRam(2)).is_some();
        let clock_len = gb
            .export_battery(SystemTime::now())
            .and_then(|b| b.rtc)
            .map_or(0, |c| c.len());
        let mut memory = Self {
            rom: Block::new(0x8000),
            work: Block::new(if color { 0x8000 } else { 0x2000 }),
            video: Block::new(if color { 0x4000 } else { 0x2000 }),
            save: Block::new(cart.ram_and_flash().len()),
            ram_len: cart.ram().len(),
            battery: cart.has_battery(),
            clock: Block::new(clock_len),
            upper: Block::new(0x200),
        };
        memory.refresh(gb);
        memory
    }

    pub fn get(&self, id: u32) -> (*mut c_void, usize) {
        let block = match id {
            SAVE if self.battery => &self.save,
            RTC => &self.clock,
            SYSTEM => &self.work,
            VIDEO => &self.video,
            _ => return (ptr::null_mut(), 0),
        };
        (block.ptr(), block.data.len())
    }

    pub fn descriptors(&self) -> Vec<Descriptor> {
        let mut map = Vec::new();
        self.rom.describe(&mut map, CONST, 0, 0, 0x8000);
        self.video.describe(&mut map, VIDEO_RAM, 0, 0x8000, 0x2000);
        let ram = self.ram_len.min(16 * 0x2000);
        self.save
            .describe(&mut map, SAVE_RAM, 0, 0xa000, ram.min(0x2000));
        self.work.describe(&mut map, SYSTEM_RAM, 0, 0xc000, 0x2000);
        self.work.describe(&mut map, SYSTEM_RAM, 0, 0xe000, 0x1e00);
        self.upper.describe(&mut map, VIDEO_RAM, 0, 0xfe00, 0xa0);
        self.upper.describe(&mut map, 0, 0x100, 0xff00, 0x80);
        self.upper
            .describe(&mut map, SYSTEM_RAM, 0x180, 0xff80, 0x7f);
        self.upper.describe(&mut map, 0, 0x1ff, 0xffff, 1);
        if self.work.last.len() > 0x2000 {
            self.work
                .describe(&mut map, SYSTEM_RAM, 0x2000, EXTRA_WORK, 0x6000);
        }
        if ram > 0x2000 {
            self.save
                .describe(&mut map, SAVE_RAM, 0x2000, EXTRA_SAVE, ram - 0x2000);
        }
        map
    }

    /// Apply host saves before execution, reset or a requested checkpoint.
    /// A missing or malformed RTC file must never discard valid SRAM.
    pub fn import(&mut self, gb: &mut GameBoy) {
        self.work
            .apply(gb, 0x1000, self.work.last.len(), Region::WorkRam);
        self.video
            .apply(gb, 0x2000, self.video.last.len(), Region::VideoRam);
        // MBC6 flash follows SRAM in SAVE but is no CartridgeRam region. Import
        // the whole save when the host replaces flash. Otherwise only patch SRAM.
        let flash = self.save.data[self.ram_len..].iter().map(Cell::get);
        if flash.ne(self.save.last[self.ram_len..].iter().copied()) {
            for (byte, cell) in self.save.last.iter_mut().zip(&self.save.data) {
                *byte = cell.get();
            }
            gb.import_sav(&self.save.last, BatteryClock::Emulated)
                .expect("same cartridge save size");
        } else {
            self.save
                .apply(gb, 0x2000, self.ram_len, Region::CartridgeRam);
        }
        if self.clock.changed() {
            let now = SystemTime::now();
            if let Some(mut image) = gb.export_battery(now) {
                image.rtc = Some(self.clock.data.iter().map(Cell::get).collect());
                let _ = gb.import_battery(&image, BatteryClock::CatchUpTo(now));
            }
            self.refresh_clock(gb);
        }
    }

    fn refresh_clock(&mut self, gb: &GameBoy) {
        if !self.clock.last.is_empty()
            && let Some(clock) = gb.export_battery(SystemTime::now()).and_then(|b| b.rtc)
        {
            self.clock.last.copy_from_slice(&clock);
            self.clock.publish();
        }
    }

    pub fn refresh(&mut self, gb: &GameBoy) {
        self.rom.capture(gb, 0);
        self.upper.capture(gb, 0xfe00);
        read(gb, 0xc000, &mut self.work.last[..0x2000]);
        read(gb, EXTRA_WORK, &mut self.work.last[0x2000..]);
        self.work.publish();
        read(gb, 0x8000, &mut self.video.last[..0x2000]);
        if let Some(bank) = gb.inspect().region(Region::VideoRam(1)) {
            self.video.last[0x2000..].copy_from_slice(bank);
        }
        self.video.publish();
        self.save
            .last
            .copy_from_slice(gb.cartridge().unwrap().ram_and_flash());
        self.save.publish();
        self.refresh_clock(gb);
    }
}
