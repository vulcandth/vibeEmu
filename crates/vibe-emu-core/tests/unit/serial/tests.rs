use super::{LinkPort, Serial, serial_dot_cycles_per_bit};
use crate::hardware::Model;

struct FixedInLinkPort {
    ret: u8,
    calls: usize,
    last_out: Option<u8>,
}

impl FixedInLinkPort {
    fn new(ret: u8) -> Self {
        Self {
            ret,
            calls: 0,
            last_out: None,
        }
    }
}

impl LinkPort for FixedInLinkPort {
    fn transfer(&mut self, byte: u8) -> u8 {
        self.calls += 1;
        self.last_out = Some(byte);
        self.ret
    }
}

struct DelayedTryPort {
    incoming: u8,
    polls_before_ready: usize,
    polls: usize,
}

impl DelayedTryPort {
    fn new(incoming: u8, polls_before_ready: usize) -> Self {
        Self {
            incoming,
            polls_before_ready,
            polls: 0,
        }
    }
}

impl LinkPort for DelayedTryPort {
    fn transfer(&mut self, _byte: u8) -> u8 {
        panic!("DelayedTryPort::transfer should not be used in this test");
    }

    fn try_transfer(&mut self, _byte: u8) -> Option<u8> {
        self.polls += 1;
        if self.polls > self.polls_before_ready {
            Some(self.incoming)
        } else {
            None
        }
    }
}

struct ExternalTryPort {
    incoming: u8,
}

impl ExternalTryPort {
    fn new(incoming: u8) -> Self {
        Self { incoming }
    }
}

impl LinkPort for ExternalTryPort {
    fn transfer(&mut self, _byte: u8) -> u8 {
        panic!("ExternalTryPort::transfer should not be used in this test");
    }

    fn try_transfer(&mut self, _byte: u8) -> Option<u8> {
        panic!("ExternalTryPort::try_transfer should not be used in this test");
    }

    fn try_external_transfer(&mut self, _byte: u8) -> Option<u8> {
        Some(self.incoming)
    }
}

#[test]
fn clearing_start_during_an_active_transfer_cancels_it() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    // Attempt to clear SC mid-transfer. The transfer should be cancelled
    // and must not complete later.
    serial.write(0xFF02, 0x00);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);

    let mut if_reg = 0u8;
    serial.step(0, 4096, false, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);
}

#[test]
fn internal_clock_transfer_completes_and_requests_irq() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    // Two falling edges of CPU DIV bit 7 shift one bit.
    // 8 bits = 8 falling edges = 8 * 512 DIV increments.
    serial.step(0, 4096, false, &mut if_reg);

    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn moving_a_device_does_not_move_model_or_pending_transfer() {
    let mut old = Serial::new(Model::from_cgb_flag(true));
    old.connect(Box::new(FixedInLinkPort::new(0x34)));
    old.write(0xff01, 0x12);
    old.write(0xff02, 0x83);
    let mut next = Serial::new(Model::Sgb);
    next.connect(old.take_port());
    assert_eq!(next.read(0xff02) & 0x80, 0);
    next.write(0xff01, 0x56);
    next.write(0xff02, 0x83);
    let mut irq = 0;
    next.step(0, 128, false, &mut irq);
    assert_eq!(irq, 0, "SGB must not acquire the CGB fast serial clock");
    next.step(128, 4096, false, &mut irq);
    assert_eq!(next.read(0xff01), 0x34);
    assert_ne!(irq & 8, 0);
}

#[test]
fn reply_before_first_shift_keeps_the_original_divider_phase() {
    for (model, control, double, half_period) in [
        (Model::default(), 0x81, false, 256u16),
        (Model::from_cgb_flag(true), 0x81, false, 256),
        (Model::from_cgb_flag(true), 0x81, true, 256),
        (Model::from_cgb_flag(true), 0x83, false, 8),
        (Model::from_cgb_flag(true), 0x83, true, 8),
    ] {
        for phase in 0..2 * half_period {
            let mut serial = Serial::new(model);
            serial.connect(Box::new(DelayedTryPort::new(0x3c, 1)));
            serial.write(0xff01, 0xa5);
            serial.write(0xff02, control);
            let mut irq = 0;

            // The host cannot reply during the last M-cycle of the SC write.
            // That cycle can contain a clock rise, but never the first shift.
            serial.step_cpu_steps(phase, 4, double, &mut irq);
            let end = 16 * half_period - phase % half_period;
            serial.step_cpu_steps(phase + 4, u32::from(end - 5), double, &mut irq);
            assert_eq!(irq, 0);
            assert_eq!(
                serial.read(0xff01),
                0x9e,
                "seven bits shifted at phase {phase}"
            );
            serial.step_cpu_steps(phase + end - 1, 1, double, &mut irq);
            assert_eq!(irq, 8);
            assert_eq!(serial.read(0xff02) & 0x80, 0);
            assert_eq!(serial.read(0xff01), 0x3c);
        }
    }
}

