//! APU (Audio Processing Unit) implementation for Game Boy / Game Boy Color.
//!
//! This implementation incorporates code and algorithms derived from SameBoy,
//! a highly accurate Game Boy and Game Boy Color emulator.
//!
//! SameBoy is licensed under the MIT (Expat) License:
//!   Copyright (c) 2015-2025 Lior Halphon
//!   <https://github.com/LIJI32/SameBoy>
//!
//! Specifically, the following components are derived from SameBoy's `Core/apu.c`:
//! - NRX2 "zombie mode" envelope glitch logic (`nrx2_glitch_step` and related functions)
//! - Envelope clock/lock mechanism (`EnvelopeClock` struct and `set_envelope_clock`)
//! - DIV-APU event skip state machine (`SkipDivEvent`)
//! - Sweep calculation and overflow check timing
//! - Various hardware quirk emulation for different CGB revisions

use std::cell::Cell;

use crate::audio_queue::{AudioConsumer, AudioProducer, audio_queue};

use crate::hardware::{CgbRevision, DmgRevision, Model};

/// State machine for skipping DIV-APU events when APU powers on with DIV bit already set.
///
/// When the APU is enabled while the DIV APU bit (bit 12 in normal speed, bit 13 in
/// double speed) is already set, the first falling-edge event is skipped. Additionally,
/// the second event (first "real" event) does not increment the frame sequencer divider,
/// effectively delaying all frame sequencer-based effects by one event.
///
/// This behavior is derived from SameBoy's `skip_div_event` handling.
/// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
/// <https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/apu.c>
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
enum SkipDivEvent {
    #[default]
    Inactive,
    Skip,
    Skipped,
}

#[cfg(feature = "apu-trace")]
#[allow(unused_macros)]
macro_rules! apu_trace {
    ($($arg:tt)*) => {
        core_trace!(target: "vibe_emu_core::apu", "{}", format_args!($($arg)*));
    };
}

#[cfg(not(feature = "apu-trace"))]
#[allow(unused_macros)]
macro_rules! apu_trace {
    ($($arg:tt)*) => {};
}

const CPU_CLOCK_HZ: u32 = 4_194_304;
// 512 Hz frame sequencer tick (not doubled in CGB mode)
const FRAME_SEQUENCER_PERIOD: u32 = 8192;
const VOLUME_FACTOR: i16 = 64;

/// Round to nearest, ties away from zero, then saturate exactly as `round() as
/// i16`. Decode the float directly so ARM11 needs no floating-point round helper.
#[inline]
fn round_pcm_sample(sample: f32) -> i16 {
    let bits = sample.to_bits();
    let magnitude = bits & 0x7fff_ffff;
    if magnitude < 0x3f00_0000 {
        return 0;
    }
    if magnitude >= 0x4700_0000 {
        // Rust's saturating float cast maps NaNs to zero and infinities to
        // the corresponding endpoint, as it does finite values outside i16.
        return if magnitude > 0x7f80_0000 {
            0
        } else if bits >> 31 == 0 {
            i16::MAX
        } else {
            i16::MIN
        };
    }
    // In [0.5, 32768), the binary point is 9..=24 bits below the end of the
    // implicit-leading-one significand. Add half a unit before shifting.
    let shift = 150 - (magnitude >> 23);
    let significand = (magnitude & 0x007f_ffff) | 0x0080_0000;
    let rounded = ((significand + (1 << (shift - 1))) >> shift) as i32;
    let sign = (bits as i32) >> 31;
    ((rounded ^ sign) - sign).min(i32::from(i16::MAX)) as i16
}

/// Three byte-wide sample latches, newest in the low byte. Packing them makes
/// each pipeline advance a single word load/store on 32-bit hosts as well.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct OutputPipeline(u32);

impl OutputPipeline {
    #[inline]
    fn advance(&mut self, sample: u8, ticks: u16) {
        let sample = u32::from(sample);
        self.0 = match ticks {
            0 => self.0,
            1 => ((self.0 << 8) | sample) & 0xFF_FFFF,
            2 => ((self.0 << 16) | (sample * 0x0101)) & 0xFF_FFFF,
            _ => sample * 0x01_0101,
        };
    }

    #[inline]
    fn fill(&mut self, sample: u8) {
        self.0 = u32::from(sample) * 0x01_0101;
    }

    #[inline]
    fn sample(&self) -> u8 {
        (self.0 >> 16) as u8
    }
}
/// Target audio latency in milliseconds used to size the output ring buffer.
pub const AUDIO_LATENCY_MS: u32 = 40;
// Audio sample pipeline delay is computed dynamically when a channel is
// triggered.  See `trigger_square` for details.

const POWER_ON_REGS: [u8; 0x30] = [
    0x80, 0xBF, 0xF3, 0xFF, 0xBF, 0xFF, 0x3F, 0x00, 0xFF, 0xBF, 0x7F, 0xFF, 0x9F, 0xFF, 0xBF, 0xFF,
    0xFF, 0x00, 0x00, 0xBF, 0x77, 0xF3, 0xF1, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

// Duty table for pulse channels (CH1, CH2). Each entry is an 8-step
// waveform. Index (0..3) corresponds to duty selector in NRx1:
// 0 -> 00000001 (12.5%)
// 1 -> 10000001 (25%)
// 2 -> 10000111 (50%)
// 3 -> 01111110 (75%)
const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 1], // 12.5% -> 00000001
    [1, 0, 0, 0, 0, 0, 0, 1], // 25%   -> 10000001
    [1, 0, 0, 0, 0, 1, 1, 1], // 50%   -> 10000111
    [0, 1, 1, 1, 1, 1, 1, 0], // 75%   -> 01111110
];

const NR41_IDX: usize = (0xFF20 - 0xFF10) as usize;
const NR42_IDX: usize = (0xFF21 - 0xFF10) as usize;
const NR43_IDX: usize = (0xFF22 - 0xFF10) as usize;
const NR44_IDX: usize = (0xFF23 - 0xFF10) as usize;

/// Envelope clock/lock state for square and noise channels.
///
/// This mechanism is derived from SameBoy's envelope clock implementation.
/// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
/// <https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/apu.c>
#[derive(Default, Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(serde::Serialize, serde::Deserialize)]
struct EnvelopeClock {
    clock: bool,
    locked: bool,
    should_lock: bool,
}

#[derive(Default, Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(serde::Serialize, serde::Deserialize)]
struct Envelope {
    initial: u8,
    period: u8,
    add: bool,
    volume: u8,
    timer: u8,
}

impl Envelope {
    fn clock(&mut self) {
        let period = if self.period == 0 { 8 } else { self.period };
        if self.timer == 0 {
            self.timer = period;
            if self.add && self.volume < 15 {
                self.volume += 1;
            } else if !self.add && self.volume > 0 {
                self.volume -= 1;
            }
        } else {
            self.timer -= 1;
        }
    }

    fn reset(&mut self, val: u8) {
        self.initial = val >> 4;
        self.volume = self.initial;
        self.period = val & 0x07;
        self.add = val & 0x08 != 0;
        self.timer = if self.period == 0 { 8 } else { self.period };
    }

    fn zombie_update(&mut self, old_val: u8, new_val: u8) {
        let old_period = old_val & 0x07;
        let old_add = old_val & 0x08 != 0;
        let new_add = new_val & 0x08 != 0;
        let mut vol = self.volume;
        if old_period == 0 {
            let automatic = if old_add { vol < 15 } else { vol > 0 };
            if automatic {
                vol = vol.wrapping_add(1);
            } else if !old_add {
                vol = vol.wrapping_add(2);
            }
        }
        if old_add != new_add {
            vol = 16 - vol;
        }
        self.volume = vol & 0x0F;
        self.initial = new_val >> 4;
        self.period = new_val & 0x07;
        self.add = new_add;
    }
}

// Handles Channel 1 frequency sweep logic. See TODO.md #257.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Sweep {
    period: u8,
    negate: bool,
    shift: u8,
    timer: u8,
    shadow: u16,
    enabled: bool,
    /// True if a subtraction sweep calculation has occurred since the last
    /// trigger.
    neg_used: bool,
}

impl Sweep {
    fn calculate(&self) -> u16 {
        let delta = self.shadow >> self.shift;
        if self.negate {
            self.shadow.wrapping_sub(delta)
        } else {
            self.shadow.wrapping_add(delta)
        }
    }

    fn set_params(&mut self, val: u8) -> bool {
        let new_period = (val >> 4) & 0x07;
        let old_negate = self.negate;
        self.negate = val & 0x08 != 0;
        self.shift = val & 0x07;

        self.period = new_period;
        self.enabled = self.period != 0 || self.shift != 0;
        if old_negate && !self.negate && self.neg_used {
            self.enabled = false;
            return true;
        }
        false
    }

    fn reload(&mut self, freq: u16) {
        self.shadow = freq;
        self.timer = if self.period == 0 { 8 } else { self.period };
        self.enabled = self.period != 0 || self.shift != 0;
        self.neg_used = false;
    }
}

// Frequency writes are rare compared with waveform edges. Store an exact
// reciprocal with the latched sample length, including sweep updates, so ARM11
// does not need a software division each time a batch crosses an edge.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct PeriodReciprocal<const INITIAL_PERIOD: u32>(u32);

impl<const INITIAL_PERIOD: u32> Default for PeriodReciprocal<INITIAL_PERIOD> {
    fn default() -> Self {
        Self(((1u64 << 32) / INITIAL_PERIOD as u64) as u32)
    }
}

impl<const INITIAL_PERIOD: u32> PeriodReciprocal<INITIAL_PERIOD> {
    fn set_period(&mut self, period: u32) {
        let d = period.max(2);
        // floor(2^32 / d), using a 32-bit divide/remainder during setup.
        self.0 = u32::MAX / d + u32::from(u32::MAX % d == d - 1);
    }

    #[inline]
    fn div_rem(&self, numerator: i32, period: i32) -> (i32, i32) {
        debug_assert!(numerator >= 0 && period > 0);
        if period == 1 {
            return (numerator, 0);
        }
        let n = numerator as u32;
        let d = period as u32;
        // The rounded-down reciprocal is at most one quotient below n/d for
        // n < 2^32. Correct its remainder rather than approximating edge times.
        let q = ((u64::from(n) * u64::from(self.0)) >> 32) as u32;
        let r = n - q * d;
        let correction = u32::from(r >= d);
        ((q + correction) as i32, (r - correction * d) as i32)
    }
}

// NR43 selects one of eight 2 MHz prescalers. A single 32-byte table avoids
// runtime division and any extra cache state on channel/register updates.
const NOISE_PERIOD_RECIPROCALS: [PeriodReciprocal<2>; 8] = {
    let mut table = [PeriodReciprocal(0); 8];
    let mut code = 0;
    while code < table.len() {
        let period = if code == 0 { 2 } else { code * 4 };
        table[code] = PeriodReciprocal(((1u64 << 32) / period as u64) as u32);
        code += 1;
    }
    table
};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct SquareChannel {
    enabled: bool,
    dac_enabled: bool,
    active: bool,
    length: u8,
    length_enable: bool,
    duty: u8,
    /// Next duty value written via NRx1; becomes effective only after the
    /// current sample finishes (at the next duty edge).
    duty_next: u8,
    duty_pos: u8,
    pending_reset: bool,
    frequency: u16,
    timer: i32,
    envelope: Envelope,
    sweep: Option<Sweep>,
    sample_length: u16,
    #[serde(skip)]
    sample_period_reciprocal: PeriodReciprocal<4096>,
    sample_countdown: i32,
    delay: i32,
    sample_surpressed: bool,
    just_reloaded: bool,
    did_tick: bool,
    output_pipeline: OutputPipeline,
}

impl SquareChannel {
    fn set_sample_length(&mut self, length: u16) {
        self.sample_length = length;
        self.sample_period_reciprocal
            .set_period((Self::sample_countdown_from_length(length) + 1) as u32);
    }

    fn new(with_sweep: bool) -> Self {
        Self {
            sweep: if with_sweep {
                Some(Sweep::default())
            } else {
                None
            },
            ..Default::default()
        }
    }

    fn write_duty(&mut self, duty: u8) {
        self.duty_next = duty & 0x03;
        // If the channel isn't active yet, update immediately so the
        // upcoming trigger uses the new duty right away.
        if !self.active {
            self.duty = self.duty_next;
        }
    }

    fn sample_countdown_from_length(length: u16) -> i32 {
        (((length ^ 0x07FF) as i32) * 2 + 1).max(1)
    }

    fn refresh_sample_length(&mut self) {
        self.set_sample_length(self.frequency & 0x07FF);
        if self.just_reloaded {
            self.sample_countdown = Self::sample_countdown_from_length(self.sample_length);
        }
    }

    fn write_frequency_low(&mut self, value: u8) {
        self.frequency = (self.frequency & 0x700) | value as u16;
        // Update only the low 8 bits of sample_length
        self.set_sample_length((self.sample_length & 0x700) | value as u16);
        if self.just_reloaded {
            self.sample_countdown = Self::sample_countdown_from_length(self.sample_length);
        }
    }

    fn write_frequency_high(&mut self, value: u8) {
        self.frequency = (self.frequency & 0xFF) | (((value & 0x07) as u16) << 8);
        // Update only the high 3 bits of sample_length
        // This preserves the low bits that may have been modified by sweep
        self.set_sample_length((self.sample_length & 0xFF) | (((value & 0x07) as u16) << 8));
        if self.just_reloaded {
            self.sample_countdown = Self::sample_countdown_from_length(self.sample_length);
        }
    }

    fn reset_sample_timing(&mut self) {
        self.set_sample_length(self.frequency & 0x07FF);
        self.sample_countdown = Self::sample_countdown_from_length(self.sample_length);
        self.delay = 0;
        self.just_reloaded = true;
        self.did_tick = false;
        self.sample_surpressed = true;
    }

    fn clock_2mhz(&mut self, mut cycles_left: i32) {
        if !self.enabled || !self.dac_enabled {
            self.just_reloaded = false;
            return;
        }
        if self.delay > 0 {
            // Delay is accounted for in initial sample_countdown at trigger.
            self.delay = 0;
        }
        if cycles_left > self.sample_countdown {
            let advance_to_first_edge = self.sample_countdown + 1;
            cycles_left -= advance_to_first_edge;

            let sample_period = SquareChannel::sample_countdown_from_length(self.sample_length) + 1;
            let (additional_edges, remaining_cycles) = self
                .sample_period_reciprocal
                .div_rem(cycles_left, sample_period);
            let total_edges = 1 + additional_edges;

            self.timer = self.period();
            self.sample_countdown = sample_period - 1;
            self.duty_pos = (self.duty_pos + ((total_edges & 7) as u8)) & 7;
            self.duty = self.duty_next;
            self.sample_surpressed = false;
            self.pending_reset = false;
            self.did_tick = true;

            cycles_left = remaining_cycles;
        }

        if cycles_left > 0 {
            self.sample_countdown -= cycles_left;
            if self.sample_countdown < 0 {
                self.sample_countdown = 0;
            }
        }
        self.just_reloaded = cycles_left == 0;
    }

    fn period(&self) -> i32 {
        ((2048 - self.frequency) * 4) as i32
    }

    fn step(&mut self, cycles: u32) {
        if !self.enabled || !self.dac_enabled {
            return;
        }
        let mut cycles = cycles as i32;
        while self.timer <= cycles {
            cycles -= self.timer;
            self.timer = self.period();
            if self.pending_reset {
                self.pending_reset = false;
            } else {
                self.duty_pos = (self.duty_pos + 1) & 7;
            }
        }
        self.timer -= cycles;
    }

    #[inline]
    fn compute_output(&self) -> u8 {
        if !self.enabled || !self.dac_enabled {
            return 0;
        }
        if self.sample_surpressed {
            return 0;
        }
        let level = DUTY_TABLE[self.duty as usize][self.duty_pos as usize];
        level * self.envelope.volume
    }

    fn output(&self) -> u8 {
        self.compute_output()
    }

    /// Shift the 1 MHz staging pipeline by one step.
    ///
    /// The third stage is the delayed sample consumed by the mixer.
    fn tick_1mhz(&mut self) {
        let sample = self.compute_output();
        self.tick_1mhz_with_sample(sample);
    }

    #[inline]
    fn tick_1mhz_with_sample(&mut self, sample: u8) {
        self.output_pipeline.advance(sample, 1);
    }

    fn tick_1mhz_batch(&mut self, ticks: u16) {
        if ticks == 0 {
            return;
        }
        let sample = self.compute_output();
        self.output_pipeline.advance(sample, ticks);
    }

    fn current_sample(&self) -> u8 {
        self.output_pipeline.sample()
    }

    #[inline]
    fn peek_sample(&self) -> u8 {
        // The PCM read path is not gated by the channel's internal `pending_reset` flag.
        // Visibility is controlled only by DAC/enabled state and `sample_surpressed`.
        if !self.enabled || !self.dac_enabled || self.sample_surpressed {
            return 0;
        }
        let level = DUTY_TABLE[self.duty as usize][self.duty_pos as usize];
        level * self.envelope.volume
    }

    fn clock_length(&mut self) {
        if self.length_enable && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
                self.active = false;
            }
        }
    }
    fn clock_sweep(&mut self) -> bool {
        let mut freq_changed = false;
        if let Some(sweep) = self.sweep.as_mut() {
            if !sweep.enabled {
                return false;
            }
            if sweep.timer > 0 {
                sweep.timer -= 1;
            }
            if sweep.timer == 0 {
                sweep.timer = if sweep.period == 0 { 8 } else { sweep.period };
                if sweep.period == 0 {
                    return false;
                }
                let mut new_freq = sweep.calculate();
                if sweep.negate {
                    sweep.neg_used = true;
                }
                if new_freq > 2047 {
                    self.enabled = false;
                    self.active = false;
                    sweep.enabled = false;
                } else if sweep.shift != 0 {
                    sweep.shadow = new_freq;
                    self.frequency = new_freq;
                    freq_changed = true;
                    new_freq = sweep.calculate();
                    if new_freq > 2047 {
                        self.enabled = false;
                        self.active = false;
                        sweep.enabled = false;
                    }
                }
            }
        }
        if freq_changed {
            self.refresh_sample_length();
        }

        freq_changed
    }
}

#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(serde::Serialize, serde::Deserialize)]
struct WaveChannel {
    enabled: bool,
    dac_enabled: bool,
    length: u16,
    length_enable: bool,
    frequency: u16,
    timer: i32,
    shift: u8,
    sample_length: u16,
    #[serde(skip)]
    sample_period_reciprocal: PeriodReciprocal<2048>,
    sample_countdown: i32,
    delay: i32,
    pending_reset: bool,
    did_tick: bool,
    current_sample_index: u8,
    current_sample_byte: u8,
    wave_position: Cell<u8>,
    wave_sample_buffer: u8,
    wave_ram_access_index: Cell<u8>,
    wave_ram_locked: Cell<bool>,
    wave_form_just_read: Cell<bool>,
    sample_suppressed: Cell<bool>,
    bugged_read_countdown: u8,
    bugged_read_index: u8,
    #[serde(with = "crate::save_state::arrays")]
    wave_shadow: [u8; 0x10],
    wave_ram_state: u16,
    tick_count: u8,
    output_pipeline: OutputPipeline,
}

impl Default for WaveChannel {
    fn default() -> Self {
        Self {
            enabled: false,
            dac_enabled: false,
            length: 0,
            length_enable: false,
            frequency: 0,
            timer: 0,
            shift: 4,
            sample_length: 0,
            sample_period_reciprocal: PeriodReciprocal::default(),
            sample_countdown: 0,
            delay: 0,
            pending_reset: false,
            did_tick: false,
            current_sample_index: 0,
            current_sample_byte: 0,
            wave_position: Cell::new(0),
            wave_sample_buffer: 0,
            wave_ram_access_index: Cell::new(0),
            wave_ram_locked: Cell::new(false),
            wave_form_just_read: Cell::new(false),
            sample_suppressed: Cell::new(false),
            bugged_read_countdown: 0,
            bugged_read_index: 0,
            wave_shadow: [0; 0x10],
            wave_ram_state: 0,
            tick_count: 0,
            output_pipeline: OutputPipeline::default(),
        }
    }
}

impl WaveChannel {
    fn set_sample_length(&mut self, length: u16) {
        self.sample_length = length;
        self.sample_period_reciprocal
            .set_period(Self::period_from_sample_length(length) as u32);
    }

    #[inline]
    fn period_from_sample_length(sample_length: u16) -> i32 {
        ((sample_length ^ 0x07FF) as i32) + 1
    }

    #[inline]
    fn compute_output(&self) -> u8 {
        if !self.enabled || !self.dac_enabled || self.sample_suppressed.get() {
            return 0;
        }
        if self.shift >= 4 {
            return 0;
        }
        self.wave_sample_buffer >> self.shift
    }

    fn set_pipeline_sample(&mut self, sample: u8) {
        self.output_pipeline.fill(sample);
    }

    fn tick_1mhz(&mut self) {
        let sample = self.compute_output();
        self.tick_1mhz_with_sample(sample);
    }

    #[inline]
    fn tick_1mhz_with_sample(&mut self, sample: u8) {
        self.output_pipeline.advance(sample, 1);
    }

    fn tick_1mhz_batch(&mut self, ticks: u16) {
        if ticks == 0 {
            return;
        }
        let sample = self.compute_output();
        self.output_pipeline.advance(sample, ticks);
    }

    fn current_sample(&self) -> u8 {
        self.output_pipeline.sample()
    }

    fn step(&mut self, cycles: u32, wave_ram: &[u8; 0x10]) {
        if cycles == 0 {
            return;
        }

        self.tick_count = 0;
        if self.sample_countdown < 0 {
            self.sample_countdown = 0;
        }

        let mut cycles_left = cycles as i32;
        self.did_tick = false;
        self.wave_position.set(self.current_sample_index);
        self.wave_ram_access_index
            .set(self.current_sample_index >> 1);
        self.wave_form_just_read.set(false);

        if self.delay > 0 {
            let consumed = self.delay.min(cycles_left);
            self.delay -= consumed;
            cycles_left -= consumed;
            if cycles_left <= 0 {
                self.timer = self.sample_countdown;
                self.wave_ram_locked.set(self.enabled && self.dac_enabled);
                return;
            }
        }

        if !self.enabled || !self.dac_enabled {
            self.wave_ram_locked.set(false);
            self.sample_suppressed.set(true);
            self.pending_reset = false;
            if self.sample_countdown > 0 {
                let advance = cycles_left.min(self.sample_countdown);
                self.sample_countdown -= advance;
            }
            self.timer = self.sample_countdown;
            return;
        }

        self.wave_ram_locked.set(true);

        if cycles_left > self.sample_countdown {
            let advance_to_first_edge = self.sample_countdown + 1;
            cycles_left -= advance_to_first_edge;

            let sample_period = WaveChannel::period_from_sample_length(self.sample_length);
            let (additional_edges, remaining_cycles) = self
                .sample_period_reciprocal
                .div_rem(cycles_left, sample_period);
            let total_edges = 1 + additional_edges;

            self.sample_countdown = sample_period - 1;
            if self.sample_countdown < 0 {
                self.sample_countdown = 0;
            }
            self.current_sample_index =
                self.current_sample_index.wrapping_add(total_edges as u8) & 0x1F;
            self.wave_position.set(self.current_sample_index);
            let byte_index = (self.current_sample_index >> 1) as usize;
            let byte = wave_ram[byte_index];
            self.current_sample_byte = byte;
            self.wave_sample_buffer = if self.current_sample_index & 1 == 0 {
                byte >> 4
            } else {
                byte & 0x0F
            };
            self.wave_ram_access_index.set(byte_index as u8);
            self.wave_form_just_read.set(remaining_cycles == 0);
            self.sample_suppressed.set(false);
            self.pending_reset = false;
            self.did_tick = true;
            self.tick_count = self
                .tick_count
                .saturating_add(total_edges.min(i32::from(u8::MAX)) as u8);

            cycles_left = remaining_cycles;
        }

        if cycles_left > 0 {
            self.sample_countdown -= cycles_left;
            if self.sample_countdown < 0 {
                self.sample_countdown = 0;
            }
            self.wave_form_just_read.set(false);
        }

        self.timer = self.sample_countdown;
    }
    fn clock_length(&mut self) {
        if self.length_enable && (self.length > 0 || self.enabled) {
            self.length = self.length.saturating_sub(1);
            if self.length == 0 {
                self.enabled = false;
                self.sample_suppressed.set(true);
                self.pending_reset = false;
                self.wave_ram_locked.set(false);
                self.set_pipeline_sample(0);
            }
        }
    }

    fn output(&self) -> u8 {
        self.compute_output()
    }

    #[inline]
    fn peek_sample(&self) -> u8 {
        self.compute_output()
    }
}

#[derive(Default)]
#[cfg_attr(test, derive(Debug, PartialEq, Clone))]
#[derive(serde::Serialize, serde::Deserialize)]
struct NoiseChannel {
    enabled: bool,
    dac_enabled: bool,
    length: u8,
    length_enable: bool,
    envelope: Envelope,
    clock_shift: u8,
    divisor: u8,
    narrow: bool,
    lfsr: u16,
    timer: i32,
    alignment: i32,
    current_lfsr_sample: bool,
    counter: i32,
    reload_counter: i32,
    counter_countdown: i32,
    delta: i32,
    countdown_reloaded: bool,
    dmg_delayed_start: u8,
    pending_disable: bool,
    pending_reset: bool,
    sample_suppressed: bool,
    volume_countdown: u8,
    current_volume: u8,
    envelope_clock: EnvelopeClock,
    output_pipeline: OutputPipeline,
}

impl NoiseChannel {
    fn period(&self) -> i32 {
        let r = match self.divisor {
            0 => 8,
            _ => (self.divisor as i32) * 16,
        };
        r << self.clock_shift
    }

    fn base_divisor(&self) -> i32 {
        let mut divisor = (self.divisor as i32) << 2;
        if divisor == 0 {
            divisor = 2;
        }
        divisor
    }

