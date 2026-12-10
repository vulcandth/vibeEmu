use super::*;

fn wp(id: u32, range: RangeInclusive<u16>) -> Watchpoint {
    Watchpoint {
        id,
        enabled: true,
        range,
        on_read: false,
        on_write: false,
        on_execute: false,
        on_jump: false,
        value_match: None,
        message: None,
    }
}

#[test]
fn read_watchpoint_hits_and_records_details() {
    let mut engine = WatchpointEngine::default();
    let mut w = wp(1, 0xC000..=0xC000);
    w.on_read = true;
    engine.set_watchpoints(vec![w]);

    engine.note_read(Some(0x0100), 0xC000, 0x12);
    assert_eq!(
        engine.take_hit(),
        Some(WatchpointHit {
            id: 1,
            trigger: WatchpointTrigger::Read,
            addr: 0xC000,
            value: Some(0x12),
            pc: Some(0x0100),
        })
    );
}

#[test]
fn value_match_filters_hits() {
    let mut engine = WatchpointEngine::default();
    let mut w = wp(1, 0xC000..=0xC000);
    w.on_write = true;
    w.value_match = Some(0xAA);
    engine.set_watchpoints(vec![w]);

    engine.note_write(Some(0x0100), 0xC000, 0x12);
    assert_eq!(engine.take_hit(), None);

    engine.note_write(Some(0x0100), 0xC000, 0xAA);
    assert!(engine.take_hit().is_some());
}

#[test]
fn suspended_disables_hits() {
    let mut engine = WatchpointEngine::default();
    let mut w = wp(1, 0xC000..=0xC000);
    w.on_read = true;
    engine.set_watchpoints(vec![w]);

    engine.set_suspended(true);
    engine.note_read(Some(0x0100), 0xC000, 0x12);
    assert_eq!(engine.take_hit(), None);

    engine.set_suspended(false);
    engine.note_read(Some(0x0100), 0xC000, 0x12);
    assert!(engine.take_hit().is_some());
}

#[test]
fn filtered_jump_cannot_match_without_a_bus_value_and_suspension_discards_hit() {
    let mut engine = WatchpointEngine::default();
    let mut watch = wp(1, 0x1000..=0x1000);
    watch.on_jump = true;
    watch.value_match = Some(0x42);
    engine.set_watchpoints(vec![watch.clone()]);
    assert_eq!(engine.watchpoints(), &[watch.clone()]);
    engine.jump(0x100, 0x1000);
    assert_eq!(engine.take_hit(), None);

    watch.value_match = None;
    engine.set_watchpoints(vec![watch]);
    engine.jump(0x100, 0x1000);
    engine.set_suspended(true);
    assert!(engine.suspended());
    assert_eq!(engine.take_hit(), None);
    engine.set_suspended(false);
    assert!(!engine.suspended());
    engine.jump(0x100, 0x1000);
    assert_eq!(engine.take_hit().unwrap().trigger, WatchpointTrigger::Jump);
}
