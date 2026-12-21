//! Opt-in analysis on the emulation thread, using only the core's public
//! debugger. The normal runner installs no observer and does no profiling.
pub mod profiler;
use super::{
    BankMatch, BreakpointSpec as Location, DebuggerPauseReason, FrameSource, GameBoy,
    debug_run::StackEffect, execution::Execution,
};
use profiler::{Measurement, Node, Options, Profiler};
use std::{
    collections::{HashMap, VecDeque},
    ops::RangeInclusive,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
};
use vibe_emu_core::{
    debug::{CpuEvent, LineTiming, TraceEvent, WriteOrigin},
    gameboy::{RunStop, StepResult},
    watchpoints::WatchpointTrigger,
};

const HISTORY: usize = 8;
const EVENTS_PER_FRAME: usize = 16_384;
const ROW_LIMIT: usize = 131_072;
const STACK_LIMIT: usize = 256;

pub struct Plan {
    /// Zero means stop on request.
    pub frames: usize,
    pub pause_after: bool,
    pub options: Options,
    pub watch: Option<RangeInclusive<u16>>,
    pub progress: Arc<AtomicUsize>,
    pub reply: mpsc::Sender<Report>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read(u8),
    Write(u8),
    Dma {
        src: u16,
        value: u8,
    },
    Halt(bool),
    Break {
        id: u32,
        trigger: WatchpointTrigger,
        value: Option<u8>,
    },
    Interrupt {
        return_pc: u16,
        entry_dots: u16,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub dot: u64,
    pub beam: Option<(u8, u16)>,
    pub source: Option<Location>,
    pub address: u16,
    pub access: Access,
    pub previous: Option<u8>,
}

#[derive(Clone, Default)]
pub struct Trace {
    pub number: u64,
    pub reached_end: bool,
    pub start: u64,
    pub end: u64,
    pub pixels: Vec<u32>,
    pub lines: Vec<LineTiming>,
    pub events: Vec<Event>,
    pub dropped: usize,
}

impl Trace {
    pub fn partial(&self) -> bool {
        !self.reached_end || self.lines.len() < 144
    }

    fn push(&mut self, event: Event) {
        if self.events.len() < EVENTS_PER_FRAME {
            self.events.push(event);
        } else {
            // Keep the final stop reachable even if ROM fetches filled the trace.
            if matches!(event.access, Access::Break { .. }) {
                self.events[EVENTS_PER_FRAME - 1] = event;
            }
            self.dropped += 1;
        }
    }

    /// A stop is an instruction boundary. Its timestamp can be later than
    /// the bus access that caused it and the LCD may have been switched off.
    fn mark_stop(&mut self, gb: &GameBoy, before: Location, reason: DebuggerPauseReason) {
        if let DebuggerPauseReason::Watchpoint {
            id,
            trigger,
            addr,
            value,
            pc,
        } = reason
        {
            self.push(Event {
                dot: gb.elapsed_dots(),
                beam: gb.inspect().lcd_position(),
                source: pc.map(|addr| {
                    if before.addr == addr {
                        before
                    } else {
                        location(gb, addr)
                    }
                }),
                address: addr,
                access: Access::Break { id, trigger, value },
                previous: None,
            });
        }
    }
}

/// Instruction hits or routine entries. Routine totals include callees but
/// exclude idle intervals, as do the instruction totals.
#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub hits: u64,
    pub own: u64,
    pub total: u64,
    pub min: u64,
    pub peak: u64,
    pub bytes: [u8; 3],
}

impl Stats {
    fn observe(&mut self, own: u64, duration: u64) {
        if self.hits == 0 || duration < self.min {
            self.min = duration;
        }
        self.peak = self.peak.max(duration);
        self.hits += 1;
        self.own += own;
        self.total += duration;
    }

    pub fn merge(&mut self, other: Self) {
        if other.hits == 0 {
            return;
        }
        if self.hits == 0 || other.min < self.min {
            self.min = other.min;
        }
        self.peak = self.peak.max(other.peak);
        self.hits += other.hits;
        self.own += other.own;
        self.total += other.total;
    }

    pub fn mean(self) -> f64 {
        self.total as f64 / self.hits.max(1) as f64
    }
}

