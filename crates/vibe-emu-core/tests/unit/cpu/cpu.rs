use crate::{
    cartridge::Cartridge,
    cpu::Cpu,
    hardware::{CgbRevision, Model},
    mmu::Mmu,
};

#[test]
fn halt_samples_interrupts_at_the_model_specific_clock_phase() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        for irq_after in 1..=4 {
            for ime in [false, true] {
                let mut cpu = Cpu::new(model);
                let mut mmu = Mmu::new_power_on(model);
                mmu.write_byte(0xff40, 0);
                mmu.write_byte(0xff40, 0x91);
                mmu.write_byte(0xff41, 8); // HBlank interrupt.
                // LCD startup: 80 dots before transfer, then 172 dots.
                mmu.ppu.step(252 - irq_after, &mut mmu.if_reg);
                mmu.if_reg = 0;
                mmu.ie_reg = 2;
                cpu.halted = true;
                cpu.ime = ime;
                let before = cpu.cycles;
                cpu.step(&mut mmu);
                let deferred = model.is_cgb() || irq_after > 2;
                assert_eq!(cpu.halted, deferred, "{model:?}, IRQ at {irq_after}");
                if deferred {
                    assert_eq!(cpu.cycles - before, 4);
                    assert_ne!(mmu.if_reg & 2, 0);
                    let before_wake = cpu.cycles;
                    cpu.step(&mut mmu);
                    assert!(!cpu.halted);
                    assert_eq!(cpu.cycles - before_wake, if ime { 24 } else { 4 });
                }
                if ime {
                    assert_eq!(cpu.pc, 0x48);
                }
            }
        }
    }
}

#[test]
fn dmg_halt_distinguishes_an_irq_during_fetch_from_its_first_idle_cycle() {
    for irq_after in [4, 6] {
        let mut cpu = Cpu::new(Model::default());
        let mut mmu = Mmu::new_power_on(Model::default());
        let mut rom = vec![0; 0x8000];
        rom[0x100] = 0x76;
        mmu.load_cart(Cartridge::from_bytes(rom));
        mmu.write_byte(0xff40, 0);
        mmu.write_byte(0xff40, 0x91);
        mmu.write_byte(0xff41, 8);
        mmu.ppu.step(252 - irq_after, &mut mmu.if_reg);
        mmu.if_reg = 0;
        mmu.ie_reg = 2;
        cpu.ime = true;
        cpu.step(&mut mmu);
        if irq_after == 6 {
            assert!(cpu.halted);
            cpu.step(&mut mmu);
            assert!(cpu.halted, "the first idle cycle sampled before the IRQ");
            cpu.step(&mut mmu);
        }
        assert_eq!(cpu.pc, 0x48);
        let return_pc = u16::from_le_bytes([mmu.read_byte(cpu.sp), mmu.read_byte(cpu.sp + 1)]);
        assert_eq!(return_pc, if irq_after == 4 { 0x100 } else { 0x101 });
    }
}