#[test]
fn div_reset_can_raise_the_serial_clock_while_a_reply_is_pending() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(DelayedTryPort::new(0x80, 1)));
    serial.write(0xff01, 0x12);
    serial.write(0xff02, 0x81);
    let mut irq = 0;
    serial.on_div_reset(0x80, false, &mut irq);
    assert_eq!(serial.read(0xff01), 0x12);
    serial.step_cpu_steps(0, 256, false, &mut irq);
    assert_eq!(serial.read(0xff01), 0x25);
    assert_eq!(irq, 0);
}

#[test]
fn a_late_reply_shifts_once_on_the_next_falling_edge() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(DelayedTryPort::new(0x80, 2)));
    serial.write(0xff01, 0x12);
    serial.write(0xff02, 0x81);
    let mut irq = 0;
    serial.step(0, 512, false, &mut irq);
    serial.step(512, 1024, false, &mut irq);
    assert_eq!(serial.read(0xff01), 0x12);
    serial.step(1024, 1279, false, &mut irq);
    assert_eq!(serial.read(0xff01), 0x12);
    serial.step(1279, 1280, false, &mut irq);
    assert_eq!(serial.read(0xff01), 0x25);
    assert_eq!(irq, 0);
}

#[test]
fn internal_clock_waits_for_partner_byte_before_clocking() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(DelayedTryPort::new(0x34, 1)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    serial.step(0, 4096, false, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x12);

    serial.step(4096, 8192, false, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn internal_clock_shifts_bits_into_sb() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x80)));

    serial.write(0xFF01, 0x00);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    serial.step(0, 512, false, &mut if_reg);
    assert_eq!(serial.read(0xFF01), 0x01);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.step(512, 4096, false, &mut if_reg);
    assert_eq!(serial.read(0xFF01), 0x80);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
}

#[test]
fn external_pulses_wait_for_a_reply_and_do_not_replay_after_completion() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(DelayedTryPort::new(0xa6, 1)));
    let mut flags = 0x10;
    serial.external_clock_pulse(8, &mut flags);
    serial.write(0xff01, 0x42);
    serial.write(0xff02, 0x80);
    serial.write(0xff03, 0);
    assert_eq!(serial.read(0xff03), 0xff);
    serial.external_clock_pulse(8, &mut flags);
    assert_eq!(serial.pending_external_clock_outgoing(), Some(0x42));
    assert_eq!(serial.read(0xff01), 0x42);
    assert_eq!(flags, 0x10);
    assert!(format!("{serial:?}").contains("transfer_active: true"));

    serial.external_clock_pulse(4, &mut flags);
    assert_eq!(serial.read(0xff01), 0x2a);
    assert_eq!(flags, 0x10);
    serial.external_clock_pulse(6, &mut flags);
    assert_eq!(serial.read(0xff01), 0xa6);
    assert_eq!(flags, 0x18);
    assert!(format!("{serial:?}").contains("transfer_active: false"));
    flags = 0;
    serial.external_clock_pulse(1, &mut flags);
    assert_eq!(flags, 0);
}

#[test]
fn a_finished_shift_register_keeps_its_last_byte() {
    let mut transfer = super::TransferState::new(0, false, false);
    let mut sb = 0;
    assert!(transfer.poll_incoming(|_| Some(0x81)));
    for bit in 1..=8 {
        assert_eq!(transfer.shift(&mut sb), bit == 8);
    }
    assert!(transfer.shift(&mut sb));
    assert_eq!(sb, 0x81);
}

#[test]
fn external_clock_stalls_without_pulses() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80);

    let mut if_reg = 0u8;
    serial.step(0, 60000, false, &mut if_reg);

    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);
}

#[test]
fn external_clock_completes_with_pulses() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80);

    let mut if_reg = 0u8;
    serial.external_clock_pulse(7, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.external_clock_pulse(1, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn external_clock_latches_and_shifts_partner_byte() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(ExternalTryPort::new(0xA5)));

    serial.write(0xFF01, 0x00);
    serial.write(0xFF02, 0x80);

    let mut if_reg = 0u8;
    serial.external_clock_pulse(1, &mut if_reg);
    assert_eq!(serial.read(0xFF01), 0x01);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.external_clock_pulse(7, &mut if_reg);
    assert_eq!(serial.read(0xFF01), 0xA5);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
}

