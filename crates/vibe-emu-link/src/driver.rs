//! Instruction-boundary serial clock adapter used by non-desktop frontends and
//! the headless interoperability harness. It never blocks the emulation thread.
use crate::*;
use vibe_emu_core::gameboy::GameBoy;

#[derive(Default)]
pub struct ClockPacer {
    timestamp: u32,
    bits: u8,
    accum: u32,
    period: u32,
}
impl ClockPacer {
    fn next_edge_dots(&self, pending: &ExternalClockPending) -> u32 {
        if self.bits == 0 {
            pending.dot_cycles_per_bit().max(1)
        } else {
            self.period.saturating_sub(self.accum).max(1)
        }
    }

    /// Advance the external cable clock by actual PPU dots, including CGB
    /// double-speed conversion already performed by the core's dot divider.
    pub fn advance(
        &mut self,
        gb: &mut GameBoy,
        dots: u32,
        transfer_dots: u32,
        pending: &ExternalClockPending,
        ready: &SlaveReadyState,
        timestamp: &AtomicU32,
    ) {
        self.timestamp = self.timestamp.wrapping_add(dots / 2);
        timestamp.store(self.timestamp & 0x7fff_ffff, Ordering::Release);
        if pending.is_pending() && gb.mmu.serial.has_external_clock_transfer_pending() {
            if self.bits == 0 {
                self.bits = 8;
                self.accum = 0;
                self.period = pending.dot_cycles_per_bit().max(1);
            }
            self.accum = self.accum.saturating_add(transfer_dots);
            while self.bits != 0 && self.accum >= self.period {
                self.accum -= self.period;
                gb.mmu.serial.external_clock_pulse(1, &mut gb.mmu.if_reg);
                self.bits -= 1;
                if !gb.mmu.serial.has_external_clock_transfer_pending() {
                    break;
                }
            }
            if self.bits == 0 || !gb.mmu.serial.has_external_clock_transfer_pending() {
                self.bits = 0;
                self.accum = 0;
                // Withdraw the old byte before releasing the worker's busy
                // flag. Otherwise a fast next SYNC1 can reuse the preceding
                // byte before the CPU has serviced the IRQ and rearmed SC.
                ready.set_not_ready();
                pending.clear();
            }
        } else {
            self.bits = 0;
            self.accum = 0;
        }
        if let Some(byte) = gb.mmu.serial.pending_external_clock_outgoing() {
            ready.set_ready(byte);
        } else {
            ready.set_not_ready();
        }
    }
}