    fn advance_lfsr(&mut self) {
        let bit0 = self.lfsr & 1;
        let bit1 = (self.lfsr >> 1) & 1;
        // The Game Boy noise channel feeds back the XNOR of bit 0 and bit 1.
        let bit = (!(bit0 ^ bit1)) & 1;
        self.lfsr >>= 1;
        self.lfsr |= bit << 14;
        if self.narrow {
            self.lfsr = (self.lfsr & !0x40) | (bit << 6);
        }
        self.current_lfsr_sample = self.lfsr & 1 != 0;
    }

    /// Evaluate several XNOR feedback bits in parallel. Before feedback reaches
    /// either input tap, bit j depends only on the original bits j and j+1.
    /// That permits blocks of 14 wide-mode or 6 narrow-mode transitions, with
    /// no lookup table and with both narrow-mode feedback destinations retained.
    fn advance_lfsr_by(&mut self, mut steps: u32) {
        if steps == 0 {
            return;
        }
        let mut state = u32::from(self.lfsr);
        if self.narrow {
            while steps != 0 {
                let n = steps.min(6);
                let mask = (1 << n) - 1;
                let feedback = !(state ^ (state >> 1)) & mask;
                state = ((state >> n) & !(mask << (7 - n)))
                    | (feedback << (7 - n))
                    | (feedback << (15 - n));
                steps -= n;
            }
        } else {
            while steps != 0 {
                let n = steps.min(14);
                let feedback = !(state ^ (state >> 1)) & ((1 << n) - 1);
                state = (state >> n) | (feedback << (15 - n));
                steps -= n;
            }
        }
        self.lfsr = state as u16;
        self.current_lfsr_sample = state & 1 != 0;
    }

    #[inline]
    fn compute_output(&self) -> u8 {
        if !self.enabled || !self.dac_enabled || self.sample_suppressed {
            return 0;
        }
        if self.lfsr & 1 != 0 {
            self.current_volume
        } else {
            0
        }
    }

    fn set_pipeline_sample(&mut self, sample: u8) {
        self.output_pipeline.fill(sample);
    }

    fn tick_1mhz(&mut self) {
        let sample = self.compute_output();
        self.tick_1mhz_with_sample(sample);
    }

    #[inline]
    fn tick_1mhz_with_sample(&mut self, sample: u8) {
        self.output_pipeline.advance(sample, 1);
    }

    fn tick_1mhz_batch(&mut self, ticks: u16) {
        if ticks == 0 {
            return;
        }
        let sample = self.compute_output();
        self.output_pipeline.advance(sample, ticks);
    }

    fn current_sample(&self) -> u8 {
        self.output_pipeline.sample()
    }

    fn output(&self) -> u8 {
        self.compute_output()
    }

    #[inline]
    fn peek_sample(&self) -> u8 {
        self.compute_output()
    }

    fn clock_length(&mut self) {
        if self.length_enable && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                // Length expiration is visible in NR52 on this DIV edge,
                // just as for pulse and wave; it does not wait for the LFSR.
                self.enabled = false;
                self.pending_disable = false;
                self.sample_suppressed = true;
                self.set_pipeline_sample(0);
            }
        }
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(serde::Serialize, serde::Deserialize)]
struct FrameSequencer {
    step: u8,
}

impl FrameSequencer {
    fn new() -> Self {
        Self { step: 0 }
    }

    fn advance(&mut self) -> u8 {
        let s = self.step;
        self.step = (self.step + 1) & 7;
        s
    }
}

/// Audio Processing Unit emulating the Game Boy's four sound channels.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Apu {
    // Scoped by Cpu::run_for_dots: no caller can observe these pending clocks
    // except through MMIO, which synchronizes them before reading/writing.
    defer_cpu_ticks: bool,
    pending_cpu_dots: u16,
    pending_cpu_div: u16,
    pending_dot_div: u16,
    pending_double_speed: bool,
    ch1: SquareChannel,
    ch2: SquareChannel,
    ch3: WaveChannel,
    ch4: NoiseChannel,
    #[serde(with = "crate::save_state::arrays")]
    wave_ram: [u8; 0x10],
    nr50: u8,
    nr51: u8,
    nr52: u8,
    sequencer: FrameSequencer,
    sample_rate: u32,
    /// floor(2^32 / max(sample_rate, 2)); used for exact sample deadlines.
    sample_rate_reciprocal: u32,
    sample_timer_accum: u64,
    #[serde(skip)]
    audio_out: Option<AudioProducer>,
    #[serde(with = "crate::save_state::arrays")]
    pcm_samples: [u8; 4],
    #[serde(with = "crate::save_state::arrays")]
    pcm_active: [bool; 4],
    #[serde(with = "crate::save_state::arrays")]
    pcm_mask: [u8; 2],
    speed_factor: f32,
    hp_coef: f32,
    hp_prev_input_left: f32,
    hp_prev_output_left: f32,
    hp_prev_input_right: f32,
    hp_prev_output_right: f32,
    // A constant input can leave a nonzero subnormal fixed point in the f32
    // filter. Reuse that exact state after observing it repeat, so silence
    // does not keep paying for subnormal multiplication on every sample.
    #[serde(skip)]
    hp_steady_left: bool,
    #[serde(skip)]
    hp_steady_right: bool,
    pcm12: u8,
    pcm34: u8,
    pcm_dirty: bool,
    pcm12_ch1_glitch_once: bool,
    #[serde(with = "crate::save_state::arrays")]
    regs: [u8; 0x30],
    cpu_cycles: u64,
    /// Counts 1 MHz ticks; the low two bits determine the phase of the
    /// square channels' low-frequency divider.
    lf_div_counter: u64,
    /// Parity bit that toggles with 2 MHz ticks to align square channels to 1 MHz.
    /// Used for trigger delay calculations.
    // Minimal envelope clock/lock model (inspired by observed hardware behavior)
    ch1_env_clock: EnvelopeClock,
    ch2_env_clock: EnvelopeClock,
    ch4_env_clock: EnvelopeClock,
    // Divider used for envelope countdown scheduling
    div_divider: u32,
    // Powered-on speed switches alternate the double-speed frame-sequencer
    // phase. A delayed falling edge arrives one CPU M-cycle later.
    frame_seq_ds_delay: bool,
    frame_seq_pending_clocks: u8,
    ch1_env_countdown: u8,
    ch2_env_countdown: u8,
    lf_div: u8,
    /// True when the CPU is in double-speed mode (KEY1 bit 0 set and prepared).
    double_speed: bool,
    ch1_last_env_write_cycle: u64,
    apu_enable_tick: u64,
    /// Accumulates CPU cycles to emit 2 MHz ticks (1 tick per 2 CPU cycles).
    mhz2_residual: i32,
    /// Dots before the next square/wave edge, with their output latches settled.
    /// Public timing/register entry points invalidate this conservative deadline.
    quiet_dots: u16,
    /// Square/wave ticks already elapsed within the quiet deadline. Their
    /// outputs cannot change; materialize counters before an event or access.
    deferred_waveform_ticks: u16,
    /// Tracks 2 MHz ticks pre-stepped to compensate for write-before-tick ordering.
    /// Our CPU does write→tick, but hardware steps APU before each bus access.
    wave_prestep_deficit: i32,
    /// True if running in CGB mode; used for model-specific APU quirks.
    model: Model,
    /// State machine for skipping DIV-APU events when APU powers on with DIV bit set.
    skip_div_event: SkipDivEvent,

    // ── Sweep state ──
    /// 128Hz sweep countdown (0-7), incremented when (div_divider & 3) == 3
    sweep_countdown: u8,
    /// Dot countdown until the next `tick_sweep(1)` scheduling point in `tick()`.
    sweep_dot_countdown: u8,
    /// 1 MHz countdown for delayed sweep calculation
    sweep_calc_countdown: u8,
    /// Reload timer for sweep calculation countdown (handles glitches)
    sweep_calc_reload_timer: u8,
    /// Shadow copy of frequency used for sweep calculations
    sweep_shadow_freq: u16,
    /// The delta (addend) to apply during sweep calculation
    sweep_addend: u16,
    /// Completed addend from last calculation
    sweep_completed_addend: u16,
    /// True if sweep shift is zero (no actual shifting)
    sweep_unshifted: bool,
    /// True if an instant calculation was already done this trigger
    sweep_instant_calc_done: bool,
    /// Hold period after channel 1 restart (delays sweep shadow reload)
    ch1_restart_hold: u8,
    /// Skip hold decrement for the write M-cycle (write-before-tick compensation)
    ch1_restart_hold_skip: bool,
    /// True if a negate calculation has been used since last trigger
    sweep_neg_used: bool,
}

pub(crate) struct OutputState {
    sample_rate: u32,
    speed_factor: f32,
    audio_out: Option<AudioProducer>,
}

impl std::fmt::Debug for Apu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Apu")
            .field("nr52", &self.nr52)
            .field("nr50", &self.nr50)
            .field("nr51", &self.nr51)
            .field("sample_rate", &self.sample_rate)
            .field("model", &self.model)
            .field("double_speed", &self.double_speed)
            .finish_non_exhaustive()
    }
}

/// Lightweight snapshot of APU state for test diagnostics.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApuDebugState {
    pub nr52: u8,
    pub ch1_enabled: bool,
    pub ch1_active: bool,
    pub ch1_dac_enabled: bool,
    pub ch1_length: u8,
    pub ch1_length_enable: bool,
    pub ch2_enabled: bool,
    pub ch2_active: bool,
    pub ch2_dac_enabled: bool,
    pub ch2_length: u8,
    pub ch2_length_enable: bool,
    pub ch3_enabled: bool,
    pub ch3_dac_enabled: bool,
    pub ch3_length: u16,
    pub ch3_length_enable: bool,
    pub ch4_enabled: bool,
    pub ch4_dac_enabled: bool,
    pub ch4_length: u8,
    pub ch4_length_enable: bool,
    pub sequencer_step: u8,
}

/// Snapshot of APU register/memory-visible state for boot-handoff parity checks.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApuBootSnapshot {
    pub regs: [u8; 0x30],
    pub wave_ram: [u8; 0x10],
    pub nr50: u8,
    pub nr51: u8,
    pub nr52: u8,
    pub debug: ApuDebugState,
    pub pulse_position: u8,
    pub pulse_countdown: i32,
}

impl Apu {
    pub(crate) fn validate_state(&mut self, model: Model) -> bool {
        // Rebuild arithmetic caches instead of accepting divisors from a file.
        self.ch1.set_sample_length(self.ch1.sample_length);
        self.ch2.set_sample_length(self.ch2.sample_length);
        self.ch3.set_sample_length(self.ch3.sample_length);
        let envelope =
            |e: &Envelope| e.volume < 16 && e.initial < 16 && e.period < 8 && e.timer <= 8;
        let square = |c: &SquareChannel| {
            c.duty < 4
                && c.duty_next < 4
                && c.duty_pos < 8
                && c.frequency < 2048
                && c.sample_length < 2048
                && envelope(&c.envelope)
                && c.sweep.as_ref().is_none_or(|s| s.shift < 8 && s.period < 8)
        };
        self.model == model
            && !self.defer_cpu_ticks
            && self.pending_cpu_dots == 0
            && square(&self.ch1)
            && square(&self.ch2)
            && envelope(&self.ch4.envelope)
            && self.ch3.current_sample_index < 32
            && self.ch3.wave_position.get() < 32
            && self.ch3.wave_ram_access_index.get() < 16
            && self.ch3.bugged_read_index < 16
            && self.ch3.frequency < 2048
            && self.ch3.sample_length < 2048
            && self.ch3.shift <= 4
            && self.ch4.clock_shift < 16
            && self.ch4.divisor < 8
            && self.sequencer.step < 8
            // Audio stepping keeps the phase below one sample period. An
            // imported larger value can overflow or flood the live queue.
            && self.sample_timer_accum < u64::from(model.clock_hz())
            && self.speed_factor.is_finite()
            && self.speed_factor > 0.0
            && [
                self.hp_coef,
                self.hp_prev_input_left,
                self.hp_prev_output_left,
                self.hp_prev_input_right,
                self.hp_prev_output_right,
            ]
            .iter()
            .all(|v| v.is_finite())
    }
}

impl Apu {
    pub(crate) fn new_power_on(model: Model) -> Self {
        let mut apu = Self::new(model);
        apu.write_reg(0xff26, 0);
        apu
    }

    pub(crate) fn apply_post_boot_state(&mut self) {
        // The boot program enables sound, routes the pulse channel to both
        // speakers, and plays its second note at $7c1. The envelope has
        // reached silence by handoff, but the oscillator is still advancing.
        for (addr, value) in [
            (0xff26, 0x80),
            (0xff24, 0x77),
            (0xff25, 0xf3),
            (0xff11, 0x80),
            (0xff12, 0xf3),
            (0xff13, 0xc1),
            (0xff14, 7),
        ] {
            self.write_reg(addr, value);
        }
        if !self.model.is_sgb() {
            self.regs[4] |= 0x80;
            self.ch1.enabled = true;
            self.ch1.active = true;
            self.ch1.did_tick = true;
            self.ch1.timer = self.ch1.period();
            self.ch1.envelope.volume = 0;
            self.ch1_env_clock.locked = true;
            self.ch1_env_clock.should_lock = true;
        }
        if self.cgb_mode() {
            for i in 0..16 {
                self.write_reg(0xff30 + i, if i & 1 == 0 { 0 } else { 0xff });
            }
            self.ch1.duty_pos = 6;
            self.ch1_env_countdown = 2;
            self.ch2_env_countdown = 1;
            self.ch4.volume_countdown = 1;
            self.set_cgb_boot_audio_phase(false, 0x267c, 0);
        } else {
            self.ch1_env_countdown = if self.model.is_sgb() { 6 } else { 1 };
            self.ch2_env_countdown = 6;
            self.ch4.volume_countdown = 6;
            self.sequencer.step = if self.model.is_sgb() { 2 } else { 1 };
            self.div_divider = u32::from(self.sequencer.step);
            self.sweep_countdown = if self.model.is_sgb() { 4 } else { 2 };
            if !self.model.is_sgb() {
                self.ch1.duty_pos = 2;
                self.ch1.sample_countdown = 11;
            }
        }
    }

    pub(crate) fn set_cgb_boot_audio_phase(&mut self, native: bool, div: u16, extra_dots: i32) {
        // By default the sixth duty step is in progress. Each step of the
        // final $7c1 note takes 126 APU ticks at 2 MHz.
        let period = SquareChannel::sample_countdown_from_length(self.ch1.sample_length) + 1;
        let countdown = if native { 73 } else { 79 };
        let elapsed = 6 * period + period - 1 - countdown + extra_dots / 2;
        self.ch1.duty_pos = elapsed.div_euclid(period).rem_euclid(8) as u8;
        self.ch1.sample_countdown = period - 1 - elapsed.rem_euclid(period);
        self.sequencer.step = (div >> 13) as u8;
        self.div_divider = u32::from(self.sequencer.step);
    }

    /// Returns a snapshot of APU state relevant to post-boot handoff parity.
    #[doc(hidden)]
    pub fn debug_boot_snapshot(&self) -> ApuBootSnapshot {
        let mut pulse = self.ch1.clone();
        if self.deferred_waveform_ticks != 0 {
            pulse.clock_2mhz(i32::from(self.deferred_waveform_ticks));
        }
        ApuBootSnapshot {
            regs: self.regs,
            wave_ram: self.wave_ram,
            nr50: self.nr50,
            nr51: self.nr51,
            nr52: self.nr52,
            debug: self.debug_state(),
            pulse_position: pulse.duty_pos,
            pulse_countdown: pulse.sample_countdown,
        }
    }

    /// Returns a snapshot of internal APU state useful for integration-test diagnostics.
    #[doc(hidden)]
    pub fn debug_state(&self) -> ApuDebugState {
        ApuDebugState {
            nr52: self.nr52,
            ch1_enabled: self.ch1.enabled,
            ch1_active: self.ch1.active,
            ch1_dac_enabled: self.ch1.dac_enabled,
            ch1_length: self.ch1.length,
            ch1_length_enable: self.ch1.length_enable,
            ch2_enabled: self.ch2.enabled,
            ch2_active: self.ch2.active,
            ch2_dac_enabled: self.ch2.dac_enabled,
            ch2_length: self.ch2.length,
            ch2_length_enable: self.ch2.length_enable,
            ch3_enabled: self.ch3.enabled,
            ch3_dac_enabled: self.ch3.dac_enabled,
            ch3_length: self.ch3.length,
            ch3_length_enable: self.ch3.length_enable,
            ch4_enabled: self.ch4.enabled,
            ch4_dac_enabled: self.ch4.dac_enabled,
            ch4_length: self.ch4.length,
            ch4_length_enable: self.ch4.length_enable,
            sequencer_step: self.sequencer.step,
        }
    }

    // Keep <= AUDIO_LATENCY_MS of stereo frames in the queue
    fn max_frames_for_rate(rate: u32) -> usize {
        ((rate as usize * AUDIO_LATENCY_MS as usize) / 1000).max(1)
    }

    fn calc_hp_coef(rate: u32) -> f32 {
        0.999_958_f32.powf(4_194_304.0 / rate as f32)
    }