#[test]
fn oam_hl_increment_and_decrement_writes_use_write_corruption() {
    let mut results = Vec::new();
    for opcode in [0x77, 0x22, 0x32] {
        // LD [HL],A; LD [HL+],A; LD [HL-],A.
        let mut cpu = Cpu::new(Model::default());
        let mut mmu = Mmu::new_power_on(Model::default());
        let mut rom = vec![0; 0x8000];
        rom[0x100] = opcode;
        mmu.load_cart(Cartridge::from_bytes(rom));
        mmu.write_byte(0xff40, 0);
        mmu.write_byte(0xff40, 0x91);
        mmu.ppu.skip_startup_for_test();
        for (i, byte) in mmu.ppu.oam.iter_mut().enumerate() {
            *byte = (i as u8).wrapping_mul(37) ^ 0xa5;
        }
        mmu.ppu.step(16, &mut mmu.if_reg);
        cpu.h = 0xfe;
        cpu.l = 0x2e;
        cpu.a = 0x81;
        let original = mmu.ppu.oam;
        cpu.step(&mut mmu);
        assert_ne!(mmu.ppu.oam, original, "the blocked write must corrupt OAM");
        results.push(mmu.ppu.oam);
        assert_eq!(
            cpu.l,
            match opcode {
                0x22 => 0x2f,
                0x32 => 0x2d,
                _ => 0x2e,
            }
        );
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn oam_reads_sample_the_idu_on_the_matching_cpu_bus_cycle() {
    let model = Model::default();
    let machine = || {
        let mut mmu = Mmu::new(model);
        mmu.write_byte(0xff40, 0x91);
        mmu.ppu.skip_startup_for_test();
        mmu.ppu.oam = std::array::from_fn(|i| (i as u8).wrapping_mul(37) ^ 0xa5);
        mmu
    };
    // Each tuple describes the opcode fetch location and the selected OAM
    // reads as (machine cycle, address, simultaneous IDU activity).
    type ReadCycle = (u16, u16, bool);
    let cases: &[(u16, u8, &[ReadCycle])] = &[
        (0xff80, 0x2a, &[(1, 0xfe25, true)]),  // LD A,[HL+]
        (0xff80, 0x3a, &[(1, 0xfe25, true)]),  // LD A,[HL-]
        (0xff80, 0x7e, &[(1, 0xfe25, false)]), // LD A,[HL]
        (0xff80, 0xc1, &[(1, 0xfe25, true), (2, 0xfe26, false)]), // POP BC
        (0xfdff, 0x06, &[(1, 0xfe00, true)]),  // LD B,n across the OAM boundary
        (0xfe25, 0xff, &[(0, 0xfe25, true)]),  // blocked opcode fetch executes RST
    ];
    for &(pc, op, reads) in cases {
        for start in [0, 8, 24, 52, 68] {
            let mut mmu = machine();
            let mut reference = machine();
            let mut cpu = Cpu::new(model);
            cpu.pc = pc;
            cpu.h = 0xfe;
            cpu.l = 0x25;
            cpu.sp = if op == 0xc1 { 0xfe25 } else { 0xfffe };
            if pc >> 8 != 0xfe {
                mmu.write_byte(pc, op);
            }
            mmu.ppu.step(start, &mut mmu.if_reg);
            cpu.step(&mut mmu);
            let mut dot = 0;
            for &(cycle, addr, idu) in reads {
                let next_dot = start + cycle * 4;
                reference.ppu.step(next_dot - dot, &mut reference.if_reg);
                dot = next_dot;
                if idu {
                    reference.read_byte_with_idu(addr);
                } else {
                    reference.read_byte(addr);
                }
            }
            assert_eq!(
                mmu.ppu.oam, reference.ppu.oam,
                "PC={pc:04x} OP={op:02x} dot={start}"
            );
        }
    }
}

#[test]
fn stack_push_drives_the_idu_before_both_memory_writes() {
    let machine = || {
        let mut mmu = Mmu::new(Model::default());
        mmu.write_byte(0xff40, 0x91);
        mmu.ppu.skip_startup_for_test();
        mmu.ppu.oam = std::array::from_fn(|i| (i as u8).wrapping_mul(53) ^ 0x47);
        mmu
    };
    for interrupt in [false, true] {
        for sp in [0xfe00_u16, 0xfe01, 0xfe80, 0xff00] {
            for start in [4, 12, 52, 68] {
                let mut mmu = machine();
                let mut reference = machine();
                let mut cpu = Cpu::new(Model::default());
                cpu.pc = 0xff80;
                cpu.sp = sp;
                let (before_idu, value) = if interrupt {
                    mmu.write_byte(cpu.pc, 0); // NOP followed by IRQ entry
                    cpu.ime = true;
                    mmu.if_reg = 1;
                    mmu.ie_reg = 1;
                    (12, 0xff81_u16)
                } else {
                    mmu.write_byte(cpu.pc, 0xc5); // PUSH BC
                    cpu.b = 0x34;
                    cpu.c = 0x56;
                    (4, 0x3456)
                };
                mmu.ppu.step(start, &mut mmu.if_reg);
                cpu.step(&mut mmu);
                reference
                    .ppu
                    .step(start + before_idu, &mut reference.if_reg);
                if sp >> 8 == 0xfe {
                    reference
                        .ppu
                        .oam_bug_access(sp, crate::ppu::OamBugAccess::Write);
                }
                for (i, byte) in value.to_be_bytes().into_iter().enumerate() {
                    reference.ppu.step(4, &mut reference.if_reg);
                    reference.write_byte(sp.wrapping_sub(i as u16 + 1), byte);
                }
                assert_eq!(cpu.sp, sp - 2);
                assert_eq!(
                    mmu.ppu.oam, reference.ppu.oam,
                    "IRQ={interrupt} SP={sp:04x} dot={start}"
                );
            }
        }
    }
}

#[test]
fn ei_halt_dispatches_without_waiting_for_a_second_interrupt() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        for pending in [2, 3] {
            let mut rom = vec![0; 0x8000];
            rom[0x100..0x103].copy_from_slice(&[0xFB, 0x76, 0x07]); // EI; HALT; RLCA
            for vector in [0x40, 0x48] {
                rom[vector..vector + 2].copy_from_slice(&[0x3C, 0xC9]); // INC A; RET
            }
            let mut cpu = Cpu::new(model);
            let mut mmu = Mmu::new(model);
            mmu.load_cart(Cartridge::from_bytes(rom));
            mmu.write_byte(0xFF40, 0); // Only explicitly requested interrupts.
            mmu.ie_reg = 3;
            mmu.if_reg = pending;
            cpu.a = 0x20;

            cpu.step(&mut mmu); // EI
            cpu.step(&mut mmu); // HALT and interrupt dispatch
            assert!(
                !cpu.halted,
                "the interrupt handler must execute immediately"
            );
            assert_eq!(cpu.pc, if pending == 2 { 0x48 } else { 0x40 });
            assert_eq!(mmu.read_byte(cpu.sp), 1); // Return to HALT at $0101.
            cpu.step(&mut mmu); // INC A
            assert_eq!(cpu.a, 0x21);
            cpu.step(&mut mmu); // RET
            assert_eq!(cpu.pc, 0x101);
            cpu.step(&mut mmu); // Re-execute HALT.
            if pending == 2 {
                assert!(cpu.halted);
                mmu.if_reg = 1;
                cpu.step(&mut mmu); // Wake without dispatch (IME is off).
                cpu.step(&mut mmu); // RLCA, once.
                assert_eq!(cpu.a, 0x42);
            } else {
                assert!(!cpu.halted);
                cpu.step(&mut mmu); // Remaining IRQ causes the HALT bug.
                cpu.step(&mut mmu); // RLCA is fetched twice.
                assert_eq!(cpu.a, 0x84);
            }
        }
    }
}

