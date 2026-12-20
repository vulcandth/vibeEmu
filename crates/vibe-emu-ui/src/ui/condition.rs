//! Compile a small, side-effect-free breakpoint predicate on the UI thread.
//! The worker evaluates it only at a matching pre-instruction boundary.
use super::address::hex_word;
use super::ports;
use vibe_emu_core::{GameBoy, debug::CpuSnapshot};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Condition {
    text: String,
    tests: Vec<Test>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Register {
    A,
    F,
    B,
    C,
    D,
    E,
    H,
    L,
    AF,
    BC,
    DE,
    HL,
    SP,
    PC,
    Ime,
}

impl Register {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "A" => Self::A,
            "F" => Self::F,
            "B" => Self::B,
            "C" => Self::C,
            "D" => Self::D,
            "E" => Self::E,
            "H" => Self::H,
            "L" => Self::L,
            "AF" => Self::AF,
            "BC" => Self::BC,
            "DE" => Self::DE,
            "HL" => Self::HL,
            "SP" => Self::SP,
            "PC" => Self::PC,
            "IME" => Self::Ime,
            _ => return None,
        })
    }

    fn word(self) -> bool {
        matches!(
            self,
            Self::AF | Self::BC | Self::DE | Self::HL | Self::SP | Self::PC
        )
    }

    fn read(self, cpu: &CpuSnapshot) -> u16 {
        match self {
            Self::A => cpu.a.into(),
            Self::F => cpu.f.into(),
            Self::B => cpu.b.into(),
            Self::C => cpu.c.into(),
            Self::D => cpu.d.into(),
            Self::E => cpu.e.into(),
            Self::H => cpu.h.into(),
            Self::L => cpu.l.into(),
            Self::AF => u16::from_be_bytes([cpu.a, cpu.f]),
            Self::BC => u16::from_be_bytes([cpu.b, cpu.c]),
            Self::DE => u16::from_be_bytes([cpu.d, cpu.e]),
            Self::HL => u16::from_be_bytes([cpu.h, cpu.l]),
            Self::SP => cpu.sp,
            Self::PC => cpu.pc,
            Self::Ime => cpu.ime.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Register(Register),
    Address(u16),
    Indirect(Register),
}

impl Source {
    fn parse(input: &str) -> Result<Self, &'static str> {
        let name = input.trim().to_ascii_uppercase();
        if let Some(inner) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            let operand = inner.trim();
            if let Some(register) = Register::parse(operand).filter(|r| r.word()) {
                return Ok(Self::Indirect(register));
            }
            return hex_word(operand)
                .or_else(|| ports::address(operand))
                .map(Self::Address)
                .ok_or("Use a hex address or a register pair inside brackets.");
        }
        Register::parse(&name)
            .map(Self::Register)
            .or_else(|| ports::address(&name).map(Self::Address))
            .ok_or("Expected a register, I/O name or [address].")
    }

    fn limit(self) -> u16 {
        match self {
            Self::Register(r) if r.word() => u16::MAX,
            Self::Register(Register::Ime) => 1,
            _ => 0xff,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compare {
    Equal,
    Different,
    Less,
    More,
    AtMost,
    AtLeast,
}

impl Compare {
    fn split(input: &str) -> Option<(&str, Self, &str)> {
        for (op, cmp) in [
            ("==", Self::Equal),
            ("!=", Self::Different),
            ("<=", Self::AtMost),
            (">=", Self::AtLeast),
            ("=", Self::Equal),
            ("<", Self::Less),
            (">", Self::More),
        ] {
            if let Some((a, b)) = input.split_once(op) {
                return Some((a, cmp, b));
            }
        }
        None
    }

    fn matches(self, a: u16, b: u16) -> bool {
        match self {
            Self::Equal => a == b,
            Self::Different => a != b,
            Self::Less => a < b,
            Self::More => a > b,
            Self::AtMost => a <= b,
            Self::AtLeast => a >= b,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Test {
    source: Source,
    mask: u16,
    cmp: Compare,
    value: u16,
}

fn number(input: &str, limit: u16) -> Result<u16, &'static str> {
    let s = input.trim();
    let n = match s.strip_prefix('#') {
        Some(decimal) if decimal.bytes().all(|b| b.is_ascii_digit()) => decimal.parse::<u16>().ok(),
        _ => hex_word(s),
    }
    .ok_or("Enter a hex constant, or use # for decimal.")?;
    if n > limit {
        return Err(if limit == 1 {
            "IME is 0 or 1."
        } else {
            "This value must fit in one byte."
        });
    }
    Ok(n)
}

impl Test {
    fn parse(s: &str) -> Result<Self, &'static str> {
        let (input, cmp, rhs) = Compare::split(s).ok_or("Compare with =, !=, <, <=, > or >=.")?;
        let (name, mask) = input
            .split_once('&')
            .map_or((input, None), |(a, b)| (a, Some(b)));
        let source = Source::parse(name)?;
        let max = source.limit();
        let mask = mask.map_or(Ok(max), |s| number(s, max))?;
        let value = number(rhs, max)?;
        Ok(Self {
            source,
            mask,
            cmp,
            value,
        })
    }
}

impl Condition {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        if text.len() > 256 {
            return Err("Use at most 256 characters.");
        }
        let tests = text
            .split("&&")
            .map(Test::parse)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            text: text.into(),
            tests,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn matches(&self, gb: &GameBoy) -> bool {
        let view = gb.inspect();
        let cpu = view.cpu();
        self.tests.iter().all(|test| {
            let value = match test.source {
                Source::Register(reg) => reg.read(&cpu),
                Source::Address(addr) => view.peek(addr).into(),
                Source::Indirect(reg) => view.peek(reg.read(&cpu)).into(),
            };
            test.cmp.matches(value & test.mask, test.value)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{Cartridge, debug::Register as RegisterId};

    #[test]
    fn matches_registers_direct_and_indirect_bytes_and_io() {
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
        gb.edit().set_register(RegisterId::HL, 0xc001);
        gb.edit().set_register(RegisterId::AF, 0x3fa0);
        gb.edit().write(0xc001, 0x8c).unwrap();
        let line = gb.inspect().peek(0xff44);
        for c in [
            "A = $3F && f & 80 != 0",
            "AF == 3fa0 && HL >= 0xc001",
            "[$c001] < 90 && [hl] <= #140",
            " [HL] & 0f > 0b ",
            &format!("LY == #{line} && [rLY] = ${line:02x}"),
        ] {
            assert!(Condition::parse(c).unwrap().matches(&gb), "{c}");
        }
        assert!(!Condition::parse("[hl] < 8c").unwrap().matches(&gb));
        assert!(!Condition::parse("A = 3f && HL = 0").unwrap().matches(&gb));
    }

    #[test]
    fn rejects_ambiguous_and_out_of_range_edits() {
        for s in [
            "",
            "foo==1",
            "A>=",
            "A&&B",
            "A==100",
            "A=-1",
            "B=1 || C=2",
            "[HL] & 1ff = 1",
            "[HL=4",
            "[abcd] = #256",
            "IME=2",
            "[HL]==A+1",
            "B=#2 &&",
            "[10000]=0",
            "LY=123",
        ] {
            assert!(Condition::parse(s).is_err(), "{s}");
        }
    }
}