    /// Set the playback speed factor; values other than 1.0 disable audio output.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed_factor = speed;
    }

    fn tracking_audio(&self) -> bool {
        (self.speed_factor - 1.0).abs() < f32::EPSILON
    }

    /// Number of stereo frames currently queued in the output buffer.
    pub fn queued_frames(&self) -> usize {
        self.audio_out.as_ref().map(|q| q.len()).unwrap_or(0)
    }

    /// Maximum capacity (in frames) of the output ring buffer.
    pub fn max_queue_capacity(&self) -> usize {
        self.audio_out
            .as_ref()
            .map(|q| q.capacity_frames())
            .unwrap_or(0)
    }

    /// Enable lock-free audio output and return a consumer handle that can be
    /// drained by the audio backend.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::apu::Apu;
    /// use vibe_emu_core::hardware::Model;
    ///
    /// let mut apu = Apu::new(Model::default());
    /// let consumer = apu.enable_output(44_100);
    ///
    /// // The consumer can be sent to an audio callback thread.
    /// // After the APU produces samples, drain them:
    /// while let Some((left, right)) = consumer.pop_stereo() {
    ///     // send left/right to the audio device
    ///     let _ = (left, right);
    /// }
    /// ```
    pub fn enable_output(&mut self, sample_rate: u32) -> AudioConsumer {
        self.set_sample_rate(sample_rate);
        let capacity_frames = Self::max_frames_for_rate(sample_rate);
        let (producer, consumer) = audio_queue(capacity_frames);
        self.audio_out = Some(producer);
        consumer
    }

    /// Disable audio output.
    pub fn disable_output(&mut self) {
        self.audio_out = None;
    }

    /// Push a raw stereo sample into the output queue (bypasses speed gating).
    pub fn push_samples(&mut self, left: i16, right: i16) {
        if !self.tracking_audio() {
            return;
        }
        if let Some(out) = &self.audio_out {
            let _ = out.push_stereo(left, right);
        }
    }

    fn read_mask(addr: u16) -> u8 {
        match addr {
            0xFF10 => 0x80,
            0xFF11 => 0x3F,
            0xFF12 => 0x00,
            0xFF13 => 0xFF,
            0xFF14 => 0xBF,
            0xFF16 => 0x3F,
            0xFF17 => 0x00,
            0xFF18 => 0xFF,
            0xFF19 => 0xBF,
            0xFF1A => 0x7F,
            0xFF1B => 0xFF,
            0xFF1C => 0x9F,
            0xFF1D => 0xFF,
            0xFF1E => 0xBF,
            0xFF20 => 0xFF,
            0xFF21 => 0x00,
            0xFF22 => 0x00,
            0xFF23 => 0xBF,
            0xFF24 => 0x00,
            0xFF25 => 0x00,
            0xFF26 => 0x70,
            0xFF15 | 0xFF1F => 0xFF,
            0xFF30..=0xFF3F => 0x00,
            _ => 0xFF,
        }
    }

    fn wave_current_byte_index(&self) -> usize {
        (self.ch3.current_sample_index >> 1) as usize
    }

    fn wave_update_output(&mut self, byte_index: usize, byte: u8) -> bool {
        if self.wave_current_byte_index() != byte_index {
            return false;
        }
        self.ch3.current_sample_byte = byte;
        let nibble = if self.ch3.current_sample_index & 1 == 0 {
            byte >> 4
        } else {
            byte & 0x0F
        };
        self.ch3.wave_sample_buffer = nibble;
        if self.ch3.enabled && self.ch3.dac_enabled {
            let sample = self.ch3.compute_output();
            self.ch3.set_pipeline_sample(sample);
        } else {
            self.ch3.set_pipeline_sample(0);
        }
        true
    }

    fn commit_pending_wave_byte(&mut self, byte_index: usize) -> bool {
        let value = self.ch3.wave_shadow[byte_index];
        self.wave_ram[byte_index] = value;
        self.ch3.wave_shadow[byte_index] = value;
        self.ch3.wave_ram_state &= !(1 << byte_index);
        self.wave_update_output(byte_index, value)
    }

    fn flush_wave_shadow(&mut self) -> bool {
        let mut changed = false;
        while self.ch3.wave_ram_state != 0 {
            let byte_index = self.ch3.wave_ram_state.trailing_zeros() as usize;
            changed |= self.commit_pending_wave_byte(byte_index);
        }
        changed
    }

    fn apply_pending_wave_commits(&mut self) -> bool {
        let mut changed = false;
        if self.ch3.tick_count == 0 {
            return false;
        }
        let final_index = self.ch3.current_sample_index;
        for step in 0..self.ch3.tick_count {
            let finished_sample = final_index.wrapping_sub(step + 1) & 0x1F;
            if finished_sample & 1 == 1 {
                let byte_index = (finished_sample >> 1) as usize;
                if (self.ch3.wave_ram_state & (1 << byte_index)) != 0 {
                    changed |= self.commit_pending_wave_byte(byte_index);
                }
            }
        }
        self.ch3.tick_count = 0;
        changed
    }

    fn finish_bugged_read(&mut self) {
        let byte_index = self.ch3.bugged_read_index as usize;
        if (self.ch3.wave_ram_state & (1 << byte_index)) != 0 {
            self.commit_pending_wave_byte(byte_index);
        }
        let byte = self.wave_ram[byte_index];
        self.wave_update_output(byte_index, byte);
        self.ch3.sample_suppressed.set(false);
        self.ch3.bugged_read_countdown = 0;
        self.mark_pcm_dirty();
    }

    fn advance_bugged_read(&mut self, ticks: u32) {
        if self.ch3.bugged_read_countdown == 0 || ticks == 0 {
            return;
        }
        let countdown = u32::from(self.ch3.bugged_read_countdown);
        if ticks >= countdown {
            self.finish_bugged_read();
        } else {
            self.ch3.bugged_read_countdown -= ticks as u8;
        }
    }

    fn wave_cpu_read_locked(&mut self, _: usize) -> u8 {
        // AGB disconnects CPU access entirely while channel 3 is playing.
        if self.model.is_agb() {
            return 0xff;
        }
        let just_read = self.ch3.wave_form_just_read.get();
        let byte_idx = self.wave_current_byte_index();
        self.ch3.wave_form_just_read.set(false);
        self.ch3.bugged_read_index = byte_idx as u8;
        self.ch3.bugged_read_countdown = 2;
        self.ch3.sample_suppressed.set(true);

        // CPU access selects the same full byte CH3 is reading. DMG adds
        // a narrow access window; it does not duplicate the output nibble.
        // Gambatte ch3_reset_nr4init_freq7fd/7ff_read_ff30 distinguishes
        // bytes 10/32/54 from the old synthesized values 00/22/44.
        if self.cgb_mode() || just_read {
            self.wave_ram[byte_idx]
        } else {
            0xFF
        }
    }

    fn wave_cpu_read(&mut self, index: usize) -> u8 {
        self.ch3.wave_ram_access_index.set(index as u8);
        self.ch3.wave_position.set(self.ch3.current_sample_index);
        let locked = self.ch3.enabled && self.ch3.dac_enabled;
        self.ch3.wave_ram_locked.set(locked);
        if locked {
            self.wave_cpu_read_locked(index)
        } else {
            let changed = self.flush_wave_shadow();
            if changed {
                self.mark_pcm_dirty();
            }
            self.ch3.wave_form_just_read.set(true);
            self.wave_ram[index]
        }
    }

    fn wave_cpu_write(&mut self, index: usize, value: u8) {
        self.ch3.wave_ram_access_index.set(index as u8);
        self.ch3.wave_position.set(self.ch3.current_sample_index);
        let locked = self.ch3.enabled && self.ch3.dac_enabled;
        self.ch3.wave_ram_locked.set(locked);
        if locked {
            if self.model.is_agb() {
                return;
            }
            if !self.cgb_mode() && !self.ch3.wave_form_just_read.get() {
                return;
            }
            let target = self.wave_current_byte_index();
            self.ch3.wave_shadow[target] = value;
            self.ch3.wave_ram_state |= 1 << target;
            self.ch3.bugged_read_index = target as u8;
            self.ch3.bugged_read_countdown = 2;
            self.ch3.sample_suppressed.set(true);
            self.ch3.wave_form_just_read.set(false);
        } else {
            let mut changed = self.flush_wave_shadow();
            self.wave_ram[index] = value;
            self.ch3.wave_shadow[index] = value;
            changed |= self.wave_update_output(index, value);
            if changed {
                self.mark_pcm_dirty();
            }
        }
    }

    /// Returns the pending wave RAM write mask (one bit per byte) for debugging and tests.
    pub fn wave_pending_mask(&self) -> u16 {
        self.ch3.wave_ram_state
    }

    /// Returns the staged shadow byte for the given wave RAM index (used for testing).
    pub fn wave_shadow_byte(&self, index: usize) -> u8 {
        self.ch3.wave_shadow[index]
    }

    fn power_off(&mut self) {
        // On DMG, length counters survive power off/on cycles
        let ch1_len = self.ch1.length;
        let ch2_len = self.ch2.length;
        let ch3_len = self.ch3.length;
        let ch4_len = self.ch4.length;
        self.ch1 = SquareChannel::new(true);
        self.ch2 = SquareChannel::new(false);
        self.ch3 = WaveChannel::default();
        self.ch4 = NoiseChannel::default();
        self.regs.fill(0);
        if !self.cgb_mode() {
            self.ch1.length = ch1_len;
            self.ch2.length = ch2_len;
            self.ch3.length = ch3_len;
            self.ch4.length = ch4_len;
        }
        self.nr50 = 0;
        self.nr51 = 0;
        // NR52 controls emulated hardware, not the frontend's audio stream.
        // Keep the queue, host sample phase, and playback-speed setting so
        // powering the APU back on resumes audio through the same consumer.
        self.pcm_samples = [0; 4];
        self.pcm_active = [false; 4];
        self.pcm_mask = [0xFF; 2];
        self.hp_coef = Apu::calc_hp_coef(self.sample_rate);
        self.hp_prev_input_left = 0.0;
        self.hp_prev_output_left = 0.0;
        self.hp_prev_input_right = 0.0;
        self.hp_prev_output_right = 0.0;
        self.hp_steady_left = false;
        self.hp_steady_right = false;
        self.pcm12 = 0;
        self.pcm34 = 0;
        self.pcm_dirty = false;
        self.pcm12_ch1_glitch_once = false;
        self.ch1_last_env_write_cycle = 0;
        self.apu_enable_tick = 0;
        self.mhz2_residual = 0;
        self.lf_div = 1;
        self.ch1_env_clock = EnvelopeClock::default();
        self.ch2_env_clock = EnvelopeClock::default();
        self.ch4_env_clock = EnvelopeClock::default();
        self.ch1_env_countdown = 0;
        self.ch2_env_countdown = 0;
        self.div_divider = 0;
        self.frame_seq_ds_delay = false;
        self.frame_seq_pending_clocks = 0;
        self.skip_div_event = SkipDivEvent::Inactive;
        self.sweep_dot_countdown = 1;
        self.sweep_countdown = 0;
        self.sweep_calc_countdown = 0;
        self.sweep_calc_reload_timer = 0;
        self.sweep_shadow_freq = 0;
        self.sweep_addend = 0;
        self.sweep_completed_addend = 0;
        self.sweep_unshifted = false;
        self.sweep_instant_calc_done = false;
        self.ch1_restart_hold = 0;
        self.ch1_restart_hold_skip = false;
        self.sweep_neg_used = false;
    }

    /// Update envelope clock state, handling lock conditions.
    ///
    /// Derived from SameBoy's `set_envelope_clock` function.
    /// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    /// <https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/apu.c>
    #[inline]
    fn set_envelope_clock(clock: &mut EnvelopeClock, value: bool, direction_add: bool, volume: u8) {
        if clock.clock == value {
            return;
        }
        if value {
            clock.clock = true;
            clock.should_lock =
                (volume == 0x0F && direction_add) || (volume == 0x00 && !direction_add);
        } else {
            clock.clock = false;
            if clock.should_lock {
                clock.locked = true;
            }
        }
    }

    /// Core of the NRX2 glitch logic, using the channel's envelope clock/lock state.
    ///
    /// This "zombie mode" implementation is derived from SameBoy's `_nrx2_glitch` function.
    /// The complex envelope behavior when NRX2 is written while the channel is active
    /// was reverse-engineered and documented by LIJI32 in SameBoy.
    /// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    /// <https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/apu.c>
    fn nrx2_glitch_step(mut vol: u8, new_v: u8, old_v: u8, lock: &mut EnvelopeClock) -> u8 {
        let old_period = old_v & 0x07;
        let new_period = new_v & 0x07;
        let new_add = new_v & 0x08 != 0;
        // If the envelope clock is currently high, countdown would reload to new period.
        if lock.clock {
            // Our countdown is kept externally; observable effect is handled by secondary event.
        }
        let mut should_tick = (new_period != 0) && (old_period == 0) && !lock.locked;
        let should_invert = (new_v ^ old_v) & 0x08 != 0;

        if (new_v & 0x0F) == 0x08 && (old_v & 0x0F) == 0x08 && !lock.locked {
            should_tick = true;
        }

        if should_invert {
            if new_add {
                if old_period == 0 && !lock.locked {
                    vol ^= 0x0F;
                } else {
                    vol = 0x0Eu8.wrapping_sub(vol) & 0x0F;
                }
                // Prevent ticking after the special inversion
                should_tick = false;
            } else {
                vol = 0x10u8.wrapping_sub(vol) & 0x0F;
            }
        }

        if should_tick {
            if new_add {
                vol = vol.wrapping_add(1);
            } else {
                vol = vol.wrapping_sub(1);
            }
            vol &= 0x0F;
        } else if new_period == 0 && lock.clock {
            // Clear the envelope clock if period becomes 0 while clock is high.
            Apu::set_envelope_clock(lock, false, false, 0);
        }
        vol & 0x0F
    }

    /// Apply the NRX2 write glitch ("zombie mode") to the given current volume for a square channel.
    // Adapted from SameBoy v1.0.2, Core/apu.c (nrx2_glitch).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn apply_nrx2_glitch_square(&mut self, ch: u8, vol: u8, old_val: u8, new_val: u8) -> u8 {
        let model = self.model;
        let lock = if ch == 1 {
            &mut self.ch1_env_clock
        } else {
            &mut self.ch2_env_clock
        };
        // On pre CGB-D models (DMG and up to CGB-C) the glitch behaves as if two writes happen via 0xFF
        let is_old_model = !model.is_cgb()
            || matches!(
                model.cgb_revision(),
                Some(CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB | CgbRevision::RevC)
            );
        if is_old_model {
            let v1 = Apu::nrx2_glitch_step(vol, 0xFF, old_val, lock);
            Apu::nrx2_glitch_step(v1, new_val, 0xFF, lock)
        } else {
            Apu::nrx2_glitch_step(vol, new_val, old_val, lock)
        }
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (_nrx2_glitch).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn nrx2_glitch_noise_step(&mut self, new_val: u8, old_val: u8) {
        let lock = &mut self.ch4_env_clock;
        if lock.clock {
            self.ch4.volume_countdown = new_val & 0x07;
        }

        let mut should_tick = (new_val & 0x07) != 0 && (old_val & 0x07) == 0 && !lock.locked;
        let should_invert = (new_val ^ old_val) & 0x08 != 0;

        if (new_val & 0x0F) == 0x08 && (old_val & 0x0F) == 0x08 && !lock.locked {
            should_tick = true;
        }

        if should_invert {
            if new_val & 0x08 != 0 {
                if (old_val & 0x07) == 0 && !lock.locked {
                    self.ch4.current_volume ^= 0x0F;
                } else {
                    self.ch4.current_volume =
                        (0x0E_u8.wrapping_sub(self.ch4.current_volume)) & 0x0F;
                }
                should_tick = false;
            } else {
                self.ch4.current_volume = (0x10_u8.wrapping_sub(self.ch4.current_volume)) & 0x0F;
            }
        }

        if should_tick {
            if new_val & 0x08 != 0 {
                self.ch4.current_volume = (self.ch4.current_volume + 1) & 0x0F;
            } else {
                self.ch4.current_volume = self.ch4.current_volume.wrapping_sub(1) & 0x0F;
            }
        } else if (new_val & 0x07) == 0 && lock.clock {
            Apu::set_envelope_clock(lock, false, false, 0);
        }

        self.ch4.envelope.volume = self.ch4.current_volume;
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (nrx2_glitch).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn apply_nrx2_glitch_noise(&mut self, old_val: u8, new_val: u8) {
        if self.is_pre_de_revision() {
            self.nrx2_glitch_noise_step(0xFF, old_val);
            self.nrx2_glitch_noise_step(new_val, 0xFF);
        } else {
            self.nrx2_glitch_noise_step(new_val, old_val);
        }
        self.ch4.envelope.initial = new_val >> 4;
        self.ch4.envelope.period = new_val & 0x07;
        self.ch4.envelope.add = new_val & 0x08 != 0;
    }
    fn new_internal() -> Self {
        let mut apu = Self {
            defer_cpu_ticks: false,
            pending_cpu_dots: 0,
            pending_cpu_div: 0,
            pending_dot_div: 0,
            pending_double_speed: false,
            ch1: SquareChannel::new(true),
            ch2: SquareChannel::new(false),
            ch3: WaveChannel::default(),
            ch4: NoiseChannel::default(),
            wave_ram: [0; 0x10],
            regs: POWER_ON_REGS,
            nr50: 0x77,
            nr51: 0xF3,
            nr52: 0xF1,
            sequencer: FrameSequencer::new(),
            sample_rate: 44_100,
            sample_rate_reciprocal: ((1u64 << 32) / 44_100) as u32,
            sample_timer_accum: 0,
            audio_out: None,
            pcm_samples: [0; 4],
            pcm_active: [false; 4],
            pcm_mask: [0xFF; 2],
            speed_factor: 1.0,
            hp_coef: Apu::calc_hp_coef(44_100),
            hp_prev_input_left: 0.0,
            hp_prev_output_left: 0.0,
            hp_prev_input_right: 0.0,
            hp_prev_output_right: 0.0,
            hp_steady_left: false,
            hp_steady_right: false,
            pcm12: 0,
            pcm34: 0,
            pcm_dirty: true,
            pcm12_ch1_glitch_once: false,
            cpu_cycles: 0,
            lf_div_counter: 0,
            lf_div: 1,
            double_speed: false,
            ch1_last_env_write_cycle: 0,
            apu_enable_tick: 0,
            mhz2_residual: 0,
            quiet_dots: 0,
            deferred_waveform_ticks: 0,
            wave_prestep_deficit: 0,
            model: Model::default(),
            ch1_env_clock: EnvelopeClock::default(),
            ch2_env_clock: EnvelopeClock::default(),
            ch4_env_clock: EnvelopeClock::default(),
            div_divider: 0,
            frame_seq_ds_delay: false,
            frame_seq_pending_clocks: 0,
            ch1_env_countdown: 0,
            ch2_env_countdown: 0,
            skip_div_event: SkipDivEvent::Inactive,
            // Sweep state initialization
            sweep_countdown: 0,
            sweep_dot_countdown: 1,
            sweep_calc_countdown: 0,
            sweep_calc_reload_timer: 0,
            sweep_shadow_freq: 0,
            sweep_addend: 0,
            sweep_completed_addend: 0,
            sweep_unshifted: false,
            sweep_instant_calc_done: false,
            ch1_restart_hold: 0,
            ch1_restart_hold_skip: false,
            sweep_neg_used: false,
        };

        // Apply power-on register defaults (boot ROM may be skipped).
        apu.ch1.duty = 2;
        apu.ch1.duty_next = 2;
        apu.ch1.length = 0x3F;
        apu.ch1.envelope.initial = 0xF;
        apu.ch1.envelope.volume = 0xF;
        apu.ch1.envelope.period = 3;
        apu.ch1.frequency = 0x03FF;
        apu.ch1.dac_enabled = true;

        apu.ch2.length = 0x3F;
        apu.ch2.frequency = 0x03FF;
        apu.ch2.dac_enabled = false;

        apu.ch3.dac_enabled = true;
        apu.ch3.length = 0xFF;
        apu.ch3.frequency = 0x03FF;

        apu.ch4.length = 0xFF;
        apu.ch4.dac_enabled = false;

        apu
    }

    /// Create an APU for the given hardware model.
    pub fn new(model: Model) -> Self {
        let mut apu = Self::new_internal();
        apu.model = model;
        apu.hp_coef = Apu::calc_hp_coef(apu.sample_rate);
        apu
    }

    #[inline]
    fn cgb_mode(&self) -> bool {
        self.model.is_cgb()
    }

    #[inline]
    fn cgb_revision(&self) -> CgbRevision {
        self.model.cgb_revision().unwrap_or_default()
    }

    #[inline]
    fn dmg_revision(&self) -> DmgRevision {
        self.model.dmg_revision().unwrap_or_default()
    }

    pub(crate) fn take_output_state(&mut self) -> OutputState {
        OutputState {
            sample_rate: self.sample_rate,
            speed_factor: self.speed_factor,
            audio_out: self.audio_out.take(),
        }
    }

    pub(crate) fn restore_output_state(&mut self, state: OutputState) {
        self.sample_rate = state.sample_rate;
        self.sample_rate_reciprocal = ((1u64 << 32) / u64::from(state.sample_rate.max(2))) as u32;
        self.speed_factor = state.speed_factor;
        self.hp_coef = Apu::calc_hp_coef(state.sample_rate);
        self.hp_steady_left = false;
        self.hp_steady_right = false;
        self.audio_out = state.audio_out;
    }

    /// Inspect stored register/channel state without advancing audio or consuming
    /// CPU access effects. Wave RAM is unblocked; PCM reflects the cached output.
    pub(crate) fn peek_reg(&self, addr: u16) -> u8 {
        match addr {
            0xFF26 => {
                (self.nr52 & 0x80)
                    | u8::from(self.ch1.enabled)
                    | (u8::from(self.ch2.enabled) << 1)
                    | (u8::from(self.ch3.enabled) << 2)
                    | (u8::from(self.ch4.enabled) << 3)
                    | Self::read_mask(addr)
            }
            0xFF30..=0xFF3F => self.wave_ram[(addr - 0xFF30) as usize],
            0xFF10..=0xFF25 | 0xFF27..=0xFF2F => {
                self.regs[(addr - 0xFF10) as usize] | Self::read_mask(addr)
            }
            0xFF76 if self.cgb_mode() && self.nr52 & 0x80 != 0 => self.pcm12,
            0xFF77 if self.cgb_mode() && self.nr52 & 0x80 != 0 => self.pcm34,
            _ => 0xFF,
        }
    }

    /// Read an APU register at `addr`.
    pub fn read_reg(&mut self, addr: u16) -> u8 {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        if addr == 0xFF26 {
            // Process any pending sweep calculation before reading channel status
            // This is called before reading NR52
            // Only process if reload_timer has expired (== 0)
            if self.sweep_instant_calc_done
                && self.sweep_calc_countdown == 0
                && self.sweep_calc_reload_timer == 0
            {
                self.sweep_calculation_done();
                self.sweep_instant_calc_done = false;
            }

            let mut val = self.regs[(addr - 0xFF10) as usize] & 0x7F;
            val |= self.nr52 & 0x80;
            if self.ch1.enabled {
                val |= 0x01;
            }
            if self.ch2.enabled {
                val |= 0x02;
            }
            if self.ch3.enabled {
                val |= 0x04;
            }
            if self.ch4.enabled {
                val |= 0x08;
            }
            return val | Apu::read_mask(addr);
        }

        if (0xFF30..=0xFF3F).contains(&addr) {
            let index = (addr - 0xFF30) as usize;
            // DMG needs prestep to align the wave_form_just_read timing window
            // with an advance-before-read ordering. CGB always redirects
            // reads to the current position, so the extra advance would put us
            // 2 ticks ahead of the correct phase.
            if !self.cgb_mode() {
                self.prestep_wave();
            }
            return self.wave_cpu_read(index);
        }

        let idx = (addr - 0xFF10) as usize;
        self.regs[idx] | Apu::read_mask(addr)
    }

    /// Read a PCM output register (0xFF76 / 0xFF77, CGB only).
    pub fn read_pcm(&mut self, addr: u16) -> u8 {
        self.flush_cpu_ticks();
        if !self.cgb_mode() || self.nr52 & 0x80 == 0 {
            return 0xFF;
        }
        self.ensure_pcm_regs_fresh();
        match addr {
            0xFF76 => {
                if self.pcm12_ch1_glitch_once {
                    self.pcm12_ch1_glitch_once = false;
                    self.pcm12 & 0xF0
                } else {
                    self.pcm12
                }
            }
            0xFF77 => self.pcm34,
            _ => 0xFF,
        }
    }

    /// Return the current PCM channel-enable mask for both PCM registers.
    pub fn pcm_mask(&mut self) -> [u8; 2] {
        self.ensure_pcm_regs_fresh();
        self.pcm_mask
    }

    /// Return the current raw PCM nibble samples for all four channels.
    pub fn pcm_samples(&mut self) -> [u8; 4] {
        self.ensure_pcm_regs_fresh();
        self.pcm_samples
    }

    /// The low-frequency divider phase (bits 0–1 of the internal LF counter).
    pub fn lf_div_phase(&self) -> u8 {
        (self.lf_div_counter & 0x3) as u8
    }

    /// Notify the APU that the CPU divider (FF04) was just reset.
    ///
    /// `prev_div` is the 16-bit internal divider value before the write.
    pub fn on_div_reset(&mut self, prev_div: u16, double_speed: bool) {
        self.on_div_reset_inner(prev_div, double_speed, false);
    }

    pub(crate) fn on_speed_switch_div_reset(&mut self, prev_div: u16, double_speed: bool) {
        self.on_div_reset_inner(prev_div, double_speed, true);
    }

    fn on_div_reset_inner(&mut self, prev_div: u16, double_speed: bool, speed_switch: bool) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        if self.nr52 & 0x80 == 0 {
            return;
        }
        // APU frame sequencer is clocked by DIV bit 4 in single-speed and DIV
        // bit 5 in double-speed. Our `prev_div` is the internal 16-bit divider
        // (DIV register is the upper 8 bits), so these correspond to bits 12/13.
        let bit = if double_speed { 13 } else { 12 };
        let prev_bit = (prev_div >> bit) & 1;
        // STOP's divider reset misses the first M-cycle after the APU
        // divider rises. Ordinary FF04 writes still clock that edge.
        let rising_edge = prev_div & ((1 << bit) - 1) < 4;
        if prev_bit == 1 && !(speed_switch && rising_edge) {
            self.handle_div_event();
        }
        self.frame_seq_pending_clocks = 0;
    }

    pub(crate) fn on_speed_switch(&mut self, double_speed: bool) {
        self.flush_cpu_ticks();
        if double_speed && self.nr52 & 0x80 != 0 {
            // STOP releases the double-speed CPU one LCD dot before the
            // running peripheral clock resumes its old phase.
            self.mhz2_residual -= 1;
            self.quiet_dots = 0;
            self.frame_seq_ds_delay = !self.frame_seq_ds_delay;
        }
    }

    fn handle_div_rising_edge(&mut self) {
        // Rising edge (secondary event): if countdown is zero, raise clock and reload countdown from period.
        if self.ch1.active && self.ch1_env_countdown == 0 {
            let nrx2 = self.regs[0x02]; // NR12
            if nrx2 & 0x07 != 0 {
                Apu::set_envelope_clock(
                    &mut self.ch1_env_clock,
                    true,
                    nrx2 & 0x08 != 0,
                    self.ch1.envelope.volume,
                );
                self.ch1_env_countdown = nrx2 & 0x07;
            }
        }
        if self.ch2.active && self.ch2_env_countdown == 0 {
            let nrx2 = self.regs[0x07]; // NR22
            if nrx2 & 0x07 != 0 {
                Apu::set_envelope_clock(
                    &mut self.ch2_env_clock,
                    true,
                    nrx2 & 0x08 != 0,
                    self.ch2.envelope.volume,
                );
                self.ch2_env_countdown = nrx2 & 0x07;
            }
        }
        if self.ch4.enabled && self.ch4.volume_countdown == 0 {
            let nrx2 = self.regs[NR42_IDX]; // NR42
            if nrx2 & 0x07 != 0 {
                Apu::set_envelope_clock(
                    &mut self.ch4_env_clock,
                    true,
                    nrx2 & 0x08 != 0,
                    self.ch4.envelope.volume,
                );
                self.ch4.volume_countdown = nrx2 & 0x07;
            }
        }
    }

    /// Tick the DIV-driven APU frame sequencer.
    ///
    /// `div_prev`/`div_now` are in the CPU divider domain (the same internal
    /// 16-bit divider that backs rDIV). CGB speed switching resets this divider
    /// and changes its rate relative to the APU's dot clock.
    pub fn tick_frame_sequencer(&mut self, div_prev: u16, div_now: u16, double_speed: bool) {
        self.tick_frame_sequencer_steps(div_prev, div_now.wrapping_sub(div_prev), double_speed);
    }

    /// Advance the frame sequencer by explicit divider `steps`.
    pub fn tick_frame_sequencer_steps(&mut self, div_prev: u16, steps: u16, double_speed: bool) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        if self.nr52 & 0x80 == 0 || steps == 0 {
            return;
        }

        let bit = if double_speed { 13 } else { 12 };
        let toggle_span = 1u16 << bit;
        if self.frame_seq_ds_delay && double_speed {
            let mut div = div_prev;
            let mut remaining = steps;
            while remaining != 0 {
                let to_edge = toggle_span - (div & (toggle_span - 1));
                let pending = self.frame_seq_pending_clocks;
                let advance = remaining.min(to_edge).min(if pending == 0 {
                    u16::MAX
                } else {
                    u16::from(pending)
                });
                div = div.wrapping_add(advance);
                remaining -= advance;
                if pending != 0 {
                    self.frame_seq_pending_clocks -= advance as u8;
                    if self.frame_seq_pending_clocks == 0 {
                        self.handle_div_event();
                    }
                }
                if advance == to_edge {
                    if div & toggle_span == 0 {
                        self.frame_seq_pending_clocks = 4;
                    } else {
                        self.handle_div_rising_edge();
                    }
                }
            }
            return;
        }
        if steps <= toggle_span {
            let div_now = div_prev.wrapping_add(steps);
            if ((div_prev ^ div_now) & toggle_span) == 0 {
                return;
            }
            if ((div_now >> bit) & 1) == 0 {
                self.handle_div_event();
            } else {
                self.handle_div_rising_edge();
            }
            return;
        }

        let mut div = div_prev;
        let mut remaining = steps;
        let lower_mask = toggle_span - 1;

        while remaining > 0 {
            let low = div & lower_mask;
            let to_toggle = lower_mask.wrapping_sub(low).wrapping_add(1);

            if to_toggle > remaining {
                break;
            }

            div = div.wrapping_add(to_toggle);
            remaining -= to_toggle;

            if ((div >> bit) & 1) == 0 {
                self.handle_div_event();
            } else {
                self.handle_div_rising_edge();
            }
        }
    }

    /// Write an APU register with knowledge of the current DIV state.
    /// The `div` parameter should be the 16-bit internal divider value (timer.div).
    /// NR52 samples the divider on power-up. Pulse triggers can also overlap
    /// a divider edge that clocks the envelope or sweep counter.
    pub fn write_reg_with_div(&mut self, addr: u16, val: u8, div: u16, double_speed: bool) {
        self.flush_cpu_ticks();
        if addr == 0xFF26 && val & 0x80 != 0 && self.nr52 & 0x80 == 0 {
            // APU is being powered on - check if the DIV APU bit is already set.
            // In normal speed, bit 12 drives the frame sequencer.
            // In double speed, bit 13 drives the frame sequencer.
            let bit = if double_speed { 13 } else { 12 };
            // The CPU presents the write before ticking its M-cycle. NR52
            // sees the rising divider edge on the release of that strobe.
            if ((div | div.wrapping_add(4)) >> bit) & 1 == 1 {
                // The DIV APU bit is already set, so we should skip the first
                // falling edge event that would otherwise occur.
                self.skip_div_event = SkipDivEvent::Skip;
                // When skip mechanism is active, div_divider starts at 1
                // so that after the Skipped event (which doesn't increment),
                // the length counter check (div_divider & 1) == 1 fails.
                self.div_divider = 1;
            }
        }
        self.write_reg(addr, val);
        // Trigger loads take priority over the counter clock at the end of
        // the write. Sweep has an additional two 2-MHz ticks of hold on CGB.
        if matches!(addr, 0xff14 | 0xff19)
            && val & 0x80 != 0
            && self.nr52 & 0x80 != 0
            && self.skip_div_event == SkipDivEvent::Inactive
        {
            let span = 8192u16 << u32::from(double_speed);
            let until_clock = span - (div & (span - 1));
            let reload_hold = 4u16 << u32::from(double_speed);
            if until_clock <= reload_hold && self.div_divider & 7 == 6 {
                let count = if addr == 0xff14 {
                    &mut self.ch1_env_countdown
                } else {
                    &mut self.ch2_env_countdown
                };
                *count = (*count + 1) & 7;
            }
            let sweep_hold = reload_hold << u32::from(self.cgb_mode());
            if addr == 0xff14 && until_clock <= sweep_hold && self.div_divider & 3 == 2 {
                self.sweep_countdown = self.sweep_countdown.wrapping_sub(1) & 7;
            }
        }
    }

    /// Write an APU register at `addr`.
    pub fn write_reg(&mut self, addr: u16, mut val: u8) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        if self.nr52 & 0x80 == 0 && addr != 0xFF26 && !(0xFF30..=0xFF3F).contains(&addr) {
            // On DMG, NR11/NR21/NR31/NR41 length writes are allowed even when APU is off
            if !self.cgb_mode() && matches!(addr, 0xFF11 | 0xFF16 | 0xFF1B | 0xFF20) {
                if matches!(addr, 0xFF11 | 0xFF16) {
                    val &= 0x3F;
                }
            } else {
                return;
            }
        }

        let idx = (addr - 0xFF10) as usize;
        let old_val = if (0xFF10..=0xFF3F).contains(&addr) {
            self.regs[idx]
        } else {
            0
        };

        if addr != 0xFF26 && (0xFF10..=0xFF3F).contains(&addr) {
            self.regs[idx] = val;
        }

        match addr {
            0xFF10 => {
                // Handle NR10 glitch during ongoing sweep calculation
                if self.sweep_calc_countdown > 0 || self.sweep_calc_reload_timer > 0 {
                    // Glitch handling for writes during calculation
                }

                let old_negate = if matches!(
                    self.cgb_revision(),
                    CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB | CgbRevision::RevC
                ) {
                    true // On old CGB revisions, treat old_negate as true
                } else {
                    old_val & 0x08 != 0
                };
                let new_negate = val & 0x08 != 0;

                // If sweep went from negate to non-negate and a calculation was done,
                // disable the channel (APU bug)
                if old_negate && !new_negate {
                    let overflow = self.sweep_shadow_freq
                        .wrapping_add(self.sweep_completed_addend)
                        .wrapping_add(1) // +1 for negate mode
                        > 0x07FF;
                    if overflow {
                        self.ch1.enabled = false;
                        self.ch1.active = false;
                    }
                }

                // Update the legacy sweep struct parameters only (for debug access)
                if let Some(s) = self.ch1.sweep.as_mut() {
                    s.period = (val >> 4) & 0x07;
                    s.negate = val & 0x08 != 0;
                    s.shift = val & 0x07;
                }
            }
            0xFF11 => {
                self.ch1.write_duty(val >> 6);
                self.ch1.length = 64 - (val & 0x3F);
                self.mark_pcm_dirty();
            }
            0xFF12 => {
                if self.ch1.enabled {
                    // Apply NRX2 glitch to current volume and update envelope params without resetting volume
                    let clock_high = self.ch1_env_clock.clock;
                    let new_vol =
                        self.apply_nrx2_glitch_square(1, self.ch1.envelope.volume, old_val, val);
                    self.ch1.envelope.volume = new_vol & 0x0F;
                    self.ch1.envelope.initial = val >> 4;
                    self.ch1.envelope.period = val & 0x07;
                    self.ch1.envelope.add = val & 0x08 != 0;
                    if clock_high {
                        self.ch1_env_countdown = self.ch1.envelope.period & 7;
                    }
                } else {
                    self.ch1.envelope.reset(val);
                    // When disabled, clear envelope lock state
                    self.ch1_env_clock = EnvelopeClock::default();
                }
                self.ch1.dac_enabled = val & 0xF8 != 0;
                if !self.ch1.dac_enabled {
                    self.ch1.enabled = false;
                    self.ch1.active = false;
                    self.ch1_env_clock = EnvelopeClock::default();
                }
                self.ch1_last_env_write_cycle = self.cpu_cycles;
                self.mark_pcm_dirty();
            }
            0xFF13 => self.ch1.write_frequency_low(val),
            0xFF14 => {
                let prev = self.ch1.length_enable;
                let length_enable = val & 0x40 != 0;
                self.capture_old_cgb_pcm12_glitch_on_ch1_freq_write(old_val, val);
                self.apply_square_de_freq_change_phase_quirk(1, old_val, val);
                self.ch1.write_frequency_high(val);
                let triggered = val & 0x80 != 0;
                if triggered && !self.cgb_mode() {
                    self.extra_length_clock_square(prev, length_enable, false, 1);
                    self.trigger_square(1, prev);
                } else {
                    let mut effective_prev = prev;
                    if triggered {
                        if self.ch1.length == 0 {
                            effective_prev = false;
                        }
                        self.trigger_square(1, prev);
                    }
                    self.extra_length_clock_square(effective_prev, length_enable, triggered, 1);
                }
            }
            0xFF16 => {
                self.ch2.write_duty(val >> 6);
                self.ch2.length = 64 - (val & 0x3F);
                self.mark_pcm_dirty();
            }
            0xFF17 => {
                if self.ch2.enabled {
                    let clock_high = self.ch2_env_clock.clock;
                    let new_vol =
                        self.apply_nrx2_glitch_square(2, self.ch2.envelope.volume, old_val, val);
                    self.ch2.envelope.volume = new_vol & 0x0F;
                    self.ch2.envelope.initial = val >> 4;
                    self.ch2.envelope.period = val & 0x07;
                    self.ch2.envelope.add = val & 0x08 != 0;
                    if clock_high {
                        self.ch2_env_countdown = self.ch2.envelope.period & 7;
                    }
                } else {
                    self.ch2.envelope.reset(val);
                    self.ch2_env_clock = EnvelopeClock::default();
                }
                self.ch2.dac_enabled = val & 0xF8 != 0;
                if !self.ch2.dac_enabled {
                    self.ch2.enabled = false;
                    self.ch2.active = false;
                    self.ch2_env_clock = EnvelopeClock::default();
                }
                self.mark_pcm_dirty();
            }
            0xFF18 => self.ch2.write_frequency_low(val),
            0xFF19 => {
                let prev = self.ch2.length_enable;
                let length_enable = val & 0x40 != 0;
                self.apply_square_de_freq_change_phase_quirk(2, old_val, val);
                self.ch2.write_frequency_high(val);
                let triggered = val & 0x80 != 0;
                if triggered && !self.cgb_mode() {
                    self.extra_length_clock_square(prev, length_enable, false, 2);
                    self.trigger_square(2, prev);
                } else {
                    let mut effective_prev = prev;
                    if triggered {
                        if self.ch2.length == 0 {
                            effective_prev = false;
                        }
                        self.trigger_square(2, prev);
                    }
                    self.extra_length_clock_square(effective_prev, length_enable, triggered, 2);
                }
            }
            0xFF1A => {
                self.ch3.dac_enabled = val & 0x80 != 0;
                if !self.ch3.dac_enabled {
                    self.ch3.enabled = false;
                    self.ch3.wave_ram_locked.set(false);
                    self.ch3.sample_suppressed.set(true);
                    self.ch3.pending_reset = false;
                    self.ch3.set_pipeline_sample(0);
                    self.mark_pcm_dirty();
                }
            }
            0xFF1B => self.ch3.length = 256 - val as u16,
            0xFF1C => {
                let shift_table = [4, 0, 1, 2];
                self.ch3.shift = shift_table[((val >> 5) & 0x03) as usize];
                if self.ch3.enabled && self.ch3.dac_enabled {
                    let sample = self.ch3.compute_output();
                    self.ch3.set_pipeline_sample(sample);
                    self.mark_pcm_dirty();
                }
            }
            0xFF1D => {
                self.ch3.frequency = (self.ch3.frequency & 0x700) | val as u16;
                self.ch3
                    .set_sample_length((self.ch3.sample_length & 0x700) | val as u16);
                if self.ch3.bugged_read_countdown == 1 {
                    let mut countdown =
                        WaveChannel::period_from_sample_length(self.ch3.sample_length) - 1;
                    if countdown < 0 {
                        countdown = 0;
                    }
                    self.ch3.sample_countdown = countdown;
                }
            }
            0xFF1E => {
                let prev = self.ch3.length_enable;
                let length_enable = val & 0x40 != 0;
                self.ch3.frequency = (self.ch3.frequency & 0xFF) | (((val & 0x07) as u16) << 8);
                self.ch3.set_sample_length(
                    (self.ch3.sample_length & 0xFF) | (((val & 0x07) as u16) << 8),
                );
                let triggered = val & 0x80 != 0;
                if triggered && !self.cgb_mode() {
                    self.prestep_wave();
                    self.extra_length_clock_wave(prev, length_enable, false);
                    let was_enabled = self.ch3.enabled && self.ch3.dac_enabled;
                    self.trigger_wave(was_enabled, prev, length_enable);
                    // Some hardware advances the APU before the trigger handler runs,
                    // so those ticks hit the old (pre-trigger) state. Our model
                    // fires the trigger first, then ticks the new state. Absorb
                    // the post-trigger tick so the fresh countdown isn't shortened.
                    self.wave_prestep_deficit = if self.double_speed { 1 } else { 2 };
                    self.mark_pcm_dirty();
                } else {
                    let mut effective_prev = prev;
                    if triggered {
                        if self.ch3.length == 0 {
                            effective_prev = false;
                        }
                        let was_enabled = self.ch3.enabled && self.ch3.dac_enabled;
                        self.trigger_wave(was_enabled, prev, length_enable);
                        self.mark_pcm_dirty();
                    }
                    self.extra_length_clock_wave(effective_prev, length_enable, triggered);
                }
            }
            0xFF20 => {
                self.ch4.length = 64 - (val & 0x3F);
                #[cfg(feature = "apu-trace")]
                self.trace_noise_state("NR41", Some(val));
            }
            0xFF21 => {
                let new_dac = val & 0xF8 != 0;
                if self.ch4.enabled {
                    self.apply_nrx2_glitch_noise(old_val, val);
                } else {
                    self.ch4.envelope.reset(val);
                    self.ch4.current_volume = self.ch4.envelope.volume & 0x0F;
                    self.ch4.volume_countdown = val & 0x07;
                }
                self.ch4.dac_enabled = new_dac;
                if !self.ch4.dac_enabled {
                    self.ch4.enabled = false;
                    self.ch4.sample_suppressed = true;
                    self.ch4.pending_disable = false;
                    self.ch4.pending_reset = false;
                    self.ch4.dmg_delayed_start = 0;
                    self.ch4_env_clock = EnvelopeClock::default();
                    self.ch4.set_pipeline_sample(0);
                }
                #[cfg(feature = "apu-trace")]
                self.trace_noise_state("NR42", Some(val));
                self.mark_pcm_dirty();
            }
            0xFF22 => {
                let prev_shift = (old_val >> 4) & 0x0F;
                let new_shift = (val >> 4) & 0x0F;
                self.ch4.clock_shift = val >> 4;
                self.ch4.narrow = val & 0x08 != 0;
                self.ch4.divisor = val & 0x07;

                let effective = self.effective_noise_counter();
                let old_bit = ((effective >> prev_shift) & 1) != 0;
                let new_bit = ((effective >> new_shift) & 1) != 0;

                if self.ch4.countdown_reloaded {
                    let base = self.ch4.base_divisor();
                    let offset = self.noise_alignment_offset(base);
                    self.ch4.counter_countdown = (base + offset).max(1);
                    self.ch4.delta = 0;
                }

                if new_bit && (!old_bit || self.is_pre_de_revision()) {
                    if self.is_pre_de_revision() {
                        let saved = self.ch4.narrow;
                        self.ch4.narrow = true;
                        self.ch4.advance_lfsr();
                        self.ch4.narrow = saved;
                    } else {
                        self.ch4.advance_lfsr();
                    }
                }
                #[cfg(feature = "apu-trace")]
                self.trace_noise_state("NR43", Some(val));
            }
            0xFF23 => {
                let prev = self.ch4.length_enable;
                let length_enable = val & 0x40 != 0;
                let triggered = val & 0x80 != 0;
                if triggered && !self.cgb_mode() {
                    self.extra_length_clock_noise(prev, length_enable, false);
                    self.trigger_noise(prev, length_enable);
                    self.mark_pcm_dirty();
                } else {
                    let mut effective_prev = prev;
                    if triggered {
                        if self.ch4.length == 0 {
                            effective_prev = false;
                        }
                        self.trigger_noise(prev, length_enable);
                        self.mark_pcm_dirty();
                    }
                    self.extra_length_clock_noise(effective_prev, length_enable, triggered);
                }
                #[cfg(feature = "apu-trace")]
                self.trace_noise_state("NR44", Some(val));
            }
            0xFF24 => self.nr50 = val,
            0xFF25 => self.nr51 = val,
            0xFF26 => {
                if val & 0x80 == 0 {
                    self.nr52 &= !0x80;
                    self.power_off();
                } else {
                    if self.nr52 & 0x80 == 0 {
                        // On 0->1 transition, reset internal timing/pipelines to match hardware startup state.
                        self.lf_div = 1;
                        self.ch1.output_pipeline.fill(0);
                        self.ch2.output_pipeline.fill(0);
                        self.ch3.set_pipeline_sample(0);
                        self.ch4.set_pipeline_sample(0);
                        self.ch4.sample_suppressed = true;
                        self.cpu_cycles = 0;
                        self.sequencer.step = 0;
                        self.apu_enable_tick = 0;
                    }
                    self.nr52 |= 0x80;
                    if self.apu_enable_tick == 0 {
                        self.apu_enable_tick = self.lf_div_counter;
                    }
                }
                let idx = (addr - 0xFF10) as usize;
                self.regs[idx] = 0x70 | (self.nr52 & 0x80);
            }
            0xFF30..=0xFF3F => {
                if !self.cgb_mode() {
                    self.prestep_wave();
                }
                let index = (addr - 0xFF30) as usize;
                self.wave_cpu_write(index, val);
            }
            _ => {}
        }
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_write, NR14/NR24).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn trigger_square(&mut self, idx: u8, prev_length_enable: bool) {
        let model = self.model;
        let reg_idx = if idx == 1 { 0x04 } else { 0x09 };
        let value = self.regs[reg_idx];
        let length_enable = value & 0x40 != 0;
        let was_active_before_trigger = if idx == 1 {
            self.ch1.active
        } else {
            self.ch2.active
        };

        let freq_updated = false;
        let de_window =
            model.is_cgb() && model.cgb_revision().is_some_and(|r| r.supports_de_window());
        {
            let ch = if idx == 1 {
                &mut self.ch1
            } else {
                &mut self.ch2
            };

            let prev_sample_length = ch.sample_length;
            let prev_delay = ch.delay;
            let prev_countdown = ch.sample_countdown;
            let prev_just_reloaded = ch.just_reloaded;
            let was_active = ch.active;
            // A trigger reloads the period/envelope, not the waveform latch.
            // Keep the pending duty and the initial suppressed sample until a
            // real duty edge (Gambatte ch1_duty*_pos0 and duty0_to_duty3_pos3).
            let lf_div = (self.lf_div & 0x1) as i32;

            // Don't call refresh_sample_length - sample_length has already been updated
            // by NR13/NR14 writes. This preserves the swept frequency's low bits.
            // Only update countdown if just_reloaded is set.
            if ch.just_reloaded {
                ch.sample_countdown = SquareChannel::sample_countdown_from_length(ch.sample_length);
            }
            ch.did_tick = false;

            // A running oscillator can finish the current 1-MHz interval
            // before the retrigger takes ownership of its frequency counter.
            let reload_phase = match (was_active, self.double_speed) {
                (false, _) => 0,
                (true, true) => lf_div * 2,
                // A return from double speed can leave the CPU between
                // two APU ticks. A reload just past the 1-MHz edge then
                // waits a complete interval instead of taking that edge.
                (true, false) if lf_div == 1 => 2 * self.mhz2_residual.rem_euclid(2),
                (true, false) => 1,
            };
            if reload_phase != 0 {
                ch.clock_2mhz(reload_phase);
            }
            let force_unsurpressed = false;
            let mut extra_delay = 0;

            if !was_active {
                // The trigger synchronizes with the APU's low-frequency
                // divider regardless of the CPU's current bus speed.
                let delay = 6 - lf_div;
                ch.delay = delay;
                ch.sample_countdown = ((ch.sample_length ^ 0x07FF) as i32) * 2 + ch.delay;
                ch.sample_surpressed = ch.dac_enabled && !force_unsurpressed;
            } else {
                if de_window {
                    if !prev_just_reloaded && (value & 0x04) == 0 {
                        let window = ((prev_countdown - 1 - prev_delay) / 2) & 0x400;
                        if window & 0x400 == 0 {
                            ch.duty_pos = (ch.duty_pos + 1) & 7;
                            ch.sample_surpressed = false;
                        }
                    } else if ch.sample_length == 0x07FF
                        && prev_sample_length != 0x07FF
                        && ch.sample_surpressed
                    {
                        extra_delay += 2;
                    }
                }

                let mut delay = 4 - lf_div + extra_delay + reload_phase;
                if delay < 0 {
                    delay = 0;
                }
                ch.delay = delay;
                ch.sample_countdown = ((ch.sample_length ^ 0x07FF) as i32) * 2 + ch.delay;
            }

            ch.pending_reset = true;

            if ch.dac_enabled {
                let level = DUTY_TABLE[ch.duty as usize][ch.duty_pos as usize];
                let sample = if ch.sample_surpressed {
                    0
                } else {
                    level * ch.envelope.volume
                };
                if was_active || force_unsurpressed {
                    ch.output_pipeline.fill(sample);
                } else if !was_active {
                    ch.output_pipeline.fill(0);
                }
            } else {
                ch.output_pipeline.fill(0);
            }

            let mut new_timer = ch.period();
            if was_active {
                let low_bits = ch.timer & 0x3;
                new_timer = (new_timer & !0x3) | low_bits;
            }
            if new_timer <= 0 {
                new_timer = 1;
            }
            ch.timer = new_timer;

            ch.enabled = ch.dac_enabled;
            ch.active = ch.enabled;

            // Clear envelope clock locks on trigger
            if idx == 1 {
                self.ch1_env_clock.locked = false;
                self.ch1_env_clock.clock = false;
                self.ch1_env_countdown = self.regs[0x02] & 0x07; // NR12 period
            } else {
                self.ch2_env_clock.locked = false;
                self.ch2_env_clock.clock = false;
                self.ch2_env_countdown = self.regs[0x07] & 0x07; // NR22 period
            }
            ch.envelope.volume = ch.envelope.initial;
            let mut env_timer = if ch.envelope.period == 0 {
                8
            } else {
                ch.envelope.period
            };
            if (self.sequencer.step + 1) & 7 == 7 {
                env_timer = env_timer.wrapping_add(1);
            }
            ch.envelope.timer = env_timer;
            ch.length_enable = length_enable;

            if ch.length == 0 {
                ch.length = 64;
                if !model.is_cgb()
                    && ch.length_enable
                    && (!prev_length_enable || (self.sequencer.step & 1) != 0)
                {
                    ch.length = 63;
                }
            }
        }

        // Handle sweep initialization for channel 1 (at APU level)
        if idx == 1 {
            let nr10 = self.regs[0x00];
            let shift = nr10 & 0x07;
            let was_active = was_active_before_trigger;

            // Reset sweep state
            self.sweep_instant_calc_done = false;
            self.sweep_shadow_freq = 0;
            self.sweep_completed_addend = 0;
            self.sweep_neg_used = false;

            if shift != 0 {
                // APU bug: if shift is nonzero, overflow check also occurs on trigger
                self.sweep_calc_countdown = shift;

                // Reload timer depends on lf_div and CGB revision
                let base_timer = if (self.lf_div & 1) != (if self.double_speed { 1 } else { 0 })
                    && matches!(
                        self.cgb_revision(),
                        CgbRevision::Rev0
                            | CgbRevision::RevA
                            | CgbRevision::RevB
                            | CgbRevision::RevC
                    ) {
                    3
                } else {
                    2
                };
                self.sweep_calc_reload_timer = if was_active {
                    base_timer
                } else {
                    base_timer + 1
                };
                self.sweep_unshifted = false;

                // Calculate initial addend
                self.sweep_addend = self.ch1.sample_length >> shift;
            } else {
                self.sweep_addend = 0;
            }

            // These are set unconditionally.
            // In double-speed, ticks_2mhz=1 per step so hold decrements half as
            // fast; subtract 1 to compensate for the skip adding one effective tick.
            let cgb_not_d = self.cgb_mode() && self.cgb_revision() != CgbRevision::RevD;
            let base_hold = 2 - (self.lf_div & 1) + if cgb_not_d { 2 } else { 0 };
            self.ch1_restart_hold = if self.double_speed {
                base_hold - 1
            } else {
                base_hold
            };
            self.ch1_restart_hold_skip = true;
            self.sweep_countdown = ((nr10 >> 4) & 7) ^ 7;

            #[cfg(feature = "apu-trace")]
            eprintln!(
                "apu-trace: CH1 trigger freq={} sweep_period={} sweep_shift={} sweep_neg={} hold={} lf_div={} ds={} was_active={} cycle={}",
                self.ch1.sample_length,
                (nr10 >> 4) & 7,
                shift,
                nr10 & 0x08 != 0,
                self.ch1_restart_hold,
                self.lf_div,
                self.double_speed,
                was_active,
                self.cpu_cycles
            );
        }

        if idx == 1 && freq_updated {
            self.update_ch1_freq_regs();
        }
        if idx == 1 {
            self.ch1.length_enable = length_enable;
        } else {
            self.ch2.length_enable = length_enable;
        }
        self.mark_pcm_dirty();
    }
    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_write, NR34).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn trigger_wave(&mut self, was_enabled: bool, prev_length_enable: bool, length_enable: bool) {
        let prev_sample = self.ch3.compute_output();
        let retrigger_bug = !self.cgb_mode() && was_enabled && self.ch3.sample_countdown == 0;
        if retrigger_bug {
            // DMG hardware copies upcoming wave RAM bytes into the first slot when retriggered on the read edge.
            let byte_index =
                (((self.ch3.current_sample_index.wrapping_add(1)) >> 1) & 0x0F) as usize;
            if byte_index < 4 {
                let value = self.wave_ram[byte_index];
                self.wave_ram[0] = value;
                if self.ch3.wave_ram_state & 1 == 0 {
                    self.ch3.wave_shadow[0] = value;
                }
            } else {
                let base = byte_index & !0x03;
                for i in 0..4 {
                    let value = self.wave_ram[base + i];
                    self.wave_ram[i] = value;
                    if self.ch3.wave_ram_state & (1 << i) == 0 {
                        self.ch3.wave_shadow[i] = value;
                    }
                }
            }
        }

        let countdown = WaveChannel::period_from_sample_length(self.ch3.sample_length) + 2;
        let first_byte = self.wave_ram[0];

        self.ch3.enabled = self.ch3.dac_enabled;
        self.ch3.current_sample_index = 0;
        if !was_enabled || self.ch3.sample_countdown == 0 {
            self.ch3.current_sample_byte = first_byte;
            self.ch3.wave_sample_buffer = (first_byte >> 4) & 0x0F;
        }
        self.ch3.wave_position.set(0);
        self.ch3.wave_ram_access_index.set(0);
        self.ch3.sample_countdown = countdown.max(0);
        self.ch3.timer = self.ch3.sample_countdown;
        self.ch3.delay = 0;
        self.ch3.did_tick = false;
        self.ch3
            .wave_ram_locked
            .set(self.ch3.enabled && self.ch3.dac_enabled);
        self.ch3.wave_form_just_read.set(false);
        self.ch3.bugged_read_countdown = 0;
        self.ch3.bugged_read_index = 0;
        self.ch3.tick_count = 0;
        self.ch3.pending_reset = true;

        if self.ch3.dac_enabled {
            if was_enabled && !self.ch3.sample_suppressed.get() {
                // Retrigger after the initial delay expired: preserve current output
                self.ch3.set_pipeline_sample(prev_sample);
            } else if !was_enabled {
                // Cold trigger: suppress until first sample boundary
                self.ch3.sample_suppressed.set(true);
                self.ch3.set_pipeline_sample(0);
            }
            // Retrigger during initial delay: sample_suppressed stays true
        } else {
            self.ch3.sample_suppressed.set(true);
            self.ch3.set_pipeline_sample(0);
        }

        self.ch3.length_enable = length_enable;
        if self.ch3.length == 0 {
            self.ch3.length = 256;
            if !self.cgb_mode()
                && self.ch3.length_enable
                && (!prev_length_enable || (self.sequencer.step & 1) != 0)
            {
                self.ch3.length = 255;
            }
        }
    }

    fn trigger_noise(&mut self, prev_length_enable: bool, length_enable: bool) {
        self.ch4.length_enable = length_enable;
        if self.ch4.length == 0 {
            self.ch4.length = 64;
            if !self.cgb_mode()
                && self.ch4.length_enable
                && (!prev_length_enable || (self.sequencer.step & 1) != 0)
            {
                self.ch4.length = 63;
            }
        }
        self.ch4_env_clock.locked = false;
        self.ch4_env_clock.clock = false;
        self.ch4.volume_countdown = self.regs[NR42_IDX] & 0x07;
        self.ch4.pending_reset = true;
        self.ch4.pending_disable = false;

        if !self.cgb_mode() && (self.ch4.alignment & 3) != 0 {
            self.ch4.dmg_delayed_start = 6;
            self.ch4.enabled = false;
            self.ch4.sample_suppressed = true;
            self.ch4.set_pipeline_sample(0);
        } else {
            self.start_noise_channel(false);
        }

        #[cfg(feature = "apu-trace")]
        self.trace_noise_state("trigger", None);
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_div_event).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn handle_div_event(&mut self) {
        // Skip mechanism for when APU was powered on while the DIV APU bit was already set.
        // Uses a 3-state machine:
        // - Skip: First event is completely skipped, transitions to Skipped
        // - Skipped: Frame sequencer advances but length/sweep/envelope are NOT clocked,
        //            div_divider is NOT incremented, transitions to Inactive
        // - Inactive: Normal operation
        if self.skip_div_event == SkipDivEvent::Skip {
            self.skip_div_event = SkipDivEvent::Skipped;
            return;
        }

        // In Skipped state, transition to Inactive but
        // still process the frame sequencer. Just don't increment div_divider.
        let was_skipped = self.skip_div_event == SkipDivEvent::Skipped;
        if was_skipped {
            self.skip_div_event = SkipDivEvent::Inactive;
        }

        let step = self.sequencer.advance();
        self.clock_frame_sequencer(step);

        if !was_skipped {
            self.div_divider = self.div_divider.wrapping_add(1);
        }

        if (self.div_divider & 7) == 7 {
            if !self.ch1_env_clock.clock {
                self.ch1_env_countdown = self.ch1_env_countdown.wrapping_sub(1) & 7;
            }
            if !self.ch2_env_clock.clock {
                self.ch2_env_countdown = self.ch2_env_countdown.wrapping_sub(1) & 7;
            }
            if !self.ch4_env_clock.clock {
                self.ch4.volume_countdown = self.ch4.volume_countdown.wrapping_sub(1) & 7;
            }
        }

        // Tick envelopes if their clock is high; clear the clock and honor lock state.
        if self.ch1_env_clock.clock {
            Apu::set_envelope_clock(&mut self.ch1_env_clock, false, false, 0);
            if !self.ch1_env_clock.locked {
                let nr12 = self.regs[0x02];
                if nr12 & 7 != 0 {
                    if nr12 & 8 != 0 {
                        self.ch1.envelope.volume = (self.ch1.envelope.volume + 1) & 0x0F;
                    } else {
                        self.ch1.envelope.volume =
                            (self.ch1.envelope.volume.wrapping_sub(1)) & 0x0F;
                    }
                }
            }
        }
        if self.ch2_env_clock.clock {
            Apu::set_envelope_clock(&mut self.ch2_env_clock, false, false, 0);
            if !self.ch2_env_clock.locked {
                let nr22 = self.regs[0x07];
                if nr22 & 7 != 0 {
                    if nr22 & 8 != 0 {
                        self.ch2.envelope.volume = (self.ch2.envelope.volume + 1) & 0x0F;
                    } else {
                        self.ch2.envelope.volume =
                            (self.ch2.envelope.volume.wrapping_sub(1)) & 0x0F;
                    }
                }
            }
        }
        if self.ch4_env_clock.clock {
            Apu::set_envelope_clock(&mut self.ch4_env_clock, false, false, 0);
            if !self.ch4_env_clock.locked {
                let nr42 = self.regs[NR42_IDX];
                if nr42 & 7 != 0 {
                    if nr42 & 8 != 0 {
                        self.ch4.current_volume = (self.ch4.current_volume + 1) & 0x0F;
                    } else {
                        self.ch4.current_volume = (self.ch4.current_volume.wrapping_sub(1)) & 0x0F;
                    }
                    self.ch4.envelope.volume = self.ch4.current_volume;
                }
            }
        }

        // Sweep is clocked when (div_divider & 3) == 3 (128 Hz rate)
        if (self.div_divider & 3) == 3 {
            self.sweep_countdown = self.sweep_countdown.wrapping_add(1) & 7;
            self.trigger_sweep_calculation();
        }
    }

    /// Called when sweep calculation countdown reaches zero.
    /// Performs the actual frequency calculation and overflow check.
    ///
    /// The timing and behavior of sweep calculations, including the "APU bug" where
    /// the frequency is checked after adding the delta twice, is derived from SameBoy.
    /// Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    /// <https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/apu.c>
    fn sweep_calculation_done(&mut self) {
        let nr10 = self.regs[0x00];
        let negate = nr10 & 0x08 != 0;

        // APU bug: sweep frequency is checked after adding the sweep delta twice
        if self.ch1_restart_hold == 0 {
            self.sweep_shadow_freq = self.ch1.sample_length;
        }

        // Calculate the addend
        if negate {
            self.sweep_addend ^= 0x07FF;
        }

        // Overflow check
        let sum = self.sweep_shadow_freq.wrapping_add(self.sweep_addend);
        if sum > 0x07FF && !negate {
            self.ch1.enabled = false;
            self.ch1.active = false;
        }

        self.sweep_completed_addend = self.sweep_addend;
    }

    /// Called when (div_divider & 3) == 3 to potentially trigger a sweep calculation.
    // Adapted from SameBoy v1.0.2, Core/apu.c (trigger_sweep_calculation).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn trigger_sweep_calculation(&mut self) {
        let nr10 = self.regs[0x00];
        let period = (nr10 >> 4) & 0x07;
        let shift = nr10 & 0x07;

        if period != 0 && self.sweep_countdown == 7 {
            if shift != 0 {
                // Update frequency from shadow + addend
                let negate_add = if nr10 & 0x08 != 0 { 1 } else { 0 };
                let new_freq = self
                    .sweep_addend
                    .wrapping_add(self.sweep_shadow_freq)
                    .wrapping_add(negate_add);
                self.ch1.set_sample_length(new_freq & 0x07FF);
                self.ch1.frequency = self.ch1.sample_length;
                // The sweep frequency change runs between the 2 MHz channel
                // step and the dot-clock tick.  If clock_2mhz just reloaded
                // sample_countdown from the old sample_length, re-sync it to
                // the new frequency so the next edge uses the correct period.
                if self.ch1.just_reloaded {
                    self.ch1.sample_countdown =
                        SquareChannel::sample_countdown_from_length(self.ch1.sample_length);
                }
            }

            if self.ch1_restart_hold == 0 {
                self.sweep_addend = self.ch1.sample_length >> shift;
            }

            // Recalculation and overflow check only occurs after a delay
            self.sweep_calc_countdown = shift;
            self.sweep_calc_reload_timer = 1 + (self.lf_div & 1);
            self.sweep_unshifted = shift == 0;

            if self.sweep_calc_countdown == 0 {
                self.sweep_instant_calc_done = true;
            }

            // Reset countdown for next sweep period
            self.sweep_countdown = period ^ 7;
        }
    }

    /// Tick sweep-related countdowns. Called during APU run with 1 MHz cycles.
    fn tick_sweep(&mut self, cycles: u8) {
        if self.sweep_calc_reload_timer > 0 {
            if self.sweep_calc_reload_timer > cycles {
                self.sweep_calc_reload_timer -= cycles;
                return;
            }

            // Reload timer expired
            if self.sweep_calc_countdown == 0 && self.sweep_instant_calc_done {
                self.sweep_calculation_done();
            }
            self.sweep_instant_calc_done = false;
            let remaining = cycles - self.sweep_calc_reload_timer;
            self.sweep_calc_reload_timer = 0;

            // Now tick the calculation countdown
            if self.sweep_calc_countdown > 0
                && (self.regs[0x00] & 0x07 != 0 || self.sweep_unshifted)
            {
                if self.sweep_calc_countdown > remaining {
                    self.sweep_calc_countdown -= remaining;
                } else {
                    self.sweep_calc_countdown = 0;
                    self.sweep_calculation_done();
                }
            }
        } else if self.sweep_calc_countdown > 0
            && (self.regs[0x00] & 0x07 != 0 || self.sweep_unshifted)
        {
            if self.sweep_calc_countdown > cycles {
                self.sweep_calc_countdown -= cycles;
            } else {
                self.sweep_calc_countdown = 0;
                self.sweep_calculation_done();
            }
        }
    }

    #[inline]
    fn sweep_tick_pending(&self) -> bool {
        self.sweep_calc_reload_timer > 0
            || self.sweep_instant_calc_done
            || (self.sweep_calc_countdown > 0
                && ((self.regs[0x00] & 0x07 != 0) || self.sweep_unshifted))
    }

    fn clock_frame_sequencer(&mut self, step: u8) {
        if matches!(step, 0 | 2 | 4 | 6) {
            self.ch1.clock_length();
            self.ch2.clock_length();
            self.ch3.clock_length();
            self.ch4.clock_length();
        }
        // Note: Sweep is now clocked via div_divider in handle_div_event
        if step == 7 {
            // No action here; envelope countdown scheduling is tied to DIV edges below.
        }
    }

    /// Tick the APU once per machine step in the dot clock domain.
    ///
    /// This advances the 1 MHz staging pipeline and PCM registers. The
    /// frame sequencer is clocked separately via `tick_frame_sequencer`.
    pub fn tick(&mut self, div_prev: u16, div_now: u16, double_speed: bool) {
        self.tick_steps(div_prev, div_now.wrapping_sub(div_prev), double_speed);
    }

    /// Advance the APU audio pipeline by explicit divider `ticks`.
    pub fn tick_steps(&mut self, _div_prev: u16, ticks: u16, double_speed: bool) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        let speed_changed = self.double_speed != double_speed;
        // Store the current CPU speed so trigger_square can select the
        // correct initial delay when a channel is triggered.
        self.double_speed = double_speed;
        if ticks == 0 {
            return;
        }
        if !self.sweep_tick_pending() {
            self.tick_output_pipelines(ticks);

            self.lf_div_counter = self.lf_div_counter.wrapping_add(ticks as u64);
            self.sweep_dot_countdown = 0;
            self.mark_pcm_dirty();
            self.cpu_cycles = self.cpu_cycles.wrapping_add(1);
            return;
        }
        self.tick_steps_with_sweep(ticks, double_speed, speed_changed);
        self.mark_pcm_dirty();
        // cpu_cycles remains a CPU cycle counter for timers and IRQs.
        self.cpu_cycles = self.cpu_cycles.wrapping_add(1);
    }

    #[inline]
    fn tick_output_pipelines(&mut self, ticks: u16) {
        // All four channels share the staging clock. Dispatch once so the
        // per-channel shifts are constants, including complete pipeline flushes.
        match ticks {
            0 => {}
            1 => self.tick_output_pipelines_fixed::<1>(),
            2 => self.tick_output_pipelines_fixed::<2>(),
            _ => self.tick_output_pipelines_fixed::<3>(),
        }
    }

    #[inline]
    fn tick_output_pipelines_fixed<const TICKS: u16>(&mut self) {
        self.ch1.tick_1mhz_batch(TICKS);
        self.ch2.tick_1mhz_batch(TICKS);
        self.ch3.tick_1mhz_batch(TICKS);
        self.ch4.tick_1mhz_batch(TICKS);
    }

    #[inline(never)]
    fn tick_steps_with_sweep(&mut self, ticks: u16, double_speed: bool, speed_changed: bool) {
        // Sweep ticks are tied to dot-phase boundaries. Keep a countdown to
        // the next boundary and avoid per-chunk modulo/phase calculations.
        let divisor: u8 = if double_speed { 2 } else { 4 };
        if speed_changed || self.sweep_dot_countdown == 0 || self.sweep_dot_countdown > divisor {
            let phase = self.lf_div_counter % u64::from(divisor);
            self.sweep_dot_countdown = if phase == 0 {
                1
            } else {
                (u64::from(divisor) - phase + 1) as u8
            };
        }
        let mut remaining = ticks;
        while remaining > 0 {
            let chunk = remaining.min(self.sweep_dot_countdown as u16);

            // Within each chunk, channel state is constant with respect to 1 MHz
            // pipeline sampling; only pipeline registers shift.
            self.tick_output_pipelines(chunk);

            self.lf_div_counter = self.lf_div_counter.wrapping_add(chunk as u64);
            remaining -= chunk;

            if chunk as u8 == self.sweep_dot_countdown {
                self.tick_sweep(1);
                self.sweep_dot_countdown = divisor;
            } else {
                self.sweep_dot_countdown -= chunk as u8;
            }
        }
    }

    fn clock_square_channels_2mhz(&mut self, cycles: i32) {
        self.ch1.clock_2mhz(cycles);
        self.ch2.clock_2mhz(cycles);
    }

    /// Synchronizes wave channel state before a timing-sensitive register write.
    /// Compensates for our CPU's write-before-tick ordering.
    fn prestep_wave(&mut self) {
        if self.nr52 & 0x80 != 0
            && self.wave_prestep_deficit == 0
            && self.ch3.enabled
            && self.ch3.dac_enabled
        {
            let ticks = if self.double_speed { 1 } else { 2 };
            self.clock_wave_channel_2mhz_inner(ticks);
            self.wave_prestep_deficit = ticks;
        }
    }

    fn clock_wave_channel_2mhz(&mut self, cycles: i32) {
        let adjusted = cycles - self.wave_prestep_deficit;
        self.wave_prestep_deficit = 0;
        if adjusted <= 0 {
            return;
        }
        self.clock_wave_channel_2mhz_inner(adjusted);
    }

    fn clock_wave_channel_2mhz_inner(&mut self, cycles: i32) {
        if cycles <= 0 {
            return;
        }

        let ticks = cycles as u32;
        self.ch3.step(ticks, &self.wave_ram);
        if self.ch3.wave_ram_state == 0 && self.ch3.bugged_read_countdown == 0 {
            return;
        }
        let mut changed = self.apply_pending_wave_commits();
        if !self.ch3.enabled || !self.ch3.dac_enabled {
            changed |= self.flush_wave_shadow();
        }
        if changed {
            self.mark_pcm_dirty();
        }
        self.advance_bugged_read(ticks);
    }

    #[inline(always)]
    fn clock_noise_channel_2mhz(&mut self, cycles: i32) {
        if cycles <= 0 {
            return;
        }
        if self.ch4.dmg_delayed_start == 0 {
            if !self.ch4.enabled && self.cgb_mode() {
                self.ch4.alignment = self.ch4.alignment.wrapping_add(cycles);
                return;
            }
            if !self.ch4.pending_disable && self.ch4.counter_countdown > 0 {
                let remaining = cycles - self.ch4.counter_countdown;
                if remaining < 0 {
                    self.ch4.alignment = self.ch4.alignment.wrapping_add(cycles);
                    self.ch4.counter_countdown = -remaining;
                    self.ch4.timer = -remaining;
                    self.ch4.countdown_reloaded = false;
                    return;
                }
                let period = self.ch4.base_divisor();
                if self.ch4.delta == 0 && remaining < period {
                    // Handle the common tick with exactly one prescaler edge.
                    // Recognize the selected counter bit's rising edge directly;
                    // bits 14/15 never rise in the 14-bit ripple counter.
                    let counter = (self.ch4.counter + 1) & 0x3fff;
                    let bit = 1 << (self.regs[NR43_IDX] >> 4);
                    if counter & (bit * 2 - 1) == bit {
                        self.ch4.advance_lfsr();
                    }
                    self.ch4.counter = counter;
                    self.ch4.alignment = self.ch4.alignment.wrapping_add(cycles);
                    self.ch4.counter_countdown = period - remaining;
                    self.ch4.timer = self.ch4.counter_countdown;
                    self.ch4.countdown_reloaded = remaining == 0;
                    if self.ch4.enabled && self.ch4.dac_enabled {
                        self.ch4.sample_suppressed = false;
                    }
                    return;
                }
                if self.ch4.delta == 0 {
                    self.clock_noise_regular_batch(cycles, remaining, period);
                    return;
                }
            }
        }
        self.clock_noise_channel_2mhz_slow(cycles);
    }

    // Keep bulk arithmetic out of the much more frequent single-M-cycle path.
    #[inline(never)]
    fn clock_noise_regular_batch(&mut self, cycles: i32, remaining: i32, period: i32) {
        let (additional, tail) =
            NOISE_PERIOD_RECIPROCALS[usize::from(self.ch4.divisor)].div_rem(remaining, period);
        let reloads = 1 + additional;
        let shift = self.regs[NR43_IDX] >> 4;
        if shift < 14 {
            let bit = 1 << shift;
            let to_edge = ((bit - self.ch4.counter - 1) & (2 * bit - 1)) + 1;
            if reloads >= to_edge {
                let edges = 1 + ((reloads - to_edge) >> (shift + 1));
                self.ch4.advance_lfsr_by(edges as u32);
            }
        }
        self.ch4.counter = (self.ch4.counter + reloads) & 0x3fff;
        self.ch4.alignment = self.ch4.alignment.wrapping_add(cycles);
        self.ch4.counter_countdown = period - tail;
        self.ch4.timer = self.ch4.counter_countdown;
        self.ch4.countdown_reloaded = tail == 0;
        if self.ch4.enabled && self.ch4.dac_enabled {
            self.ch4.sample_suppressed = false;
        }
    }

    // Preserve the general event loop for delayed starts, disable boundaries,
    // and divisor glitches.
    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_run, noise channel).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn clock_noise_channel_2mhz_slow(&mut self, mut cycles: i32) {
        if cycles <= 0 {
            return;
        }

        self.ch4.alignment = self.ch4.alignment.wrapping_add(cycles);

        // Handle the DMG delayed-start quirk by consuming the requested ticks before
        // the channel actually begins running.
        if self.ch4.dmg_delayed_start > 0 {
            let delay = i32::from(self.ch4.dmg_delayed_start);
            if delay > cycles {
                self.ch4.dmg_delayed_start = (delay - cycles) as u8;
            } else {
                cycles -= delay;
                self.ch4.dmg_delayed_start = 0;
                self.start_noise_channel(true);
            }
        }

        if cycles <= 0 {
            return;
        }

        let should_step = self.ch4.enabled || !self.cgb_mode();
        if !should_step {
            return;
        }

        if self.ch4.counter_countdown <= 0 {
            let base = self.ch4.base_divisor();
            self.ch4.counter_countdown = base.max(1);
        }

        let mut cycles_left = cycles;
        let width_shift = (self.regs[NR43_IDX] >> 4) & 0x0F;
        let mut stepped = false;

        while cycles_left >= self.ch4.counter_countdown {
            cycles_left -= self.ch4.counter_countdown;

            let divisor = self.ch4.base_divisor();
            let mut next = divisor + self.ch4.delta;
            if next <= 0 {
                next = 1;
            }
            self.ch4.counter_countdown = next;
            self.ch4.delta = 0;

            let old_bit = ((self.ch4.counter >> width_shift) & 1) != 0;
            self.ch4.counter = (self.ch4.counter + 1) & 0x3FFF;
            let new_bit = ((self.ch4.counter >> width_shift) & 1) != 0;

            if new_bit && !old_bit {
                self.ch4.advance_lfsr();
            }

            stepped = true;

            if self.ch4.pending_disable {
                self.ch4.pending_disable = false;
                self.ch4.enabled = false;
                self.ch4.sample_suppressed = true;
                self.ch4.set_pipeline_sample(0);
                if self.cgb_mode() {
                    break;
                }
            }
        }

        if cycles_left > 0 {
            self.ch4.counter_countdown -= cycles_left;
            self.ch4.countdown_reloaded = false;
        } else {
            self.ch4.countdown_reloaded = true;
        }

        self.ch4.timer = self.ch4.counter_countdown;

        if self.ch4.pending_disable {
            self.ch4.pending_disable = false;
            self.ch4.enabled = false;
            self.ch4.sample_suppressed = true;
            self.ch4.set_pipeline_sample(0);
        }

        if stepped && self.ch4.sample_suppressed && self.ch4.enabled && self.ch4.dac_enabled {
            self.ch4.sample_suppressed = false;
        }
    }

    fn is_pre_de_revision(&self) -> bool {
        !self.cgb_mode()
            || matches!(
                self.cgb_revision(),
                CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB | CgbRevision::RevC
            )
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_write, NR43/NR44).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn noise_alignment_offset(&self, divisor: i32) -> i32 {
        if divisor == 2 {
            return 0;
        }
        const PRE_DE_TABLE: [i32; 4] = [2, 1, 4, 3];
        const DE_TABLE: [i32; 4] = [2, 1, 0, 3];
        let index = (self.ch4.alignment & 3) as usize;
        if self.is_pre_de_revision() {
            PRE_DE_TABLE[index]
        } else {
            DE_TABLE[index]
        }
    }

    fn effective_noise_counter(&self) -> u16 {
        let mut counter = (self.ch4.counter & 0x3FFF) as u16;
        let nr43 = self.regs[NR43_IDX];
        if !self.cgb_mode() {
            if counter & 0x8 != 0 {
                counter |= 0xE;
            }
            if counter & 0x80 != 0 {
                counter |= 0xFF;
            }
            if counter & 0x100 != 0 {
                counter |= 0x1;
            }
            if counter & 0x200 != 0 {
                counter |= 0x2;
            }
            if counter & 0x400 != 0 {
                counter |= 0x4;
            }
            if counter & 0x800 != 0 {
                if nr43 & 0x08 != 0 {
                    counter |= 0x400;
                }
                counter |= 0x8;
            }
            if counter & 0x1000 != 0 {
                counter |= 0x10;
            }
            if counter & 0x2000 != 0 {
                counter |= 0x20;
            }
            return counter;
        }

        match self.cgb_revision() {
            CgbRevision::RevB => {
                if counter & 0x8 != 0 {
                    counter |= 0xE;
                }
                if counter & 0x80 != 0 {
                    counter |= 0xFF;
                }
                if counter & 0x100 != 0 {
                    counter |= 0x1;
                }
                if counter & 0x200 != 0 {
                    counter |= 0x2;
                }
                if counter & 0x400 != 0 {
                    counter |= 0x4;
                }
                if counter & 0x800 != 0 {
                    counter |= 0x408;
                }
                if counter & 0x1000 != 0 {
                    counter |= 0x10;
                }
                if counter & 0x2000 != 0 {
                    counter |= 0x20;
                }
            }
            CgbRevision::RevD => {
                let mask = if nr43 & 0x08 != 0 { 0x40 } else { 0x80 };
                if counter & mask != 0 {
                    counter |= 0xFF;
                }
                if counter & 0x100 != 0 {
                    counter |= 0x1;
                }
                if counter & 0x200 != 0 {
                    counter |= 0x2;
                }
                if counter & 0x400 != 0 {
                    counter |= 0x4;
                }
                if counter & 0x800 != 0 {
                    counter |= 0x8;
                }
                if counter & 0x1000 != 0 {
                    counter |= 0x10;
                }
            }
            CgbRevision::RevE => {
                let mask = if nr43 & 0x08 != 0 { 0x40 } else { 0x80 };
                if counter & mask != 0 {
                    counter |= 0xFF;
                }
                if counter & 0x1000 != 0 {
                    counter |= 0x10;
                }
            }
            _ => {
                if counter & 0x8 != 0 {
                    counter |= 0xE;
                }
                if counter & 0x80 != 0 {
                    counter |= 0xFF;
                }
                if counter & 0x100 != 0 {
                    counter |= 0x1;
                }
                if counter & 0x200 != 0 {
                    counter |= 0x2;
                }
                if counter & 0x400 != 0 {
                    counter |= 0x4;
                }
                if counter & 0x800 != 0 {
                    if nr43 & 0x08 != 0 {
                        counter |= 0x400;
                    }
                    counter |= 0x8;
                }
                if counter & 0x1000 != 0 {
                    counter |= 0x10;
                }
                if counter & 0x2000 != 0 {
                    counter |= 0x20;
                }
            }
        }

        counter
    }

    // Adapted from SameBoy v1.0.2, Core/apu.c (GB_apu_write, NR44).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn start_noise_channel(&mut self, from_delay: bool) {
        let was_active = self.ch4.enabled && self.ch4.dac_enabled && !self.ch4.sample_suppressed;

        self.ch4.pending_reset = false;
        self.ch4.pending_disable = false;
        self.ch4.dmg_delayed_start = 0;

        if !self.ch4.dac_enabled {
            self.ch4.enabled = false;
            self.ch4.sample_suppressed = true;
            self.ch4.set_pipeline_sample(0);
            return;
        }

        let base = self.ch4.base_divisor();
        let mut countdown = base + 4;
        self.ch4.delta = 0;

        if base == 2 {
            if self.is_pre_de_revision() {
                countdown += i32::from(self.lf_div & 1);
                if !self.double_speed {
                    countdown -= 1;
                }
            } else {
                countdown += 1 - i32::from(self.lf_div & 1);
            }
        } else {
            countdown += self.noise_alignment_offset(base);
            // Only the low phase bits matter, including across signed wrap.
            if (self.ch4.alignment.wrapping_add(1) & 3) < 2 {
                if self.ch4.divisor == 1 {
                    countdown -= 2;
                    self.ch4.delta = 2;
                } else {
                    countdown -= 4;
                }
            }
        }

        if self.is_pre_de_revision() {
            let nr43 = self.regs[NR43_IDX];
            if self.double_speed {
                if (nr43 & 0xF0) == 0 && (nr43 & 0x07) != 0 {
                    countdown -= 1;
                } else if (nr43 & 0xF0) != 0 && (nr43 & 0x07) == 0 {
                    countdown += 1;
                }
            } else {
                countdown -= 2;
            }
        }

        if countdown <= 0 {
            countdown = 1;
        }

        self.ch4.counter_countdown = countdown;
        self.ch4.timer = countdown;
        self.ch4.countdown_reloaded = true;
        self.ch4.reload_counter = countdown;
        self.ch4.counter &= 0x3FFF;

        self.ch4.lfsr = 0;
        self.ch4.current_lfsr_sample = false;

        self.ch4.envelope.volume = self.ch4.envelope.initial & 0x0F;
        let mut env_timer = if self.ch4.envelope.period == 0 {
            8
        } else {
            self.ch4.envelope.period
        };
        if (self.sequencer.step + 1) & 7 == 7 {
            env_timer = env_timer.wrapping_add(1);
        }
        self.ch4.envelope.timer = env_timer;
        self.ch4.current_volume = self.ch4.envelope.volume;
        self.ch4.volume_countdown = self.regs[NR42_IDX] & 0x07;
        let retrigger_sample = if was_active && (self.ch4.lfsr & 1) != 0 {
            self.ch4.current_volume
        } else {
            0
        };

        if self.ch4.length == 0 {
            self.ch4.length = 64;
        }

        self.ch4.enabled = true;
        if was_active {
            self.ch4.sample_suppressed = false;
            self.ch4.set_pipeline_sample(retrigger_sample);
        } else {
            self.ch4.sample_suppressed = !from_delay;
            self.ch4.set_pipeline_sample(0);
        }
    }

    fn cgb_early_length_bug(&self) -> bool {
        self.cgb_mode()
            && matches!(
                self.cgb_revision(),
                CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB
            )
    }

    fn extra_length_clock_square(
        &mut self,
        prev_length_enable: bool,
        new_length_enable: bool,
        triggered: bool,
        idx: u8,
    ) {
        let bugged = self.cgb_early_length_bug();
        let should_clock = {
            let ch = if idx == 1 {
                &mut self.ch1
            } else {
                &mut self.ch2
            };
            let tick = !prev_length_enable
                && (new_length_enable || bugged)
                && ch.length > 0
                && (self.div_divider & 1) != 0;
            if tick {
                ch.length = ch.length.saturating_sub(1);
                if ch.length == 0 {
                    if triggered {
                        ch.length = 63;
                        ch.enabled = ch.dac_enabled;
                        ch.active = ch.enabled;
                        ch.sample_surpressed = false;
                    } else {
                        ch.enabled = false;
                        ch.active = false;
                    }
                }
            }
            tick
        };
        if idx == 1 {
            self.ch1.length_enable = new_length_enable;
        } else {
            self.ch2.length_enable = new_length_enable;
        }
        if should_clock {
            self.mark_pcm_dirty();
        }
    }

    fn extra_length_clock_wave(
        &mut self,
        prev_length_enable: bool,
        new_length_enable: bool,
        triggered: bool,
    ) {
        let tick = !prev_length_enable
            && (new_length_enable || self.cgb_early_length_bug())
            && (self.div_divider & 1) != 0;
        self.ch3.length_enable = new_length_enable;
        if !tick {
            return;
        }

        let was_zero = self.ch3.length == 0;
        // On CGB-B, a spurious NR34 clock with length disabled advances
        // the counter, but the channel observes its *previous* terminal
        // count. SameSuite measures two clocks at length 1, three at 2.
        let delayed_expiry =
            self.model == Model::Cgb(CgbRevision::RevB) && !new_length_enable && !triggered;
        if was_zero && !self.ch3.enabled {
            return;
        }
        self.ch3.length = self.ch3.length.saturating_sub(1);
        if self.ch3.length == 0 && (!delayed_expiry || was_zero) {
            if triggered {
                self.ch3.length = 255;
                self.ch3.enabled = self.ch3.dac_enabled;
            } else {
                self.ch3.enabled = false;
                self.ch3.sample_suppressed.set(true);
                self.ch3.set_pipeline_sample(0);
            }
        }
        self.mark_pcm_dirty();
    }

    fn extra_length_clock_noise(
        &mut self,
        prev_length_enable: bool,
        new_length_enable: bool,
        triggered: bool,
    ) {
        let bugged = self.cgb_early_length_bug();
        let should_clock = {
            let tick = !prev_length_enable
                && (new_length_enable || bugged)
                && self.ch4.length > 0
                && (self.div_divider & 1) != 0;
            if tick {
                self.ch4.length = self.ch4.length.saturating_sub(1);
                if self.ch4.length == 0 {
                    if triggered {
                        self.ch4.length = 63;
                        self.ch4.enabled = self.ch4.dac_enabled;
                        self.ch4.sample_suppressed = false;
                        self.ch4.pending_disable = false;
                    } else {
                        self.ch4.enabled = false;
                        self.ch4.sample_suppressed = true;
                        self.ch4.pending_disable = true;
                    }
                }
            }
            tick
        };
        self.ch4.length_enable = new_length_enable;
        if should_clock {
            self.mark_pcm_dirty();
        }
    }

    fn apply_square_de_freq_change_phase_quirk(
        &mut self,
        idx: u8,
        old_reg_value: u8,
        new_reg_value: u8,
    ) {
        if !self.cgb_mode()
            || !matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE)
            || !self.double_speed
            || (new_reg_value & 0x80) != 0
        {
            return;
        }

        let ch = if idx == 1 {
            &mut self.ch1
        } else {
            &mut self.ch2
        };

        if !ch.active || (old_reg_value & 0x07) != 0x07 || (new_reg_value & 0x07) == 0x07 {
            return;
        }

        if ch.did_tick && (ch.sample_countdown >> 1) == ((ch.sample_length ^ 0x07FF) as i32) {
            ch.duty_pos = ch.duty_pos.wrapping_sub(1) & 7;
            ch.sample_surpressed = false;
        }
    }

    fn capture_old_cgb_pcm12_glitch_on_ch1_freq_write(
        &mut self,
        old_reg_value: u8,
        new_reg_value: u8,
    ) {
        if !self.cgb_mode()
            || !matches!(
                self.cgb_revision(),
                CgbRevision::Rev0 | CgbRevision::RevB | CgbRevision::RevC
            )
            || (new_reg_value & 0x80) != 0
            || (old_reg_value & 0x07) == (new_reg_value & 0x07)
            || !self.ch1.active
        {
            return;
        }

        let should_mask_immediate_pcm = if self.double_speed {
            self.ch1.sample_countdown == 1
        } else {
            self.ch1.sample_countdown == 3
        };

        if should_mask_immediate_pcm {
            self.pcm12_ch1_glitch_once = true;
        }
    }

    fn mark_pcm_dirty(&mut self) {
        self.pcm_dirty = true;
    }

    fn ensure_pcm_regs_fresh(&mut self) {
        if self.pcm_dirty {
            self.refresh_pcm_regs();
            self.pcm_dirty = false;
        }
    }

    fn refresh_pcm_regs(&mut self) {
        let mut samples = [0u8; 4];
        let mut active = [false; 4];

        let ch1_sample = self.ch1.peek_sample() & 0x0F;
        let ch1_active = self.ch1.enabled && self.ch1.dac_enabled && !self.ch1.sample_surpressed;
        samples[0] = ch1_sample;
        active[0] = ch1_active;

        let ch2_sample = self.ch2.peek_sample() & 0x0F;
        let ch2_active = self.ch2.enabled && self.ch2.dac_enabled && !self.ch2.sample_surpressed;
        samples[1] = ch2_sample;
        active[1] = ch2_active;

        let ch3_sample = self.ch3.peek_sample() & 0x0F;
        let ch3_active =
            self.ch3.enabled && self.ch3.dac_enabled && !self.ch3.sample_suppressed.get();
        samples[2] = ch3_sample;
        active[2] = ch3_active;

        let ch4_sample = self.ch4.peek_sample() & 0x0F;
        let ch4_active = self.ch4.enabled && self.ch4.dac_enabled && !self.ch4.sample_suppressed;
        samples[3] = ch4_sample;
        active[3] = ch4_active;

        let mut mask = [0xFFu8; 2];
        if self.cgb_revision().has_pcm_mask_glitch() {
            mask = [0, 0];
            if active[0] && samples[0] > 0 {
                mask[0] |= 0x0F;
            }
            if active[1] && samples[1] > 0 {
                mask[0] |= 0xF0;
            }
            if active[2] {
                mask[1] |= 0x0F;
            }
            if active[3] && samples[3] > 0 {
                mask[1] |= 0xF0;
            }
        }

        self.pcm_samples = samples;
        self.pcm_active = active;
        self.pcm_mask = mask;

        let ch1 = if active[0] { samples[0] } else { 0 };
        let ch2 = if active[1] { samples[1] } else { 0 };
        let ch3 = if active[2] { samples[2] } else { 0 };
        let ch4 = if active[3] { samples[3] } else { 0 };

        self.pcm12 = ((ch2 << 4) | ch1) & mask[0];
        self.pcm34 = ((ch4 << 4) | ch3) & mask[1];
    }

    /// Mirror the current channel 1 frequency into NR13/NR14.
    fn update_ch1_freq_regs(&mut self) {
        let freq = self.ch1.frequency;
        self.regs[0x03] = (freq & 0xFF) as u8;
        self.regs[0x04] = (self.regs[0x04] & !0x07) | ((freq >> 8) as u8 & 0x07);
    }

    #[inline]
    /// Run one full CPU tick: sample pipeline, frame sequencer, and APU tick.
    pub fn run_cpu_tick(
        &mut self,
        dot_cycles: u16,
        prev_cpu_div: u16,
        curr_cpu_div: u16,
        prev_dot_div: u16,
        curr_dot_div: u16,
        double_speed: bool,
    ) {
        self.run_cpu_tick_steps(
            dot_cycles,
            prev_cpu_div,
            curr_cpu_div.wrapping_sub(prev_cpu_div),
            prev_dot_div,
            curr_dot_div.wrapping_sub(prev_dot_div),
            double_speed,
        );
    }

    #[inline]
    /// Run one full CPU tick using explicit step counts for each clock domain.
    pub fn run_cpu_tick_steps(
        &mut self,
        dot_cycles: u16,
        prev_cpu_div: u16,
        cpu_div_steps: u16,
        prev_dot_div: u16,
        dot_div_steps: u16,
        double_speed: bool,
    ) {
        let m_dots = if double_speed { 2 } else { 4 };
        if self.defer_cpu_ticks {
            if dot_cycles == m_dots && cpu_div_steps == 4 && dot_div_steps == m_dots {
                self.queue_cpu_ticks(dot_cycles, prev_cpu_div, prev_dot_div, double_speed);
                return;
            }
            // A multi-M-cycle CPU tick has different pipeline/sample ordering
            // from separate M-cycles; retain it as an indivisible operation.
            self.flush_cpu_ticks();
        }
        self.run_cpu_tick_steps_now(
            dot_cycles,
            prev_cpu_div,
            cpu_div_steps,
            prev_dot_div,
            dot_div_steps,
            double_speed,
        );
    }

    #[inline]
    fn run_cpu_tick_steps_now(
        &mut self,
        dot_cycles: u16,
        prev_cpu_div: u16,
        cpu_div_steps: u16,
        prev_dot_div: u16,
        dot_div_steps: u16,
        double_speed: bool,
    ) {
        let div_span = 1 << if double_speed { 13 } else { 12 };
        if dot_cycles != 0
            && dot_cycles & 1 == 0
            && dot_cycles <= self.quiet_dots
            && dot_div_steps == dot_cycles
            && double_speed == self.double_speed
            && self.frame_seq_pending_clocks == 0
            && cpu_div_steps <= div_span
            && (prev_cpu_div ^ prev_cpu_div.wrapping_add(cpu_div_steps)) & div_span == 0
        {
            self.advance_quiet(dot_cycles);
            return;
        }
        self.step(dot_cycles);
        self.tick_frame_sequencer_steps(prev_cpu_div, cpu_div_steps, double_speed);
        self.tick_steps(prev_dot_div, dot_div_steps, double_speed);
        self.quiet_dots = self.predict_quiet_dots();
    }

    /// Dots with settled outputs and no waveform or frame-sequencer event.
    /// Unlike `quiet_dots`, this also bounds noise transitions, allowing audio
    /// sampling and pipeline shifts to be combined across several CPU calls.
    fn halt_idle_dots(&self, cpu_div: u16, double_speed: bool) -> u16 {
        if self.double_speed != double_speed
            || self.frame_seq_pending_clocks != 0
            || self.quiet_dots == 0
            || self.ch4.output_pipeline.0 != u32::from(self.ch4.compute_output()) * 0x01_0101
        {
            return 0;
        }
        let span = 1u16 << if double_speed { 13 } else { 12 };
        let cpu_dots = (span - 1 - (cpu_div & (span - 1))) >> u32::from(double_speed);
        let mut dots = self.quiet_dots.min(cpu_dots);
        if self.nr52 & 0x80 != 0 {
            if self.ch4.dmg_delayed_start != 0 || self.ch4.pending_disable {
                return 0;
            }
            if self.ch4.enabled || !self.cgb_mode() {
                if self.ch4.counter_countdown <= 0
                    || self.ch4.delta != 0
                    || (self.ch4.sample_suppressed && self.ch4.enabled && self.ch4.dac_enabled)
                {
                    return 0;
                }
                let shift = self.regs[NR43_IDX] >> 4;
                // Bits 14 and 15 never rise in the 14-bit noise counter.
                if shift < 14 {
                    let bit = 1 << shift;
                    let reloads = ((bit - self.ch4.counter - 1) & (2 * bit - 1)) + 1;
                    let ticks =
                        self.ch4.counter_countdown + (reloads - 1) * self.ch4.base_divisor();
                    dots = dots.min(((ticks - 1) * 2).min(i32::from(u16::MAX)) as u16);
                }
            }
        }
        dots
    }

    /// Advance a HALT interval certified by `halt_idle_dots`.
    fn advance_halt_idle(&mut self, dots: u16, double_speed: bool) {
        self.advance_quiet(dots);
        // tick_steps adds one bookkeeping cycle per original M-cycle call.
        let calls = dots / if double_speed { 2 } else { 4 };
        self.cpu_cycles = self.cpu_cycles.wrapping_add(u64::from(calls - 1));
    }

    /// Run an integral number of halted CPU M-cycles. Audio events need not
    /// wake the CPU, so handle them locally instead of revisiting every device.
    pub(crate) fn run_halt_steps(
        &mut self,
        dots: u16,
        cpu_div: u16,
        dot_div: u16,
        double_speed: bool,
    ) {
        if self.defer_cpu_ticks {
            self.queue_cpu_ticks(dots, cpu_div, dot_div, double_speed);
        } else {
            self.run_machine_cycles(dots, cpu_div, dot_div, double_speed);
        }
    }

    fn run_machine_cycles(&mut self, dots: u16, cpu_div: u16, dot_div: u16, double_speed: bool) {
        // Clock mode cannot change inside a queued interval. Specialize once
        // per batch so its inner deadline/replay loop uses fixed clock ratios.
        if double_speed {
            self.run_machine_cycles_at_speed::<true>(dots, cpu_div, dot_div);
        } else {
            self.run_machine_cycles_at_speed::<false>(dots, cpu_div, dot_div);
        }
    }

    fn run_machine_cycles_at_speed<const DOUBLE_SPEED: bool>(
        &mut self,
        mut dots: u16,
        mut cpu_div: u16,
        mut dot_div: u16,
    ) {
        let double_speed = DOUBLE_SPEED;
        let m_dots = if double_speed { 2 } else { 4 };
        debug_assert_eq!(dots % m_dots, 0);
        while dots != 0 {
            let idle = self.halt_idle_dots(cpu_div, double_speed).min(dots) / m_dots * m_dots;
            // Constant outputs may span audio samples, so retain that cheaper
            // path when it reaches farther than projection between samples.
            let unobserved = if idle == dots {
                0
            } else {
                self.unobserved_dots(cpu_div, double_speed).min(dots) / m_dots * m_dots
            };
            if unobserved >= 4 * m_dots && unobserved > idle {
                self.advance_unobserved::<DOUBLE_SPEED>(unobserved);
                dots -= unobserved;
                cpu_div = cpu_div.wrapping_add(unobserved << u32::from(double_speed));
                dot_div = dot_div.wrapping_add(unobserved);
                continue;
            }
            let consumed = if idle >= 2 * m_dots {
                self.advance_halt_idle(idle, double_speed);
                idle
            } else {
                self.run_cpu_tick_steps_now(m_dots, cpu_div, 4, dot_div, m_dots, double_speed);
                m_dots
            };
            dots -= consumed;
            cpu_div = cpu_div.wrapping_add(consumed << u32::from(double_speed));
            dot_div = dot_div.wrapping_add(consumed);
        }
    }

    pub(crate) fn begin_cpu_batch(&mut self) {
        debug_assert!(!self.defer_cpu_ticks);
        self.defer_cpu_ticks = true;
    }

    pub(crate) fn end_cpu_batch(&mut self) {
        self.flush_cpu_ticks();
        self.defer_cpu_ticks = false;
    }

    fn queue_cpu_ticks(&mut self, dots: u16, cpu_div: u16, dot_div: u16, double_speed: bool) {
        if self.pending_cpu_dots != 0
            && (self.pending_double_speed != double_speed
                || self
                    .pending_cpu_div
                    .wrapping_add(self.pending_cpu_dots << u32::from(double_speed))
                    != cpu_div
                || self.pending_dot_div.wrapping_add(self.pending_cpu_dots) != dot_div
                || u32::from(self.pending_cpu_dots) + u32::from(dots) > 16_384)
        {
            self.flush_cpu_ticks();
        }
        if self.pending_cpu_dots == 0 {
            self.pending_cpu_div = cpu_div;
            self.pending_dot_div = dot_div;
            self.pending_double_speed = double_speed;
        }
        self.pending_cpu_dots += dots;
    }

    #[inline]
    fn flush_cpu_ticks(&mut self) {
        let dots = std::mem::take(&mut self.pending_cpu_dots);
        if dots != 0 {
            self.run_machine_cycles(
                dots,
                self.pending_cpu_div,
                self.pending_dot_div,
                self.pending_double_speed,
            );
        }
    }

    /// Without CPU register accesses, channel transitions are only observed by
    /// audio samples and DIV/sweep events. Ordinary waveform edges can be
    /// crossed analytically; trigger and wave-RAM effects keep the reference path.
    fn unobserved_dots(&self, cpu_div: u16, double_speed: bool) -> u16 {
        if self.double_speed != double_speed
            || self.frame_seq_pending_clocks != 0
            || self.mhz2_residual != 0
            || self.sweep_tick_pending()
            || self.ch1_restart_hold != 0
            || self.ch1_restart_hold_skip
            || self.wave_prestep_deficit != 0
            || self.ch3.delay != 0
            || self.ch3.wave_ram_state != 0
            || self.ch3.bugged_read_countdown != 0
            || self.ch4.dmg_delayed_start != 0
            || self.ch4.pending_disable
        {
            return 0;
        }
        let span = 1u16 << if double_speed { 13 } else { 12 };
        let dots = (span - 1 - (cpu_div & (span - 1))) >> u32::from(double_speed);
        if self.audio_out.is_none() || self.sample_rate == 0 {
            return dots;
        }
        let before_sample = self.dots_before_sample();
        dots.min(before_sample.min(u32::from(u16::MAX)) as u16)
    }

    #[inline]
    fn dots_before_sample(&self) -> u32 {
        let numerator = self.model.clock_hz() - 1 - self.sample_timer_accum as u32;
        if self.sample_rate <= 1 {
            return if self.sample_rate == 0 {
                u32::MAX
            } else {
                numerator
            };
        }
        // The rounded-down reciprocal underestimates the quotient by at most
        // one: numerator < 2^32. Correct using the remainder, retaining the
        // exact sample boundary without division in the scheduler loop.
        let quotient =
            ((u64::from(numerator) * u64::from(self.sample_rate_reciprocal)) >> 32) as u32;
        quotient + u32::from(numerator - quotient * self.sample_rate >= self.sample_rate)
    }

    fn advance_unobserved<const DOUBLE_SPEED: bool>(&mut self, dots: u16) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        let m_dots = if DOUBLE_SPEED { 2 } else { 4 };
        // Only three pipeline latches survive. In double speed the oldest is
        // the output one M-cycle before the end; the other two are the final
        // output. Normal speed replaces all three with the final output.
        // Project to that penultimate observation, then advance one last
        // M-cycle to restore both output latches and per-call wave flags.
        // Samples, DIV edges, sweep and bus effects were excluded by the caller.
        let prefix_ticks = i32::from((dots - m_dots) / 2);
        if self.nr52 & 0x80 != 0 {
            self.lf_div ^= ((dots / 2) & 1) as u8;
            self.ch1.clock_2mhz(prefix_ticks);
            self.ch2.clock_2mhz(prefix_ticks);
            self.ch3.step(prefix_ticks as u32, &self.wave_ram);
            self.clock_noise_channel_2mhz(prefix_ticks);
        }
        if DOUBLE_SPEED {
            self.tick_output_pipelines_fixed::<3>();
        }
        if self.nr52 & 0x80 != 0 {
            self.ch1.clock_2mhz(i32::from(m_dots / 2));
            self.ch2.clock_2mhz(i32::from(m_dots / 2));
            self.ch3.step(u32::from(m_dots / 2), &self.wave_ram);
            self.clock_noise_channel_2mhz(i32::from(m_dots / 2));
        }
        self.tick_output_pipelines(m_dots);
        let calls = dots / m_dots;
        self.cpu_cycles = self
            .cpu_cycles
            .wrapping_add(u64::from(dots) + u64::from(calls));
        self.lf_div_counter = self.lf_div_counter.wrapping_add(u64::from(dots));
        self.sweep_dot_countdown = 0;
        self.advance_sample_clock(dots);
        self.mark_pcm_dirty();
        self.quiet_dots = self.predict_quiet_dots();
    }

    /// Predict intervals where the square/wave staged outputs are constant. DIV
    /// edges are checked separately against the caller's CPU-domain divider.
    fn predict_quiet_dots(&self) -> u16 {
        if self.mhz2_residual != 0
            || self.sweep_tick_pending()
            || self.ch1.output_pipeline.0 != u32::from(self.ch1.compute_output()) * 0x01_0101
            || self.ch2.output_pipeline.0 != u32::from(self.ch2.compute_output()) * 0x01_0101
            || self.ch3.output_pipeline.0 != u32::from(self.ch3.compute_output()) * 0x01_0101
        {
            return 0;
        }
        if self.nr52 & 0x80 == 0 {
            return u16::MAX;
        }
        if self.ch1_restart_hold != 0
            || self.ch1_restart_hold_skip
            || self.wave_prestep_deficit != 0
            || self.ch3.delay != 0
            || self.ch3.wave_ram_state != 0
            || self.ch3.bugged_read_countdown != 0
        {
            return 0;
        }
        let mut ticks = i32::from(u16::MAX / 2);
        if self.ch1.enabled && self.ch1.dac_enabled {
            ticks = ticks.min(self.ch1.sample_countdown);
        }
        if self.ch2.enabled && self.ch2.dac_enabled {
            ticks = ticks.min(self.ch2.sample_countdown);
        }
        if self.ch3.enabled && self.ch3.dac_enabled {
            ticks = ticks.min(self.ch3.sample_countdown);
        }
        (ticks.max(0) * 2) as u16
    }

    /// Apply elapsed ticks only after leaving an interval with constant output.
    /// The deadline guarantees no waveform edge, delay, or wave-RAM commit can
    /// occur here, so one batch is equivalent to the original individual calls.
    #[inline]
    fn synchronize_waveforms(&mut self) {
        self.flush_cpu_ticks();
        let ticks = self.deferred_waveform_ticks;
        if ticks != 0 {
            self.deferred_waveform_ticks = 0;
            self.ch1.clock_2mhz(i32::from(ticks));
            self.ch2.clock_2mhz(i32::from(ticks));
            self.ch3.step(u32::from(ticks), &self.wave_ram);
        }
    }

    #[inline(always)]
    fn advance_quiet(&mut self, dots: u16) {
        self.quiet_dots -= dots;
        let ticks = i32::from(dots / 2);
        if self.nr52 & 0x80 != 0 {
            self.lf_div ^= (ticks & 1) as u8;
            self.deferred_waveform_ticks += dots / 2;
            // Noise's small prescaler often expires every M-cycle. Keeping it
            // independent avoids rebuilding the square/wave deadline each time.
            self.clock_noise_channel_2mhz(ticks);
        }
        // Sampling still precedes the noise pipeline shift, as in step(). The
        // square/wave pipelines are settled and cannot change in this interval.
        self.cpu_cycles = self.cpu_cycles.wrapping_add(u64::from(dots));
        self.advance_sample_clock(dots);
        self.ch4.tick_1mhz_batch(dots);
        self.lf_div_counter = self.lf_div_counter.wrapping_add(u64::from(dots));
        self.sweep_dot_countdown = 0;
        self.mark_pcm_dirty();
        self.cpu_cycles = self.cpu_cycles.wrapping_add(1);
    }

    /// Advance the audio sample pipeline by `cycles` CPU cycles.
    pub fn step(&mut self, cycles: u16) {
        self.synchronize_waveforms();
        self.quiet_dots = 0;
        // Advance square channels at 2 MHz: 1 tick per 2 CPU cycles (accumulated)
        self.mhz2_residual += cycles as i32;
        let ticks_2mhz = self.mhz2_residual / 2;
        self.mhz2_residual -= ticks_2mhz * 2;
        if ticks_2mhz > 0 {
            // Only advance the APU's 2 MHz domain (and lf_div parity) when the APU is enabled (NR52 bit 7 set).
            // This keeps internal clocks effectively gated while the APU is disabled.
            if self.nr52 & 0x80 != 0 {
                if self.ch1_restart_hold_skip {
                    #[cfg(feature = "apu-trace")]
                    eprintln!(
                        "apu-trace: CH1 hold_skip ticks_2mhz={} hold={} lf_div={} ds={} cycle={}",
                        ticks_2mhz,
                        self.ch1_restart_hold,
                        self.lf_div,
                        self.double_speed,
                        self.cpu_cycles
                    );
                    self.ch1_restart_hold_skip = false;
                } else if self.ch1_restart_hold > 0 {
                    let dec = ticks_2mhz as u8;
                    if self.ch1_restart_hold > dec {
                        self.ch1_restart_hold -= dec;
                    } else {
                        self.ch1_restart_hold = 0;
                    }
                }

                // Toggle parity of lf_div: xor with odd count of 2 MHz ticks
                if (ticks_2mhz & 1) != 0 {
                    self.lf_div ^= 1;
                }
                self.clock_square_channels_2mhz(ticks_2mhz);
                self.clock_wave_channel_2mhz(ticks_2mhz);
                self.clock_noise_channel_2mhz(ticks_2mhz);
                self.mark_pcm_dirty();
            }
        }
        self.cpu_cycles = self.cpu_cycles.wrapping_add(cycles as u64);

        self.advance_sample_clock(cycles);
    }

    #[inline(always)]
    fn advance_sample_clock(&mut self, cycles: u16) {
        let rate = self.sample_rate as u64;
        let sample_period = u64::from(self.model.clock_hz());
        self.sample_timer_accum += rate * cycles as u64;
        if self.sample_timer_accum < sample_period {
            return;
        }
        if self.audio_out.is_none() {
            // Keep both divisors constant: the ordinary clock reduces to a
            // mask, while SGB retains its exact SNES-derived sample phase.
            // A runtime u64 remainder here requires software division on ARM11.
            self.sample_timer_accum = if matches!(self.model, Model::Sgb) {
                self.sample_timer_accum % u64::from(Model::Sgb.clock_hz())
            } else {
                self.sample_timer_accum % u64::from(CPU_CLOCK_HZ)
            };
            return;
        }
        self.emit_audio_samples();
    }

    // Sample production is much less frequent than the emulated CPU ticks.
    // Keep mixing/filtering/queue work outside the inlined clock update.
    #[inline(never)]
    fn emit_audio_samples(&mut self) {
        let sample_period = u64::from(self.model.clock_hz());
        while self.sample_timer_accum >= sample_period {
            self.sample_timer_accum -= sample_period;
            let (left, right) = self.mix_output();
            self.push_samples(left, right);
        }
    }

    fn mix_output(&mut self) -> (i16, i16) {
        let dacs_on = self.ch1.dac_enabled
            || self.ch2.dac_enabled
            || self.ch3.dac_enabled
            || self.ch4.dac_enabled;

        let out1 = self.ch1.current_sample();
        let out2 = self.ch2.current_sample();
        let out3 = self.ch3.current_sample();
        let out4 = self.ch4.current_sample();

        // Digital zero is a positive analog level only while the DAC is on.
        // A disabled DAC contributes analog zero, even if another DAC keeps
        // the mixer/HPF connected. Gate on DAC state, not channel activity:
        // inactive channels still drive digital zero into their enabled DACs.
        // This preserves the DC-offset edges used by DAC-switching sample
        // players. Analog DAC attack/decay is approximated as instantaneous.
        let dac_output = |sample: u8, enabled: bool| {
            if enabled { 8 - sample as i16 } else { 0 }
        };
        let ch1 = dac_output(out1, self.ch1.dac_enabled);
        let ch2 = dac_output(out2, self.ch2.dac_enabled);
        let ch3 = dac_output(out3, self.ch3.dac_enabled);
        let ch4 = dac_output(out4, self.ch4.dac_enabled);

        let mut left = 0i16;
        let mut right = 0i16;

        if self.nr51 & 0x10 != 0 {
            left += ch1;
        }
        if self.nr51 & 0x01 != 0 {
            right += ch1;
        }
        if self.nr51 & 0x20 != 0 {
            left += ch2;
        }
        if self.nr51 & 0x02 != 0 {
            right += ch2;
        }
        if self.nr51 & 0x40 != 0 {
            left += ch3;
        }
        if self.nr51 & 0x04 != 0 {
            right += ch3;
        }
        if self.nr51 & 0x80 != 0 {
            left += ch4;
        }
        if self.nr51 & 0x08 != 0 {
            right += ch4;
        }

        let left_vol = ((self.nr50 >> 4) & 0x07) + 1;
        let right_vol = (self.nr50 & 0x07) + 1;

        let left_sample = left * left_vol as i16 * VOLUME_FACTOR;
        let right_sample = right * right_vol as i16 * VOLUME_FACTOR;

        if !dacs_on {
            self.hp_prev_input_left = 0.0;
            self.hp_prev_output_left = 0.0;
            self.hp_prev_input_right = 0.0;
            self.hp_prev_output_right = 0.0;
            self.hp_steady_left = false;
            self.hp_steady_right = false;
            (0, 0)
        } else {
            self.dc_block(left_sample, right_sample)
        }
    }

    fn dc_block(&mut self, left: i16, right: i16) -> (i16, i16) {
        #[inline]
        fn filter_sample(
            input: i16,
            coefficient: f32,
            prev_input: &mut f32,
            prev_output: &mut f32,
            steady: &mut bool,
        ) -> i16 {
            let input = input as f32;
            let same_input = input.to_bits() == prev_input.to_bits();
            if !(*steady && same_input) {
                let output = input - *prev_input + coefficient * *prev_output;
                // Bit equality preserves signed zero as well as subnormals.
                // Do not memoize exceptional results from a malformed state.
                *steady =
                    same_input && output.to_bits() == prev_output.to_bits() && output.is_finite();
                *prev_input = input;
                *prev_output = output;
            }
            round_pcm_sample(*prev_output)
        }

        (
            filter_sample(
                left,
                self.hp_coef,
                &mut self.hp_prev_input_left,
                &mut self.hp_prev_output_left,
                &mut self.hp_steady_left,
            ),
            filter_sample(
                right,
                self.hp_coef,
                &mut self.hp_prev_input_right,
                &mut self.hp_prev_output_right,
                &mut self.hp_steady_right,
            ),
        )
    }

    /// Current frequency register value for channel 1.
    pub fn ch1_frequency(&self) -> u16 {
        self.ch1.frequency
    }

    /// Current duty setting for channel 1.
    pub fn ch1_duty(&self) -> u8 {
        self.ch1.duty
    }

    /// Current duty step position for channel 1.
    pub fn ch1_duty_pos(&self) -> u8 {
        self.ch1.duty_pos
    }

    /// Current length counter value for channel 1.
    pub fn ch1_length(&self) -> u8 {
        self.ch1.length
    }

    /// Current envelope volume for channel 1.
    pub fn ch1_volume(&self) -> u8 {
        self.ch1.envelope.volume
    }

    /// Current envelope timer value for channel 1.
    pub fn ch1_envelope_timer(&self) -> u8 {
        self.ch1.envelope.timer
    }

    /// Set the audio output sample rate in Hz.
    pub fn set_sample_rate(&mut self, rate: u32) {
        self.sample_rate = rate;
        self.sample_rate_reciprocal = ((1u64 << 32) / u64::from(rate.max(2))) as u32;
        self.sample_timer_accum = 0;
        self.hp_coef = Apu::calc_hp_coef(rate);
        self.hp_steady_left = false;
        self.hp_steady_right = false;
        // Queue sizing is handled by `enable_output()`.
    }

    /// Current frame sequencer step (0–7).
    pub fn sequencer_step(&self) -> u8 {
        self.sequencer.step
    }

    /// Current period timer value for channel 1.
    pub fn ch1_timer(&self) -> i32 {
        self.ch1.timer
    }

    /// Current sweep shadow register value for channel 1.
    pub fn ch1_sweep_shadow(&self) -> u16 {
        self.ch1.sweep.as_ref().map(|s| s.shadow).unwrap_or(0)
    }

    /// Current sweep timer value for channel 1.
    pub fn ch1_sweep_timer(&self) -> u8 {
        self.ch1.sweep.as_ref().map(|s| s.timer).unwrap_or(0)
    }

    /// Whether channel 1 sweep is currently enabled.
    pub fn ch1_sweep_enabled(&self) -> bool {
        self.ch1.sweep.as_ref().map(|s| s.enabled).unwrap_or(false)
    }

    /// Current frequency register value for channel 2.
    pub fn ch2_frequency(&self) -> u16 {
        self.ch2.frequency
    }

    /// Current duty setting for channel 2.
    pub fn ch2_duty(&self) -> u8 {
        self.ch2.duty
    }

    /// Current duty step position for channel 2.
    pub fn ch2_duty_pos(&self) -> u8 {
        self.ch2.duty_pos
    }

    /// Current length counter value for channel 2.
    pub fn ch2_length(&self) -> u8 {
        self.ch2.length
    }

    /// Current envelope volume for channel 2.
    pub fn ch2_volume(&self) -> u8 {
        self.ch2.envelope.volume
    }

    /// Current envelope timer value for channel 2.
    pub fn ch2_envelope_timer(&self) -> u8 {
        self.ch2.envelope.timer
    }

    /// Current period timer value for channel 2.
    pub fn ch2_timer(&self) -> i32 {
        self.ch2.timer
    }

    /// Current length counter value for channel 3.
    pub fn ch3_length(&self) -> u16 {
        self.ch3.length
    }

    /// Current frequency setting for channel 3.
    pub fn ch3_frequency(&self) -> u16 {
        self.ch3.frequency
    }

    /// Current period timer for channel 3.
    pub fn ch3_timer(&self) -> i32 {
        if self.deferred_waveform_ticks == 0 {
            self.ch3.timer
        } else {
            (self.ch3.sample_countdown - i32::from(self.deferred_waveform_ticks)).max(0)
        }
    }

    /// Current playback position within wave RAM for channel 3.
    pub fn ch3_position(&self) -> u8 {
        self.ch3.current_sample_index
    }

    /// Current length counter value for channel 4.
    pub fn ch4_length(&self) -> u8 {
        self.ch4.length
    }

    /// Current envelope volume for channel 4.
    pub fn ch4_volume(&self) -> u8 {
        self.ch4.envelope.volume
    }

    /// Current envelope timer for channel 4.
    pub fn ch4_envelope_timer(&self) -> u8 {
        self.ch4.envelope.timer
    }

    /// Current LFSR state for channel 4.
    pub fn ch4_lfsr(&self) -> u16 {
        self.ch4.lfsr
    }

    /// Current period timer for channel 4.
    pub fn ch4_timer(&self) -> i32 {
        self.ch4.timer
    }

    /// Current clock shift setting for channel 4.
    pub fn ch4_clock_shift(&self) -> u8 {
        self.ch4.clock_shift
    }

    /// Current divisor ratio for channel 4.
    pub fn ch4_divisor(&self) -> u8 {
        self.ch4.divisor
    }

    /// Whether channel 4 is currently using the 7-bit ("narrow") LFSR mode.
    pub fn ch4_narrow(&self) -> bool {
        self.ch4.narrow
    }

    /// Current reload counter value mirrored from NR43.
    pub fn ch4_reload_counter(&self) -> i32 {
        self.ch4.reload_counter
    }

    /// Current effective counter value for the noise LFSR.
    pub fn ch4_counter(&self) -> i32 {
        self.ch4.counter
    }

    /// Countdown until the next counter reload.
    pub fn ch4_counter_countdown(&self) -> i32 {
        self.ch4.counter_countdown
    }
}