#[test]
fn interrupt_after_halt_prefetch_and_completed_hblank_dma_restarts_at_halt() {
    let model = Model::Cgb(CgbRevision::RevE);
    let mut cpu = Cpu::new(model);
    let mut mmu = Mmu::new(model);
    let mut rom = vec![0; 0x8000];
    rom[0x143] = 0x80;
    rom[0x1ff] = 0x76; // HALT at the end of a page.
    rom[0x200] = 0x3c; // INC A must not retire before the interrupt.
    rom[0x40..0x42].copy_from_slice(&[0x00, 0xc9]); // NOP; RET
    mmu.load_cart(Cartridge::from_bytes(rom));
    cpu.pc = 0x1ff;
    cpu.ime = true;
    mmu.ie_reg = 1;
    mmu.if_reg = 0;
    mmu.write_byte(0xff40, 0);
    mmu.write_byte(0xff40, 0x91);
    // Arm DMA during mode 3 so the HALT fetch spans the first HBlank grant.
    mmu.ppu.step(250, &mut mmu.if_reg);
    assert_eq!(mmu.ppu.mode, 3);
    mmu.write_byte(0xff55, 0x80);
    cpu.step(&mut mmu);
    assert!(cpu.halted);
    assert_eq!(cpu.pc, 0x200);
    // Clock the granted block to completion before asserting the interrupt.
    mmu.hdma_hblank_transfer();
    mmu.gdma_step(9);
    assert_eq!(mmu.read_byte(0xff55), 0xff);
    let accumulator = cpu.a;
    mmu.if_reg = 1;
    cpu.step(&mut mmu);
    assert_eq!(cpu.pc, 0x40);
    assert_eq!(cpu.a, accumulator);
    assert_eq!(mmu.read_byte(cpu.sp), 0xff);
    assert_eq!(mmu.read_byte(cpu.sp + 1), 0x01);
    cpu.step(&mut mmu);
    assert_eq!(cpu.pc, 0x41); // The handler fetch increments PC normally.
    cpu.step(&mut mmu);
    assert_eq!(cpu.pc, 0x1ff);
    cpu.step(&mut mmu);
    assert!(cpu.halted);
    assert_eq!(cpu.pc, 0x200);
}

fn hram_program(mmu: &mut Mmu, bytes: &[u8]) -> Cpu {
    let cpu = Cpu {
        pc: 0xff80,
        ..Cpu::default()
    };
    for (i, &byte) in bytes.iter().enumerate() {
        mmu.write_byte(cpu.pc + i as u16, byte);
    }
    cpu
}

#[test]
fn register_loads_preserve_flags_and_charge_only_for_hl_accesses() {
    let mut mmu = Mmu::new(Model::default());
    // Run each opcode from HRAM, with a distinct byte for each register.
    for opcode in 0x40..=0x7f_u8 {
        if opcode == 0x76 {
            continue; // HALT
        }
        let mut cpu = hram_program(&mut mmu, &[opcode]);
        cpu.f = 0xf0;
        [cpu.b, cpu.c, cpu.d, cpu.e, cpu.h, cpu.l, cpu.a] = [1, 2, 3, 4, 0xc0, 6, 8];
        mmu.write_byte(0xc006, 7);
        let mut expected = [1, 2, 3, 4, 0xc0, 6, 7, 8];
        let dest = usize::from((opcode >> 3) & 7);
        let src = usize::from(opcode & 7);
        expected[dest] = expected[src];
        cpu.step(&mut mmu);
        assert_eq!(
            [
                cpu.b,
                cpu.c,
                cpu.d,
                cpu.e,
                cpu.h,
                cpu.l,
                mmu.read_byte(0xc006),
                cpu.a
            ],
            expected,
            "opcode {opcode:02x}"
        );
        assert_eq!((cpu.pc, cpu.f), (0xff81, 0xf0));
        assert_eq!(cpu.cycles, if src == 6 || dest == 6 { 8 } else { 4 });
    }
}

