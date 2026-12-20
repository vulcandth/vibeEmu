use crate::ui::snapshot::UiSnapshot;
use std::collections::{HashMap, HashSet};

/// Inferred instruction boundaries for memory highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    /// No information yet; treat as data for rendering.
    Unknown,
    /// Start of an instruction.
    CodeStart { len: u8 },
    /// Bytes that are part of an instruction body (not an instruction boundary).
    CodeBody,
    /// Known data (non-code).
    Data,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExecutedInstruction {
    pub bank: u16,
    pub addr: u16,
    pub len: u8,
}

/// Inferred instructions and explicit data marks are independent. Clearing a
/// mark should reveal previous observations, including recorded execution.
#[derive(Debug, Default, Clone)]
pub struct CodeDataTracker {
    mapping: Option<(u16, u16)>,
    banks: HashMap<u16, Vec<CellKind>>,
    observed_entrypoints: HashSet<(u16, u16)>,
    // Index by physical ROM bank and offset, even when mapped into ROM0.
    data: HashMap<u16, Vec<bool>>,
}

impl CodeDataTracker {
    pub fn note_executed(&mut self, executed: impl IntoIterator<Item = ExecutedInstruction>) {
        for e in executed {
            if is_rom_addr(e.addr) {
                self.mark_code(e.bank, e.addr, e.len);
                self.observe_entrypoint(e.bank, e.addr);
            }
        }
    }

    pub fn mark_data(&mut self, bank: u16, start: u16, end: u16, marked: bool) {
        let indices = usize::from(start & 0x3fff)..=usize::from(end & 0x3fff);
        if marked {
            let data = self.data.entry(bank).or_insert_with(|| vec![false; 0x4000]);
            data[indices].fill(true);
        } else if let Some(data) = self.data.get_mut(&bank) {
            data[indices].fill(false);
            if !data.contains(&true) {
                self.data.remove(&bank);
            }
        }
        self.mapping = None;
    }

    pub fn is_data(&self, bank: u16, addr: u16) -> bool {
        self.data
            .get(&bank)
            .is_some_and(|data| data[usize::from(addr & 0x3fff)])
    }

    pub fn observe_entrypoint(&mut self, bank: u16, addr: u16) -> bool {
        let inserted = self.observed_entrypoints.insert((bank, addr));
        if !inserted {
            return false;
        }

        self.mapping = None;
        true
    }

    pub fn kind_at(&self, addr: u16, active_rom_bank: u16) -> CellKind {
        if addr < 0x8000 {
            let idx = usize::from(addr & 0x3fff);
            return self
                .banks
                .get(&active_rom_bank)
                .and_then(|cells| cells.get(idx))
                .copied()
                .unwrap_or(CellKind::Unknown);
        }

        CellKind::Data
    }

    pub fn code_len_at(&self, addr: u16, active_rom_bank: u16) -> Option<u8> {
        match self.kind_at(addr, active_rom_bank) {
            CellKind::CodeStart { len } if len != 0 => Some(len),
            _ => None,
        }
    }