#[cfg(feature = "apu-trace")]
impl Apu {
    fn trace_noise_state(&self, event: &str, reg_value: Option<u8>) {
        let noise = &self.ch4;
        let env = &noise.envelope;
        let env_clock = &self.ch4_env_clock;
        apu_trace!(
            "noise event={} reg={:?} cycle={} enabled={} dac={} length={} length_enable={} envelope{{initial={}, volume={}, timer={}, period={}, add={}}} volume_countdown={} current_volume={} envelope_clock{{clock={}, locked={}, should_lock={}}} clock_shift={} divisor={} narrow={} lfsr=0x{:04X} current_lfsr_sample={} timer={} alignment={} counter={} reload_counter={} counter_countdown={} dmg_delayed_start={} pending_disable={} pending_reset={} sample_suppressed={} current_sample={} lf_div={}",
            event,
            reg_value,
            self.cpu_cycles,
            noise.enabled,
            noise.dac_enabled,
            noise.length,
            noise.length_enable,
            env.initial,
            env.volume,
            env.timer,
            env.period,
            env.add,
            noise.volume_countdown,
            noise.current_volume,
            env_clock.clock,
            env_clock.locked,
            env_clock.should_lock,
            noise.clock_shift,
            noise.divisor,
            noise.narrow,
            noise.lfsr,
            noise.current_lfsr_sample,
            noise.timer,
            noise.alignment,
            noise.counter,
            noise.reload_counter,
            noise.counter_countdown,
            noise.dmg_delayed_start,
            noise.pending_disable,
            noise.pending_reset,
            noise.sample_suppressed,
            noise.peek_sample(),
            self.lf_div,
        );
    }
}