#[test]
fn restart_vectors_stack_the_address_following_the_opcode() {
    let mut mmu = Mmu::new(Model::default());
    for vector in (0..=0x38).step_by(8) {
        let mut cpu = hram_program(&mut mmu, &[0xc7 | vector]);
        cpu.sp = 0xc102;
        cpu.step(&mut mmu);
        assert_eq!(
            (cpu.pc, cpu.sp, cpu.cycles),
            (u16::from(vector), 0xc100, 16)
        );
        assert_eq!(mmu.read_byte(0xc100), 0x81);
        assert_eq!(mmu.read_byte(0xc101), 0xff);
    }
}

#[test]
fn storing_sp_writes_low_then_high_across_wram_banks() {
    let mut mmu = Mmu::new(Model::default());
    let mut cpu = hram_program(&mut mmu, &[0x08, 0xff, 0xcf]);
    cpu.sp = 0x1234;
    cpu.step(&mut mmu);
    assert_eq!((cpu.pc, cpu.cycles), (0xff83, 20));
    assert_eq!(mmu.read_byte(0xcfff), 0x34);
    assert_eq!(mmu.read_byte(0xd000), 0x12);
}

#[test]
fn arithmetic_uses_the_correct_width_for_each_carry() {
    let mut mmu = Mmu::new(Model::default());
    // ADD HL,SP keeps Z and carries from bits 11 and 15.
    for (hl, sp, result, flags) in [
        (0x001f, 1, 0x0020, 0x80),
        (0x0fff, 1, 0x1000, 0xa0),
        (0xf000, 0x1000, 0, 0x90),
        (0xffff, 1, 0, 0xb0),
    ] {
        let mut cpu = hram_program(&mut mmu, &[0x39]);
        cpu.set_hl(hl);
        cpu.sp = sp;
        cpu.f = 0xf0;
        cpu.step(&mut mmu);
        assert_eq!((cpu.get_hl(), cpu.f), (result, flags));
    }

    // ADD SP,e8 signs the offset for the result but uses its low byte for H and C.
    for (sp, offset, result, flags) in [
        (0xff00, 0xff, 0xfeff, 0),
        (0x000f, 1, 0x10, 0x20),
        (0x00f0, 0x10, 0x100, 0x10),
        (1, 0xff, 0, 0x30),
    ] {
        let mut cpu = hram_program(&mut mmu, &[0xe8, offset]);
        cpu.sp = sp;
        cpu.f = 0xf0;
        cpu.step(&mut mmu);
        assert_eq!((cpu.sp, cpu.f), (result, flags));
    }

    // SBC A,0 with carry borrows from the tens digit. DAA fixes that
    // digit without a full-byte carry. Adding 1 to 99 BCD carries out.
    for (a, opcode, operand, f, raw, adjusted) in [
        (0x10, 0xde, 0, 0x10, (0x0f, 0x60), (0x09, 0x40)),
        (0x99, 0xc6, 1, 0, (0x9a, 0), (0, 0x90)),
    ] {
        let mut cpu = hram_program(&mut mmu, &[opcode, operand, 0x27]);
        cpu.a = a;
        cpu.f = f;
        cpu.step(&mut mmu);
        assert_eq!((cpu.a, cpu.f), raw);
        cpu.step(&mut mmu);
        assert_eq!((cpu.a, cpu.f), adjusted);
    }
}

#[test]
fn instruction_observers_bound_the_private_batch_runners() {
    let mut mmu = Mmu::new(Model::default());
    let mut cpu = hram_program(&mut mmu, &[0x04, 0x04]); // INC B twice
    mmu.observer = Some(Box::new(|_| {}));
    let before = cpu.b;
    cpu.run_for_dots(&mut mmu, 256);
    assert_eq!(
        (cpu.pc, cpu.b, cpu.cycles),
        (0xff81, before.wrapping_add(1), 4)
    );
    cpu.step_with_halt_batch(&mut mmu, 256);
    assert_eq!(
        (cpu.pc, cpu.b, cpu.cycles),
        (0xff82, before.wrapping_add(2), 8)
    );
}

#[test]
fn simple_program() {
    // Program that loads values and stores to RAM then jumps
    let program = vec![
        0x06, 0x12, // LD B,0x12
        0x0E, 0x34, // LD C,0x34
        0x26, 0xC0, // LD H,0xC0
        0x2E, 0x00, // LD L,0x00
        0x3E, 0x56, // LD A,0x56
        0x77, // LD (HL),A
        0xAF, // XOR A
        0xC3, 0x10, 0x00, // JP 0x0010
        0x00, // padding
        0x00, // 0x0010: NOP
    ];

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0; // start executing at 0
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));

    for _ in 0..8 {
        cpu.step(&mut mmu);
    }

    assert_eq!(cpu.b, 0x12);
    assert_eq!(cpu.c, 0x34);
    assert_eq!(cpu.a, 0x00); // XOR A cleared A
    assert_eq!(mmu.read_byte(0xC000), 0x56);
    assert_eq!(cpu.pc, 0x0010);
    assert_eq!(cpu.cycles, 68);
}

