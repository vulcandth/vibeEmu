//! Four mixer-input scopes with listening controls independent of game state.
mod channels;
mod scope;

use crate::{EmuCommand, UiSnapshot, VibeEmuApp, desktop};
use channels::Link;
use eframe::egui::{self, RichText, Ui};
use std::sync::{Arc, atomic::Ordering, mpsc};
use vibe_emu_core::GameBoy;

const WINDOWS: [(usize, &str); 6] = [
    (128, "128 samples"),
    (256, "256 samples"),
    (512, "512 samples"),
    (1024, "1024 samples"),
    (2048, "2048 samples"),
    (4096, "4096 samples"),
];

#[derive(Debug)]
pub(crate) struct Snapshot {
    samples: Box<[[u8; 4]]>,
    rate: u32,
    clock: u32,
    periods: [u16; 3],
    levels: [u8; 4],
    duty: [u8; 2],
    lfsr: u16,
    noise: u8,
    routes: u8,
    enabled: [bool; 4],
    dac: [bool; 4],
    powered: bool,
}

impl Snapshot {
    pub(crate) fn capture(gb: &GameBoy) -> Option<Self> {
        let view = gb.inspect();
        let tap = view.audio_monitor()?;
        let apu = view.audio();
        Some(Self {
            samples: tap.samples().collect(),
            rate: tap.sample_rate,
            clock: gb.model().clock_hz(),
            periods: tap.period_values,
            levels: tap.levels,
            duty: tap.duty,
            lfsr: tap.noise_lfsr,
            noise: view.peek(0xff22),
            routes: view.peek(0xff25),
            enabled: [
                apu.ch1_enabled,
                apu.ch2_enabled,
                apu.ch3_enabled,
                apu.ch4_enabled,
            ],
            dac: [
                apu.ch1_dac_enabled,
                apu.ch2_dac_enabled,
                apu.ch3_dac_enabled,
                apu.ch4_dac_enabled,
            ],
            powered: apu.nr52 & 0x80 != 0,
        })
    }

    fn route(&self, channel: usize) -> &'static str {
        match (self.routes >> channel) & 0x11 {
            0x11 => "L + R",
            0x10 => "Left",
            0x01 => "Right",
            _ => "Unrouted",
        }
    }

    fn detail(&self, channel: usize) -> String {
        if !self.powered {
            return "APU off".into();
        }
        if !self.dac[channel] {
            return "DAC off".into();
        }
        if !self.enabled[channel] {
            return "Idle".into();
        }
        if channel == 3 {
            let bits = if self.noise & 8 == 0 { 15 } else { 7 };
            return format!("{bits}-bit noise");
        }
        let period = self.periods[channel];
        // A pulse uses eight duty steps, wave RAM provides 32 nibbles.
        // Use the actual model clock, including the Super Game Boy.
        let divisor = if channel == 2 { 64 } else { 32 };
        let hz = self.clock as f32 / ((2048 - u32::from(period)) * divisor) as f32;
        format!("{}   {hz:.1} Hz", pitch(hz))
    }

    fn register_detail(&self, channel: usize) -> String {
        match channel {
            0 | 1 => format!(
                "Timer ${:03X}   Duty {}",
                self.periods[channel],
                ["12.5%", "25%", "50%", "75%"][self.duty[channel] as usize]
            ),
            2 => format!("Timer ${:03X}   Maximum after NR32 shift", self.periods[2]),
            _ => format!("NR43 ${:02X}   LFSR ${:04X}", self.noise, self.lfsr),
        }
    }

    fn span(&self, window: usize) -> &[[u8; 4]] {
        &self.samples[self.samples.len().saturating_sub(window)..]
    }
}

fn pitch(hz: f32) -> String {
    const NOTES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let key = (69.0 + 12.0 * (hz / 440.0).log2()).round() as usize;
    format!("{}{}", NOTES[key % 12], (key / 12) as i32 - 1)
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Mix {
    muted: [bool; 4],
    solo: Option<usize>,
}

impl Mix {
    fn effective(self) -> [bool; 4] {
        match self.solo {
            Some(only) => std::array::from_fn(|ch| ch != only),
            None => self.muted,
        }
    }

    fn controls(&mut self, ui: &mut Ui, channel: usize) {
        let solo = self.solo == Some(channel);
        if ui
            .selectable_label(solo, "Solo")
            .on_hover_text(
                "Listen to this channel alone. Toggle again to restore the previous mix.",
            )
            .clicked()
        {
            self.solo = (!solo).then_some(channel);
        }
        let mut mute = self.effective()[channel];
        if ui
            .checkbox(&mut mute, "Mute")
            .on_hover_text(
                "Change this channel in the listening mix and leave Solo. The trace stays visible.",
            )
            .changed()
        {
            self.solo = None;
            self.muted[channel] = mute;
        }
    }
}

pub(super) struct Viewer {
    drawn: bool,
    sent: Option<[bool; 4]>,
    mix: Mix,
    window: usize,
    frozen: Option<Arc<Snapshot>>,
    cursor: Option<usize>,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            drawn: false,
            sent: None,
            mix: Default::default(),
            window: 1024,
            frozen: None,
            cursor: None,
        }
    }
}

