use super::{Case, Check, SECOND};

pub(super) fn register(cases: &mut Vec<Case>, cgb: bool) {
    let model = if cgb { "cgb" } else { "dmg" };
    for (rom, seconds) in [
        ("cpu_instrs/cpu_instrs.gb", 65),
        ("mem_timing/mem_timing.gb", 10),
        ("mem_timing-2/mem_timing.gb", 10),
        ("mem_timing-2/rom_singles/01-read_timing.gb", 10),
        ("mem_timing-2/rom_singles/02-write_timing.gb", 10),
        ("mem_timing-2/rom_singles/03-modify_timing.gb", 10),
    ] {
        let check = if rom.contains("rom_singles") {
            Check::Blargg { seconds }
        } else {
            let directory = rom.split('/').next().unwrap();
            let stem = if directory == "mem_timing-2" {
                "mem_timing"
            } else {
                directory
            };
            Check::Screenshot {
                png: format!("blargg/{directory}/{stem}-dmg-cgb.png"),
                dots: seconds * SECOND,
            }
        };
        cases.push(Case {
            rom: format!("blargg/{rom}"),
            cgb,
            check,
        });
    }
    cases.push(Case {
        rom: format!("blargg/{model}_sound/{model}_sound.gb"),
        cgb,
        check: Check::Screenshot {
            png: format!("blargg/{model}_sound/{model}_sound-{model}.png"),
            dots: 50 * SECOND,
        },
    });
    if !cgb {
        for rom in ["oam_bug.gb", "rom_singles/7-timing_effect.gb"] {
            cases.push(Case {
                rom: format!("blargg/oam_bug/{rom}"),
                cgb: false,
                check: if rom == "oam_bug.gb" {
                    Check::Screenshot {
                        png: "blargg/oam_bug/oam_bug-dmg.png".into(),
                        dots: 30 * SECOND,
                    }
                } else {
                    Check::Blargg { seconds: 60 }
                },
            });
        }
    }
}