#[test]
fn interrupt_handling() {
    let program = vec![0x00]; // NOP

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    cpu.sp = 0xC100;
    cpu.ime = true;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));
    mmu.if_reg = 0x01;
    mmu.ie_reg = 0x01;

    cpu.step(&mut mmu);

    assert_eq!(cpu.pc, 0x0040);
    assert_eq!(mmu.if_reg & 0x01, 0);
    assert_eq!(cpu.sp, 0xC0FE);
    assert_eq!(mmu.read_byte(0xC0FF), 0x00);
    assert_eq!(mmu.read_byte(0xC0FE), 0x01);
    assert_eq!(cpu.cycles, 24); // 4 for NOP + 20 for interrupt
}

#[test]
fn jr_nz_cycles() {
    // JR NZ should take 12 cycles when branch taken and 8 when not
    let program = vec![0x20, 0x01, 0x00];

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    cpu.f = 0x00; // Z flag cleared
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program.clone()));
    cpu.step(&mut mmu);

    assert_eq!(cpu.pc, 3);
    assert_eq!(cpu.cycles, 12);

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    cpu.f = 0x80; // Z flag set
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));
    cpu.step(&mut mmu);

    assert_eq!(cpu.pc, 2);
    assert_eq!(cpu.cycles, 8);
}

#[test]
fn ei_delay() {
    let program = vec![0xFB, 0x00]; // EI; NOP

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));

    cpu.step(&mut mmu); // EI
    assert!(!cpu.ime);
    cpu.step(&mut mmu); // NOP
    assert!(cpu.ime);
}

#[test]
fn ld_rr_instructions() {
    let program = vec![
        0x01, 0x00, 0xC0, // LD BC,0xC000
        0x11, 0x00, 0xC1, // LD DE,0xC100
        0x21, 0x00, 0xC0, // LD HL,0xC000
        0x31, 0xFE, 0xFF, // LD SP,0xFFFE
        0x3E, 0x11, // LD A,0x11
        0x02, // LD (BC),A
        0x0A, // LD A,(BC)
        0x12, // LD (DE),A
        0x1A, // LD A,(DE)
        0x22, // LDI (HL),A
        0x2A, // LDI A,(HL)
        0x32, // LDD (HL),A
        0x3A, // LDD A,(HL)
        0x7E, // LD A,(HL)
        0x70, // LD (HL),B
    ];

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));

    for _ in 0..15 {
        cpu.step(&mut mmu);
    }

    assert_eq!(mmu.read_byte(0xC000), cpu.b);
    assert_eq!(mmu.read_byte(0xC100), 0x11);
    assert_eq!(cpu.a, 0x11);
    assert_eq!(cpu.sp, 0xFFFE);
    assert_eq!(cpu.get_hl(), 0xC000);
}

#[test]
fn alu_immediate_ops() {
    let program = vec![
        0x3E, 0x0F, // LD A,0x0F
        0xC6, 0x01, // ADD A,0x01 -> A=0x10
        0xD6, 0x10, // SUB 0x10 -> A=0x00
        0xEE, 0xFF, // XOR 0xFF -> A=0xFF
    ];

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));

    for _ in 0..4 {
        cpu.step(&mut mmu);
    }

    assert_eq!(cpu.a, 0xFF);
    assert_eq!(cpu.f, 0x00);
}

#[test]
fn alu_register_ops() {
    let program = vec![
        0x3E, 0x10, // LD A,0x10
        0x06, 0x05, // LD B,0x05
        0x80, // ADD A,B -> 0x15
        0x90, // SUB B -> 0x10
        0xA0, // AND B -> 0x00
        0x3E, 0x0F, // LD A,0x0F
        0xA8, // XOR B -> 0x0A
        0xB0, // OR B -> 0x0F
        0xB8, // CP B
        0x21, 0x00, 0xC0, // LD HL,0xC000
        0x36, 0x12, // LD (HL),0x12
        0x00, // NOP
    ];

    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));

    for _ in 0..12 {
        cpu.step(&mut mmu);
    }

    assert_eq!(cpu.a, 0x0F);
    assert_eq!(cpu.b, 0x05);
    assert_eq!(cpu.f, 0x40);
    assert_eq!(mmu.read_byte(0xC000), 0x12);
    assert_eq!(cpu.cycles, 76);
}

#[test]
fn halt_bug() {
    // DI; HALT; LD A,0x12
    let program = vec![0xF3, 0x76, 0x3E, 0x12];
    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(program));
    mmu.if_reg = 0x01;
    mmu.ie_reg = 0x01;

    cpu.step(&mut mmu); // DI
    cpu.step(&mut mmu); // HALT -> triggers halt bug
    cpu.step(&mut mmu); // LD A,(bugged immediate)

    assert_eq!(cpu.a, 0x3E); // immediate read again
    assert_eq!(cpu.pc, 3);
}

