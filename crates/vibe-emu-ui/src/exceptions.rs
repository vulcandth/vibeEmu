//! One rule list for settings, saved preferences and the stop description.
//! Leave the core's observation path entirely off until a rule is enabled.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use vibe_emu_core::watchpoints::{
    Exception::{self, *},
    WatchpointTrigger,
};

struct Rule {
    kind: Exception,
    key: &'static str,
    label: &'static str,
    help: &'static str,
}

const fn rule(kind: Exception, key: &'static str, label: &'static str, help: &'static str) -> Rule {
    Rule {
        kind,
        key,
        label,
        help,
    }
}

const CPU: &[Rule] = &[
    rule(
        SourceBreakpoint,
        "ld_b_b",
        "LD B,B ($40)",
        "Use LD B,B in your source to mark a place to stop. The instruction leaves B unchanged.",
    ),
    rule(
        HaltBug,
        "halt_bug",
        "HALT bug",
        "HALT with interrupt handling disabled and an enabled interrupt pending. The next opcode fetch will skip its usual PC increment.",
    ),
    rule(
        InvalidOpcode,
        "invalid_opcode",
        "Invalid opcode",
        "Open the debugger when an illegal opcode locks the CPU. Even with this off, the CPU stays locked until you reset or jump to a valid instruction.",
    ),
];

const MEMORY: &[Rule] = &[
    rule(
        EchoRam,
        "echo_ram",
        "Echo RAM access",
        "A read or write through the work RAM mirror at $E000–$FDFF.",
    ),
    rule(
        UninitializedRam,
        "uninitialized_ram",
        "Uninitialized RAM read",
        "A read before the first write to a byte of work RAM, high RAM or OAM. Tracking begins on load or reset. After restoring a save state, reset to start a new history.",
    ),
    rule(
        LockedRam,
        "locked_ram",
        "Locked cartridge RAM",
        "A read or write while the cartridge RAM window is disabled, or a write to read-only TPP1 RAM.",
    ),
    rule(
        MapperWrite,
        "mapper_write",
        "Nonstandard MBC write",
        "An unusual cartridge control value, unsupported register or out-of-range bank. Some games deliberately rely on aliases.",
    ),
];

const SPRITES: &[Rule] = &[
    rule(
        BlockedOam,
        "blocked_oam",
        "Blocked OAM access",
        "The LCD controller blocked a CPU read or write to sprite memory at $FE00–$FE9F.",
    ),
    rule(
        OamDmaConflict,
        "oam_dma",
        "OAM DMA conflict",
        "The CPU tried to use a bus owned by sprite DMA. Independent accesses, including code in high RAM, are allowed.",
    ),
    rule(
        OamIncDec,
        "oam_inc_dec",
        "16-bit inc/dec in $FE00–$FEFF",
        "The CPU incremented or decremented an address in the OAM page, including stack and HL transfers. This can corrupt sprites on some systems.",
    ),
];

const DISPLAY: &[Rule] = &[
    rule(
        BlockedVram,
        "blocked_vram",
        "Blocked VRAM access",
        "The LCD controller blocked a CPU read or write at $8000–$9FFF.",
    ),
    rule(
        LcdOffOutsideVBlank,
        "lcd_off",
        "LCD off outside VBlank",
        "A write to LCDC ($FF40) cleared bit 7 while the screen was enabled outside VBlank.",
    ),
    rule(
        SgbPacket,
        "sgb_packet",
        "SGB transfer start",
        "The first data bit of a packet after a JOYP reset and release. Requires an active Super Game Boy command receiver.",
    ),
];

const GROUPS: [(&str, &[Rule]); 4] = [
    ("CPU", CPU),
    ("Memory", MEMORY),
    ("Sprite memory", SPRITES),
    ("Display and Super Game Boy", DISPLAY),
];

pub(super) fn matches(query: &str) -> bool {
    static LABELS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        GROUPS
            .into_iter()
            .flat_map(|(title, group)| std::iter::once(title).chain(group.iter().map(|r| r.label)))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    });
    query
        .split_whitespace()
        .all(|word| OptionsTab::Exceptions.matches(word) || LABELS.contains(&word.to_lowercase()))
}

