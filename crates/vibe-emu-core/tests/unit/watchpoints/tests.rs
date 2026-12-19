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
fn jump_has_no_byte_to_match_even_when_it_targets_the_right_address() {
    let mut filtered = wp(1, 0x100..=0x103);
    filtered.on_jump = true;
    filtered.value_match = Some(0x00);
    let mut any = filtered.clone();
    any.id = 2;
    any.value_match = None;
    let mut engine = WatchpointEngine::default();
    engine.set_watchpoints(vec![filtered, any]);
    engine.jump(0x200, 0x103);
    let hit = engine.take_hit().unwrap();
    assert_eq!(hit.id, 2);
    assert_eq!(hit.value, None);
    assert_eq!(hit.pc, Some(0x200));
}

#[test]
fn suspended_disables_hits() {
    let mut engine = WatchpointEngine::default();
    let mut w = wp(1, 0xC000..=0xC000);
    w.on_read = true;
    engine.set_watchpoints(vec![w.clone()]);
    engine.note_read(Some(0x0100), 0xC000, 0x12);
    engine.set_suspended(true);
    assert!(engine.suspended());
    assert_eq!(engine.take_hit(), None);
    assert_eq!(engine.watchpoints(), &[w]);
    engine.note_read(Some(0x0100), 0xC000, 0x12);
    assert_eq!(engine.take_hit(), None);

    engine.set_suspended(false);
    assert!(!engine.suspended());
    engine.note_read(Some(0x0100), 0xC000, 0x12);
    assert!(engine.take_hit().is_some());
}
