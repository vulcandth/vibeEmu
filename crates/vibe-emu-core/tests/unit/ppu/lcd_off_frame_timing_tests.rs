use super::*;

fn step_for_dots(ppu: &mut Ppu, dots: u32, if_reg: &mut u8) {
    let mut remaining = dots;
    while remaining > 0 {
        let step = remaining.min(u16::MAX as u32) as u16;
        let _ = ppu.step(step, if_reg);
        remaining -= step as u32;
    }
}

#[test]
fn lcd_off_keeps_frame_cadence() {
    let mut ppu = Ppu::new(Model::default());
    let mut if_reg = 0u8;

    assert!(!ppu.lcd_enabled());
    assert_eq!(ppu.frames(), 0);

    step_for_dots(&mut ppu, FRAME_DOT_CYCLES - 1, &mut if_reg);
    assert!(!ppu.frame_ready());
    assert_eq!(ppu.frames(), 0);
    assert_eq!(ppu.ly(), 0);
    assert_eq!(ppu.mode(), MODE_HBLANK);

    step_for_dots(&mut ppu, 1, &mut if_reg);
    assert!(ppu.frame_ready());
    assert_eq!(ppu.frames(), 1);

    ppu.clear_frame_flag();
    step_for_dots(&mut ppu, FRAME_DOT_CYCLES, &mut if_reg);
    assert!(ppu.frame_ready());
    assert_eq!(ppu.frames(), 2);
    assert_eq!(ppu.ly(), 0);
    assert_eq!(ppu.mode(), MODE_HBLANK);
}