#[derive(Default)]
pub struct Report {
    pub frames: usize,
    pub dots: u64,
    pub idle: u64,
    /// A boundary can include both an instruction and an interrupt.
    /// Account for entry separately, even when the CPU woke from HALT.
    pub irq_entry: u64,
    pub instructions: u64,
    pub code: HashMap<Location, Stats>,
    /// An instruction can belong to multiple entries (shared tails or
    /// trampolines). Attribute each execution to its actual active routine.
    pub routine_code: HashMap<(Location, Location), Stats>,
    pub routines: HashMap<Location, Stats>,
    pub callers: HashMap<(Location, Location), Stats>,
    pub traces: VecDeque<Trace>,
    pub limited: bool,
    pub paths: Vec<Node>,
    pub measurements: Vec<Measurement>,
    pub nest_interrupts: bool,
}

/// Keep at most two new frames while the UI is busy. The emulation
/// thread must never wait for a view to consume old data.
#[derive(Clone, Default)]
pub struct Live(Arc<Mutex<VecDeque<Trace>>>);

impl Live {
    pub fn drain(&self, report: &mut Report) -> bool {
        let queue = std::mem::take(&mut *self.0.lock().unwrap());
        if queue.is_empty() {
            return false;
        }
        for next in queue {
            Self::retain(&mut report.traces, next);
        }
        true
    }

    fn publish(&self, frame: Trace) {
        if let Ok(mut queue) = self.0.try_lock() {
            Self::retain(&mut queue, frame);
        }
    }

    /// Both queues see pieces of a frame when the user steps or continues
    /// from a breakpoint. Only join observations with contiguous timestamps.
    fn retain(queue: &mut VecDeque<Trace>, next: Trace) {
        if let Some(last) = queue.back_mut() {
            if last.number == next.number && last.end == next.start && !last.reached_end {
                last.end = next.end;
                last.reached_end = next.reached_end;
                last.pixels = next.pixels;
                for line in next.lines {
                    if last.lines.last().is_none_or(|l| l.line != line.line) {
                        last.lines.push(line);
                    }
                }
                for event in next.events {
                    last.push(event);
                }
                last.dropped += next.dropped;
                return;
            }
            // Reattaching after a hidden tab or a recording can leave
            // a gap. Never label an unrelated frame as the previous one.
            if next.number != last.number.wrapping_add(1) || next.start != last.end {
                queue.clear();
            }
        }
        if queue.len() == 2 {
            queue.pop_front();
        }
        queue.push_back(next);
    }

    /// Synchronous instruction steps use the same event decoder as the
    /// worker. A HALT wait can cross a presentation boundary before waking.
    pub fn step(&self, gb: &mut GameBoy) -> StepResult {
        let mut recorder = Recorder::live(self.clone());
        recorder.begin_frame(gb);
        let result = super::debug_run::step_instruction(gb, |gb| {
            let cpu = gb.inspect().cpu();
            let pc = location(gb, cpu.pc);
            recorder.note_line(gb);
            let step = gb.step();
            recorder.collect(gb, pc, cpu.halted);
            if let Some(hit) = &step.hit {
                recorder.trace.mark_stop(gb, pc, hit.into());
            }
            if step.frames > 0 {
                recorder.end_frame(gb, true);
                recorder.begin_frame(gb);
            }
            step
        });
        recorder.end_frame(gb, false);
        result
    }
}

#[derive(Default)]
struct Decoded {
    opcode: Option<u8>,
    branch: Option<u16>,
    interrupt: Option<u16>,
    irq_entry: u64,
}

enum Destination {
    Recording(Plan),
    Viewer(Live),
}

pub struct Recorder {
    destination: Destination,
    report: Report,
    profile: Profiler,
    trace: Trace,
    waiting_at: Option<u64>,
    buffer: Arc<Observations>,
}

/// The public callback is Send + 'static, but runs synchronously on the
/// worker that drains it. Most live instructions have no visible events.
/// Avoid taking the lock at every boundary just to find an empty vector.
#[derive(Default)]
struct Observations {
    events: Mutex<Vec<TraceEvent>>,
    ready: AtomicBool,
    flow: AtomicBool,
}

impl Observations {
    fn push(&self, event: TraceEvent) {
        let mut events = self.events.lock().unwrap();
        events.push(event);
        self.ready.store(true, Ordering::Relaxed);
    }