#[test]
fn internal_clock_irq_only_on_final_bit_dmg() {
    let mut serial = Serial::new(Model::default());
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    // 7 bits worth of falling edges: 7 * 512 DIV increments.
    serial.step(0, 3584, false, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    // Final bit.
    serial.step(3584, 4096, false, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn internal_clock_rate_cgb_normal_speed() {
    let mut serial = Serial::new(Model::from_cgb_flag(true));
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    // CGB internal, normal clock.
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    // Eight bits at 512 dots per bit.
    serial.step(0, 4095, false, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.step(4095, 4096, false, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn internal_clock_rate_cgb_double_speed() {
    let mut serial = Serial::new(Model::from_cgb_flag(true));
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    // CGB internal, normal clock (fast bit clear) in double-speed mode.
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    // Double speed halves the dot count to 256 per bit.
    serial.step(0, 2047, true, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.step(2047, 2048, true, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn internal_clock_rate_cgb_fast_clock() {
    let mut serial = Serial::new(Model::from_cgb_flag(true));
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    // CGB internal + fast clock (SC bit1).
    serial.write(0xFF02, 0x80 | 0x01 | 0x02);

    let mut if_reg = 0u8;
    // Two falling edges of CPU DIV bit 2 shift one bit every 16 dots.
    serial.step(0, 127, false, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.step(127, 128, false, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn internal_clock_rate_cgb_fast_clock_double_speed() {
    let mut serial = Serial::new(Model::from_cgb_flag(true));
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    // CGB internal + fast clock (SC bit1) in double-speed mode.
    serial.write(0xFF02, 0x80 | 0x01 | 0x02);

    let mut if_reg = 0u8;
    // Fast clock in double-speed uses 8 dot cycles per bit.
    serial.step(0, 63, true, &mut if_reg);
    assert_ne!(serial.read(0xFF02) & 0x80, 0);
    assert_eq!(if_reg & 0x08, 0);

    serial.step(63, 64, true, &mut if_reg);
    assert_eq!(serial.read(0xFF02) & 0x80, 0);
    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0x34);
}

#[test]
fn serial_dot_cycles_match_speed_table() {
    assert_eq!(serial_dot_cycles_per_bit(false, false), 512);
    assert_eq!(serial_dot_cycles_per_bit(false, true), 256);
    assert_eq!(serial_dot_cycles_per_bit(true, false), 16);
    assert_eq!(serial_dot_cycles_per_bit(true, true), 8);
}

#[test]
fn open_bus_no_partner_internal_clock_receives_ff() {
    let mut serial = Serial::new(Model::default());
    // No connect(): uses NullLinkPort which shifts in 1s.
    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    serial.step(0, 4096, false, &mut if_reg);

    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0xFF);
}

#[test]
fn open_bus_no_partner_external_clock_receives_ff() {
    let mut serial = Serial::new(Model::default());
    // No connect(): uses NullLinkPort which shifts in 1s.
    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80);

    let mut if_reg = 0u8;
    serial.external_clock_pulse(8, &mut if_reg);

    assert_ne!(if_reg & 0x08, 0);
    assert_eq!(serial.read(0xFF01), 0xFF);
}

#[test]
fn sc_write_with_bit7_restarts_transfer_using_current_sb() {
    let mut serial = Serial::new(Model::default());
    let (tx, rx) = std::sync::mpsc::channel();
    serial.observer = Some(Box::new(move |event| tx.send(event).unwrap()));
    serial.connect(Box::new(FixedInLinkPort::new(0x34)));

    serial.write(0xFF01, 0x12);
    serial.write(0xFF02, 0x80 | 0x01);

    let mut if_reg = 0u8;
    // Advance one bit.
    serial.step(0, 512, false, &mut if_reg);
    assert_eq!(if_reg & 0x08, 0);

    // Update SB and restart.
    serial.write(0xFF01, 0x55);
    serial.write(0xFF02, 0x80 | 0x01);

    // Complete transfer.
    serial.step(512, 512 + 4096, false, &mut if_reg);
    assert_ne!(if_reg & 0x08, 0);
    // Output buffer records the outgoing byte that was actually used.
    assert_eq!(
        rx.try_iter().last(),
        Some(super::SerialEvent::Transmitted(0x55))
    );
}