    pub fn ensure_up_to_date(&mut self, snapshot: &UiSnapshot) {
        let Some(mem) = snapshot.debugger.mem_image.as_deref().map(|m| m.as_slice()) else {
            self.mapping = None;
            self.banks.clear();
            return;
        };

        // Always observe the current PC (and vectors) as a seed. If this introduces a new
        // entrypoint, we rebuild even when the mapper state hasn't changed.
        self.observe_common_entrypoints(snapshot);

        let active_bank = snapshot.debugger.active_rom_bank;
        let lower_bank = snapshot.debugger.lower_rom_bank;
        let mapped = |addr| {
            if addr < 0x4000 {
                lower_bank
            } else {
                active_bank
            }
        };
        let mapping = (lower_bank, active_bank);
        if self.mapping == Some(mapping) {
            return;
        }
        self.mapping = Some(mapping);

        let mut work: Vec<(u16, u16)> = Vec::new();
        let mut queued: HashSet<(u16, u16)> = HashSet::new();

        for &(bank, addr) in &self.observed_entrypoints {
            if (bank == mapped(addr)) && queued.insert((bank, addr)) {
                work.push((bank, addr));
            }
        }

        while let Some((bank, start)) = work.pop() {
            if !is_rom_addr(start) {
                continue;
            }

            // For ROMX addresses we can only analyze the *active* bank, since mem is a mapped view.
            if bank != mapped(start) {
                continue;
            }

            let mut pc = start;
            let mut steps = 0u32;
            while steps < 0x2000 {
                steps += 1;

                if !is_rom_addr(pc) {
                    break;
                }

                let bank = mapped(pc);
                if self.is_data(bank, pc) {
                    break;
                }

                let (existing_len, already_boundary) = match self.kind_at(pc, bank) {
                    CellKind::CodeStart { len } => (len.max(1), true),
                    CellKind::CodeBody => break,
                    _ => (0, false),
                };

                let opcode = mem.get(pc as usize).copied().unwrap_or(0x00);
                let len = if already_boundary {
                    existing_len
                } else {
                    sm83_instr_len(opcode)
                };

                self.mark_code(bank, pc, len);
                let flows = flow_edges(pc, opcode, mem, len);
                if let Some(target) = flows.jump_target {
                    let target_bank = mapped(target);
                    if queued.insert((target_bank, target)) {
                        work.push((target_bank, target));
                    }
                }
                if let Some(target) = flows.call_target {
                    let target_bank = mapped(target);
                    if queued.insert((target_bank, target)) {
                        work.push((target_bank, target));
                    }
                }

                if flows.stop_linear {
                    break;
                }

                pc = pc.wrapping_add(len as u16);
            }
        }
    }

    fn observe_common_entrypoints(&mut self, snapshot: &UiSnapshot) {
        let active_bank = snapshot.debugger.active_rom_bank;

        // Cartridge entrypoint (ROM0). After the boot ROM, execution continues at $0100.
        let _ = self.observe_entrypoint(snapshot.debugger.lower_rom_bank, 0x0100);

        // Current PC as an execution hint.
        let pc = snapshot.cpu.pc;
        let bank = if pc < 0x4000 {
            snapshot.debugger.lower_rom_bank
        } else {
            active_bank
        };
        let _ = self.observe_entrypoint(bank, pc);
    }

    fn mark_code(&mut self, bank: u16, addr: u16, len: u8) {
        let len = len.max(1);

        let current = self.kind_at(addr, bank);
        if !matches!(current, CellKind::CodeStart { .. }) {
            self.set_cell(bank, addr, CellKind::CodeStart { len });
        }

        for i in 1..len {
            let a = addr.wrapping_add(i as u16);
            if a >= 0x8000 {
                break;
            }

            let cur = self.kind_at(a, bank);
            if matches!(cur, CellKind::Unknown | CellKind::Data) {
                self.set_cell(bank, a, CellKind::CodeBody);
            }
        }
    }

    fn set_cell(&mut self, bank: u16, addr: u16, kind: CellKind) {
        if addr < 0x8000 {
            let idx = usize::from(addr & 0x3fff);
            let bank_cells = self
                .banks
                .entry(bank)
                .or_insert_with(|| vec![CellKind::Unknown; 0x4000]);
            if let Some(cell) = bank_cells.get_mut(idx) {
                *cell = kind;
            }
        }
    }
}

fn is_rom_addr(addr: u16) -> bool {
    addr <= 0x7FFF
}

#[derive(Debug, Clone, Copy, Default)]
struct Flow {
    stop_linear: bool,
    jump_target: Option<u16>,
    call_target: Option<u16>,
}

fn read_u16_le(mem: &[u8], addr: u16) -> u16 {
    let lo = mem.get(addr as usize).copied().unwrap_or(0);
    let hi = mem.get(addr.wrapping_add(1) as usize).copied().unwrap_or(0);
    u16::from_le_bytes([lo, hi])
}