impl Default for Apu {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_conversion_matches_float_rounding_and_saturation() {
        let check = |sample: f32| {
            assert_eq!(
                round_pcm_sample(sample),
                sample.round() as i16,
                "sample={sample:?}, bits={:08x}",
                sample.to_bits()
            );
        };
        // Every output transition, its tie, and the adjacent representable
        // floats on both sides, including the asymmetric saturation endpoints.
        for integer in 0..=32768 {
            let tie = (integer as f32 + 0.5).to_bits();
            for bits in [tie - 1, tie, tie + 1] {
                check(f32::from_bits(bits));
                check(f32::from_bits(bits | 0x8000_0000));
            }
        }
        for bits in [
            0,
            1,
            0x007f_ffff,
            0x0080_0000,
            0x3f00_0000,
            0x46ff_ff00,
            0x4700_0000,
            0x7f7f_ffff,
            0x7f80_0000,
            0x7f80_0001,
            0x7fc0_0000,
            0x7fff_ffff,
        ] {
            check(f32::from_bits(bits));
            check(f32::from_bits(bits | 0x8000_0000));
        }
        let mut bits = 0x624f_a839u32;
        for _ in 0..1_000_000 {
            bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
            check(f32::from_bits(bits));
        }
    }

    fn check_dc_block(apu: &mut Apu, history: &mut [f32; 4], left: i16, right: i16) {
        // Keep the original recurrence and conversion independent of both
        // optimized helpers, and compare the internal f32 state bit for bit.
        let left_in = left as f32;
        let right_in = right as f32;
        let left_out = left_in - history[0] + apu.hp_coef * history[1];
        let right_out = right_in - history[2] + apu.hp_coef * history[3];
        *history = [left_in, left_out, right_in, right_out];
        assert_eq!(
            apu.dc_block(left, right),
            (left_out.round() as i16, right_out.round() as i16)
        );
        assert_eq!(
            [
                apu.hp_prev_input_left,
                apu.hp_prev_output_left,
                apu.hp_prev_input_right,
                apu.hp_prev_output_right,
            ]
            .map(f32::to_bits),
            history.map(f32::to_bits)
        );
    }

