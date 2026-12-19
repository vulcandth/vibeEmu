use super::*;

#[test]
fn register_decode_stops_on_either_side_of_div_through_tac() {
    let mut timer = Timer::default();
    let mut flags = 0x80;
    timer.write(0xff07, 5, &mut flags);
    timer.step(8, &mut flags);
    let before = timer.clone();
    for address in [0xff03, 0xff08] {
        assert_eq!(timer.read(address), 0xff);
        timer.write(address, 0, &mut flags);
        assert_eq!(timer, before);
        assert_eq!(flags, 0x80);
    }
    timer.step(8, &mut flags);
    assert_eq!(timer.read(0xff05), 1);
}

// Independent dot model: do not call the optimized step, signal, or
// increment helpers, including when checking overflow/reload collisions.
fn step_reference(timer: &mut Timer, cycles: u16, if_reg: &mut u8) {
    for _ in 0..cycles {
        timer.reloading = false;
        if let Some(value) = timer.pending_reload {
            if timer.reload_delay == 0 {
                timer.tima = value;
                *if_reg |= 4;
                timer.pending_reload = None;
                timer.reloading = true;
            } else {
                timer.reload_delay -= 1;
            }
        }
        let old_tma = timer.tma_latch.take();
        timer.div = timer.div.wrapping_add(1);
        let bit = [0x200, 0x08, 0x20, 0x80][usize::from(timer.tac & 3)];
        let signal = timer.tac & 4 != 0 && timer.div & bit != 0;
        if timer.last_signal && !signal {
            let (value, overflow) = timer.tima.overflowing_add(1);
            timer.tima = value;
            if overflow {
                timer.pending_reload = Some(old_tma.unwrap_or(timer.tma));
                timer.reload_delay = 3;
            }
        }
        timer.last_signal = signal;
    }
}

#[test]
fn batched_edges_and_idle_deadlines_match_single_cycles() {
    for tac in 0..8 {
        for div in [0, 7, 8, 15, 16, 31, 63, 127, 255, 511, 1023, 0xfffb, 0xffff] {
            for tima in [0, 113, 254, 255] {
                for cycles in [0, 1, 3, 4, 15, 16, 17, 63, 256, 4096, 65535] {
                    let make = || {
                        let mut timer = Timer::new();
                        timer.div = div;
                        timer.write(0xff07, tac, &mut 0);
                        timer.tima = tima;
                        timer.tma = 0xf7;
                        timer
                    };
                    let mut actual = make();
                    let mut expected = make();
                    let idle = actual.idle_cycles();
                    let mut actual_if = 0xe0;
                    let mut expected_if = actual_if;
                    actual.step(cycles, &mut actual_if);
                    step_reference(&mut expected, cycles, &mut expected_if);
                    assert_eq!(actual, expected);
                    assert_eq!(actual_if, expected_if);
                    if cycles <= idle {
                        assert_eq!(actual_if, 0xe0);
                        assert!(actual.pending_reload.is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn event_steps_preserve_writes_around_overflow_and_reload() {
    for tac in 4..8 {
        let period = [1024, 16, 64, 256][usize::from(tac & 3)];
        for tma in [0, 1, 127, 254, 255] {
            for delay in 0..=5 {
                for addr in 0xff04..=0xff07 {
                    for value in [0, 5, 255] {
                        let mut actual = Timer::new();
                        actual.div = period - 1;
                        actual.write(0xff07, tac, &mut 0);
                        actual.tima = 255;
                        actual.tma = tma;
                        let mut expected = actual.clone();
                        let mut actual_if = 0xe0;
                        let mut expected_if = actual_if;
                        actual.step(1 + delay, &mut actual_if);
                        step_reference(&mut expected, 1 + delay, &mut expected_if);
                        actual.write(addr, value, &mut actual_if);
                        expected.write(addr, value, &mut expected_if);
                        // Check the exact reload dot before taking a long
                        // interval through repeated overflows and DIV wrap.
                        for cycles in [0, 1, 2, 3, 4, 5, 257, u16::MAX] {
                            actual.step(cycles, &mut actual_if);
                            step_reference(&mut expected, cycles, &mut expected_if);
                            assert_eq!(
                                actual, expected,
                                "tac={tac} tma={tma} delay={delay} addr={addr:04x} value={value} cycles={cycles}"
                            );
                            assert_eq!(actual_if, expected_if);
                            actual_if = 0xe0;
                            expected_if = 0xe0;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn event_steps_preserve_direct_field_edge_latch_behavior() {
    // Direct field edits have historical short-step semantics: a step
    // before the first divider edge refreshes the latch without TIMA work.
    for tac in 4..8 {
        let period = [1024, 16, 64, 256][usize::from(tac & 3)];
        for last_signal in [false, true] {
            let mut timer = Timer::new();
            timer.tac = tac;
            timer.last_signal = last_signal;
            timer.tima = 10;
            let mut actual = timer.clone();
            actual.step(period - 1, &mut 0);
            assert_eq!(actual.tima, 10);
            assert_eq!(actual.div, period - 1);
            assert!(actual.last_signal);

            // A step reaching an edge retains the original dot behavior,
            // including an initially stale high latch at divider zero.
            for cycles in [period, period + 1, u16::MAX] {
                let mut actual = timer.clone();
                let mut expected = timer.clone();
                let mut actual_if = 0;
                let mut expected_if = 0;
                actual.step(cycles, &mut actual_if);
                step_reference(&mut expected, cycles, &mut expected_if);
                assert_eq!(actual, expected);
                assert_eq!(actual_if, expected_if);
            }
        }
    }
    let mut timer = Timer::new();
    timer.last_signal = true;
    timer.tima = 10;
    timer.step(u16::MAX, &mut 0);
    assert_eq!(
        timer.tima, 10,
        "disabled fast path does not clock a stale latch"
    );
    assert!(!timer.last_signal);
}

#[test]
fn pending_writes_and_reloads_disable_idle_prediction() {
    let mut timer = Timer::new();
    let mut if_reg = 0;
    timer.write(0xff06, 0x42, &mut if_reg);
    assert_eq!(timer.idle_cycles(), 0);
    timer.step(1, &mut if_reg);
    timer.div = 15;
    timer.write(0xff07, 5, &mut if_reg);
    timer.tima = 255;
    timer.step(1, &mut if_reg);
    for _ in 0..4 {
        assert_eq!(timer.idle_cycles(), 0);
        timer.step(1, &mut if_reg);
    }
    assert_eq!(if_reg, 4);
    assert_eq!(timer.tima, 0x42);
    assert!(timer.idle_cycles() > 0);
    // A caller may change the public divider without updating the edge latch.
    timer.div = 8;
    assert_eq!(timer.idle_cycles(), 0);
}