    fn drain(&self, collect: impl FnMut(TraceEvent)) {
        if self.ready.load(Ordering::Relaxed) {
            let mut events = self.events.lock().unwrap();
            self.ready.store(false, Ordering::Relaxed);
            events.drain(..).for_each(collect);
        }
    }
}

fn location(gb: &GameBoy, addr: u16) -> Location {
    Location {
        addr,
        bank: gb.inspect().rom_mapping(addr).unwrap_or(BankMatch::Any),
    }
}

impl Recorder {
    pub fn new(plan: Plan) -> Self {
        let report = Report {
            nest_interrupts: plan.options.nest_interrupts,
            measurements: plan
                .options
                .intervals
                .iter()
                .copied()
                .map(Measurement::new)
                .collect(),
            ..Default::default()
        };
        Self {
            report,
            ..Self::with_destination(Destination::Recording(plan))
        }
    }

    pub fn live(feed: Live) -> Self {
        Self::with_destination(Destination::Viewer(feed))
    }

    pub fn disconnected(&self) -> bool {
        matches!(&self.destination, Destination::Viewer(feed) if Arc::strong_count(&feed.0) == 1)
    }

    fn with_destination(destination: Destination) -> Self {
        Self {
            destination,
            report: Report::default(),
            profile: Profiler::default(),
            trace: Trace::default(),
            waiting_at: None,
            buffer: Arc::default(),
        }
    }

    /// Keep a partial frame private while a room waits for a packet.
    /// Debugger steps made during a pause can invalidate the continuation.
    pub fn wait_for_link(&mut self, gb: &mut GameBoy) {
        gb.set_trace_observer(None);
        self.waiting_at = Some(gb.elapsed_dots());
    }

    pub fn begin_frame(&mut self, gb: &mut GameBoy) {
        let now = gb.elapsed_dots();
        if self.waiting_at.take() != Some(now) {
            self.trace = Trace {
                start: now,
                ..Trace::default()
            };
        }
        let buffer = self.buffer.clone();
        let watch = match &self.destination {
            Destination::Recording(plan) => plan.watch.clone(),
            Destination::Viewer(_) => None,
        };
        gb.set_trace_observer(Some(Box::new(move |event| {
            // Suppress the constant stream of ROM fetches unless watched.
            if let TraceEvent::Cpu {
                event: CpuEvent::Bus { address, .. },
                ..
            } = event
                && address < 0x8000
                && !watch.as_ref().is_some_and(|r| r.contains(&address))
            {
                return;
            }
            // The live chart needs strobes, HALT changes and interrupt
            // entry, including original bank and dot. Only a profile or
            // a Step out uses instruction and branch events.
            if matches!(
                event,
                TraceEvent::Cpu {
                    event: CpuEvent::Instruction { .. } | CpuEvent::Branch { .. },
                    ..
                }
            ) && !buffer.flow.load(Ordering::Relaxed)
            {
                return;
            }
            buffer.push(event);
        })));
    }

    fn note_line(&mut self, gb: &GameBoy) {
        let view = gb.inspect();
        let video = view.video();
        if video.mode == 0
            && self.trace.lines.last().is_none_or(|l| l.line != video.line)
            && let Some(line) = view.line_timing()
        {
            self.trace.lines.push(line);
        }
    }