    #[test]
    fn high_pass_fixed_points_match_original_recurrence() {
        for rate in [0, 1, 8_000, 44_100, 48_000, 96_000, 192_000, u32::MAX] {
            let mut apu = Apu::new(Model::default());
            apu.set_sample_rate(rate);
            let mut history = [0.0; 4];
            for _ in 0..150_000 {
                check_dc_block(&mut apu, &mut history, 1024, i16::MIN);
            }
            if rate != u32::MAX {
                assert!(apu.hp_steady_left && apu.hp_steady_right, "rate={rate}");
            }
            if (8_000..=192_000).contains(&rate) {
                assert!(history[1].is_subnormal(), "rate={rate}");
                assert!(history[3].is_subnormal(), "rate={rate}");
            }
            // Disturb each channel independently after convergence. The
            // cached state must not suppress the next audible DC-offset edge.
            let mut random = 0x2c49_8301u32;
            for iteration in 0..4096 {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                let left = if iteration < 1024 {
                    1024
                } else {
                    random as i16
                };
                let right = if iteration >= 2048 {
                    0
                } else {
                    (random >> 16) as i16
                };
                check_dc_block(&mut apu, &mut history, left, right);
            }
        }
    }

    #[test]
    fn high_pass_fixed_point_cache_is_transient_and_invalidated() {
        let mut apu = Apu::new(Model::default());
        // This tiny decay preserves these subnormal states, while a normal
        // sample rate changes them. Seed a state like one restored from disk.
        apu.set_sample_rate(u32::MAX);
        apu.hp_prev_input_left = 1024.0;
        apu.hp_prev_output_left = f32::from_bits(0x0001_0000);
        apu.hp_prev_input_right = -2048.0;
        apu.hp_prev_output_right = f32::from_bits(0x8001_0000);
        let mut history = [
            apu.hp_prev_input_left,
            apu.hp_prev_output_left,
            apu.hp_prev_input_right,
            apu.hp_prev_output_right,
        ];
        check_dc_block(&mut apu, &mut history, 1024, -2048);
        assert!(apu.hp_steady_left && apu.hp_steady_right);

        let serialized = serde_json::to_value(&apu).unwrap();
        assert!(serialized.get("hp_steady_left").is_none());
        assert!(serialized.get("hp_steady_right").is_none());
        let mut restored: Apu = serde_json::from_value(serialized).unwrap();
        assert!(!restored.hp_steady_left && !restored.hp_steady_right);
        let mut restored_history = history;
        check_dc_block(&mut restored, &mut restored_history, 1024, -2048);
        assert!(restored.hp_steady_left && restored.hp_steady_right);

        apu.set_sample_rate(48_000);
        assert!(!apu.hp_steady_left && !apu.hp_steady_right);
        check_dc_block(&mut apu, &mut history, 1024, -2048);
        let output_state = apu.take_output_state();
        apu.set_sample_rate(u32::MAX);
        check_dc_block(&mut apu, &mut history, 1024, -2048);
        assert!(apu.hp_steady_left && apu.hp_steady_right);
        apu.restore_output_state(output_state);
        assert!(!apu.hp_steady_left && !apu.hp_steady_right);
        check_dc_block(&mut apu, &mut history, 1024, -2048);

        for power_off in [false, true] {
            apu.hp_steady_left = true;
            apu.hp_steady_right = true;
            if power_off {
                apu.power_off();
            } else {
                apu.ch1.dac_enabled = false;
                apu.ch2.dac_enabled = false;
                apu.ch3.dac_enabled = false;
                apu.ch4.dac_enabled = false;
                assert_eq!(apu.mix_output(), (0, 0));
            }
            assert!(!apu.hp_steady_left && !apu.hp_steady_right);
            history = [0.0; 4];
            check_dc_block(&mut apu, &mut history, -8192, 8192);
        }
    }