fn before_hblank(opcode: u8, double_speed: bool, dot: u16) -> (Cpu, Mmu) {
    let model = Model::Cgb(CgbRevision::RevE);
    let mut cpu = Cpu::new(model);
    let mut mmu = Mmu::new(model);
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x103].copy_from_slice(&[opcode, 0x04, 0x0c]); // INC B, INC C
    rom[0x143] = 0x80;
    mmu.load_cart(Cartridge::from_bytes(rom));
    mmu.write_byte(0xff40, 0);
    cpu.double_speed = double_speed;
    mmu.key1 = u8::from(double_speed) << 7;
    mmu.write_byte(0xff40, 0x91);
    mmu.ppu.step(dot, &mut mmu.if_reg);
    assert_eq!(mmu.ppu.mode, 3);
    mmu.if_reg = 0;
    mmu.ie_reg = 0;
    mmu.wram[0][..16].fill(0x5a);
    for (reg, value) in [
        (0xff51, 0xc0),
        (0xff52, 0),
        (0xff53, 0),
        (0xff54, 0),
        (0xff55, 0x80),
    ] {
        mmu.write_byte(reg, value);
    }
    (cpu, mmu)
}

#[test]
fn stop_on_an_hblank_grant_keeps_the_prefetched_byte_at_both_speeds() {
    for double in [false, true] {
        let (mut cpu, mut mmu) = before_hblank(0x10, double, 250);
        mmu.key1 |= 1;
        cpu.step(&mut mmu);
        assert_eq!(cpu.double_speed, !double);
        assert!(!cpu.stopped && !mmu.gdma_active());
        // A normal-speed grant copies data during STOP with the block
        // count held. A double-speed grant completes before the switch.
        assert_eq!(&mmu.ppu.vram[0][..16], &[0x5a; 16]);
        assert_eq!(mmu.read_byte(0xff55), if double { 0xff } else { 0x80 });
        assert_eq!(cpu.pc, 0x101);
        let b = cpu.b;
        cpu.step(&mut mmu);
        assert_eq!((cpu.pc, cpu.b), (0x102, b.wrapping_add(1)));
    }
}

#[test]
fn a_double_speed_operand_grant_allows_the_resumed_instruction_before_dma() {
    let (mut cpu, mut mmu) = before_hblank(0x10, true, 249);
    mmu.key1 |= 1;
    let c = cpu.c;
    cpu.step(&mut mmu);
    assert!(!cpu.double_speed);
    assert_eq!(cpu.pc, 0x102);
    assert_eq!(mmu.read_byte(0xff55), 0);
    cpu.step(&mut mmu);
    assert_eq!((cpu.pc, cpu.c), (0x103, c.wrapping_add(1)));
    assert_ne!(&mmu.ppu.vram[0][..16], &[0x5a; 16]);
    for _ in 0..9 {
        cpu.step(&mut mmu);
    }
    assert_eq!(cpu.pc, 0x103);
    assert_eq!(mmu.read_byte(0xff55), 0xff);
    assert_eq!(&mmu.ppu.vram[0][..16], &[0x5a; 16]);
}

#[test]
fn waking_in_hblank_finishes_the_granted_block_before_interrupt_entry() {
    let (mut cpu, mut mmu) = before_hblank(0x76, false, 242);
    mmu.ie_reg = 1;
    cpu.ime = true;
    cpu.step(&mut mmu);
    assert!(cpu.halted);
    for _ in 0..2 {
        cpu.step(&mut mmu);
    }
    assert!(mmu.ppu.in_hblank());
    mmu.if_reg = 1;
    cpu.step(&mut mmu);
    assert!(!cpu.halted);
    assert!(mmu.gdma_active());
    assert_eq!(cpu.pc, 0x101);
    for _ in 0..9 {
        cpu.step(&mut mmu);
    }
    assert_eq!(cpu.pc, 0x40);
    assert_eq!(mmu.read_byte(cpu.sp), 1);
    assert_eq!(mmu.read_byte(cpu.sp + 1), 1);
    assert_eq!(&mmu.ppu.vram[0][..16], &[0x5a; 16]);
}

#[test]
fn halt_prefetch_retires_on_the_last_dma_cycle_when_ime_is_clear() {
    let (mut cpu, mut mmu) = before_hblank(0x76, false, 250);
    mmu.ie_reg = 1;
    let b = cpu.b;
    cpu.step(&mut mmu);
    assert!(cpu.halted);
    mmu.if_reg = 1;
    cpu.step(&mut mmu);
    assert!(!cpu.halted);
    for _ in 0..8 {
        cpu.step(&mut mmu);
        assert_eq!(cpu.b, b);
    }
    assert!(mmu.gdma_active());
    cpu.step(&mut mmu);
    assert!(!mmu.gdma_active());
    assert_eq!((cpu.pc, cpu.b), (0x101, b.wrapping_add(1)));
    cpu.step(&mut mmu);
    assert_eq!((cpu.pc, cpu.b), (0x102, b.wrapping_add(2)));
}

#[test]
fn stop_speed_switch() {
    // STOP 0x00 ; NOP
    let program = vec![0x10, 0x00, 0x00];
    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    mmu.load_cart(Cartridge::from_bytes(program));
    mmu.key1 = 0x01; // request speed switch

    cpu.step(&mut mmu); // STOP

    assert_eq!(mmu.key1 & 0x81, 0x80);
    assert!(cpu.double_speed);
    // With no DMA grant or pending IRQ the wake cycle consumes the padding.
    assert_eq!(cpu.pc, 2);
    cpu.step(&mut mmu);
    assert_eq!(cpu.pc, 3);
}