// Ordinary watchpoint IDs count up from one. Diagnostics count down from
// the other end. Only descriptive keys are persisted between app versions.
fn rules() -> impl Iterator<Item = (u32, &'static Rule)> {
    GROUPS
        .into_iter()
        .flat_map(|(_, group)| group)
        .enumerate()
        .map(|(n, r)| (u32::MAX - n as u32, r))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub(crate) struct Choices(BTreeSet<String>);

impl Choices {
    pub(super) fn install(&self, gb: &mut GameBoy) {
        gb.set_exception_watchpoints(
            rules()
                .filter(|(_, r)| self.0.contains(r.key))
                .map(|(id, r)| (r.kind, id)),
        );
    }

    fn set_enabled(&mut self, key: &str, enabled: bool) -> bool {
        if enabled {
            self.0.insert(key.to_owned())
        } else {
            self.0.remove(key)
        }
    }

    fn group(&mut self, ui: &mut egui::Ui, title: &str, group: &[Rule]) {
        ui.strong(title);
        for rule in group {
            let mut enabled = self.0.contains(rule.key);
            if ui
                .checkbox(&mut enabled, rule.label)
                .on_hover_text(rule.help)
                .changed()
            {
                self.set_enabled(rule.key, enabled);
            }
        }
        ui.add_space(6.);
    }
}

fn find(id: u32) -> Option<&'static Rule> {
    rules()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, rule)| rule)
}

pub(super) fn kind(id: u32) -> Option<Exception> {
    Some(find(id)?.kind)
}

pub(super) fn label(id: u32) -> Option<&'static str> {
    Some(find(id)?.label)
}

pub(super) fn key(id: u32) -> Option<&'static str> {
    Some(find(id)?.key)
}

pub(super) fn help(id: u32) -> Option<&'static str> {
    Some(find(id)?.help)
}

pub(super) fn describe(
    id: u32,
    trigger: WatchpointTrigger,
    addr: u16,
    byte: Option<u8>,
    pc: Option<u16>,
) -> Option<String> {
    let rule = find(id)?;
    let origin = pc.map_or_else(
        || "interrupt entry".to_owned(),
        |pc| format!("PC ${pc:04X}"),
    );
    let value = byte.map_or_else(String::new, |b| format!(" ${b:02X}"));
    let detail = match rule.kind {
        OamIncDec => format!("  ·  ${addr:04X}"),
        InvalidOpcode => {
            return Some(format!(
                "Invalid opcode{value}  ·  {origin}  ·  Reset or jump to continue"
            ));
        }
        _ if trigger == WatchpointTrigger::Execute => String::new(),
        _ => format!("  ·  {trigger:?}{value} @ ${addr:04X}"),
    };
    Some(format!("{}  ·  {origin}{detail}", rule.label))
}

impl VibeEmuApp {
    pub(super) fn apply_exceptions(&self) {
        if let Ok(mut gb) = self.gb.lock() {
            self.ui_config.exceptions.install(&mut gb);
        }
    }

    fn exceptions_changed(&self) {
        self.apply_exceptions();
        self.save_ui_config();
    }

    pub(super) fn set_exception_enabled(&mut self, id: u32, enabled: bool) {
        if let Some(key) = key(id)
            && self.ui_config.exceptions.set_enabled(key, enabled)
        {
            self.exceptions_changed();
        }
    }

    pub(super) fn exception_enabled(&self, id: u32) -> bool {
        key(id).is_some_and(|k| self.ui_config.exceptions.0.contains(k))
    }

    pub(super) fn draw_exception_settings(&mut self, ui: &mut egui::Ui) {
        ui.label("Pause and show the instruction that triggered the break.");
        ui.add_space(3.);
        let choices = &mut self.ui_config.exceptions;
        let before = choices.clone();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            let columns = if ui.available_width() >= 458.0 { 2 } else { 1 };
            ui.columns(columns, |cols| {
                for (col, groups) in cols
                    .iter_mut()
                    .zip(GROUPS.chunks(GROUPS.len().div_ceil(columns)))
                {
                    for &(title, group) in groups {
                        choices.group(col, title, group);
                    }
                }
            });
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let checked = rules().filter(|(_, r)| choices.0.contains(r.key)).count();
            if ui
                .add_enabled(checked < rules().count(), egui::Button::new("Enable all"))
                .clicked()
            {
                choices.0.extend(rules().map(|(_, r)| r.key.to_owned()));
            }
            if ui
                .add_enabled(checked > 0, egui::Button::new("Disable all"))
                .clicked()
            {
                choices.0.clear();
            }
            ui.weak(format!("{checked} of {} enabled", rules().count()));
        });
        if *choices != before {
            self.exceptions_changed();
        }
        if self.ui_config.exceptions.0.contains("uninitialized_ram")
            && self.current_rom_path.is_some()
            && self
                .gb
                .lock()
                .is_ok_and(|gb| !gb.inspect().tracking_ram_writes())
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Uninitialized RAM tracking starts on reset or ROM load.",
            );
        }
        ui.weak("Checks can slow down emulation. Hover over an option for details.");
    }
}