pub fn sm83_instr_len(opcode: u8) -> u8 {
    match opcode {
        0xCB => 2,

        // 3-byte (imm16)
        0x01 | 0x08 | 0x11 | 0x21 | 0x31 | 0xC2 | 0xC3 | 0xC4 | 0xCA | 0xCC | 0xCD | 0xD2
        | 0xD4 | 0xDA | 0xDC | 0xEA | 0xFA => 3,

        // 2-byte (imm8 / rel8)
        0x06 | 0x0E | 0x10 | 0x16 | 0x18 | 0x1E | 0x20 | 0x26 | 0x28 | 0x2E | 0x30 | 0x36
        | 0x38 | 0x3E | 0xC6 | 0xCE | 0xD6 | 0xDE | 0xE0 | 0xE6 | 0xE8 | 0xEE | 0xF0 | 0xF6
        | 0xF8 | 0xFE => 2,

        _ => 1,
    }
}

fn flow_edges(pc: u16, opcode: u8, mem: &[u8], len: u8) -> Flow {
    let mut out = Flow::default();

    match opcode {
        // Unconditional JP a16
        0xC3 => {
            let target = read_u16_le(mem, pc.wrapping_add(1));
            if is_rom_addr(target) {
                out.jump_target = Some(target);
            }
            out.stop_linear = true;
        }
        // Conditional JP a16 (keep linear + follow target)
        0xC2 | 0xCA | 0xD2 | 0xDA => {
            let target = read_u16_le(mem, pc.wrapping_add(1));
            if is_rom_addr(target) {
                out.jump_target = Some(target);
            }
        }
        // JR r8 (unconditional)
        0x18 => {
            let off = mem.get(pc.wrapping_add(1) as usize).copied().unwrap_or(0) as i8;
            let target = pc.wrapping_add(len as u16).wrapping_add(off as i16 as u16);
            if is_rom_addr(target) {
                out.jump_target = Some(target);
            }
            out.stop_linear = true;
        }
        // JR cc,r8
        0x20 | 0x28 | 0x30 | 0x38 => {
            let off = mem.get(pc.wrapping_add(1) as usize).copied().unwrap_or(0) as i8;
            let target = pc.wrapping_add(len as u16).wrapping_add(off as i16 as u16);
            if is_rom_addr(target) {
                out.jump_target = Some(target);
            }
        }
        // CALL a16
        0xCD => {
            let target = read_u16_le(mem, pc.wrapping_add(1));
            if is_rom_addr(target) {
                out.call_target = Some(target);
            }
        }
        // CALL cc,a16
        0xC4 | 0xCC | 0xD4 | 0xDC => {
            let target = read_u16_le(mem, pc.wrapping_add(1));
            if is_rom_addr(target) {
                out.call_target = Some(target);
            }
        }
        // RST vectors
        0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
            let vec = (opcode & 0x38) as u16;
            out.call_target = Some(vec);
        }
        // RET / RETI
        0xC9 | 0xD9 => {
            out.stop_linear = true;
        }
        // JP (HL)
        0xE9 => {
            out.stop_linear = true;
        }
        _ => {}
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_vectors_and_marks_simple_flow_as_code() {
        let mut snap = UiSnapshot::default();
        snap.debugger.paused = true;
        snap.debugger.active_rom_bank = 1;
        snap.cpu.pc = 0x0100;

        // Minimal ROM0 with a JP $0103 at the cartridge entrypoint.
        let mut mem = Box::new([0u8; 0x10000]);
        mem[0x0100] = 0xC3;
        mem[0x0101] = 0x03;
        mem[0x0102] = 0x01;
        mem[0x0103] = 0x00;
        snap.debugger.mem_image = Some(mem);

        let mut tracker = CodeDataTracker::default();
        tracker.ensure_up_to_date(&snap);

        let active_bank = snap.debugger.lower_rom_bank;

        assert!(matches!(
            tracker.kind_at(0x0100, active_bank),
            CellKind::CodeStart { .. }
        ));
        assert!(matches!(
            tracker.kind_at(0x0101, active_bank),
            CellKind::CodeBody
        ));
        assert!(matches!(
            tracker.kind_at(0x0103, active_bank),
            CellKind::CodeStart { .. }
        ));
    }
}