    fn collect(&mut self, gb: &GameBoy, pc: Location, was_halted: bool) -> Decoded {
        let mut opcode = None;
        let mut branch = None;
        let mut interrupt = None;
        let mut irq_start = None;
        let mut irq_entry = 0;
        self.buffer.drain(|event| match event {
            TraceEvent::Cpu {
                event: CpuEvent::Instruction { opcode: op, .. },
                ..
            } => {
                opcode = Some(op);
            }
            TraceEvent::Cpu {
                event: CpuEvent::Branch { target, .. },
                ..
            } => branch = Some(target),
            TraceEvent::InterruptStart { dot, .. } => irq_start = Some(dot),
            TraceEvent::Cpu {
                lcd_position,
                event:
                    CpuEvent::Interrupt {
                        dot,
                        return_pc,
                        vector,
                    },
            } => {
                interrupt = Some(vector);
                irq_entry = dot - irq_start.expect("interrupt completed without entry");
                self.trace.push(Event {
                    dot,
                    beam: lcd_position,
                    source: Some(location(gb, vector)),
                    address: vector,
                    access: Access::Interrupt {
                        return_pc,
                        entry_dots: irq_entry as u16,
                    },
                    previous: None,
                });
            }
            TraceEvent::Cpu {
                lcd_position,
                event:
                    CpuEvent::Bus {
                        dot,
                        pc: source,
                        address,
                        value,
                        ..
                    },
            } => {
                self.trace.push(Event {
                    dot,
                    beam: lcd_position,
                    source: source.map(|_| pc),
                    address,
                    access: Access::Read(value),
                    previous: None,
                });
            }
            TraceEvent::Write(w) => {
                let (source, access) = match w.origin {
                    WriteOrigin::Cpu { pc: issued } => (issued.map(|_| pc), Access::Write(w.value)),
                    WriteOrigin::OamDma(src) | WriteOrigin::VideoDma(src) => (
                        None,
                        Access::Dma {
                            src,
                            value: w.value,
                        },
                    ),
                    _ => return,
                };
                self.trace.push(Event {
                    dot: w.dot,
                    beam: w.lcd_position,
                    source,
                    address: w.address,
                    access,
                    previous: Some(w.previous),
                });
            }
            _ => {}
        });
        let halted = gb.inspect().cpu().halted;
        if was_halted != halted {
            let dot = gb.elapsed_dots();
            self.trace.push(Event {
                dot,
                beam: gb.inspect().lcd_position(),
                source: Some(pc),
                address: pc.addr,
                access: Access::Halt(halted),
                previous: Some(u8::from(was_halted)),
            });
        }
        Decoded {
            opcode,
            branch,
            interrupt,
            irq_entry,
        }
    }

    /// A one-dot run is a single CPU boundary that still honors the core's
    /// pre-execution breakpoints, watchpoints, frame and serial service stops.
    pub fn slice(
        &mut self,
        gb: &mut GameBoy,
        execution: &mut Execution,
        budget: u64,
    ) -> Option<DebuggerPauseReason> {
        let start = gb.elapsed_dots();
        let recording = matches!(self.destination, Destination::Recording(_));
        self.buffer
            .flow
            .store(recording || execution.stepping_out(), Ordering::Relaxed);
        while gb.elapsed_dots() - start < budget {
            let view = gb.inspect();
            let cpu = view.cpu();
            let pc = location(gb, cpu.pc);
            self.note_line(gb);
            let mut bytes = if recording {
                [
                    0,
                    view.peek(cpu.pc.wrapping_add(1)),
                    view.peek(cpu.pc.wrapping_add(2)),
                ]
            } else {
                [0; 3]
            };
            let result = execution.observed_step(gb);
            let Decoded {
                opcode,
                branch,
                interrupt,
                irq_entry,
            } = self.collect(gb, pc, cpu.halted);
            let effect = StackEffect {
                opcode,
                branch: branch.is_some(),
                interrupt: interrupt.is_some(),
                ..Default::default()
            };
            let stop = execution.observed_stop(gb, &result, cpu.sp, effect);
            if let Some(reason) = &stop {
                self.trace.mark_stop(gb, pc, *reason);
            }
            if !recording {
                if result.stop != RunStop::Budget || stop.is_some() {
                    return stop;
                }
                continue;
            }
            let execution_dots = result.dots - irq_entry;
            if let Some(op) = opcode {
                bytes[0] = op;
                self.profile
                    .instruction(&mut self.report, pc, bytes, execution_dots);
                self.profile
                    .check_return(&mut self.report, gb, cpu.sp, effect);
                if let Some(target) = branch
                    && StackEffect::is_call(op)
                {
                    self.profile
                        .enter(&mut self.report, location(gb, target), Some(pc), false);
                }
            } else {
                self.report.dots += execution_dots;
                self.report.idle += execution_dots;
            }
            if let Some(vector) = interrupt {
                self.report.irq_entry += irq_entry;
                self.report.dots += irq_entry;
                // IRQ dispatch can follow an idle boundary with no instruction.
                // In that case there is a handler but no triggering call site.
                self.profile.enter(
                    &mut self.report,
                    location(gb, vector),
                    opcode.map(|_| pc),
                    true,
                );
            }
            if result.stop != RunStop::Budget || stop.is_some() {
                return stop;
            }
        }
        None
    }