impl Viewer {
    pub(super) fn thaw(&mut self) {
        self.frozen = None;
        self.cursor = None;
    }

    /// Only observe a visible pane. Never leave Play silently soloing a
    /// channel after a tab switch, close or workspace change.
    pub(super) fn sync_live(&mut self, tx: &mpsc::Sender<EmuCommand>) {
        let drawn = std::mem::take(&mut self.drawn);
        if !drawn {
            self.mix = Mix::default();
        }
        let next = drawn.then(|| self.mix.effective());
        if self.sent != next {
            self.sent = next;
            let _ = tx.send(EmuCommand::AudioMonitor(next));
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, live: &Arc<Snapshot>, muted: bool) {
        ui.horizontal_wrapped(|ui| {
            let mut freeze = self.frozen.is_some();
            if ui.add_enabled(!live.samples.is_empty() || freeze, egui::Checkbox::new(&mut freeze, "Freeze"))
                .on_hover_text("Hold all four traces and register values. Playback continues.")
                .changed()
            {
                self.thaw();
                if freeze {
                    self.frozen = Some(live.clone());
                }
            }
            let width = desktop::button_width(ui, &["4096 samples"], 80.0) + 20.0;
            if desktop::dropdown(ui, "samples", width, &mut self.window, &WINDOWS).changed() {
                self.cursor = None;
            }
            if ui.add_enabled(self.mix != Mix::default(), egui::Button::new("Reset mix"))
                .on_hover_text("Clear all channel mutes and Solo. Hiding this viewer also resets the mix.")
                .clicked()
            {
                self.mix = Mix::default();
            }
            let data = self.frozen.as_ref().unwrap_or(live);
            if data.samples.is_empty() {
                ui.add(egui::Label::new(RichText::new("Run or step to collect samples.").weak()).extend());
            } else if ui.available_size_before_wrap().x >= 164.0 {
                let length = data.span(self.window).len();
                let ms = 1000.0 / data.rate as f32;
                let label = if let Some(index) = self.cursor {
                    let age = (length - 1 - index) as f32 * ms;
                    format!("Sample {index}   {age:.2} ms from end")
                } else {
                    format!("{:.1} ms at {} Hz", length as f32 * ms, data.rate)
                };
                ui.add(egui::Label::new(RichText::new(label).weak()).extend())
                    .on_hover_text("Samples before routing, volume and filtering. Click a trace to freeze and inspect.");
            }
            if muted {
                ui.add(egui::Label::new(RichText::new("Output muted").color(ui.visuals().warn_fg_color)).extend());
            }
        });
    }

    fn draw(&mut self, ui: &mut Ui, snapshot: &UiSnapshot, muted: bool) -> Option<Link> {
        self.drawn = true;
        let Some(live) = &snapshot.sound else {
            ui.weak("Starting Sound Viewer…");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
            return None;
        };
        self.toolbar(ui, live, muted);
        let data = self.frozen.as_ref().unwrap_or(live).clone();
        let samples = data.span(self.window);
        let mut link = None;
        egui::ScrollArea::both()
            .id_salt("audio-scopes")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let pinned = self.cursor.map(|i| samples[i]);
                let scopes = channels::layout(ui, &data, &mut self.mix, pinned, &mut link);
                let mut selected = self.cursor;
                for scope in &scopes {
                    if let Some(pick) = scope.inspect(ui, samples, data.rate, self.cursor) {
                        selected = Some(pick.index);
                        if pick.pin {
                            self.cursor = selected;
                            self.frozen = Some(data.clone());
                        }
                    }
                }
                for (channel, scope) in scopes.iter().enumerate() {
                    scope.paint(ui, channel, samples, selected);
                }
            });
        link
    }
}

impl VibeEmuApp {
    pub(super) fn draw_sound(&mut self, ui: &mut Ui, snapshot: &UiSnapshot) {
        let muted =
            !self.sound_enabled.load(Ordering::Relaxed) || self.ui_config.preferences.volume == 0;
        match self.sound.draw(ui, snapshot, muted) {
            Some(Link::Watch(range)) => self.prepare_watchpoint(range, true),
            Some(Link::Memory(range)) => self.show_memory_range(ui.ctx(), range),
            Some(Link::Writes(range)) => {
                self.analysis.filter_audio_writes(range);
                self.develop_layout.pending_focus = Some(crate::develop_layout::Panel::Events);
            }
            None => {}
        }
    }
}
