//! Game Boy I/O names shared by address entry, disassembly and bus events.
//! Only name single registers, so each spelling maps back to one address.
pub fn name(addr: u16) -> Option<&'static str> {
    Some(match addr {
        0xff00 => "JOYP",
        0xff01 => "SB",
        0xff02 => "SC",
        0xff04 => "DIV",
        0xff05 => "TIMA",
        0xff06 => "TMA",
        0xff07 => "TAC",
        0xff0f => "IF",
        0xff10 => "NR10",
        0xff11 => "NR11",
        0xff12 => "NR12",
        0xff13 => "NR13",
        0xff14 => "NR14",
        0xff16 => "NR21",
        0xff17 => "NR22",
        0xff18 => "NR23",
        0xff19 => "NR24",
        0xff1a => "NR30",
        0xff1b => "NR31",
        0xff1c => "NR32",
        0xff1d => "NR33",
        0xff1e => "NR34",
        0xff20 => "NR41",
        0xff21 => "NR42",
        0xff22 => "NR43",
        0xff23 => "NR44",
        0xff24 => "NR50",
        0xff25 => "NR51",
        0xff26 => "NR52",
        0xff40 => "LCDC",
        0xff41 => "STAT",
        0xff42 => "SCY",
        0xff43 => "SCX",
        0xff44 => "LY",
        0xff45 => "LYC",
        0xff46 => "DMA",
        0xff47 => "BGP",
        0xff48 => "OBP0",
        0xff49 => "OBP1",
        0xff4a => "WY",
        0xff4b => "WX",
        0xff4d => "KEY1",
        0xff4f => "VBK",
        0xff50 => "BOOT",
        0xff51 => "HDMA1",
        0xff52 => "HDMA2",
        0xff53 => "HDMA3",
        0xff54 => "HDMA4",
        0xff55 => "HDMA5",
        0xff56 => "RP",
        0xff68 => "BCPS",
        0xff69 => "BCPD",
        0xff6a => "OCPS",
        0xff6b => "OCPD",
        0xff6c => "OPRI",
        0xff70 => "SVBK",
        0xffff => "IE",
        0xff76 => "PCM12",
        0xff77 => "PCM34",
        _ => return None,
    })
}

/// Accept the names in the viewer as well as hardware.inc-style rSCX.
/// Check the full name first because RP itself starts with R.
pub fn address(text: &str) -> Option<u16> {
    let input = text.trim();
    if input.len() < 2 || input.len() > 6 {
        return None;
    }
    let short = input.strip_prefix(['r', 'R']).unwrap_or(input);
    (0xff00..=0xff7f).chain([0xffff]).find(|&addr| {
        name(addr).is_some_and(|n| n.eq_ignore_ascii_case(input) || n.eq_ignore_ascii_case(short))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_names_round_trip_with_and_without_the_assembly_prefix() {
        for addr in 0xff00..=0xffff {
            if let Some(n) = name(addr) {
                assert_eq!(address(n), Some(addr));
                assert_eq!(address(&format!("r{n}")), Some(addr));
            }
        }
        assert_eq!(address(" scx "), Some(0xff43));
        for other in ["r", "rSCXX", "UI", "C000", "OP", "LCD", "$FF41"] {
            assert_eq!(address(other), None);
        }
    }
}