    pub fn end_frame(&mut self, gb: &mut GameBoy, complete: bool) -> bool {
        gb.set_trace_observer(None);
        if gb.elapsed_dots() != self.trace.start {
            let frame = gb.frame(FrameSource::Lcd);
            self.trace.number = frame.number().wrapping_add(u64::from(!complete));
            self.trace.reached_end = complete;
            self.trace.end = gb.elapsed_dots();
            frame.copy_to(&mut self.trace.pixels);
            let trace = std::mem::take(&mut self.trace);
            match &self.destination {
                Destination::Recording(_) => {
                    if self.report.traces.len() == HISTORY {
                        self.report.traces.pop_front();
                    }
                    self.report.traces.push_back(trace);
                }
                Destination::Viewer(feed) => feed.publish(trace),
            }
        }
        let Destination::Recording(plan) = &self.destination else {
            return false;
        };
        if complete {
            self.report.frames += 1;
            plan.progress.store(self.report.frames, Ordering::Relaxed);
        }
        plan.frames != 0 && self.report.frames >= plan.frames
    }

    pub fn finish(mut self) -> bool {
        let Destination::Recording(plan) = self.destination else {
            return false;
        };
        self.profile.finish(&mut self.report);
        let _ = plan.reply.send(self.report);
        plan.pause_after
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::Cartridge;

    fn machine() -> GameBoy {
        let mut rom = vec![0; 0x8000];
        // CALL $0120, JR $0100. The callee reads LY, writes SCX and a WRAM
        // mirror, then returns. Two views can be verified from the same run.
        rom[0x100..0x105].copy_from_slice(&[0xcd, 0x20, 1, 0x18, 0xfb]);
        rom[0x120..0x128].copy_from_slice(&[0xf0, 0x44, 0xe0, 0x43, 0xea, 0, 0xc0, 0xc9]);
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(rom));
        gb
    }

    fn recorder(frames: usize) -> (Recorder, mpsc::Receiver<Report>) {
        let (reply, rx) = mpsc::channel();
        let plan = Plan {
            frames,
            pause_after: true,
            options: Options::default(),
            watch: Some(0xc000..=0xc000),
            progress: Default::default(),
            reply,
        };
        (Recorder::new(plan), rx)
    }

    #[test]
    fn a_room_wait_keeps_the_current_trace_and_frame_counter() {
        let (mut session, rx) = recorder(1);
        let mut gb = machine();
        let mut execution = Execution::default();
        let start = gb.elapsed_dots();
        session.begin_frame(&mut gb);
        assert!(session.slice(&mut gb, &mut execution, 4_096).is_none());
        assert!(!session.trace.events.is_empty());
        let count = session.trace.events.len();
        session.wait_for_link(&mut gb);
        assert!(rx.try_recv().is_err());
        session.begin_frame(&mut gb);
        assert_eq!(session.trace.start, start);
        assert_eq!(session.trace.events.len(), count);
        let frame = gb.frame(FrameSource::Display).number();
        while gb.frame(FrameSource::Display).number() == frame {
            assert!(session.slice(&mut gb, &mut execution, 4_096).is_none());
        }
        assert!(session.end_frame(&mut gb, true));
        assert!(session.finish());
        let report = rx.recv().unwrap();
        assert_eq!(report.frames, 1);
        assert_eq!(report.traces.len(), 1);
        assert_eq!(report.traces[0].start, start);
        assert_eq!(report.traces[0].end, gb.elapsed_dots());
    }

    #[test]
    fn irq_entry_belongs_to_neither_a_nop_nor_a_halt_wait() {
        for sleeping in [false, true] {
            let mut gb = machine();
            // EI, NOP, HALT. Trigger VBlank either on the NOP boundary
            // or after a few idle boundaries while waiting for an IRQ.
            for (address, value) in [
                (0x100, 0xfb),
                (0x101, 0),
                (0x102, 0x76),
                (0xffff, 1),
                (0xff0f, u8::from(!sleeping)),
            ] {
                gb.edit().write(address, value).unwrap();
            }
            let (mut rec, rx) = recorder(1);
            rec.begin_frame(&mut gb);
            let mut run = Execution::default();
            let start = gb.elapsed_dots();
            for boundary in 0..12 {
                if sleeping && boundary == 6 {
                    assert!(gb.inspect().cpu().halted);
                    gb.edit().write(0xff0f, 1).unwrap();
                }
                assert!(rec.slice(&mut gb, &mut run, 1).is_none());
                if gb.inspect().cpu().pc == 0x40 {
                    break;
                }
            }
            assert_eq!(gb.inspect().cpu().pc, 0x40);
            rec.end_frame(&mut gb, false);
            rec.finish();
            let report = rx.recv().unwrap();
            assert_eq!(report.dots, gb.elapsed_dots() - start);
            assert_eq!(report.irq_entry, 20);
            assert_eq!(report.idle > 0, sleeping);
            assert_eq!(report.code[&location(&gb, 0x101)].own, 4);
            let busy = report.code.values().map(|s| s.own).sum::<u64>();
            assert_eq!(busy + report.idle + report.irq_entry, report.dots);
            assert!(
                report.traces[0]
                    .events
                    .iter()
                    .any(|e| matches!(e.access, Access::Interrupt { entry_dots: 20, .. }))
            );
        }
    }