    const SAMPLE_CLOCK_MODELS: [Model; 7] = [
        Model::Dmg(DmgRevision::RevC),
        Model::Cgb(CgbRevision::RevE),
        Model::Mgb,
        Model::Sgb,
        Model::Sgb2,
        Model::Agb0,
        Model::Agb,
    ];

    #[test]
    fn silent_sample_clock_matches_exact_remainders_for_both_hardware_clocks() {
        let mut random = 0x8c31_b25du32;
        for model in SAMPLE_CLOCK_MODELS {
            let clock = model.clock_hz();
            let mut apu = Apu::new(model);
            for rate in [
                0,
                1,
                32_768,
                44_100,
                48_000,
                96_000,
                192_000,
                clock - 1,
                clock,
                clock + 1,
                u32::MAX,
            ] {
                apu.set_sample_rate(rate);
                let mut check = |phase: u32, dots: u16| {
                    apu.sample_timer_accum = u64::from(phase);
                    apu.advance_sample_clock(dots);
                    assert_eq!(
                        apu.sample_timer_accum,
                        (u64::from(phase) + u64::from(rate) * u64::from(dots)) % u64::from(clock),
                        "model={model:?} rate={rate} phase={phase} dots={dots}"
                    );
                };
                for phase in [0, 1, clock / 2, clock - 2, clock - 1] {
                    for dots in [0, 1, 2, 4, 17, 87, 88, 89, 255, 4096, 16_384, u16::MAX] {
                        check(phase, dots);
                    }
                }
                for _ in 0..256 {
                    random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                    let phase = random % clock;
                    random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                    check(phase, random as u16);
                }
            }
        }
    }

