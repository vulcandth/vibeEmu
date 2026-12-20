//! Attribute executed CPU boundaries to instructions, routines and paths.
//! This shadow stack never changes SP or reads the emulated return stack.
use super::*;

const PATH_LIMIT: usize = 32_768;

/// A full table can still accumulate hits for keys already present.
fn bucket<'a, K: std::hash::Hash + Eq>(
    rows: &'a mut HashMap<K, Stats>,
    key: K,
    limited: &mut bool,
) -> Option<&'a mut Stats> {
    use std::collections::hash_map::Entry;
    let full = rows.len() >= ROW_LIMIT;
    match rows.entry(key) {
        Entry::Occupied(hit) => Some(hit.into_mut()),
        Entry::Vacant(slot) if !full => Some(slot.insert(Stats::default())),
        Entry::Vacant(_) => {
            *limited = true;
            None
        }
    }
}

#[derive(Default, Clone)]
pub struct Options {
    pub nest_interrupts: bool,
    pub intervals: Vec<Interval>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
    pub start: Location,
    pub end: Location,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Samples {
    pub count: u64,
    pub total: u64,
    pub min: u64,
    pub max: u64,
}

impl Samples {
    pub fn mean(self) -> f64 {
        self.total as f64 / self.count.max(1) as f64
    }
    fn push(&mut self, value: u64) {
        if self.count == 0 || value < self.min {
            self.min = value;
        }
        self.max = self.max.max(value);
        self.count += 1;
        self.total += value;
    }
}

pub struct Measurement {
    pub interval: Interval,
    pub dots: Samples,
    pub instructions: Samples,
    start: Option<(u64, u64)>,
}

impl Measurement {
    pub(super) fn new(interval: Interval) -> Self {
        Self {
            interval,
            dots: Samples::default(),
            instructions: Samples::default(),
            start: None,
        }
    }

    /// Start inclusive and end exclusive. A loop back to the same address
    /// closes one sample and begins the next. Ignore reentry until an end.
    fn visit(&mut self, pc: Location, dots: u64, instructions: u64) {
        let matches = |point: Location| {
            point.addr == pc.addr && (point.bank == BankMatch::Any || point.bank == pc.bank)
        };
        if matches(self.interval.end)
            && let Some((d, n)) = self.start.take()
        {
            self.dots.push(dots - d);
            self.instructions.push(instructions - n);
        }
        if self.start.is_none() && matches(self.interval.start) {
            self.start = Some((dots, instructions));
        }
    }
}

pub struct Node {
    pub entry: Location,
    pub parent: Option<usize>,
    pub stats: Stats,
}

struct Invocation {
    slot: Option<crate::debug_run::ReturnSlot>,
    entry: Location,
    caller: Option<Location>,
    root: bool,
    node: Option<usize>,
    own: u64,
    children: u64,
}

#[derive(Default)]
pub(super) struct Profiler {
    stack: Vec<Invocation>,
    paths: HashMap<(Option<usize>, Location), usize>,
}

impl Profiler {
    pub(super) fn enter(
        &mut self,
        report: &mut Report,
        entry: Location,
        caller: Option<Location>,
        interrupt: bool,
    ) {
        if self.stack.len() >= STACK_LIMIT {
            // Unbounded recursion or a non-standard calling convention.
            // Preserve the time already measured and start a fresh root.
            self.finish(report);
            report.limited = true;
        }
        let root = self.stack.is_empty() || (interrupt && !report.nest_interrupts);
        self.stack.push(Invocation {
            slot: None,
            entry,
            caller: if root { None } else { caller },
            root,
            node: None,
            own: 0,
            children: 0,
        });
    }

    fn start_node(&mut self, report: &mut Report) {
        let depth = self.stack.len() - 1;
        let current = &self.stack[depth];
        let parent = if current.root {
            None
        } else {
            let Some(id) = self.stack[depth - 1].node else {
                return;
            };
            Some(id)
        };
        let entry = current.entry;
        let id = if let Some(&id) = self.paths.get(&(parent, entry)) {
            id
        } else if report.paths.len() < PATH_LIMIT {
            let id = report.paths.len();
            report.paths.push(Node {
                entry,
                parent,
                stats: Stats::default(),
            });
            self.paths.insert((parent, entry), id);
            id
        } else {
            report.limited = true;
            return;
        };
        self.stack[depth].node = Some(id);
    }

    pub(super) fn check_return(
        &mut self,
        report: &mut Report,
        gb: &GameBoy,
        sp: u16,
        effect: StackEffect,
    ) {
        // Observe each frame's first SP at its first instruction. Entry
        // can be preceded by IRQ service before the target executes.
        if let Some(call) = self.stack.last_mut()
            && call
                .slot
                .get_or_insert_with(|| crate::debug_run::ReturnSlot::new(sp))
                .returned(gb, sp, effect)
        {
            self.leave(report);
        }
    }

    fn leave(&mut self, report: &mut Report) {
        let Some(call) = self.stack.pop() else { return };
        let duration = call.own + call.children;
        // A dispatch on the last boundary (or a breakpoint on the target)
        // is not a second invocation of a routine that never executed.
        if duration == 0 {
            return;
        }
        if !call.root
            && let Some(parent) = self.stack.last_mut()
        {
            parent.children += duration;
        }
        if let Some(node) = call.node {
            report.paths[node].stats.observe(call.own, duration);
        }
        if let Some(stats) = bucket(&mut report.routines, call.entry, &mut report.limited) {
            stats.observe(call.own, duration);
        }
        // Caller rows use the actual CALL or RST site. Two sites in one
        // routine share a tree node but keep their independent costs here.
        if let Some(parent) = call.caller
            && let Some(stats) = bucket(
                &mut report.callers,
                (parent, call.entry),
                &mut report.limited,
            )
        {
            stats.observe(call.own, duration);
        }
    }

