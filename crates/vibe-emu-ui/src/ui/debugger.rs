use crate::ui::{
    code_data::{CodeDataTracker, ExecutedInstruction},
    condition::Condition,
    snapshot::{RomWindow, UiSnapshot},
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};
use vibe_emu_core::watchpoints::{WatchpointHit, WatchpointTrigger};

use vibe_emu_core::gameboy::BankMatch;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BreakpointSpec {
    pub bank: BankMatch,
    pub addr: u16,
}

impl BreakpointSpec {
    pub(crate) fn mapped(self, snapshot: &UiSnapshot) -> bool {
        self.bank == BankMatch::Any || self.bank == snapshot.breakpoint_bank(self.addr)
    }

    pub(crate) fn preview(self, snapshot: &UiSnapshot) -> Option<RomWindow> {
        match self.bank {
            BankMatch::Rom(bank) if !self.mapped(snapshot) => snapshot.rom_window(bank, self.addr),
            _ => None,
        }
    }

    pub(crate) fn inspectable(self, snapshot: &UiSnapshot) -> bool {
        self.mapped(snapshot) || self.preview(snapshot).is_some()
    }

    pub(crate) fn unavailable(self) -> String {
        match self.bank {
            BankMatch::Rom(bank) => format!("No ROM data at {bank:02X}:{:04X}.", self.addr),
            _ => format!(
                "Bank {:02X} is not mapped at ${:04X}.",
                self.bank, self.addr
            ),
        }
    }
}

#[derive(Default, Debug, Clone)]
struct Options {
    enabled: bool,
    condition: Option<Condition>,
}

/// Only enabled rules are forwarded to the worker. Temporary run targets
/// have their own lifetime and are independent of these conditions.
#[derive(Clone, Debug)]
pub(crate) struct BreakpointRule {
    pub point: BreakpointSpec,
    pub condition: Option<Condition>,
}