    #[test]
    fn sample_clock_preserves_audio_and_phase_across_output_boundaries() {
        for model in SAMPLE_CLOCK_MODELS {
            let clock = u64::from(model.clock_hz());
            for rate in [0, 1, 32_768, 44_100, 48_000, 96_000, 192_000] {
                for capacity in [1, 3, 128] {
                    let make = || {
                        let mut apu = Apu::new(model);
                        apu.set_sample_rate(rate);
                        let (producer, consumer) = audio_queue(capacity);
                        apu.audio_out = Some(producer);
                        apu.sample_timer_accum = clock - 1;
                        apu.nr50 = 0x65;
                        apu.nr51 = 0xa5;
                        apu.ch1.dac_enabled = true;
                        apu.ch2.dac_enabled = true;
                        apu.ch3.dac_enabled = true;
                        apu.ch4.dac_enabled = true;
                        (apu, consumer)
                    };
                    let (mut actual, audio) = make();
                    let (mut expected, reference_audio) = make();
                    for (iteration, dots) in
                        [0, 1, 2, 4, 17, 87, 88, 89, 255, 4096, 16_384, u16::MAX]
                            .into_iter()
                            .enumerate()
                    {
                        for apu in [&mut actual, &mut expected] {
                            apu.ch1.output_pipeline.fill((iteration % 16) as u8);
                            apu.ch2.output_pipeline.fill(((iteration * 3) % 16) as u8);
                            apu.ch3.output_pipeline.fill(((iteration * 7) % 16) as u8);
                            apu.ch4.output_pipeline.fill(((iteration * 11) % 16) as u8);
                            apu.set_speed(if iteration % 5 == 4 { 2.0 } else { 1.0 });
                        }
                        // Save-state restoration can temporarily detach an
                        // existing queue without resetting the sample phase.
                        let detached = (iteration % 4 == 2)
                            .then(|| (actual.take_output_state(), expected.take_output_state()));
                        actual.advance_sample_clock(dots);

                        // Reference the clock's exact quotient/remainder, then
                        // emit every elapsed sample even when the queue is full.
                        let total = expected.sample_timer_accum + u64::from(rate) * u64::from(dots);
                        expected.sample_timer_accum = total % clock;
                        if expected.audio_out.is_some() {
                            for _ in 0..total / clock {
                                let (left, right) = expected.mix_output();
                                expected.push_samples(left, right);
                            }
                        }
                        if let Some((actual_state, expected_state)) = detached {
                            actual.restore_output_state(actual_state);
                            expected.restore_output_state(expected_state);
                        }
                        assert_same_apu_state(&actual, &expected);
                        // Retain samples across some calls to exercise the
                        // queue's drop-newest behavior as well as empty queues.
                        if iteration % 3 == 2 {
                            loop {
                                let sample = audio.pop_stereo();
                                assert_eq!(sample, reference_audio.pop_stereo());
                                if sample.is_none() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn speed_switch_alternates_delayed_frame_sequencer_edges() {
        let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
        apu.write_reg(0xFF26, 0);
        apu.on_div_reset(0x1000, false);
        assert_eq!(
            apu.sequencer_step(),
            0,
            "DIV cannot clock a powered-off APU"
        );
        apu.write_reg(0xFF26, 0x80);
        for delayed in [true, false, true] {
            apu.on_speed_switch(true);
            let before = apu.sequencer_step();
            apu.tick_frame_sequencer_steps(0x3FFC, 4, true);
            assert_eq!(apu.sequencer_step(), (before + u8::from(!delayed)) & 7);
            apu.tick_frame_sequencer_steps(0x4000, 3, true);
            assert_eq!(apu.sequencer_step(), (before + u8::from(!delayed)) & 7);
            apu.tick_frame_sequencer_steps(0x4003, 1, true);
            assert_eq!(apu.sequencer_step(), (before + 1) & 7);
            apu.on_speed_switch(false);
        }
        apu.write_reg(0xFF26, 0);
        apu.on_speed_switch(true);
        apu.write_reg(0xFF26, 0x80);
        apu.tick_frame_sequencer_steps(0x3FFC, 4, true);
        assert_eq!(apu.sequencer_step(), 1, "power cycling clears the phase");
    }

    #[test]
    fn stop_div_reset_omits_only_the_first_machine_cycle_of_the_high_phase() {
        for double_speed in [false, true] {
            let high = 1 << if double_speed { 13 } else { 12 };
            for offset in [0, 3, 4, 8] {
                let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
                apu.write_reg(0xFF26, 0);
                apu.write_reg(0xFF26, 0x80);
                apu.on_speed_switch_div_reset(high + offset, double_speed);
                assert_eq!(apu.sequencer_step(), u8::from(offset >= 4));
                apu.on_div_reset(high, double_speed);
                assert_eq!(apu.sequencer_step(), 1 + u8::from(offset >= 4));
            }
        }
    }

    #[test]
    fn cpu_batches_do_not_skip_a_pending_frame_sequencer_edge() {
        for batched in [false, true] {
            let mut apu = Apu::new(Model::Cgb(CgbRevision::RevE));
            apu.write_reg(0xFF26, 0);
            apu.write_reg(0xFF26, 0x80);
            apu.on_speed_switch(true);
            let mut div = 0x3FF0u16;
            for (cycles, expected_step) in [(4, 0), (16, 1)] {
                if batched {
                    apu.begin_cpu_batch();
                }
                for _ in 0..cycles {
                    apu.run_cpu_tick_steps(2, div, 4, div / 2, 2, true);
                    div = div.wrapping_add(4);
                }
                apu.end_cpu_batch();
                assert_eq!(apu.sequencer_step(), expected_step, "batched={batched}");
            }
        }
    }

    #[test]
    fn noise_reciprocals_match_every_prescaler() {
        for (code, reciprocal) in NOISE_PERIOD_RECIPROCALS.iter().enumerate() {
            let channel = NoiseChannel {
                divisor: code as u8,
                ..Default::default()
            };
            let period = channel.base_divisor();
            for numerator in (0..=65535).chain([i32::MAX - 1, i32::MAX]) {
                assert_eq!(
                    reciprocal.div_rem(numerator, period),
                    (numerator / period, numerator % period)
                );
            }
        }
    }

    #[test]
    fn waveform_reciprocals_match_integer_division() {
        let mut square = SquareChannel::new(false);
        let mut wave = WaveChannel::default();
        assert_eq!(square.sample_period_reciprocal.div_rem(8193, 4096), (2, 1));
        assert_eq!(wave.sample_period_reciprocal.div_rem(8193, 2048), (4, 1));
        let mut seed = 0x937A_65C1u32;
        for length in 0..=0x7FF {
            square.set_sample_length(length);
            wave.set_sample_length(length);
            let wave_period = WaveChannel::period_from_sample_length(length);
            let square_period = SquareChannel::sample_countdown_from_length(length) + 1;
            for n in (0..=1024).chain([
                wave_period - 1,
                wave_period,
                wave_period + 1,
                square_period - 1,
                square_period,
                square_period + 1,
                65535,
                i32::MAX - 1,
                i32::MAX,
            ]) {
                assert_eq!(
                    wave.sample_period_reciprocal.div_rem(n, wave_period),
                    (n / wave_period, n % wave_period)
                );
                assert_eq!(
                    square.sample_period_reciprocal.div_rem(n, square_period),
                    (n / square_period, n % square_period)
                );
            }
            for _ in 0..64 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = (seed & i32::MAX as u32) as i32;
                assert_eq!(
                    wave.sample_period_reciprocal.div_rem(n, wave_period),
                    (n / wave_period, n % wave_period)
                );
                assert_eq!(
                    square.sample_period_reciprocal.div_rem(n, square_period),
                    (n / square_period, n % square_period)
                );
            }
        }
    }

    #[test]
    fn reciprocal_sample_deadlines_match_integer_division() {
        let mut apu = Apu::new(Model::default());
        // Every accumulator phase at common rates, including rates that do
        // not divide the emulated clock, must keep the exact same boundary.
        for rate in [44_100, 48_000, 96_000] {
            apu.set_sample_rate(rate);
            for phase in 0..CPU_CLOCK_HZ {
                apu.sample_timer_accum = u64::from(phase);
                assert_eq!(apu.dots_before_sample(), (CPU_CLOCK_HZ - 1 - phase) / rate);
            }
        }
        let mut random = 0x1234_5678u32;
        for rate in (0..1024).chain([
            32_768,
            192_000,
            CPU_CLOCK_HZ - 1,
            CPU_CLOCK_HZ,
            CPU_CLOCK_HZ + 1,
            u32::MAX,
        ]) {
            apu.set_sample_rate(rate);
            // Output restoration may change the rate without resetting phase.
            let state = apu.take_output_state();
            apu.set_sample_rate(123);
            apu.restore_output_state(state);
            for phase in [0, 1, CPU_CLOCK_HZ - 2, CPU_CLOCK_HZ - 1]
                .into_iter()
                .chain((0..64).map(|_| {
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    random % CPU_CLOCK_HZ
                }))
            {
                apu.sample_timer_accum = u64::from(phase);
                let expected = (CPU_CLOCK_HZ - 1 - phase)
                    .checked_div(rate)
                    .unwrap_or(u32::MAX);
                assert_eq!(
                    apu.dots_before_sample(),
                    expected,
                    "rate={rate} phase={phase}"
                );
            }
        }
    }

    #[test]
    fn projected_pipeline_tail_matches_each_machine_cycle() {
        let mut projections = 0;
        for model in [
            Model::default(),
            Model::Cgb(CgbRevision::RevC),
            Model::Cgb(CgbRevision::RevE),
        ] {
            for double_speed in [false, true] {
                if double_speed && !model.is_cgb() {
                    continue;
                }
                let m_dots = if double_speed { 2 } else { 4 };
                for freq in [0u16, 2040, 2047] {
                    for noise in [0, 8, 0x37, 0xe7] {
                        let make = || {
                            let mut apu = Apu::new(model);
                            let audio = apu.enable_output(48_000);
                            apu.write_reg(0xff26, 0);
                            apu.write_reg(0xff26, 0x80);
                            for (addr, val) in [
                                (0xff24, 0x77),
                                (0xff25, 0xff),
                                (0xff11, 0x80),
                                (0xff12, 0xf0),
                                (0xff13, freq as u8),
                                (0xff14, 0x80 | (freq >> 8) as u8),
                                (0xff16, 0x40),
                                (0xff17, 0xa0),
                                (0xff18, freq as u8),
                                (0xff19, 0x80 | (freq >> 8) as u8),
                                (0xff1a, 0x80),
                                (0xff1c, 0x20),
                                (0xff1d, freq as u8),
                                (0xff1e, 0x80 | (freq >> 8) as u8),
                                (0xff21, 0xf0),
                                (0xff22, noise),
                                (0xff23, 0x80),
                            ] {
                                apu.write_reg(addr, val);
                            }
                            for i in 0..16 {
                                apu.write_reg(0xff30 + i, (i * 17) as u8);
                            }
                            apu.cpu_cycles = u64::MAX - 127;
                            apu.lf_div_counter = u64::MAX - 127;
                            (apu, audio)
                        };
                        let (mut actual, audio) = make();
                        let (mut expected, reference_audio) = make();
                        let mut cpu_div = 0xff80u16;
                        let mut dot_div = 0xff80u16;
                        for iteration in 0..256 {
                            let available = actual.unobserved_dots(cpu_div, double_speed);
                            let dots = available.min([4, 5, 16, 31][iteration % 4] * m_dots)
                                / m_dots
                                * m_dots;
                            let dots = if dots >= 4 * m_dots {
                                if double_speed {
                                    actual.advance_unobserved::<true>(dots);
                                } else {
                                    actual.advance_unobserved::<false>(dots);
                                }
                                projections += 1;
                                dots
                            } else {
                                actual.run_cpu_tick_steps_now(
                                    m_dots,
                                    cpu_div,
                                    4,
                                    dot_div,
                                    m_dots,
                                    double_speed,
                                );
                                m_dots
                            };
                            for _ in 0..dots / m_dots {
                                expected.step(m_dots);
                                expected.tick_frame_sequencer_steps(cpu_div, 4, double_speed);
                                expected.tick_steps(dot_div, m_dots, double_speed);
                                cpu_div = cpu_div.wrapping_add(4);
                                dot_div = dot_div.wrapping_add(m_dots);
                            }
                            assert_same_apu_state(&actual, &expected);
                            loop {
                                let sample = audio.pop_stereo();
                                assert_eq!(sample, reference_audio.pop_stereo());
                                if sample.is_none() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            projections > 1_000,
            "only {projections} projections exercised"
        );
    }

    fn assert_same_apu_state(actual: &Apu, expected: &Apu) {
        // Project the deferred representation without flushing the real APU:
        // subsequent ticks must exercise accumulation across multiple calls.
        let mut ch1 = actual.ch1.clone();
        let mut ch2 = actual.ch2.clone();
        let mut ch3 = actual.ch3.clone();
        if actual.deferred_waveform_ticks != 0 {
            ch1.clock_2mhz(i32::from(actual.deferred_waveform_ticks));
            ch2.clock_2mhz(i32::from(actual.deferred_waveform_ticks));
            ch3.step(u32::from(actual.deferred_waveform_ticks), &actual.wave_ram);
        }
        assert_eq!(ch1, expected.ch1);
        assert_eq!(ch2, expected.ch2);
        assert_eq!(ch3, expected.ch3);
        assert_eq!(actual.ch3_timer(), expected.ch3_timer());
        macro_rules! check {
            ($($field:ident),* $(,)?) => { $(
                assert_eq!(actual.$field, expected.$field, stringify!($field));
            )* };
        }
        check!(
            ch4,
            wave_ram,
            nr50,
            nr51,
            nr52,
            sequencer,
            sample_rate,
            sample_timer_accum,
            pcm_samples,
            pcm_active,
            pcm_mask,
            speed_factor,
            hp_coef,
            hp_prev_input_left,
            hp_prev_output_left,
            hp_prev_input_right,
            hp_prev_output_right,
            pcm12,
            pcm34,
            pcm_dirty,
            pcm12_ch1_glitch_once,
            regs,
            cpu_cycles,
            lf_div_counter,
            ch1_env_clock,
            ch2_env_clock,
            ch4_env_clock,
            div_divider,
            ch1_env_countdown,
            ch2_env_countdown,
            lf_div,
            double_speed,
            ch1_last_env_write_cycle,
            apu_enable_tick,
            mhz2_residual,
            wave_prestep_deficit,
            model,
            skip_div_event,
            sweep_countdown,
            sweep_dot_countdown,
            sweep_calc_countdown,
            sweep_calc_reload_timer,
            sweep_shadow_freq,
            sweep_addend,
            sweep_completed_addend,
            sweep_unshifted,
            sweep_instant_calc_done,
            ch1_restart_hold,
            ch1_restart_hold_skip,
            sweep_neg_used
        );
    }

    #[test]
    fn deferred_waveforms_survive_frozen_divider_and_counter_wrap() {
        let mut actual = Apu::new(Model::Cgb(CgbRevision::RevE));
        let mut expected = Apu::new(Model::Cgb(CgbRevision::RevE));
        for apu in [&mut actual, &mut expected] {
            apu.cpu_cycles = u64::MAX - 7;
            apu.lf_div_counter = u64::MAX - 7;
        }
        let mut max_deferred = 0;
        // A frozen CPU divider permits a full u16-sized quiet interval. The
        // wave timer getter must project state without flushing that interval.
        for _ in 0..40_000 {
            actual.run_cpu_tick_steps(2, 0, 0, 0, 2, false);
            expected.step(2);
            expected.tick_steps(0, 2, false);
            max_deferred = max_deferred.max(actual.deferred_waveform_ticks);
            assert_same_apu_state(&actual, &expected);
        }
        assert_eq!(max_deferred, u16::MAX / 2);
        actual.write_reg(0xff26, 0);
        expected.write_reg(0xff26, 0);
        assert_eq!(actual.deferred_waveform_ticks, 0);
        assert_same_apu_state(&actual, &expected);
    }

    #[test]
    fn parallel_lfsr_matches_every_state_and_width() {
        for narrow in [false, true] {
            for state in 0..=0x7fff {
                let mut expected = NoiseChannel {
                    lfsr: state,
                    narrow,
                    ..Default::default()
                };
                for steps in 0..=64 {
                    let mut actual = NoiseChannel {
                        lfsr: state,
                        narrow,
                        ..Default::default()
                    };
                    actual.advance_lfsr_by(steps);
                    assert_eq!(
                        actual.lfsr, expected.lfsr,
                        "state={state} narrow={narrow} steps={steps}"
                    );
                    assert_eq!(actual.current_lfsr_sample, expected.current_lfsr_sample);
                    expected.advance_lfsr();
                }
            }
        }
    }

    #[test]
    fn deferred_cpu_clocks_match_eager_mmio_observations() {
        for model in [
            Model::Dmg(DmgRevision::RevB),
            Model::Cgb(CgbRevision::RevC),
            Model::Cgb(CgbRevision::RevE),
        ] {
            for rate in [0, 48_000, 192_000] {
                let mut actual = Apu::new(model);
                let mut expected = Apu::new(model);
                let audio = actual.enable_output(rate);
                let reference_audio = expected.enable_output(rate);
                for apu in [&mut actual, &mut expected] {
                    apu.cpu_cycles = u64::MAX - 17;
                    apu.lf_div_counter = u64::MAX - 17;
                    for (addr, val) in [
                        (0xff26, 0x80),
                        (0xff24, 0x77),
                        (0xff25, 0xff),
                        (0xff12, 0xf3),
                        (0xff14, 0x87),
                        (0xff17, 0xa2),
                        (0xff19, 0x87),
                        (0xff1a, 0x80),
                        (0xff1c, 0x20),
                        (0xff1e, 0x87),
                        (0xff21, 0xf1),
                        (0xff22, 0x08),
                        (0xff23, 0x80),
                    ] {
                        apu.write_reg(addr, val);
                    }
                }
                let mut cpu_div = 0xfff0u16;
                let mut dot_div = 0xfff0u16;
                actual.begin_cpu_batch();
                for i in 0..20_000 {
                    let speed = model.is_cgb() && i / 997 % 2 != 0;
                    let m_dots = if speed { 2 } else { 4 };
                    let cycles = if i % 31 == 0 { 3 } else { 1 };
                    let dots = m_dots * cycles;
                    let cpu_steps = if i % 257 == 0 { 0 } else { 4 * cycles };
                    actual.run_cpu_tick_steps(dots, cpu_div, cpu_steps, dot_div, dots, speed);
                    expected.step(dots);
                    expected.tick_frame_sequencer_steps(cpu_div, cpu_steps, speed);
                    expected.tick_steps(dot_div, dots, speed);
                    cpu_div = cpu_div.wrapping_add(cpu_steps);
                    dot_div = dot_div.wrapping_add(dots);
                    if i % 61 == 0 {
                        let addr = [0xff26, 0xff76, 0xff77, 0xff30, 0xff3f][i / 61 % 5];
                        if addr >= 0xff76 {
                            assert_eq!(actual.read_pcm(addr), expected.read_pcm(addr));
                        } else {
                            assert_eq!(actual.read_reg(addr), expected.read_reg(addr));
                        }
                    }
                    if i % 67 == 0 {
                        let addr = [
                            0xff10, 0xff12, 0xff13, 0xff14, 0xff1a, 0xff1e, 0xff22, 0xff23, 0xff26,
                            0xff30,
                        ][i / 67 % 10];
                        let value = (i as u8).wrapping_mul(29);
                        actual.write_reg_with_div(addr, value, cpu_div, speed);
                        expected.write_reg_with_div(addr, value, cpu_div, speed);
                    }
                    if i % 521 == 0 {
                        actual.on_div_reset(cpu_div, speed);
                        expected.on_div_reset(cpu_div, speed);
                        cpu_div = 0;
                    }
                    if i % 113 == 0 {
                        actual.end_cpu_batch();
                        assert_same_apu_state(&actual, &expected);
                        assert_eq!(actual.pending_cpu_dots, 0);
                        loop {
                            let sample = audio.pop_stereo();
                            assert_eq!(sample, reference_audio.pop_stereo());
                            if sample.is_none() {
                                break;
                            }
                        }
                        actual.begin_cpu_batch();
                    }
                }
                actual.end_cpu_batch();
                assert_same_apu_state(&actual, &expected);
            }
        }
    }

    #[test]
    fn noise_fast_ticks_match_event_loop() {
        for model in [Model::Dmg(DmgRevision::RevB), Model::Cgb(CgbRevision::RevE)] {
            let mut actual = Apu::new(model);
            let mut expected = Apu::new(model);
            for nr43 in 0..=255u8 {
                for phase in 0..32u16 {
                    for cycles in [0, 1, 2, 3, 4, 7, 16, 61, 257, 1024, 32767] {
                        let bit = 1u16 << (nr43 >> 4);
                        actual.regs[NR43_IDX] = nr43;
                        actual.ch4 = NoiseChannel {
                            enabled: phase & 1 != 0,
                            dac_enabled: phase & 2 != 0,
                            divisor: nr43 & 7,
                            clock_shift: nr43 >> 4,
                            narrow: nr43 & 8 != 0,
                            // Include selected-bit rises, falls, and counter wrap.
                            counter: i32::from(bit.wrapping_sub(phase / 4) & 0x3fff),
                            counter_countdown: i32::from(phase / 4) - 1,
                            delta: if phase & 4 != 0 {
                                0
                            } else {
                                i32::from(phase % 5) - 2
                            },
                            alignment: i32::MAX - 3,
                            lfsr: phase.wrapping_mul(997) & 0x7fff,
                            pending_disable: phase % 7 == 0,
                            dmg_delayed_start: if phase % 11 == 0 { 3 } else { 0 },
                            sample_suppressed: phase & 8 != 0,
                            current_volume: 11,
                            ..NoiseChannel::default()
                        };
                        expected.regs[NR43_IDX] = nr43;
                        expected.ch4 = actual.ch4.clone();
                        actual.clock_noise_channel_2mhz(cycles);
                        expected.clock_noise_channel_2mhz_slow(cycles);
                        assert_eq!(
                            actual.ch4, expected.ch4,
                            "{model:?} NR43={nr43:02x} phase={phase} cycles={cycles}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn quiet_intervals_match_full_stepping() {
        compare_quiet_intervals(0);
    }

    #[test]
    fn halt_batches_match_machine_cycle_stepping() {
        compare_quiet_intervals(1);
    }

    #[test]
    fn halt_scheduler_matches_machine_cycle_stepping() {
        compare_quiet_intervals(2);
    }

    fn compare_quiet_intervals(halt_mode: u8) {
        let halt_batch = halt_mode != 0;
        for model in [
            Model::Dmg(DmgRevision::Rev0),
            Model::Dmg(DmgRevision::RevA),
            Model::Dmg(DmgRevision::RevB),
            Model::Dmg(DmgRevision::RevC),
            Model::Cgb(CgbRevision::Rev0),
            Model::Cgb(CgbRevision::RevA),
            Model::Cgb(CgbRevision::RevB),
            Model::Cgb(CgbRevision::RevC),
            Model::Cgb(CgbRevision::RevD),
            Model::Cgb(CgbRevision::RevE),
        ] {
            for rate in [0, 48_000, 96_000] {
                let mut actual = Apu::new(model);
                let mut expected = Apu::new(model);
                let consumers = if rate == 0 {
                    actual.set_sample_rate(0);
                    expected.set_sample_rate(0);
                    None
                } else {
                    Some((actual.enable_output(rate), expected.enable_output(rate)))
                };
                let mut cpu_div = 0xfff0u16;
                let mut dot_div = 0xfff0u16;
                let mut random = 0x12345678u32;
                let mut quiet_steps = 0;
                let mut max_deferred = 0;
                let mut batched_calls = 0;
                let mut projected_calls = 0;
                for iteration in 0..if halt_mode == 2 { 4_000 } else { 30_000 } {
                    let double_speed = model.is_cgb() && iteration / 997 % 2 != 0;
                    if iteration % 4096 == 0 {
                        for apu in [&mut actual, &mut expected] {
                            apu.write_reg(0xff26, 0);
                            apu.write_reg_with_div(0xff26, 0x80, cpu_div, double_speed);
                            for (addr, value) in [
                                (0xff24, 0x77),
                                (0xff25, 0xff),
                                (0xff10, 0x21),
                                (0xff11, 0x80),
                                (0xff12, 0xa3),
                                (0xff13, 0x32),
                                (0xff14, 0x83),
                                (0xff16, 0x40),
                                (0xff17, 0x59),
                                (0xff18, 0x51),
                                (0xff19, 0x85),
                                (0xff1a, 0x80),
                                (0xff1c, 0x20),
                                (0xff1d, 0x23),
                                (0xff1e, 0x86),
                                (0xff21, 0x93),
                                (0xff22, 0x37),
                                (0xff23, 0x80),
                            ] {
                                apu.write_reg(addr, value);
                            }
                            for index in 0..16 {
                                apu.write_reg(0xff30 + index, (index * 17) as u8);
                            }
                        }
                    }
                    if iteration % 4096 == 3840 {
                        actual.write_reg(0xff26, 0);
                        expected.write_reg(0xff26, 0);
                    }
                    if iteration % 257 == 256 {
                        // Deterministic writes exercise sweep/envelope changes,
                        // retriggers, wave RAM collisions, and DAC/power gating.
                        random ^= random << 13;
                        random ^= random >> 17;
                        random ^= random << 5;
                        let addr = 0xff10 + (random % 0x30) as u16;
                        let value = (random >> 16) as u8;
                        actual.write_reg_with_div(addr, value, cpu_div, double_speed);
                        expected.write_reg_with_div(addr, value, cpu_div, double_speed);
                    }
                    if iteration % 521 == 520 {
                        actual.on_div_reset(cpu_div, double_speed);
                        expected.on_div_reset(cpu_div, double_speed);
                        cpu_div = 0;
                    }
                    if iteration % 127 == 126 {
                        let addr = 0xff30 + (iteration % 16) as u16;
                        assert_eq!(actual.read_reg(addr), expected.read_reg(addr));
                        assert_eq!(actual.read_reg(0xff26), expected.read_reg(0xff26));
                    }
                    if iteration % 701 == 700 {
                        // The standalone clocks used during speed-switch stalls
                        // must invalidate predictions made by the combined API.
                        actual.step(1);
                        expected.step(1);
                        actual.tick_steps(dot_div, 1, double_speed);
                        expected.tick_steps(dot_div, 1, double_speed);
                        actual.tick_frame_sequencer_steps(cpu_div, 8192, double_speed);
                        expected.tick_frame_sequencer_steps(cpu_div, 8192, double_speed);
                    }
                    if iteration % 1597 == 1596 {
                        let next_rate = if iteration & 1 == 0 { rate } else { 32_768 };
                        actual.set_sample_rate(next_rate);
                        expected.set_sample_rate(next_rate);
                    }
                    let m_dots = if double_speed { 2 } else { 4 };
                    let idle =
                        actual.halt_idle_dots(cpu_div, double_speed).min(1024) / m_dots * m_dots;
                    let batch = halt_mode == 2 || (halt_batch && idle >= 2 * m_dots);
                    let dots = if halt_mode == 2 {
                        [2, 3, 16, 127, 256][iteration % 5] * m_dots
                    } else if batch {
                        idle
                    } else if iteration % 101 == 100 {
                        [0, 1, 3, 255, 8192][iteration / 101 % 5]
                    } else {
                        [2, 4, 4, 8, 2, 6, 12, 16][iteration % 8]
                    };
                    // Include independently frozen dividers, as during STOP,
                    // and unequal clock-domain increments in the public API.
                    let cpu_steps = if !batch && iteration % 73 == 72 {
                        0
                    } else {
                        dots * if double_speed { 2 } else { 1 }
                    };
                    let dot_steps = if !batch && iteration % 79 == 78 {
                        dots / 2
                    } else {
                        dots
                    };
                    let before = actual.quiet_dots;
                    if batch {
                        if halt_mode == 2 {
                            if actual.unobserved_dots(cpu_div, double_speed).min(dots) >= 4 * m_dots
                            {
                                projected_calls += 1;
                            }
                            actual.run_halt_steps(dots, cpu_div, dot_div, double_speed);
                        } else {
                            actual.advance_halt_idle(dots, double_speed);
                        }
                        for elapsed in (0..dots).step_by(usize::from(m_dots)) {
                            let cpu_elapsed = elapsed * if double_speed { 2 } else { 1 };
                            expected.step(m_dots);
                            expected.tick_frame_sequencer_steps(
                                cpu_div.wrapping_add(cpu_elapsed),
                                4,
                                double_speed,
                            );
                            expected.tick_steps(
                                dot_div.wrapping_add(elapsed),
                                m_dots,
                                double_speed,
                            );
                        }
                        batched_calls += 1;
                    } else {
                        actual.run_cpu_tick_steps(
                            dots,
                            cpu_div,
                            cpu_steps,
                            dot_div,
                            dot_steps,
                            double_speed,
                        );
                        expected.step(dots);
                        expected.tick_frame_sequencer_steps(cpu_div, cpu_steps, double_speed);
                        expected.tick_steps(dot_div, dot_steps, double_speed);
                    }
                    if dots != 0 && before.checked_sub(dots) == Some(actual.quiet_dots) {
                        quiet_steps += 1;
                    }
                    max_deferred = max_deferred.max(actual.deferred_waveform_ticks);
                    cpu_div = cpu_div.wrapping_add(cpu_steps);
                    dot_div = dot_div.wrapping_add(dot_steps);
                    assert_same_apu_state(&actual, &expected);
                    assert_eq!(actual.read_pcm(0xff76), expected.read_pcm(0xff76));
                    assert_eq!(actual.read_pcm(0xff77), expected.read_pcm(0xff77));
                    assert_same_apu_state(&actual, &expected);
                    if let Some((actual_audio, expected_audio)) = &consumers {
                        loop {
                            let sample = actual_audio.pop_stereo();
                            assert_eq!(sample, expected_audio.pop_stereo());
                            if sample.is_none() {
                                break;
                            }
                        }
                    }
                }
                if halt_batch {
                    assert!(
                        batched_calls > 100,
                        "HALT path not exercised: {model:?}, {rate}"
                    );
                }
                if halt_mode == 2 {
                    assert!(
                        projected_calls > 100,
                        "projection not exercised: {model:?}, {rate}"
                    );
                } else {
                    assert!(
                        max_deferred > 16,
                        "multiple ticks were not deferred: {model:?}, {rate}"
                    );
                    assert!(
                        quiet_steps > 100,
                        "deadline path not exercised: {model:?}, {rate}"
                    );
                }
            }
        }
    }

    #[test]
    fn packed_pipeline_matches_individual_latches() {
        // Exhaust every valid starting combination of the three 4-bit DAC
        // samples, including transitions to silence and partial flushes.
        for latched in 0..16u32 {
            for stage1 in 0..16u32 {
                for stage2 in 0..16u32 {
                    for sample in 0..16u8 {
                        for ticks in [0, 1, 2, 3, 4, 255, u16::MAX] {
                            let mut reference = [latched as u8, stage1 as u8, stage2 as u8];
                            let mut packed = OutputPipeline(latched | stage1 << 8 | stage2 << 16);
                            for _ in 0..ticks.min(3) {
                                reference = [sample, reference[0], reference[1]];
                            }
                            packed.advance(sample, ticks);
                            assert_eq!(packed.0.to_le_bytes()[..3], reference);
                            assert_eq!(packed.sample(), reference[2]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn dc_filter_reduces_constant_input() {
        let mut apu = Apu::new(Model::default());
        let first = apu.dc_block(1000, 1000);
        let second = apu.dc_block(1000, 1000);
        assert!(second.0 < first.0);
        assert!(second.1 < first.1);
    }

    #[test]
    fn dc_filter_converges_to_zero() {
        let mut apu = Apu::new(Model::default());
        let mut out = (0i16, 0i16);
        for _ in 0..8192 {
            out = apu.dc_block(1000, 1000);
        }
        assert!(out.0.abs() < 10);
        assert!(out.1.abs() < 10);
    }

    #[test]
    fn dc_filter_channels_independent() {
        let mut apu = Apu::new(Model::default());
        let mut last_left = 0i16;
        let mut last_right = 0i16;
        for _ in 0..8 {
            let (l, r) = apu.dc_block(1000, 0);
            last_left = l;
            last_right = r;
        }
        assert!(last_left > 0);
        assert_eq!(last_right, 0);
    }

    #[test]
    fn dc_filter_reset_when_all_dacs_off() {
        let mut apu = Apu::new(Model::default());
        apu.nr50 = 0x00;
        apu.nr51 = 0x11;
        apu.ch1.enabled = true;
        apu.ch1.dac_enabled = true;
        apu.ch1.output_pipeline.0 = 15;
        let _ = apu.mix_output();

        apu.ch1.dac_enabled = false;
        apu.ch2.dac_enabled = false;
        apu.ch3.dac_enabled = false;
        apu.ch4.dac_enabled = false;
        let (l, r) = apu.mix_output();
        assert_eq!(l, 0);
        assert_eq!(r, 0);
    }

    #[test]
    fn dc_filter_active_when_dac_on() {
        let mut apu = Apu::new(Model::default());
        apu.nr50 = 0x00;
        apu.nr51 = 0x11;
        apu.ch1.enabled = true;
        apu.ch1.dac_enabled = true;
        apu.ch1.output_pipeline.0 = 15;
        let (first, _) = apu.mix_output();
        apu.ch1.output_pipeline.0 = 15;
        let (second, _) = apu.mix_output();
        assert!(second.abs() < first.abs());
    }

    #[test]
    fn square_clock_2mhz_batches_multiple_edges() {
        let mut square = SquareChannel::new(false);
        square.enabled = true;
        square.dac_enabled = true;
        square.frequency = 2046;
        square.set_sample_length(2046);
        square.sample_countdown = 1;
        square.duty = 1;
        square.duty_next = 2;
        square.duty_pos = 7;
        square.pending_reset = true;
        square.sample_surpressed = true;

        square.clock_2mhz(10);

        assert_eq!(square.timer, square.period());
        assert_eq!(
            square.sample_countdown,
            SquareChannel::sample_countdown_from_length(square.sample_length)
        );
        assert_eq!(square.duty_pos, 2);
        assert_eq!(square.duty, 2);
        assert!(!square.sample_surpressed);
        assert!(!square.pending_reset);
        assert!(square.did_tick);
        assert!(square.just_reloaded);
    }

    #[test]
    fn square_clock_2mhz_consumes_remainder_after_batch() {
        let mut square = SquareChannel::new(false);
        square.enabled = true;
        square.dac_enabled = true;
        square.frequency = 2046;
        square.set_sample_length(2046);
        square.sample_countdown = 1;

        square.clock_2mhz(11);

        assert_eq!(square.sample_countdown, 2);
        assert!(!square.just_reloaded);
    }

    #[test]
    fn wave_step_batches_to_exact_boundary() {
        let mut wave = WaveChannel::default();
        let mut wave_ram = [0u8; 0x10];
        wave_ram[0] = 0xAB;
        wave.enabled = true;
        wave.dac_enabled = true;
        wave.set_sample_length(2046);
        wave.sample_countdown = 0;
        wave.current_sample_index = 30;
        wave.pending_reset = true;
        wave.sample_suppressed.set(true);

        wave.step(5, &wave_ram);

        assert_eq!(wave.sample_countdown, 1);
        assert_eq!(wave.timer, 1);
        assert_eq!(wave.current_sample_index, 1);
        assert_eq!(wave.wave_position.get(), 1);
        assert_eq!(wave.wave_ram_access_index.get(), 0);
        assert_eq!(wave.current_sample_byte, 0xAB);
        assert_eq!(wave.wave_sample_buffer, 0x0B);
        assert!(wave.wave_form_just_read.get());
        assert!(!wave.sample_suppressed.get());
        assert!(!wave.pending_reset);
        assert!(wave.did_tick);
        assert_eq!(wave.tick_count, 3);
    }

    #[test]
    fn wave_step_clears_just_read_after_remainder() {
        let mut wave = WaveChannel::default();
        let mut wave_ram = [0u8; 0x10];
        wave_ram[0] = 0xAB;
        wave.enabled = true;
        wave.dac_enabled = true;
        wave.set_sample_length(2046);
        wave.sample_countdown = 0;
        wave.current_sample_index = 29;

        wave.step(6, &wave_ram);

        assert_eq!(wave.sample_countdown, 0);
        assert_eq!(wave.timer, 0);
        assert_eq!(wave.current_sample_index, 0);
        assert_eq!(wave.wave_sample_buffer, 0x0A);
        assert!(!wave.wave_form_just_read.get());
    }
}