#[test]
fn speed_switch_stall_runs_timer_with_lcd_disabled() {
    for double_speed in [false, true] {
        let model = Model::Cgb(CgbRevision::RevE);
        let mut cpu = Cpu::new(model);
        let mut mmu = Mmu::new(model);
        cpu.pc = 0;
        cpu.double_speed = double_speed;
        mmu.load_cart(Cartridge::from_bytes(vec![0x10, 0x00, 0x00]));
        mmu.write_byte(0xFF40, 0);
        mmu.ie_reg = 0;
        mmu.key1 = if double_speed { 0x81 } else { 0x01 };
        mmu.timer.div = 0;
        mmu.timer.tima = 0;
        mmu.timer.tac = 4; // 4096 Hz: one increment per 1024 CPU clocks.

        cpu.step(&mut mmu);

        assert_eq!(cpu.double_speed, !double_speed);
        // AGE's spsw-tima measures 128 increments during the wait. DIV
        // wraps twice and then advances four clocks during the wake M-cycle.
        assert_eq!(mmu.timer.tima, 128);
        assert_eq!(mmu.timer.div, 4);
        assert_eq!(
            cpu.cycles,
            if double_speed {
                0x20000 + 8
            } else {
                0x10000 + 10
            }
        );
    }
}

#[test]
fn pending_speed_switch_interrupt_uses_revision_specific_entry_timing() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        for double_speed in [false, true] {
            for bit in 0..5 {
                let model = Model::Cgb(revision);
                let mut cpu = Cpu::new(model);
                let mut mmu = Mmu::new(model);
                let mut rom = vec![0; 0x8000];
                rom[..3].copy_from_slice(&[0xfb, 0x10, 0]); // EI; STOP padding
                let vector = 0x40 + bit * 8;
                rom[vector] = 0xc9; // RET
                mmu.load_cart(Cartridge::from_bytes(rom));
                mmu.write_byte(0xff40, 0);
                cpu.pc = 0;
                cpu.sp = 0xd000;
                cpu.ime = false;
                cpu.double_speed = double_speed;
                mmu.key1 = if double_speed { 0x81 } else { 1 };
                mmu.ie_reg = 1 << bit;
                mmu.if_reg = 1 << bit;

                cpu.step(&mut mmu); // EI defers dispatch through STOP.
                assert_eq!(cpu.pc, 1);
                cpu.step(&mut mmu);

                assert_eq!(cpu.pc, vector as u16);
                assert_eq!(cpu.double_speed, !double_speed);
                assert_eq!(
                    mmu.timer.div,
                    if revision == CgbRevision::RevE {
                        20
                    } else {
                        16
                    }
                );
                assert_eq!(
                    mmu.read_byte(cpu.sp),
                    2,
                    "pending IRQ returns to the prefetched byte"
                );
                assert_eq!(mmu.if_reg & mmu.ie_reg & 0x1f, 0);
                cpu.step(&mut mmu); // RET
                assert_eq!(cpu.pc, 2);
                cpu.step(&mut mmu); // The padding byte is fetched as NOP.
                assert_eq!(cpu.pc, 3);
            }
        }
    }
}

#[test]
fn timer_interrupt_wakes_speed_switch_and_returns_after_stop_padding() {
    let model = Model::Cgb(CgbRevision::RevE);
    let mut cpu = Cpu::new(model);
    let mut mmu = Mmu::new(model);
    let mut rom = vec![0; 0x8000];
    rom[0] = 0x10; // STOP, with its second byte at address 1.
    rom[0x50] = 0xC9; // Timer handler: RET.
    mmu.load_cart(Cartridge::from_bytes(rom));
    cpu.pc = 0;
    cpu.sp = 0xD000;
    cpu.ime = true;
    mmu.write_byte(0xFF40, 0);
    mmu.write_byte(0xFF04, 0);
    mmu.write_byte(0xFF05, 0xFF);
    mmu.write_byte(0xFF06, 0);
    mmu.write_byte(0xFF07, 5);
    mmu.ie_reg = 4;
    mmu.if_reg = 0;
    mmu.key1 = 1;

    cpu.step(&mut mmu);

    assert!(cpu.double_speed);
    assert_eq!(cpu.pc, 0x50);
    assert_eq!(
        mmu.timer.div, 28,
        "4 reload clocks, 4 wake clocks, 20 entry clocks"
    );
    assert_eq!(
        mmu.read_byte(cpu.sp),
        2,
        "the return address skips STOP padding"
    );
    assert_eq!(mmu.read_byte(cpu.sp + 1), 0);
    cpu.step(&mut mmu);
    assert_eq!(cpu.pc, 2);
}