impl From<BreakpointSpec> for BreakpointRule {
    fn from(point: BreakpointSpec) -> Self {
        Self {
            point,
            condition: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebuggerPauseReason {
    Manual,
    /// Entering the debugger or following a link to code stops the CPU.
    Inspection,
    /// Link protocol resumes only release pauses created by the peer.
    Remote,
    Step,
    Frame,
    Capture,
    Fault,
    Breakpoint {
        bank: BankMatch,
        addr: u16,
    },
    Watchpoint {
        id: u32,
        trigger: WatchpointTrigger,
        addr: u16,
        value: Option<u8>,
        pc: Option<u16>,
    },
}

impl DebuggerPauseReason {
    /// Never release a user or link pause by clicking the game. A locked
    /// CPU needs an explicit recovery action before it can continue.
    pub(crate) fn resume_on_picture_click(self) -> bool {
        matches!(
            self,
            Self::Inspection
                | Self::Breakpoint { .. }
                | Self::Watchpoint { .. }
                | Self::Step
                | Self::Frame
                | Self::Capture
        )
    }

    pub(crate) fn is_exception(self) -> bool {
        matches!(self, Self::Watchpoint { id, .. } if crate::exceptions::kind(id).is_some())
    }
}

impl From<&WatchpointHit> for DebuggerPauseReason {
    fn from(hit: &WatchpointHit) -> Self {
        Self::Watchpoint {
            id: hit.id,
            trigger: hit.trigger,
            addr: hit.addr,
            value: hit.value,
            pc: hit.pc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DisassemblyMapping {
    rom: [Option<u16>; 3],
    boot: bool,
    color: bool,
    vram: u8,
    sram: [u8; 2],
    wram: u8,
}

// Cache the virtual list, not the decoded text. Changes to RAM, mapping or
// manual alignment can create new rows even when the PC has not moved.
#[derive(Clone, Debug)]
struct DisassemblyIndex {
    image: Box<[u8]>,
    mapping: DisassemblyMapping,
    anchors: [u16; 3],
    rows: std::sync::Arc<[(u16, bool)]>,
}

// A manual selection (including *:addr) carries its own bank. A stop at a
// watchpoint origin needs the machine's mapping once the snapshot arrives.
#[derive(Clone, Copy, Debug)]
enum ScrollTo {
    Pc,
    Origin(u16),
    Selection(BreakpointSpec),
}

#[derive(Debug, Default, Clone)]
pub struct DebuggerState {
    breakpoints: BTreeMap<BreakpointSpec, Options>,
    cursor: Option<BreakpointSpec>,
    history: Vec<BreakpointSpec>,
    index: Option<DisassemblyIndex>,
    pub focus_address: bool,
    sym: Option<RgbdsSymbols>,
    sym_path: Option<PathBuf>,
    status_line: Option<String>,
    pending_scroll: Option<ScrollTo>,
    pause_reason: Option<DebuggerPauseReason>,
    code_data: CodeDataTracker,
    pending_breakpoints_sync: bool,
}

impl DebuggerState {
    pub fn note_executed_instructions(&mut self, events: &[ExecutedInstruction]) {
        self.code_data.note_executed(events.iter().copied());
    }

    pub fn set_pause_reason(&mut self, reason: DebuggerPauseReason) {
        self.pause_reason = Some(reason);
        if reason != DebuggerPauseReason::Manual {
            self.status_line = None;
        }
        // An access can stop *after* an instruction. Keep its origin visible,
        // even if it branched. Interrupt-entry cycles have no instruction PC.
        self.pending_scroll = Some(match reason {
            DebuggerPauseReason::Breakpoint { bank, addr } => {
                ScrollTo::Selection(BreakpointSpec { bank, addr })
            }
            DebuggerPauseReason::Watchpoint { pc: Some(pc), .. } => ScrollTo::Origin(pc),
            _ => ScrollTo::Pc,
        });
    }

    /// Reset, restore and PC edits invalidate the old location. Keep an
    /// explicit user or link pause, even when reset finishes on the worker.
    pub fn pause_after_reposition(&self) -> DebuggerPauseReason {
        match self.pause_reason {
            Some(reason @ (DebuggerPauseReason::Manual | DebuggerPauseReason::Remote)) => reason,
            _ => DebuggerPauseReason::Inspection,
        }
    }

    pub fn repositioned(&mut self) {
        self.set_pause_reason(self.pause_after_reposition());
    }

    pub fn request_scroll_to_pc(&mut self) {
        self.pending_scroll = Some(ScrollTo::Pc);
    }

    pub fn request_scroll_to_cursor(&mut self) {
        self.pending_scroll = self.cursor.map(ScrollTo::Selection);
    }

    pub fn has_pending_target(&self) -> bool {
        matches!(
            self.pending_scroll,
            Some(ScrollTo::Origin(_) | ScrollTo::Selection(_))
        )
    }

    /// Resolve a stop against the fresh snapshot only once, so the keyboard
    /// and the highlight always act on exactly the same logical location.
    pub fn take_pending_scroll(&mut self, snapshot: &UiSnapshot) -> Option<u16> {
        let requested = self.pending_scroll.take()?;
        let mapped = |addr| BreakpointSpec {
            addr,
            bank: snapshot.breakpoint_bank(addr),
        };
        let point = match requested {
            ScrollTo::Selection(bp) if bp.inspectable(snapshot) => bp,
            ScrollTo::Origin(addr) => mapped(addr),
            _ => mapped(snapshot.cpu.pc),
        };
        self.cursor = Some(point);
        Some(point.addr)
    }

    pub fn watchpoint_origin(&self) -> Option<u16> {
        match self.pause_reason {
            Some(DebuggerPauseReason::Watchpoint { pc, .. }) => pc,
            _ => None,
        }
    }

    pub fn resume(&mut self) {
        self.pause_reason = None;
    }

    pub fn take_breakpoint_update(&mut self) -> Option<Vec<BreakpointRule>> {
        std::mem::take(&mut self.pending_breakpoints_sync).then(|| {
            self.breakpoints
                .iter()
                .filter(|(_, slot)| slot.enabled)
                .map(|(&point, slot)| BreakpointRule {
                    point,
                    condition: slot.condition.clone(),
                })
                .collect()
        })
    }

    pub fn load_symbols_for_rom_path(&mut self, rom_path: Option<&Path>) {
        // A new machine must not inherit inferred code boundaries from the last ROM.
        self.code_data = CodeDataTracker::default();
        self.index = None;
        self.cursor = None;
        self.history.clear();
        self.pause_reason = None;
        self.request_scroll_to_pc();
        let Some(rom_path) = rom_path else {
            self.sym = None;
            self.sym_path = None;
            return;
        };

        let sym_path = rom_path.with_extension("sym");
        self.read_symbols(sym_path);
    }

    fn read_symbols(&mut self, path: PathBuf) {
        self.index = None;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match fs::read_to_string(&path) {
            Ok(text) => match RgbdsSymbols::parse(&text) {
                Ok(sym) => {
                    self.status_line = Some(format!(
                        "{} from {name}",
                        crate::desktop::count(sym.by_name.len(), "symbol", "symbols")
                    ));
                    self.sym = Some(sym);
                }
                Err(e) => {
                    self.sym = None;
                    self.status_line = Some(format!("Could not parse {name}: {e}"));
                }
            },
            Err(e) => {
                self.sym = None;
                self.status_line = Some(if e.kind() == std::io::ErrorKind::NotFound {
                    format!("No symbols • {name} not found")
                } else {
                    format!("Could not read {name}: {e}")
                });
            }
        }
        self.sym_path = Some(path);
    }

    pub fn status_line(&self) -> Option<&str> {
        self.status_line.as_deref()
    }

    pub fn pause_reason(&self) -> Option<DebuggerPauseReason> {
        self.pause_reason
    }

    pub fn add_breakpoint(&mut self, bp: BreakpointSpec) {
        let slot = self.breakpoints.entry(bp).or_default();
        self.pending_breakpoints_sync |= !slot.enabled;
        slot.enabled = true;
    }

    pub fn condition(&self, bp: &BreakpointSpec) -> Option<&str> {
        self.breakpoints
            .get(bp)?
            .condition
            .as_ref()
            .map(Condition::text)
    }

    /// An edit is applied as one change, so a failed edit can never make an
    /// existing breakpoint unconditional or accidentally re-enable it.
    pub fn set_condition(&mut self, bp: BreakpointSpec, condition: Option<Condition>) {
        let slot = self.breakpoints.entry(bp).or_insert_with(|| Options {
            enabled: true,
            condition: None,
        });
        slot.condition = condition;
        self.pending_breakpoints_sync = true;
    }

    pub fn remove_breakpoint(&mut self, bp: &BreakpointSpec) {
        if self.breakpoints.remove(bp).is_some() {
            self.pending_breakpoints_sync = true;
        }
    }

    pub fn toggle_breakpoint(&mut self, bp: BreakpointSpec) {
        let slot = self.breakpoints.entry(bp).or_default();
        slot.enabled = !slot.enabled;
        self.pending_breakpoints_sync = true;
    }

    pub fn clear_breakpoints(&mut self) {
        if !self.breakpoints.is_empty() {
            self.breakpoints.clear();
            self.pending_breakpoints_sync = true;
        }
    }

    pub fn has_breakpoint(&self, bp: &BreakpointSpec) -> Option<bool> {
        self.breakpoints.get(bp).map(|slot| slot.enabled)
    }

    pub fn all_breakpoints(&self) -> impl Iterator<Item = (&BreakpointSpec, &bool)> {
        self.breakpoints
            .iter()
            .map(|(bp, slot)| (bp, &slot.enabled))
    }

    pub fn set_cursor(&mut self, bp: BreakpointSpec) {
        self.cursor = Some(bp);
    }

    pub fn cursor(&self) -> Option<BreakpointSpec> {
        self.cursor
    }

    pub fn lookup_symbol(&self, name: &str) -> Option<(u16, u16)> {
        self.sym.as_ref()?.resolve_input(name)
    }

    pub fn first_label_for(&self, bank: u16, addr: u16) -> Option<&str> {
        self.sym.as_ref()?.first_label_for(bank, addr)
    }

    pub fn mapped_label(&self, snapshot: &UiSnapshot, addr: u16) -> Option<&str> {
        let symbols = self.symbols()?;
        snapshot
            .symbol_banks(addr)
            .find_map(|bank| symbols.first_label_for(bank, addr))
    }

    /// Every bank covered by the rule must refer to the same label.
    /// A wildcard in a switchable region also matches other mappings.
    pub fn breakpoint_label(&self, bp: BreakpointSpec) -> String {
        let mut label = format!("{:02X}:{:04X}", bp.bank, bp.addr);
        let bank = match (bp.bank, bp.addr) {
            (BankMatch::Rom(bank), 0..=0x7fff) => Some(bank),
            (BankMatch::Any, 0xc000..=0xcfff | 0xe000..=0xefff | 0xfe00..=0xffff) => Some(0),
            _ => None,
        };
        if let Some(symbol) = bank.and_then(|n| self.first_label_for(n, bp.addr)) {
            label.push_str("  ");
            label.push_str(symbol);
        }
        label
    }

    pub fn parse_breakpoint_input(
        &self,
        input: &str,
        snapshot: &UiSnapshot,
    ) -> Option<BreakpointSpec> {
        parse_breakpoint_input(input, snapshot, self.sym.as_ref()).ok()
    }

    pub fn resolve_address(
        &self,
        input: &str,
        snapshot: &UiSnapshot,
    ) -> Result<BreakpointSpec, String> {
        let point = parse_breakpoint_input(input, snapshot, self.sym.as_ref())?;
        if !point.inspectable(snapshot) {
            return Err(point.unavailable());
        }
        Ok(point)
    }

    pub fn go_to(&mut self, point: BreakpointSpec, snapshot: &UiSnapshot) -> bool {
        if !point.inspectable(snapshot) {
            self.status_line = Some(point.unavailable());
            return false;
        }
        let previous = self.cursor.unwrap_or_else(|| BreakpointSpec {
            bank: snapshot.breakpoint_bank(snapshot.cpu.pc),
            addr: snapshot.cpu.pc,
        });
        if previous != point && self.history.last() != Some(&previous) {
            if self.history.len() == 64 {
                self.history.remove(0);
            }
            self.history.push(previous);
        }
        self.status_line = None;
        self.cursor = Some(point);
        self.request_scroll_to_cursor();
        true
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn go_back(&mut self, snapshot: &UiSnapshot) {
        while let Some(previous) = self.history.pop() {
            if previous.inspectable(snapshot) {
                self.cursor = Some(previous);
                self.request_scroll_to_cursor();
                self.status_line = None;
                break;
            }
        }
    }

    pub fn goto_address(&mut self, input: &str, snapshot: &UiSnapshot) -> bool {
        match parse_breakpoint_input(input, snapshot, self.sym.as_ref()) {
            Ok(point) => self.go_to(point, snapshot),
            Err(message) => {
                self.status_line = Some(message);
                false
            }
        }
    }

    pub fn reload_symbols(&mut self) {
        if let Some(path) = self.sym_path.clone() {
            self.read_symbols(path);
        }
    }

    pub fn set_status(&mut self, status: String) {
        self.status_line = Some(status);
    }

    /// Apply a session-only display annotation. A selection must live entirely
    /// within one visible ROM window. Boot overlays and RAM are excluded.
    pub fn mark_data(&mut self, snap: &UiSnapshot, start: u16, end: u16, marked: bool) -> bool {
        let Some(bank) = snap.rom_range_bank(start, end) else {
            return false;
        };
        self.code_data.mark_data(snap, bank, start, end, marked);
        self.index = None;
        true
    }

    pub fn is_data(&self, snap: &UiSnapshot, addr: u16) -> bool {
        matches!(snap.breakpoint_bank(addr), BankMatch::Rom(bank) if self.code_data.is_data(bank, addr))
    }

    /// A multi-byte opcode truncated by a data boundary must not appear to
    /// consume bytes from the table, even if its first byte was unmarked.
    pub fn display_data(&self, snap: &UiSnapshot, addr: u16, opcode: u8) -> bool {
        if addr >= 0x8000 {
            return false;
        }
        let size = u16::from(super::code_data::sm83_instr_len(opcode));
        (addr..addr + size).any(|a| self.is_data(snap, a))
    }

    pub fn disassembly_rows(
        &mut self,
        snapshot: &UiSnapshot,
        image: &[u8],
        anchors: [u16; 3],
    ) -> std::sync::Arc<[(u16, bool)]> {
        let dbg = &snapshot.debugger;
        let mapping = DisassemblyMapping {
            rom: dbg.rom_windows(),
            boot: dbg.boot_mapped,
            color: dbg.cgb_mode,
            vram: dbg.vram_bank,
            sram: [dbg.ram_bank(0xa000), dbg.ram_bank(0xb000)],
            wram: dbg.wram_bank,
        };
        if let Some(index) = &self.index
            && index.mapping == mapping
            && index.anchors == anchors
            && index.image.as_ref() == image
        {
            return index.rows.clone();
        }
        let addresses = super::disasm::instruction_addresses(image, &anchors, |addr, byte| {
            self.display_data(snapshot, addr, byte)
        });
        let mut rows = Vec::with_capacity(addresses.len());
        for addr in addresses {
            if self.mapped_label(snapshot, addr).is_some() {
                rows.push((addr, true));
            }
            rows.push((addr, false));
        }
        let index = DisassemblyIndex {
            mapping,
            anchors,
            image: image.into(),
            rows: rows.into(),
        };
        let result = index.rows.clone();
        self.index = Some(index);
        result
    }

    pub fn prepare_code_colors(&mut self, snapshot: &UiSnapshot) {
        self.code_data.ensure_up_to_date(snapshot);
    }

    /// Only color bytes identified as code by execution/flow analysis. Unknown
    /// data stays neutral rather than pretending every memory byte is an opcode.
    pub fn memory_byte_role(&self, snapshot: &UiSnapshot, addr: u16) -> super::highlight::Role {
        let Some(mem) = &snapshot.debugger.mem_image else {
            return super::highlight::Role::Plain;
        };
        if self.is_data(snapshot, addr) {
            return super::highlight::Role::Plain;
        }
        for offset in 0..3u16 {
            let start = addr.wrapping_sub(offset);
            let BankMatch::Rom(bank) = snapshot.breakpoint_bank(start) else {
                continue;
            };
            if !self.display_data(snapshot, start, mem[start as usize])
                && self
                    .code_data
                    .code_len_at(start, bank)
                    .is_some_and(|len| u16::from(len) > offset)
            {
                return super::highlight::byte_role(mem[start as usize], offset as usize);
            }
        }
        super::highlight::Role::Plain
    }

    pub fn symbols(&self) -> Option<&RgbdsSymbols> {
        self.sym.as_ref()
    }
}

fn parse_breakpoint_input(
    input: &str,
    snapshot: &UiSnapshot,
    sym: Option<&RgbdsSymbols>,
) -> Result<BreakpointSpec, String> {
    let trimmed = input.trim();
    let unknown = || format!("Unknown symbol or address: {input}");

    // The core can constrain code breakpoints to a ROM bank. In RAM it
    // compares the CPU address only. Reject a different RAM mapping so a
    // name cannot send the user to unrelated code in the current bank.
    let banked = |bank: u16, addr: u16| {
        let bank = if addr < 0x8000 {
            BankMatch::Rom(bank)
        } else if snapshot.symbol_banks(addr).any(|n| n == bank) {
            BankMatch::Any
        } else {
            return Err(format!("Bank {bank:02X} is not mapped at ${addr:04X}."));
        };
        Ok(BreakpointSpec { bank, addr })
    };

    if let Some((bank, addr)) = trimmed.split_once(':') {
        let addr = super::address::address(addr).ok_or_else(unknown)?;
        let bank = match bank.trim() {
            "*" => BankMatch::Any,
            s if s.eq_ignore_ascii_case("boot") && matches!(addr, 0..=0xff | 0x200..=0x8ff) => {
                BankMatch::Boot
            }
            _ => return banked(super::address::hex_word(bank).ok_or_else(unknown)?, addr),
        };
        return Ok(BreakpointSpec { bank, addr });
    }

    if let Some((bank, addr)) = sym.and_then(|s| s.resolve_input(trimmed)) {
        return banked(bank, addr);
    }

    let addr = super::address::address(trimmed).ok_or_else(unknown)?;
    let bank = snapshot.breakpoint_bank(addr);
    Ok(BreakpointSpec { bank, addr })
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Symbol {
    pub name: String,
    pub bank: u16,
    pub addr: u16,
}

impl Symbol {
    pub(crate) fn exact_index(rows: &[Self], name: &str) -> Option<usize> {
        rows.iter()
            .take_while(|s| s.name.len() == name.len())
            .position(|s| s.name == name)
    }
}

#[derive(Debug, Default, Clone)]
pub struct RgbdsSymbols {
    by_bank_addr: BTreeMap<(u16, u16), Vec<String>>,
    // Sorted at load time. All case variants and longer prefixes form
    // one contiguous slice, even for a large disassembly's .sym file.
    pub(super) by_name: std::sync::Arc<[Symbol]>,
}

fn folded(text: &str) -> impl Iterator<Item = u8> {
    text.bytes().map(|b| b.to_ascii_lowercase())
}

impl RgbdsSymbols {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Self::default();
        let mut names = HashMap::new();

        for (line_no, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }

            let mut fields = line.split_whitespace();
            let (Some(lhs), Some(name)) = (fields.next(), fields.next()) else {
                continue;
            };
            let Some((bank_s, addr_s)) = lhs.split_once(':') else {
                continue;
            };

            let bank = u16::from_str_radix(bank_s, 16)
                .map_err(|e| format!("line {}: invalid bank '{bank_s}': {e}", line_no + 1))?;
            let addr = u16::from_str_radix(addr_s, 16)
                .map_err(|e| format!("line {}: invalid addr '{addr_s}': {e}", line_no + 1))?;

            if name.starts_with(';') {
                continue;
            }

            out.by_bank_addr
                .entry((bank, addr))
                .or_default()
                .push(name.to_string());
            names.insert(name, (bank, addr));
        }

        let mut by_name: Vec<_> = names
            .into_iter()
            .map(|(name, (bank, addr))| Symbol {
                name: name.to_owned(),
                bank,
                addr,
            })
            .collect();
        by_name.sort_unstable_by(|a, b| {
            folded(&a.name)
                .cmp(folded(&b.name))
                .then_with(|| a.name.cmp(&b.name))
        });
        out.by_name = by_name.into();
        Ok(out)
    }

    pub fn first_label_for(&self, bank: u16, addr: u16) -> Option<&str> {
        self.labels_for(bank, addr)
            .and_then(|v| {
                v.iter()
                    .find(|name| !name.contains('.'))
                    .or_else(|| v.first())
            })
            .map(|s| s.as_str())
    }

    /// All spelling variants first, then longer names with the same prefix.
    pub(crate) fn suggestions(&self, prefix: &str) -> &[Symbol] {
        if prefix.is_empty() {
            return &[];
        }
        let compare = |name: &str| folded(name).take(prefix.len()).cmp(folded(prefix));
        let first = self.by_name.partition_point(|s| compare(&s.name).is_lt());
        let tail = &self.by_name[first..];
        &tail[..tail.partition_point(|s| compare(&s.name).is_eq())]
    }

    /// RGBDS itself distinguishes case. Exact lookup stays strict.
    pub fn lookup_name(&self, name: &str) -> Option<(u16, u16)> {
        let rows = self.suggestions(name);
        let symbol = &rows[Symbol::exact_index(rows, name)?];
        Some((symbol.bank, symbol.addr))
    }

    /// Accept a complete name with the wrong case only when unambiguous.
    /// Never reinterpret a valid hex address or port as a near match.
    fn resolve_input(&self, name: &str) -> Option<(u16, u16)> {
        let rows = self.suggestions(name);
        let first = rows.first().filter(|s| s.name.len() == name.len())?;
        if rows.get(1).is_some_and(|s| s.name.len() == name.len()) {
            return self.lookup_name(name);
        }
        (first.name == name || super::address::address(name).is_none())
            .then_some((first.bank, first.addr))
    }

    pub fn labels_for(&self, bank: u16, addr: u16) -> Option<&[String]> {
        self.by_bank_addr.get(&(bank, addr)).map(|v| v.as_slice())
    }

    pub fn nearest_mapped_label(&self, snapshot: &UiSnapshot, addr: u16) -> Option<(&str, u16)> {
        snapshot
            .symbol_banks(addr)
            .filter_map(|bank| self.nearest_label_for(bank, addr))
            .filter(|&(_, offset)| (addr - offset) / 0x1000 == addr / 0x1000)
            .min_by_key(|&(_, offset)| offset)
    }

    /// Find the nearest label at or before the given address within the same bank.
    /// Returns (label_name, offset_from_label).
    pub fn nearest_label_for(&self, bank: u16, addr: u16) -> Option<(&str, u16)> {
        let (&(_, start), labels) = self
            .by_bank_addr
            .range((bank, 0)..=(bank, addr))
            .next_back()?;
        Some((labels.first()?.as_str(), addr - start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_marks_follow_physical_banks_and_reindex_truncated_instructions() {
        use super::super::highlight::Role;
        let mut snap = UiSnapshot::default();
        snap.debugger.active_rom_bank = 5;
        snap.debugger.lower_rom_bank = 0;
        snap.cpu.pc = 0x4000;
        let mut image = Box::new([0; 0x10000]);
        image[0x4000..0x4004].copy_from_slice(&[0xc3, 0x01, 0x02, 0xc9]);
        snap.debugger.mem_image = Some(image.clone());
        let mut d = DebuggerState::default();
        d.prepare_code_colors(&snap);
        let rows =
            |d: &mut DebuggerState, s: &UiSnapshot| d.disassembly_rows(s, &image[..], [0x4000; 3]);
        assert!(!rows(&mut d, &snap).contains(&(0x4001, false)));
        assert_eq!(d.memory_byte_role(&snap, 0x4001), Role::Operand16);
        assert!(d.mark_data(&snap, 0x4001, 0x4002, true));
        assert!(d.display_data(&snap, 0x4000, 0xc3));
        for addr in 0x4000..=0x4002 {
            assert!(rows(&mut d, &snap).contains(&(addr, false)));
            assert_eq!(d.memory_byte_role(&snap, addr), Role::Plain);
        }
        assert!(!d.mark_data(&snap, 0x3fff, 0x4000, true));
        assert!(!d.mark_data(&snap, 0xff80, 0xff81, true));
        snap.debugger.active_rom_bank = 6;
        assert!(!d.is_data(&snap, 0x4001));
        snap.debugger.lower_rom_bank = 5;
        assert!(d.is_data(&snap, 1));
        snap.debugger.boot_mapped = true;
        snap.debugger.cgb_mode = true;
        assert!(!d.is_data(&snap, 1));
        assert!(!d.mark_data(&snap, 0x100, 0x900, true));
        snap.debugger.boot_mapped = false;
        assert!(d.mark_data(&snap, 1, 2, false));
        snap.debugger.active_rom_bank = 5;
        assert_eq!(d.memory_byte_role(&snap, 0x4001), Role::Operand16);
        assert!(!rows(&mut d, &snap).contains(&(0x4001, false)));
        d.mark_data(&snap, 0x4000, 0x4001, true);
        d.load_symbols_for_rom_path(None);
        assert!(!d.is_data(&snap, 0x4000));
    }

    #[test]
    fn mbc6_annotations_follow_pages_between_windows_but_exclude_flash() {
        let mut rom = vec![0; 0x8000];
        rom[0x147] = 0x20;
        let cart = vibe_emu_core::Cartridge::try_from_bytes(rom).unwrap();
        let mut snap = UiSnapshot::default();
        snap.debugger.mbc6 = cart.mbc6_mapping();
        let mut d = DebuggerState::default();
        assert!(d.mark_data(&snap, 0x6010, 0x6011, true));
        assert!(!d.is_data(&snap, 0x4010));
        snap.debugger.mbc6.as_mut().unwrap().pages = [3, 3];
        assert!(d.is_data(&snap, 0x4010));
        assert!(!d.mark_data(&snap, 0x5fff, 0x6000, true));
        snap.debugger.mbc6.as_mut().unwrap().flash[0] = true;
        assert!(!d.is_data(&snap, 0x4010));
        assert!(!d.mark_data(&snap, 0x4010, 0x4011, false));
        assert!(d.is_data(&snap, 0x6011));

        snap.debugger.mbc6.as_mut().unwrap().pages[1] = 1;
        assert!(d.mark_data(&snap, 0x6010, 0x6011, true));
        assert!(d.is_data(&snap, 0x2010));
        assert!(!d.is_data(&snap, 0x0010));
    }

    #[test]
    fn follow_resolves_current_pc_without_reserving_ffff() {
        let mut state = DebuggerState::default();
        let mut snap = UiSnapshot::default();
        snap.cpu.pc = 0x9000;
        state.request_scroll_to_pc();
        assert_eq!(state.take_pending_scroll(&snap), Some(0x9000));
        state.set_pause_reason(DebuggerPauseReason::Breakpoint {
            bank: BankMatch::Any,
            addr: 0xffff,
        });
        snap.cpu.pc = 0x100;
        assert_eq!(state.take_pending_scroll(&snap), Some(0xffff));
        assert_eq!(state.take_pending_scroll(&snap), None);
    }

    #[test]
    fn a_watchpoint_follows_its_instruction_or_uses_the_interrupt_pc() {
        let mut state = DebuggerState::default();
        for (pc, target) in [(Some(0x224), 0x224), (None, 0x40)] {
            state.set_pause_reason(DebuggerPauseReason::from(&WatchpointHit {
                id: 7,
                trigger: WatchpointTrigger::Write,
                addr: 0xff43,
                value: Some(0xff),
                pc,
            }));
            let mut snapshot = UiSnapshot::default();
            snapshot.cpu.pc = 0x40;
            assert_eq!(state.take_pending_scroll(&snapshot), Some(target));
            assert_eq!(state.watchpoint_origin(), pc);
            state.resume();
            assert_eq!(state.watchpoint_origin(), None);
        }
    }

    #[test]
    fn paused_index_reuses_rows_and_tracks_ram_alignment_and_bank_changes() {
        let mut state = DebuggerState {
            sym: Some(RgbdsSymbols::parse("02:4000 NextBank\n").unwrap()),
            ..Default::default()
        };
        let mut snap = UiSnapshot::default();
        let mut mem = vec![0; 0x10000];
        let rows = state.disassembly_rows(&snap, &mem, [0x100; 3]);
        assert_eq!(rows.len(), 0x10000);
        assert!(std::sync::Arc::ptr_eq(
            &rows,
            &state.disassembly_rows(&snap, &mem, [0x100; 3])
        ));
        mem[0xc000] = 0xcd;
        let rows = state.disassembly_rows(&snap, &mem, [0x100; 3]);
        assert!(!rows.contains(&(0xc001, false)));
        let rows = state.disassembly_rows(&snap, &mem, [0x100, 0xc001, 0x100]);
        assert!(rows.contains(&(0xc001, false)));
        snap.debugger.active_rom_bank = 2;
        let rows = state.disassembly_rows(&snap, &mem, [0x100, 0xc001, 0x100]);
        assert!(rows.contains(&(0x4000, true)));
    }

    #[test]
    fn parse_sym_file() {
        let sym = RgbdsSymbols::parse("00:0100 Start\n03:4000 Main\n").unwrap();
        assert_eq!(sym.lookup_name("Start"), Some((0x00, 0x0100)));
        assert_eq!(sym.lookup_name("Main"), Some((0x03, 0x4000)));
        assert_eq!(sym.first_label_for(0x00, 0x0100), Some("Start"));
    }

    #[test]
    fn symbol_suggestions_keep_rgbds_case_variants_and_banks_separate() {
        let table = RgbdsSymbols::parse(concat!(
            "00:0100 UpdateSound\n00:0101 updatesound\n00:0102 UpdateSOUND\n",
            "00:0103 UpdateSound.play\n104:4567 UpdateSong\n00:0180 Other\n",
            "00:0160 Update\n00:0200\tOther.loop  ; local\n",
        ))
        .unwrap();
        let collect = |name: &str| {
            table
                .suggestions(name)
                .iter()
                .map(|s| (s.name.as_str(), s.bank, s.addr))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            collect("uPdaTes"),
            [
                ("UpdateSong", 0x104, 0x4567),
                ("UpdateSOUND", 0, 0x102),
                ("UpdateSound", 0, 0x100),
                ("updatesound", 0, 0x101),
                ("UpdateSound.play", 0, 0x103)
            ]
        );
        for query in ["", "none", "01:4000", "UpdateSoundx", "Update."] {
            assert!(table.suggestions(query).is_empty());
        }
        assert_eq!(table.lookup_name("updatesound"), Some((0, 0x101)));
        assert_eq!(table.lookup_name("updaTE"), None);
        assert_eq!(table.resolve_input("updaTE"), Some((0, 0x160)));
        assert_eq!(table.resolve_input("updaTESound"), None);
        assert_eq!(table.resolve_input("UpdateSOUND"), Some((0, 0x102)));
        assert_eq!(table.resolve_input("other.LOOP"), Some((0, 0x200)));
        assert_eq!(table.resolve_input("OTH"), None);
    }

    #[test]
    fn symbol_suggestions_never_turn_hex_or_port_names_into_near_matches() {
        let table = RgbdsSymbols::parse("00:0300 Cafe\n00:0400 rScX\n02:D000 wMap\n").unwrap();
        let snapshot = UiSnapshot::default();
        let addr = |s| {
            parse_breakpoint_input(s, &snapshot, Some(&table))
                .ok()
                .map(|bp| bp.addr)
        };
        assert_eq!(addr("Cafe"), Some(0x0300));
        assert_eq!(addr("CAFE"), Some(0xcafe));
        assert_eq!(addr("$Cafe"), Some(0xcafe));
        assert_eq!(addr("rSCX"), Some(0xff43));
        assert_eq!(addr("rScX"), Some(0x0400));
        assert_eq!(addr("00:0224"), Some(0x0224));
        assert_eq!(addr("wmap"), None);
    }

    #[test]
    fn unbanked_rgbds_wram_resolves_only_on_the_default_upper_bank() {
        let symbols =
            "00:D35D wScene\n01:D35B wFirst\n02:D35C wSecond\n00:D360 wOld\n01:D360 wPreferred\n";
        let mut state = DebuggerState {
            sym: Some(RgbdsSymbols::parse(symbols).unwrap()),
            ..Default::default()
        };
        let mut snap = UiSnapshot::default();
        let image = vec![0; 0x10000];
        let anchors = [0xd35d; 3];
        assert_eq!(state.mapped_label(&snap, 0xd35d), Some("wScene"));
        assert_eq!(state.mapped_label(&snap, 0xd360), Some("wPreferred"));
        let nearest = |s: &UiSnapshot| state.symbols().unwrap().nearest_mapped_label(s, 0xd35e);
        assert_eq!(nearest(&snap), Some(("wScene", 1)));
        for input in ["00:D35D", "01:D35D", "wScene"] {
            let bp = state.parse_breakpoint_input(input, &snap).unwrap();
            assert_eq!(
                bp,
                BreakpointSpec {
                    bank: BankMatch::Any,
                    addr: 0xd35d
                }
            );
            assert!(bp.mapped(&snap));
            assert!(!state.breakpoint_label(bp).contains("wScene"));
        }
        assert!(state.parse_breakpoint_input("wSecond", &snap).is_none());
        assert!(state.parse_breakpoint_input("BOOT:D35D", &snap).is_none());
        let first = state.disassembly_rows(&snap, &image, anchors);
        assert!(first.contains(&(0xd35d, true)));
        snap.debugger.wram_bank = 2;
        assert_eq!(state.mapped_label(&snap, 0xd35d), None);
        assert!(state.parse_breakpoint_input("wScene", &snap).is_none());
        assert!(state.parse_breakpoint_input("00:D35D", &snap).is_none());
        assert!(state.parse_breakpoint_input("wSecond", &snap).is_some());
        assert_eq!(
            state.symbols().unwrap().nearest_mapped_label(&snap, 0xd35e),
            Some(("wSecond", 2))
        );
        let second = state.disassembly_rows(&snap, &image, anchors);
        assert!(!second.contains(&(0xd35d, true)));
        assert!(second.contains(&(0xd35c, true)));
        assert!(!second.contains(&(0xd35b, true)));
    }

    #[test]
    fn breakpoint_names_require_an_exact_address_and_unambiguous_bank() {
        let symbols = "00:0224 Update.wait\n00:0224 VBlankUpdateSound\n\
                       02:4224 Map.loop\n00:FF80 hUpdate\n";
        let state = DebuggerState {
            sym: Some(RgbdsSymbols::parse(symbols).unwrap()),
            ..Default::default()
        };
        let label = |bank, addr| state.breakpoint_label(BreakpointSpec { bank, addr });
        assert_eq!(
            label(BankMatch::Rom(0), 0x224),
            "00:0224  VBlankUpdateSound"
        );
        assert_eq!(label(BankMatch::Rom(0), 0x225), "00:0225");
        assert_eq!(label(BankMatch::Rom(2), 0x4224), "02:4224  Map.loop");
        assert_eq!(label(BankMatch::Rom(1), 0x4224), "01:4224");
        assert!(label(BankMatch::Boot, 0x224).ends_with(":0224"));
        assert!(label(BankMatch::Any, 0x224).ends_with(":0224"));
        assert!(label(BankMatch::Any, 0xff80).ends_with(":FF80  hUpdate"));
    }

    #[test]
    fn parse_breakpoint_with_bank() {
        let snap = UiSnapshot::default();
        let bp = parse_breakpoint_input("03:4000", &snap, None).unwrap();
        assert_eq!(bp.bank, BankMatch::Rom(0x03));
        assert_eq!(bp.addr, 0x4000);
    }

    #[test]
    fn parse_breakpoint_without_bank() {
        let mut snap = UiSnapshot::default();
        snap.debugger.active_rom_bank = 5;
        let bp = parse_breakpoint_input("$4100", &snap, None).unwrap();
        assert_eq!(bp.bank, BankMatch::Rom(0x05));
        assert_eq!(bp.addr, 0x4100);
    }

    #[test]
    fn breakpoint_input_accepts_symbol_name() {
        let sym = RgbdsSymbols::parse("03:4000 Start\n").unwrap();
        let mut snap = UiSnapshot::default();
        snap.debugger.active_rom_bank = 3;

        let bp = parse_breakpoint_input("Start", &snap, Some(&sym)).unwrap();
        assert_eq!(bp.bank, BankMatch::Rom(0x03));
        assert_eq!(bp.addr, 0x4000);
    }
}
