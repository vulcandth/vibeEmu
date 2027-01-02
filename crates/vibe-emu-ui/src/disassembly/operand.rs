//! Resolve addresses and conditions against one passive CPU snapshot.
//! Only the instruction at PC may use the live registers as its operands.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Code,
    Read,
    Write,
    Pointer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub address: u16,
    pub kind: Kind,
}

pub(super) fn target(
    snapshot: &UiSnapshot,
    at: u16,
    bytes: [u8; 3],
    direct: Option<u16>,
) -> Option<Target> {
    use Kind::*;
    let op = bytes[0];
    if let Some(address) = direct {
        let kind = match op {
            0x08 | 0xe0 | 0xea => Write,
            0xf0 | 0xfa => Read,
            0x01 | 0x11 | 0x21 | 0x31 => Pointer,
            _ => Code,
        };
        return Some(Target { address, kind });
    }
    if op & 0xc7 == 0xc7 {
        return Some(Target {
            address: u16::from(op & 0x38),
            kind: Code,
        });
    }
    let cpu = snapshot.cpu;
    if !snapshot.at_pc(at) || cpu.halted || cpu.stopped || cpu.faulted {
        return None;
    }
    let hl = u16::from_be_bytes([cpu.h, cpu.l]);
    let bc = u16::from_be_bytes([cpu.b, cpu.c]);
    let de = u16::from_be_bytes([cpu.d, cpu.e]);
    let (address, kind) = match op {
        0xe9 => (hl, Code),
        0xc0 | 0xc8 | 0xc9 | 0xd0 | 0xd8 | 0xd9 => {
            let mem = snapshot.debugger.mem_image.as_ref()?;
            let addr = u16::from_le_bytes([
                mem[usize::from(cpu.sp)],
                mem[usize::from(cpu.sp.wrapping_add(1))],
            ]);
            (addr, Code)
        }
        0xe2 => (0xff00 | u16::from(cpu.c), Write),
        0xf2 => (0xff00 | u16::from(cpu.c), Read),
        0x02 => (bc, Write),
        0x0a => (bc, Read),
        0x12 => (de, Write),
        0x1a => (de, Read),
        0x22 | 0x32 | 0x34..=0x36 | 0x70..=0x75 | 0x77 => (hl, Write),
        0x2a | 0x3a => (hl, Read),
        0x40..=0xbf if op & 7 == 6 && op != 0x76 => (hl, Read),
        0xcb if bytes[1] & 7 == 6 => (hl, if bytes[1] >> 6 == 1 { Read } else { Write }),
        _ => return None,
    };
    Some(Target { address, kind })
}

fn condition(op: u8, flags: u8) -> Option<bool> {
    if !matches!(
        op,
        0x20 | 0x28
            | 0x30
            | 0x38
            | 0xc0
            | 0xc2
            | 0xc4
            | 0xc8
            | 0xca
            | 0xcc
            | 0xd0
            | 0xd2
            | 0xd4
            | 0xd8
            | 0xda
            | 0xdc
    ) {
        return None;
    }
    let flag = if op & 0x10 == 0 { 0x80 } else { 0x10 };
    Some((flags & flag != 0) == (op & 8 != 0))
}

pub(super) fn hint(
    snapshot: &UiSnapshot,
    at: u16,
    op: u8,
    target: Option<Target>,
) -> Option<String> {
    let cpu = snapshot.cpu;
    if snapshot.at_pc(at)
        && !cpu.halted
        && !cpu.stopped
        && !cpu.faulted
        && let Some(taken) = condition(op, cpu.f)
    {
        return Some(if taken { "taken" } else { "not taken" }.into());
    }
    let t = target?;
    let a = t.address;
    match t.kind {
        Kind::Read | Kind::Write => {
            let mem = snapshot.debugger.mem_image.as_ref()?;
            let b = mem[usize::from(a)];
            Some(format!("${a:04X}=${b:02X}"))
        }
        Kind::Code if matches!(op, 0xe9 | 0xc9 | 0xd9) => Some(format!("${a:04X}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_registers_resolve_only_the_instruction_at_pc() {
        let mut s = UiSnapshot::default();
        s.cpu.pc = 0x201;
        s.cpu.h = 0xfe;
        s.cpu.l = 0x90;
        s.cpu.c = 0x43;
        let resolve = |bytes| target(&s, 0x201, bytes, None).map(|t| (t.address, t.kind));
        assert_eq!(resolve([0xe2, 0, 0]), Some((0xff43, Kind::Write)));
        assert_eq!(resolve([0x7e, 0, 0]), Some((0xfe90, Kind::Read)));
        assert_eq!(resolve([0xcb, 0x46, 0]), Some((0xfe90, Kind::Read)));
        assert_eq!(resolve([0xcb, 0x86, 0]), Some((0xfe90, Kind::Write)));
        assert_eq!(resolve([0x76, 0, 0]), None);
        assert_eq!(resolve([0xe9, 0, 0]), Some((0xfe90, Kind::Code)));
        assert_eq!(target(&s, 0x200, [0xe2, 0, 0], None), None);
        let rst = target(&s, 0x200, [0xef, 0, 0], None).unwrap();
        assert_eq!(rst.address, 0x28);
    }

    #[test]
    fn conditional_branches_use_z_or_c_and_invert_for_negative_forms() {
        for (op, mask) in [
            (0x20, 0x80),
            (0x30, 0x10),
            (0xc0, 0x80),
            (0xd2, 0x10),
            (0xd4, 0x10),
        ] {
            assert_eq!(condition(op, 0), Some(true));
            assert_eq!(condition(op, mask), Some(false));
            assert_eq!(condition(op | 8, mask), Some(true));
        }
        assert_eq!(condition(0xc9, 0), None);
    }
}