#[test]
fn gdma_stall_advances_cpu_div() {
    // While a CGB GDMA stall is active, the CPU is blocked from executing
    // instructions, but time still advances (including the CPU divider).
    let mut program = vec![0x00; 0x8000]; // NOP (won't execute during the stall)
    program[0x143] = 0x80; // GDMA is available only in native CGB mode.
    let model = Model::Cgb(CgbRevision::default());
    let mut cpu = Cpu::new(model);
    cpu.pc = 0;
    let mut mmu = Mmu::new(model);
    mmu.load_cart(Cartridge::from_bytes(program));

    // Point GDMA at WRAM0 -> VRAM.
    mmu.wram[0][0] = 0xAB;
    mmu.write_byte(0xFF51, 0xC0); // src hi
    mmu.write_byte(0xFF52, 0x00); // src lo (low nibble ignored)
    mmu.write_byte(0xFF53, 0x80); // dst hi
    mmu.write_byte(0xFF54, 0x00); // dst lo (low nibble ignored)

    mmu.timer.div = 0;
    let div_before = mmu.timer.div;

    // Start GDMA for 1 block (0x10 bytes). Bit7=0 => GDMA.
    mmu.write_byte(0xFF55, 0x00);
    assert!(mmu.gdma_active());

    // The bus acquisition and sixteen two-dot byte transfers take nine
    // normal-speed M-cycles. Each M-cycle advances the divider by four.
    for _ in 0..9 {
        cpu.step(&mut mmu);
    }
    assert!(!mmu.gdma_active());
    assert_eq!(mmu.timer.div.wrapping_sub(div_before), 9 * 4);
}

#[test]
fn double_speed_timer_scaling() {
    // STOP to switch speed, then NOP
    let program = vec![0x10, 0x00, 0x00];
    let mut cpu = Cpu::new(Model::default());
    cpu.pc = 0;
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    mmu.load_cart(Cartridge::from_bytes(program));
    mmu.key1 = 0x01;

    cpu.step(&mut mmu); // STOP
    let cpu_div_before = mmu.timer.div;
    let dot_div_before = mmu.dot_div;
    cpu.step(&mut mmu); // NOP

    assert!(cpu.double_speed);
    // In double speed, the dot clock advances half as many cycles per M-cycle, but
    // DIV/TIMA remain derived from the CPU clock domain.
    assert_eq!(mmu.timer.div.wrapping_sub(cpu_div_before), 4);
    // Dot clock advances by 2 cycles for a 1 M-cycle instruction.
    assert_eq!(mmu.dot_div.wrapping_sub(dot_div_before), 2);
}

#[test]
fn stop_wakes_on_a_selected_pin_and_keeps_cpu_divider_stopped() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        for batched in [false, true] {
            let mut cpu = Cpu::new(model);
            let mut mmu = Mmu::new(model);
            cpu.pc = 0;
            mmu.load_cart(Cartridge::from_bytes(vec![0x10, 0, 0x04]));
            mmu.write_byte(0xff00, 0x10); // action buttons
            mmu.ie_reg = 0;
            mmu.timer.div = 0x1234;
            cpu.step(&mut mmu);
            assert!(cpu.stopped);
            assert_eq!(cpu.pc, 2);
            mmu.input.update_state(0xfe, &mut mmu.if_reg); // direction only
            let dots = mmu.dot_div;
            for _ in 0..16 {
                if batched {
                    cpu.run_for_dots(&mut mmu, 4);
                } else {
                    cpu.step(&mut mmu);
                }
            }
            assert!(cpu.stopped);
            assert_eq!(mmu.timer.div, 0);
            assert_eq!(
                mmu.dot_div.wrapping_sub(dots),
                if model.is_cgb() { 64 } else { 0 }
            );
            mmu.input.update_state(0xee, &mut mmu.if_reg); // A shares P10
            mmu.if_reg = 0;
            cpu.step(&mut mmu);
            assert!(!cpu.stopped);
            assert_eq!(cpu.pc, 2);
            let b = cpu.b;
            cpu.step(&mut mmu);
            assert_eq!(cpu.b, b.wrapping_add(1));
        }
    }
}

#[test]
fn stop_decodes_padding_and_clock_gating_from_input_and_interrupt_pins() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevC)] {
        for held in [false, true] {
            for pending in [false, true] {
                let mut cpu = Cpu::new(model);
                let mut mmu = Mmu::new(model);
                cpu.pc = 0;
                cpu.ime = false;
                mmu.load_cart(Cartridge::from_bytes(vec![0x10, 0x04, 0]));
                mmu.write_byte(0xff00, 0x20);
                if held {
                    mmu.input.set_state(0xfd);
                    if model.is_cgb() {
                        mmu.write_byte(0xff4d, 1);
                    }
                }
                mmu.if_reg = u8::from(pending);
                mmu.ie_reg = 1;
                mmu.timer.div = 0x2340;
                cpu.step(&mut mmu);
                assert_eq!(cpu.pc, if pending { 1 } else { 2 });
                assert_eq!(cpu.stopped, !held);
                assert_eq!(cpu.halted, held && !pending);
                assert!(!cpu.double_speed);
                assert_eq!(mmu.timer.div == 0, !held);
            }
        }
    }
}
