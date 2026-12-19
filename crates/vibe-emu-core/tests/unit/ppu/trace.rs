use super::*;
use crate::diagnostics::{Level, LogSink, try_set_log_sink};
use crate::mmu::Mmu;

#[test]
fn ppu_traces_filter_lines_and_frames_without_mutating_the_machine() {
    // A separate process owns both the environment and the global diagnostic
    // sink, so other tests can run concurrently with their original settings.
    const CHILD: &str = "VIBEEMU_PPU_TRACE_TEST";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ppu::trace_tests::ppu_traces_filter_lines_and_frames_without_mutating_the_machine",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("VIBEEMU_TRACE_FRAME_MIN", "2")
            .env("VIBEEMU_TRACE_FRAME_MAX", "4")
            .env("VIBEEMU_TRACE_LCDC", "1")
            .env("VIBEEMU_TRACE_OAMBUG", "1")
            .env("VIBEEMU_TRACE_SCX_WRITES_ALL", "1")
            .env("VIBEEMU_TRACE_SCX_WRITES_LINES", "4-2, 8, 150, invalid")
            .env("VIBEEMU_TRACE_SCX_WRITES_FRAME_MIN", "3")
            .env("VIBEEMU_TRACE_SCX_WRITES_FRAME_MAX", "6")
            .env("VIBEEMU_TRACE_OBJ_DEBUG", "1")
            .env("VIBEEMU_TRACE_OBJ_DEBUG_LINES", "8")
            .env_remove("VIBEEMU_TRACE_OBJ_DEBUG_FRAME_MIN")
            .env_remove("VIBEEMU_TRACE_OBJ_DEBUG_FRAME_MAX")
            .env("VIBEEMU_TRACE_LCD_REG_WRITES_ALL", "false")
            .output()
            .unwrap();
        let logs = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{logs}");
        assert_eq!(logs.matches("SCXWR").count(), 8, "{logs}");
        for frame in [3, 4] {
            for line in [2, 3, 4, 8] {
                assert!(
                    logs.contains(&format!("SCXWR frame={frame} ly={line} ")),
                    "{logs}"
                );
            }
        }
        assert!(!logs.contains("LCDWR"));
        for record in [
            "VRAM write addr=8000 val=6A allow=true",
            "VRAM read addr=8001 val=15 allow=true",
            "LCDC write",
            "access=Write row=2",
            "OAM DMA started",
            "OBJDBG_LINE frame=3 ly=8",
            "OBJDBG_EVT t=6 x=0 val=83",
            "OBJDBG_SPR oam=2",
            "lo=6A hi=15",
        ] {
            assert!(logs.contains(record), "Missing {record} in {logs}");
        }
        return;
    }
    struct Print;
    impl LogSink for Print {
        fn log(&self, _: Level, target: &'static str, message: std::fmt::Arguments<'_>) {
            eprintln!("{target} {message}");
        }
    }
    assert!(try_set_log_sink(Box::new(Print)).is_ok());
    let mut mmu = Mmu::new(Model::default());
    mmu.write_byte(0x8000, 0x6a);
    mmu.write_byte(0x8001, 0x15);
    assert_eq!(mmu.read_byte(0x8001), 0x15);
    mmu.write_byte(0xff40, 0x93);
    let p = &mut mmu.ppu;
    p.mode = MODE_OAM;
    p.mode_clock = 4;
    p.oam_bug_access(0xfe00, OamBugAccess::Write);
    for frame in 1..=5 {
        p.frame_counter = frame;
        for line in [0, 1, 2, 3, 4, 5, 8, 153] {
            p.ly = line;
            p.write_reg(0xff43, p.scx.wrapping_add(1));
        }
    }
    p.mode = MODE_TRANSFER;
    p.ly = 8;
    p.frame_counter = 3;
    p.begin_mode3_line();
    p.write_reg(0xff40, 0x83); // Switch tile data during this sprite line.
    p.sprite_count = 1;
    p.line_sprites[0] = Sprite {
        oam_index: 2,
        y: 8,
        ..Sprite::default()
    };
    p.render_scanline();

    mmu.last_cpu_pc = Some(0x4567);
    mmu.write_byte(0xff46, 0xc0);
    mmu.dma_step(24);
    assert_eq!(mmu.last_cpu_pc, Some(0x4567));
}
