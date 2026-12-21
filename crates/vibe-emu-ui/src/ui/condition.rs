//! Compile a small, side-effect-free breakpoint predicate on the UI thread.
//! The worker evaluates it only at a matching pre-instruction boundary.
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
            if let Some(addr) = ports::address(operand) {
                return Ok(Self::Address(addr));
            }
            return number(operand, u16::MAX).map(Self::Address);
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

// The editor evaluates unsigned integers, without a source file, charmap
// or assembler settings. Use the integer prefixes from RGBASM 1.0.4:
// https://rgbds.gbdev.io/docs/v1.0.4/rgbasm.5#Numeric_literals
fn number(input: &str, limit: u16) -> Result<u16, &'static str> {
    let input = input.trim();
    let (base, digits) = match input.as_bytes() {
        [b'$', ..] => (16, &input[1..]),
        [b'%', ..] => (2, &input[1..]),
        [b'&', ..] => (8, &input[1..]),
        [b'0', b'x' | b'X', ..] => (16, &input[2..]),
        [b'0', b'b' | b'B', ..] => (2, &input[2..]),
        [b'0', b'o' | b'O', ..] => (8, &input[2..]),
        _ => (10, input),
    };
    if digits.is_empty() || digits.starts_with('_') {
        return Err("Expected a digit.");
    }
    let mut n = 0u16;
    for c in digits.chars().filter(|&c| c != '_') {
        let digit = c.to_digit(base).ok_or(match base {
            2 => "Binary digits must be 0 or 1.",
            8 => "Octal digits must be 0 through 7.",
            16 => "Expected a hexadecimal digit.",
            _ => "Expected a decimal digit. Use $ for hexadecimal.",
        })? as u16;
        n = n
            .checked_mul(base as u16)
            .and_then(|n| n.checked_add(digit))
            .filter(|&n| n <= limit)
            .ok_or(match limit {
                1 => "IME is 0 or 1.",
                255 => "This value must fit in one byte.",
                _ => "This value must fit in two bytes.",
            })?;
    }
    Ok(n)
}

impl Test {
    fn parse(s: &str) -> Result<Self, &'static str> {
        let (input, cmp, rhs) = Compare::split(s).ok_or("Compare with =, !=, <, <=, > or >=.")?;
        // In [&123] & &17, only the first ampersand after ] is a mask.
        let start = input.find(']').map_or(0, |i| i + 1);
        let (name, mask) = match input[start..].find('&') {
            Some(i) => (&input[..start + i], Some(&input[start + i + 1..])),
            None => (input, None),
        };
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
            "A = $3F && f & $80 != 0",
            "AF == $3fa0 && HL >= 0xc001",
            "[$c001] < $90 && [hl] <= 140",
            " [HL] & $0f > $0b ",
            "[49_153] = 140 && [&140001] & &17 = 12",
            "[%1100_0000_0000_0001] = $8c",
            &format!("LY == {line} && [rLY] = ${line:02x}"),
        ] {
            assert!(Condition::parse(c).unwrap().matches(&gb), "{c}");
        }
        assert!(!Condition::parse("[hl] < $8c").unwrap().matches(&gb));
        assert!(!Condition::parse("A = $3f && HL = 0").unwrap().matches(&gb));
    }

    #[test]
    fn documented_bases_masks_and_comparisons_are_unambiguous() {
        let mut gb = GameBoy::default();
        gb.edit().set_register(RegisterId::AF, 0x1380);
        for expr in [
            "A = 19",
            "A == $13",
            "A = 0x13",
            "A = 019",
            "A = %0001_0011",
            "A = 0B10011",
            "A = &23",
            "A = 0o23",
            "A != 13",
            "A & %11 = 3 && F & $80 != 0",
            "AF & $FF00 >= $1300",
            "A < 20 && A <= 19 && A > 18 && A >= 19",
        ] {
            assert!(Condition::parse(expr).unwrap().matches(&gb), "{expr}");
        }
        assert!(!Condition::parse("A = 13").unwrap().matches(&gb));
        assert!(!Condition::parse("A = 19 && F = 00").unwrap().matches(&gb));
        gb.edit().set_register(RegisterId::AF, 0x0d00);
        assert!(Condition::parse("A = 13 && A == $0D").unwrap().matches(&gb));
    }

    #[test]
    fn integer_literals_have_the_same_meaning_in_addresses_masks_and_values() {
        for text in ["13", "1_3", "$d", "0XD", "%1101", "0b11_01", "&15", "0O15"] {
            let test = Test::parse(&format!("[{text}] & {text} = {text}")).unwrap();
            assert_eq!(test.source, Source::Address(13));
            assert_eq!((test.mask, test.value), (13, 13));
        }
        assert_eq!(
            Test::parse("[1234]=0").unwrap().source,
            Source::Address(1234)
        );
        assert_eq!(
            Test::parse("[$1234]=0").unwrap().source,
            Source::Address(0x1234)
        );
        assert_eq!(Test::parse("LY=123").unwrap().value, 123);
        assert_eq!(Test::parse("PC=65535").unwrap().value, u16::MAX);
        assert_eq!(Test::parse("A=255").unwrap().value, 255);
    }

    #[test]
    fn rejects_ambiguous_and_out_of_range_edits() {
        for s in [
            "",
            "foo==1",
            "A>=",
            "A&&B",
            "A==256",
            "A=-1",
            "B=1 || C=2",
            "B | $80 = $80",
            "[$ff44] = 1 + 2",
            "[42a] = $01",
            "[HL] & $1ff = 1",
            "[HL=4",
            "[$abcd] = 256",
            "IME=2",
            "[HL]==A+1",
            "B=2 &&",
            "A=#13",
            "[65536]=0",
            "[&123] & 256 = 0",
            "LY=$123",
            "A=ff",
            "A=0x",
            "A=$",
            "A=%",
            "A=#",
            "A=0b2",
            "A=&8",
            "A=1.0",
            "A=_13",
            "A=0x_13",
            "A=1 3",
            "A=$ø",
            "A=1_2_345_678_912",
            "PC=$10000",
        ] {
            assert!(Condition::parse(s).is_err(), "{s}");
        }
    }
}