    pub(super) fn finish(&mut self, report: &mut Report) {
        while !self.stack.is_empty() {
            self.leave(report);
        }
    }

    pub(super) fn instruction(
        &mut self,
        report: &mut Report,
        pc: Location,
        bytes: [u8; 3],
        dots: u64,
    ) {
        for sample in &mut report.measurements {
            sample.visit(pc, report.dots, report.instructions);
        }
        if self.stack.is_empty() {
            // A capture can start in the middle of a routine, or see a
            // return to a caller already on the stack at capture time.
            self.enter(report, pc, None, false);
        }
        if self.stack.last().unwrap().own == 0 {
            self.start_node(report);
        }
        let current = self.stack.last_mut().unwrap();
        current.own += dots;
        report.instructions += 1;
        report.dots += dots;
        for row in [
            bucket(&mut report.code, pc, &mut report.limited),
            bucket(
                &mut report.routine_code,
                (current.entry, pc),
                &mut report.limited,
            ),
        ]
        .into_iter()
        .flatten()
        {
            row.bytes = bytes;
            row.observe(dots, dots);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(addr: u16) -> Location {
        Location {
            bank: BankMatch::Rom(2),
            addr,
        }
    }

    #[test]
    fn intervals_match_banks_and_include_idle_time_without_restarting() {
        let start = at(0x4000);
        let end = at(0x5000);
        let mut sample = Measurement::new(Interval { start, end });
        sample.visit(
            Location {
                bank: BankMatch::Rom(3),
                ..start
            },
            0,
            0,
        );
        sample.visit(end, 12, 1);
        assert_eq!(sample.dots.count, 0);
        sample.visit(start, 20, 3);
        sample.visit(start, 28, 4);
        sample.visit(end, 820, 7);
        sample.visit(start, 840, 8);
        sample.visit(end, 876, 10);
        assert_eq!(
            (sample.dots.count, sample.dots.min, sample.dots.max),
            (2, 36, 800)
        );
        assert_eq!(sample.dots.mean(), 418.0);
        assert_eq!(sample.instructions.mean(), 3.0);
    }

    #[test]
    fn same_address_and_wildcard_measure_consecutive_visits() {
        let point = Location {
            bank: BankMatch::Any,
            addr: 0x4000,
        };
        let mut sample = Measurement::new(Interval {
            start: point,
            end: point,
        });
        for i in 0..4 {
            sample.visit(at(0x4000), i * 456, i * 24);
        }
        assert_eq!(sample.dots.count, 3);
        assert_eq!(sample.dots.mean(), 456.0);
        assert_eq!(sample.instructions.total, 72);
    }

    #[test]
    fn a_shared_return_has_separate_costs_in_each_routine() {
        let mut p = Profiler::default();
        let mut r = Report::default();
        let ret = at(0x4123);
        for entry in [at(0x4000), at(0x4100), at(0x4100)] {
            p.instruction(&mut r, entry, [0; 3], 4);
            p.instruction(&mut r, ret, [0xc9, 0, 0], 16);
            p.leave(&mut r);
        }
        assert_eq!(r.code[&ret].own, 48);
        assert_eq!(r.routine_code[&(at(0x4000), ret)].own, 16);
        assert_eq!(r.routine_code[&(at(0x4100), ret)].own, 32);
        for (&entry, stats) in &r.routines {
            let own: u64 = r
                .routine_code
                .iter()
                .filter(|((owner, _), _)| *owner == entry)
                .map(|(_, s)| s.own)
                .sum();
            assert_eq!(own, stats.own);
        }
    }

    #[test]
    fn interrupt_totals_only_count_towards_ancestors_when_nested() {
        for nest_interrupts in [true, false] {
            let mut p = Profiler::default();
            let mut r = Report {
                nest_interrupts,
                ..Default::default()
            };
            p.instruction(&mut r, at(0x4020), [0; 3], 4);
            p.enter(&mut r, at(0x40), Some(at(0x4020)), true);
            p.instruction(&mut r, at(0x40), [0; 3], 8);
            p.enter(&mut r, at(0x4100), Some(at(0x40)), false);
            p.instruction(&mut r, at(0x4100), [0; 3], 16);
            p.leave(&mut r);
            p.leave(&mut r);
            p.instruction(&mut r, at(0x4021), [0; 3], 12);
            p.finish(&mut r);
            assert_eq!(r.paths.len(), 3);
            assert_eq!(r.paths[1].parent, nest_interrupts.then_some(0));
            assert_eq!(r.paths[2].parent, Some(1));
            assert_eq!(r.paths[0].stats.own, 16);
            assert_eq!(
                r.paths[0].stats.total,
                if nest_interrupts { 40 } else { 16 }
            );
            assert_eq!(r.paths[1].stats.total, 24);
            assert_eq!(
                r.paths
                    .iter()
                    .filter(|n| n.parent.is_none())
                    .map(|n| n.stats.total)
                    .sum::<u64>(),
                r.dots
            );
        }
    }
}