/// Owns a BGB worker and its connection lifecycle. Drop joins the worker before
/// the platform is allowed to tear down SOC/network services.
pub struct Driver {
    command: mpsc::Sender<LinkCommand>,
    events: cb::Receiver<LinkEvent>,
    state: Arc<Mutex<LinkState>>,
    pending: Arc<ExternalClockPending>,
    ready: Arc<SlaveReadyState>,
    timestamp: Arc<AtomicU32>,
    worker: Option<thread::JoinHandle<()>>,
    pacer: ClockPacer,
    attached: bool,
    paused: AtomicBool,
    pub status: String,
}
impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}
impl Driver {
    pub fn new() -> Self {
        let (command, rx) = mpsc::channel();
        let (tx, events) = cb::unbounded();
        let state = Arc::new(Mutex::new(LinkState::default()));
        let pending = Arc::new(ExternalClockPending::default());
        let ready = Arc::new(SlaveReadyState::default());
        let timestamp = Arc::new(AtomicU32::new(0));
        let (s, p, r, t) = (
            state.clone(),
            pending.clone(),
            ready.clone(),
            timestamp.clone(),
        );
        let worker = thread::spawn(move || network_thread_main(rx, tx, s, p, r, t));
        Self {
            command,
            events,
            state,
            pending,
            ready,
            timestamp,
            worker: Some(worker),
            pacer: ClockPacer::default(),
            attached: false,
            paused: AtomicBool::new(false),
            status: "Disconnected".into(),
        }
    }
    pub fn command(&self, command: LinkCommand) {
        match command {
            LinkCommand::NotifyPause => self.paused.store(true, Ordering::Relaxed),
            LinkCommand::NotifyResume => self.paused.store(false, Ordering::Relaxed),
            _ => {}
        }
        let _ = self.command.send(command);
    }
    pub fn connected(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.connected)
    }
    pub fn remote_paused(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.remote_paused)
    }
    /// Process connection changes even when the game is paused in a menu.
    pub fn poll(&mut self, gb: &mut GameBoy) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                LinkEvent::Listening { port } => self.status = format!("Listening on {port}"),
                LinkEvent::Connected => {
                    self.status = "Connected".into();
                    self.command(if self.paused.load(Ordering::Relaxed) {
                        LinkCommand::NotifyPause
                    } else {
                        LinkCommand::NotifyResume
                    });
                }
                LinkEvent::RemoteResumed => self.status = "Connected".into(),
                LinkEvent::RemotePaused => self.status = "Peer paused".into(),
                LinkEvent::Disconnected => self.status = "Disconnected".into(),
                LinkEvent::Error(e) => self.status = e,
                LinkEvent::SlaveTransferReady => {}
            }
        }
        let connected = self.connected();
        if connected && !self.attached {
            gb.mmu
                .serial
                .connect(Box::new(NetworkLinkPort::batched(self.state.clone())));
        } else if !connected && self.attached {
            drop(gb.mmu.serial.take_port());
        }
        self.attached = connected;
    }
    /// Batch cable waits, retaining instruction polling during clocked transfers.
    /// Returns false when transport data is unavailable. The caller must yield
    /// to its event loop without advancing guest time, then retry the same budget.
    /// Otherwise guest software can time out while its serial byte is still in
    /// flight over TCP, even though no emulated cable clocks have elapsed.
    pub fn run_for_dots(&mut self, gb: &mut GameBoy, budget: u16) -> bool {
        if !gb.mmu.serial.prepare_internal_transfer(gb.cpu.double_speed) {
            return false;
        }
        // An externally clocked machine must not run past the active peer's
        // published virtual time. Incoming SYNC1 bytes are likewise held until
        // this machine reaches their timestamp, so frame-paced game code sees
        // the same spacing even when several packets arrive together.
        let mut synchronized = false;
        let budget = if gb.mmu.serial.has_external_clock_transfer_pending() {
            let limit = self.state.lock().ok().and_then(|s| {
                s.connected
                    .then(|| s.slave_clock_budget(self.pacer.timestamp))
                    .flatten()
            });
            synchronized = limit.is_some();
            match limit {
                Some(0) => return false,
                Some(dots) => budget.min(dots.min(u32::from(u16::MAX)) as u16),
                None => budget,
            }
        } else {
            budget
        };
        let active = gb.mmu.serial.transfer_active();
        let external = gb.mmu.serial.has_external_clock_transfer_pending();
        let clocked = external && self.pending.is_pending();
        let external_wait = external && !clocked;
        let before = gb.cpu.cycles;
        let last = if external {
            // Between known cable edges the guest can batch just as it can
            // before a timer IRQ. Stop at the next bit deadline (and SB/SC
            // writes), then apply the pulse at that instruction boundary.
            // Network waits use the peer horizon and deferred-byte deadline;
            // before synchronization keep receipt observation short.
            let cap = if clocked {
                self.pacer
                    .next_edge_dots(&self.pending)
                    .min(u32::from(u16::MAX)) as u16
            } else if synchronized {
                4096
            } else {
                256
            };
            gb.cpu
                .run_for_dots_external_wait(&mut gb.mmu, budget.min(cap))
        } else {
            gb.cpu.run_for_dots_observed(&mut gb.mmu, budget)
        };
        let dots = (gb.cpu.cycles - before) as u32;
        self.pacer.advance(
            gb,
            dots,
            if external_wait {
                0
            } else if active {
                dots
            } else {
                u32::from(last)
            },
            &self.pending,
            &self.ready,
            &self.timestamp,
        );
        true
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        self.command(LinkCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Reply;
    impl LinkPort for Reply {
        fn transfer(&mut self, _: u8) -> u8 {
            0x34
        }
    }
    #[test]
    fn external_bit_deadlines_match_instruction_stepping() {
        for halted in [false, true] {
            for double in [false, true] {
                for period in [8, 16, 256, 512] {
                    let make = || {
                        let mut rom = vec![0; 32768];
                        rom[0x143] = 0x80;
                        // Read the shifting SB register between serial edges.
                        rom[0x100..0x105].copy_from_slice(&[0xf0, 1, 0xc3, 0, 1]);
                        let mut gb =
                            GameBoy::new(vibe_emu_core::hardware::Model::from_cgb_flag(true));
                        gb.load_cart(vibe_emu_core::cartridge::Cartridge::from_bytes(rom));
                        gb.cpu.double_speed = double;
                        gb.mmu.key1 = if double { 0x80 } else { 0 };
                        gb.cpu.halted = halted;
                        gb.mmu.ie_reg = 8;
                        gb.mmu.if_reg &= !8;
                        gb.mmu.serial.write(0xff01, 0x55);
                        gb.mmu.serial.write(0xff02, 0x80);
                        gb
                    };
                    let (mut actual, mut scalar) = (make(), make());
                    let (audio_a, audio_b) = (
                        actual.mmu.apu.enable_output(48000),
                        scalar.mmu.apu.enable_output(48000),
                    );
                    scalar.mmu.serial.connect(Box::new(Reply));
                    let mut driver = Driver::new();
                    driver.state.lock().unwrap().connected = true;
                    driver.poll(&mut actual);
                    driver.state.lock().unwrap().queue_slave_incoming(0x34);
                    driver.pending.mark_pending(period);
                    let (pending, ready, timestamp) = (
                        ExternalClockPending::default(),
                        SlaveReadyState::default(),
                        AtomicU32::new(0),
                    );
                    pending.mark_pending(period);
                    let mut pacer = ClockPacer::default();
                    while actual.mmu.serial.transfer_active() {
                        assert!(driver.run_for_dots(&mut actual, 4096));
                        while scalar.cpu.cycles < actual.cpu.cycles {
                            let before = scalar.cpu.cycles;
                            scalar.cpu.step(&mut scalar.mmu);
                            let dots = (scalar.cpu.cycles - before) as u32;
                            pacer.advance(&mut scalar, dots, dots, &pending, &ready, &timestamp);
                        }
                        assert_eq!(actual.cpu.cycles, scalar.cpu.cycles);
                        assert!(
                            actual.capture_boot_handoff_snapshot()
                                == scalar.capture_boot_handoff_snapshot(),
                            "halted={halted}, double={double}, period={period}"
                        );
                        assert_eq!(
                            (
                                actual.mmu.serial.read(0xff01),
                                actual.mmu.serial.read(0xff02)
                            ),
                            (
                                scalar.mmu.serial.read(0xff01),
                                scalar.mmu.serial.read(0xff02)
                            )
                        );
                        loop {
                            let sample = audio_a.pop_stereo();
                            assert_eq!(sample, audio_b.pop_stereo());
                            if sample.is_none() {
                                break;
                            }
                        }
                    }
                    assert_eq!(actual.mmu.serial.read(0xff01), 0x34);
                    assert_eq!(actual.mmu.if_reg & 8, 8);
                }
            }
        }
    }

    #[test]
    fn transport_wait_freezes_guest_time_and_resumes_exactly() {
        struct Delayed(Arc<AtomicBool>);
        impl LinkPort for Delayed {
            fn transfer(&mut self, _: u8) -> u8 {
                0x34
            }
            fn try_transfer_with_clock(&mut self, _: u8, _: SerialTransferClock) -> Option<u8> {
                self.0.load(Ordering::Acquire).then_some(0x34)
            }
        }
        for fast in [false, true] {
            for double in [false, true] {
                let make = || {
                    let mut rom = vec![0; 32768];
                    rom[0x143] = 0x80;
                    rom[0x100..0x103].copy_from_slice(&[0xc3, 0, 1]);
                    let mut gb = GameBoy::new(vibe_emu_core::hardware::Model::from_cgb_flag(true));
                    gb.load_cart(vibe_emu_core::cartridge::Cartridge::from_bytes(rom));
                    gb.cpu.double_speed = double;
                    gb.mmu.key1 = if double { 0x80 } else { 0 };
                    gb.mmu.serial.write(0xff01, 0x55);
                    gb.mmu.serial.write(0xff02, if fast { 0x83 } else { 0x81 });
                    gb
                };
                let (mut actual, mut reference) = (make(), make());
                let (audio_a, audio_b) = (
                    actual.mmu.apu.enable_output(48000),
                    reference.mmu.apu.enable_output(48000),
                );
                let available = Arc::new(AtomicBool::new(false));
                reference
                    .mmu
                    .serial
                    .connect(Box::new(Delayed(available.clone())));
                let mut driver = Driver::new();
                driver.state.lock().unwrap().connected = true;
                driver.poll(&mut actual);
                assert!(!driver.run_for_dots(&mut actual, 256));
                assert_eq!(actual.cpu.cycles, reference.cpu.cycles);
                let frozen_cycles = actual.cpu.cycles;
                assert!(
                    actual.capture_boot_handoff_snapshot()
                        == reference.capture_boot_handoff_snapshot()
                );
                for _ in 0..1000 {
                    assert!(!driver.run_for_dots(&mut actual, 256));
                }
                assert_eq!(actual.cpu.cycles, frozen_cycles);
                assert!(
                    actual.capture_boot_handoff_snapshot()
                        == reference.capture_boot_handoff_snapshot()
                );
                assert_eq!(actual.cpu.cycles, reference.cpu.cycles);
                {
                    let mut state = driver.state.lock().unwrap();
                    state.master_outgoing = None;
                    state.master_response = Some(0x34);
                    state.master_waiting = false;
                }
                available.store(true, Ordering::Release);
                while actual.mmu.serial.transfer_active() {
                    assert!(driver.run_for_dots(&mut actual, 256));
                    while reference.cpu.cycles < actual.cpu.cycles {
                        reference.cpu.step(&mut reference.mmu);
                    }
                    assert!(
                        actual.capture_boot_handoff_snapshot()
                            == reference.capture_boot_handoff_snapshot()
                    );
                    assert_eq!(
                        actual.mmu.serial.read(0xff01),
                        reference.mmu.serial.read(0xff01)
                    );
                    assert_eq!(
                        actual.mmu.serial.read(0xff02),
                        reference.mmu.serial.read(0xff02)
                    );
                    loop {
                        let sample = audio_a.pop_stereo();
                        assert_eq!(sample, audio_b.pop_stereo());
                        if sample.is_none() {
                            break;
                        }
                    }
                }
                assert_eq!(actual.mmu.serial.read(0xff01), 0x34);
            }
        }
    }
    #[test]
    fn idle_dots_do_not_retroactively_clock_a_new_slave_transfer() {
        for period in [8, 16, 256, 512] {
            let mut gb = GameBoy::new(vibe_emu_core::hardware::Model::from_cgb_flag(true));
            gb.mmu.serial.connect(Box::new(Reply));
            gb.mmu.serial.write(0xff01, 0x55);
            gb.mmu.serial.write(0xff02, 0x80);
            gb.mmu.if_reg &= !8;
            let pending = ExternalClockPending::default();
            pending.mark_pending(period);
            let ready = SlaveReadyState::default();
            let timestamp = AtomicU32::new(0);
            let mut pacer = ClockPacer::default();
            pacer.advance(&mut gb, 60000, 0, &pending, &ready, &timestamp);
            assert_eq!(gb.mmu.serial.read(0xff01), 0x55);
            for bit in 0..8 {
                let before = gb.mmu.serial.read(0xff01);
                pacer.advance(
                    &mut gb,
                    period - 1,
                    period - 1,
                    &pending,
                    &ready,
                    &timestamp,
                );
                assert_eq!(gb.mmu.serial.read(0xff01), before);
                assert_eq!(gb.mmu.if_reg & 8, 0);
                pacer.advance(&mut gb, 1, 1, &pending, &ready, &timestamp);
                assert_eq!(gb.mmu.serial.transfer_active(), bit != 7);
            }
            assert_eq!(gb.mmu.serial.read(0xff01), 0x34);
            assert_ne!(gb.mmu.if_reg & 8, 0);
            assert_eq!(ready.get_ready_byte(), None);
            assert!(!pending.is_pending());
        }
    }
}