    #[test]
    fn capture_preserves_execution_and_attributes_bus_cycles_and_calls() {
        let mut gb = machine();
        let mut reference = machine();
        let (mut rec, rx) = recorder(1);
        rec.begin_frame(&mut gb);
        let start = gb.elapsed_dots();
        let mut run = Execution::default();
        for _ in 0..6 {
            assert!(rec.slice(&mut gb, &mut run, 1).is_none());
            reference.step();
        }
        assert!(!rec.end_frame(&mut gb, false));
        assert!(rec.finish());
        let report = rx.recv().unwrap();
        assert_eq!(report.dots, gb.elapsed_dots() - start);
        assert_eq!(report.instructions, 6);
        assert_eq!(
            report.dots,
            report.code.values().map(|r| r.own).sum::<u64>()
        );
        let callee = location(&gb, 0x120);
        let root = location(&gb, 0x100);
        assert_eq!(report.routines[&callee].hits, 1);
        assert_eq!(report.routines[&callee].own, 12 + 12 + 16 + 16);
        assert_eq!(report.routines[&root].total, report.dots);
        assert_eq!(
            report.callers[&(root, callee)].total,
            report.routines[&callee].own
        );
        let events: Vec<_> = report.traces[0]
            .events
            .iter()
            .filter(|event| !matches!(event.address, 0xff80..=0xfffe))
            .collect();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].address, 0xff44);
        assert_eq!(events[0].source, Some(callee));
        let Access::Read(ly) = events[0].access else {
            panic!()
        };
        assert_eq!(events[1].address, 0xff43);
        assert_eq!(events[1].source, Some(location(&gb, 0x122)));
        assert_eq!(events[1].access, Access::Write(ly));
        assert_eq!(events[2].address, 0xc000);
        assert_eq!(events[2].access, Access::Write(ly));
        assert!(events.windows(2).all(|pair| pair[0].dot < pair[1].dot));
        let t = std::time::UNIX_EPOCH;
        assert_eq!(
            gb.save_state_at(t).unwrap(),
            reference.save_state_at(t).unwrap()
        );
    }

    #[test]
    fn pop_hl_dispatch_and_data_do_not_confuse_profile_ownership() {
        let mut gb = machine();
        // CALL $0120; INC C. Use HL as a computed jump within the callee,
        // then invoke RST $10, which returns by popping its own return PC.
        for (base, bytes) in [
            (0x0103, &[0x0c][..]),
            (0x0120, &[0x21, 0x27, 0x01, 0xe5, 0xe1, 0xe9][..]),
            (0x0127, &[0xd7, 0x04, 0xc9][..]),
            (0x0010, &[0xe1, 0xe9][..]),
        ] {
            for (i, &byte) in bytes.iter().enumerate() {
                gb.edit().write(base + i as u16, byte).unwrap();
            }
        }
        let (mut rec, rx) = recorder(1);
        let mut run = Execution::default();
        rec.begin_frame(&mut gb);
        for _ in 0..11 {
            assert!(rec.slice(&mut gb, &mut run, 1).is_none());
        }
        assert_eq!(gb.inspect().cpu().pc, 0x0104);
        rec.end_frame(&mut gb, false);
        rec.finish();
        let report = rx.recv().unwrap();
        let at = |addr| location(&gb, addr);
        let code = &report.routine_code;
        assert_eq!(report.routines.len(), 3);
        assert_eq!(report.routines[&at(0x10)].own, 12 + 4);
        assert_eq!(code[&(at(0x120), at(0x127))].own, 16);
        assert_eq!(code[&(at(0x120), at(0x128))].own, 4);
        assert_eq!(code[&(at(0x100), at(0x103))].own, 4);
        assert_eq!(report.routines[&at(0x100)].total, report.dots);
    }

    #[test]
    fn two_calls_to_one_callee_have_separate_sites() {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x107].copy_from_slice(&[0x00, 0xcd, 0x20, 1, 0xcd, 0x20, 1]);
        rom[0x120] = 0xc9;
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(rom));
        let (mut rec, rx) = recorder(1);
        rec.begin_frame(&mut gb);
        let mut run = Execution::default();
        for _ in 0..5 {
            rec.slice(&mut gb, &mut run, 1);
        }
        rec.end_frame(&mut gb, false);
        rec.finish();
        let report = rx.recv().unwrap();
        let target = location(&gb, 0x120);
        assert_eq!(report.routines[&target].hits, 2);
        assert_eq!(report.callers.len(), 2);
        assert_eq!(report.paths.len(), 2);
        assert_eq!(report.paths[1].stats.hits, 2);
        assert_eq!(report.paths[1].stats.min, 16);
        for address in [0x101, 0x104] {
            let site = &report.callers[&(location(&gb, address), target)];
            assert_eq!((site.hits, site.total, site.peak), (1, 16, 16));
        }
    }

    #[test]
    fn stepping_and_continuing_collect_one_contiguous_live_frame() {
        let mut gb = machine();
        let feed = Live::default();
        let mut report = Report::default();
        let mut reference = machine();
        // Cover both joins: pieces queued together and pieces arriving
        // on different repaints. CALL pushes two bytes, then LDH reads LY.
        for _ in 0..2 {
            assert_eq!(feed.step(&mut gb), reference.step());
        }
        assert!(feed.drain(&mut report));
        assert_eq!(report.traces.len(), 1);
        let before = report.traces[0].events.len();
        assert!(before >= 3);
        assert_eq!(feed.step(&mut gb), reference.step()); // LDH [SCX],A
        assert!(feed.drain(&mut report));
        let trace = &report.traces[0];
        assert_eq!(trace.events.len(), before + 1);
        assert_eq!(trace.events.last().unwrap().address, 0xff43);
        assert_eq!(trace.events.last().unwrap().source.unwrap().addr, 0x122);
        let mut session = Recorder::live(feed.clone());
        session.begin_frame(&mut gb);
        session.slice(&mut gb, &mut Execution::default(), 70_224);
        session.end_frame(&mut gb, true);
        assert!(feed.drain(&mut report));
        assert_eq!(report.traces.len(), 1);
        let trace = &report.traces[0];
        assert_eq!((trace.start, trace.end), (0, gb.elapsed_dots()));
        assert_eq!(trace.events[before].address, 0xff43);
        assert_eq!(trace.lines.len(), 144);
        assert!(!trace.partial());
        // Hiding the panel leaves a real gap, even within one frame.
        feed.step(&mut gb);
        gb.step();
        let start = gb.elapsed_dots();
        feed.step(&mut gb);
        assert!(feed.drain(&mut report));
        assert_eq!(report.traces.len(), 1);
        assert_eq!(report.traces[0].start, start);
    }

    #[test]
    fn step_out_and_live_events_share_the_cpu_listener() {
        use crate::{DebuggerPauseReason, debug_run::DebugRun};
        let mut gb = machine();
        gb.step();
        let mut run = Execution::default();
        run.begin(DebugRun::step_out(gb.inspect().cpu().sp), false);
        let feed = Live::default();
        let mut rec = Recorder::live(feed.clone());
        rec.begin_frame(&mut gb);
        assert!(matches!(
            rec.slice(&mut gb, &mut run, 256),
            Some(DebuggerPauseReason::Step)
        ));
        assert_eq!(gb.inspect().cpu().pc, 0x103);
        rec.end_frame(&mut gb, false);
        let mut report = Report::default();
        assert!(feed.drain(&mut report));
        let trace = &report.traces[0];
        assert!(trace.partial());
        assert!(
            trace
                .events
                .iter()
                .any(|e| e.address == 0xff44 && matches!(e.access, Access::Read(_)))
        );
        assert!(
            trace
                .events
                .iter()
                .any(|e| e.address == 0xff43 && matches!(e.access, Access::Write(_)))
        );
        feed.publish(Trace {
            number: trace.number + 4,
            ..Default::default()
        });
        assert!(feed.drain(&mut report));
        assert_eq!(report.traces.len(), 1);
    }

    #[test]
    fn recorded_break_marks_the_stop_after_the_strobe_and_respects_ignore_breaks() {
        use crate::debug_run::DebugRun;
        use vibe_emu_core::watchpoints::Watchpoint;
        for ignore_breaks in [false, true] {
            let mut gb = machine();
            gb.set_watchpoints(vec![Watchpoint {
                id: 9,
                enabled: true,
                range: 0xff43..=0xff43,
                on_write: true,
                on_read: false,
                on_jump: false,
                on_execute: false,
                value_match: None,
                message: None,
            }]);
            let (mut rec, rx) = recorder(0);
            let mut run = Execution::default();
            run.begin(
                DebugRun {
                    ignore_breaks,
                    ..Default::default()
                },
                false,
            );
            rec.begin_frame(&mut gb);
            assert_eq!(rec.slice(&mut gb, &mut run, 60).is_some(), !ignore_breaks);
            rec.end_frame(&mut gb, false);
            rec.finish();
            let report = rx.recv().unwrap();
            let events = &report.traces[0].events;
            if ignore_breaks {
                assert!(
                    !events
                        .iter()
                        .any(|e| matches!(e.access, Access::Break { .. }))
                );
            } else {
                let stop = events.last().unwrap();
                let write = &events[events.len() - 2];
                assert!(matches!(write.access, Access::Write(_)));
                assert!(matches!(
                    stop.access,
                    Access::Break {
                        id: 9,
                        trigger: WatchpointTrigger::Write,
                        ..
                    }
                ));
                assert_eq!((write.address, stop.address), (0xff43, 0xff43));
                assert_eq!(stop.source, Some(location(&gb, 0x122)));
                assert_eq!(stop.dot, gb.elapsed_dots());
                assert_eq!(stop.dot - write.dot, 4);
            }
        }
    }

    #[test]
    fn recording_stops_before_breakpoint_and_releases_observer() {
        let mut gb = machine();
        let (mut rec, rx) = recorder(0);
        let mut run = Execution::default();
        run.update(vec![location(&gb, 0x120).into()]);
        rec.begin_frame(&mut gb);
        assert!(rec.slice(&mut gb, &mut run, 200).is_some());
        assert_eq!(gb.inspect().cpu().pc, 0x120);
        rec.end_frame(&mut gb, false);
        let weak = Arc::downgrade(&rec.buffer);
        rec.finish();
        assert!(weak.upgrade().is_none());
        let report = rx.recv().unwrap();
        assert_eq!(report.instructions, 1);
        assert_eq!(report.dots, 24);
        assert!(!report.routines.contains_key(&location(&gb, 0x120)));
        assert_eq!(report.paths.len(), 1);
    }

    #[test]
    fn last_eight_frames_are_bounded_and_only_profile_totals_accumulate() {
        let mut gb = machine();
        let (mut rec, rx) = recorder(HISTORY + 1);
        let mut run = Execution::default();
        let start = gb.elapsed_dots();
        for n in 0..=HISTORY {
            let frame = gb.frame(FrameSource::Display).number();
            rec.begin_frame(&mut gb);
            for _ in 0..40 {
                assert!(rec.slice(&mut gb, &mut run, 4096).is_none());
                if gb.frame(FrameSource::Display).number() != frame {
                    break;
                }
            }
            assert_ne!(gb.frame(FrameSource::Display).number(), frame);
            assert_eq!(rec.end_frame(&mut gb, true), n == HISTORY);
        }
        rec.finish();
        let report = rx.recv().unwrap();
        assert_eq!(report.dots, gb.elapsed_dots() - start);
        assert_eq!(report.frames, HISTORY + 1);
        assert_eq!(report.traces.len(), HISTORY);
        assert!(report.traces[0].start > start);
        for trace in report.traces {
            assert_eq!(trace.pixels.len(), 160 * 144);
            assert_eq!(trace.dropped, 0);
            for e in trace.events {
                let (line, x) = e.beam.expect("LCD enabled");
                assert!(line < 154 && x < 456);
                if let Access::Read(ly) = e.access
                    && e.address == 0xff44
                    && line != 153
                    && x > 8
                    && x < 448
                {
                    assert_eq!(ly, line);
                }
            }
        }
    }
}
