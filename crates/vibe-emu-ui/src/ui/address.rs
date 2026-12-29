//! One hexadecimal input and display convention for debugger commands.
use std::ops::RangeInclusive;

fn strip_hex_prefix(input: &str) -> &str {
    input
        .strip_prefix('$')
        .or_else(|| input.strip_prefix("0x"))
        .or_else(|| input.strip_prefix("0X"))
        .unwrap_or(input)
}

fn hex(input: &str, digits: usize) -> Option<u16> {
    let hex = strip_hex_prefix(input.trim());
    if hex.len() > digits || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(hex, 16).ok()
}

pub(crate) fn hex_word(input: &str) -> Option<u16> {
    hex(input, 4)
}

pub(crate) fn hex_byte(input: &str) -> Option<u8> {
    hex(input, 2).map(|value| value as u8)
}

/// Parse the same byte pairs that Copy Bytes puts on the clipboard.
/// A lone nibble is a single value. Don't pad odd-length sequences or
/// skip empty comma-separated fields, both can shift the remaining bytes.
pub(crate) fn hex_bytes(input: &str) -> Option<Vec<u8>> {
    if let Some(byte) = hex_byte(input) {
        return Some(vec![byte]);
    }
    let mut bytes = Vec::new();
    for group in input.split(',') {
        if group.trim().is_empty() {
            return None;
        }
        for word in group.split_whitespace() {
            let digits = strip_hex_prefix(word);
            if digits.is_empty() || !digits.is_ascii() || !digits.len().is_multiple_of(2) {
                return None;
            }
            for pair in digits.as_bytes().as_chunks::<2>().0 {
                let high = char::from(pair[0]).to_digit(16)?;
                let low = char::from(pair[1]).to_digit(16)?;
                bytes.push(((high << 4) | low) as u8);
            }
        }
    }
    Some(bytes)
}

pub(crate) fn address(text: &str) -> Option<u16> {
    hex_word(text).or_else(|| super::ports::address(text))
}

pub(crate) fn address_range(input: &str) -> Option<RangeInclusive<u16>> {
    let (a, b) = input.split_once('-').unwrap_or((input, input));
    let (a, b) = (address(a)?, address(b)?);
    (a <= b).then_some(a..=b)
}

pub(crate) fn address_label(range: &RangeInclusive<u16>) -> String {
    let (a, b) = (range.start(), range.end());
    if a == b {
        format!("{a:04X}")
    } else {
        format!("{a:04X}-{b:04X}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_sequences_accept_copied_and_compact_bytes_without_padding_partial_values() {
        for text in [
            "3E 2A C9",
            "$3e, $2A, 0Xc9",
            "3e2AC9",
            "0x3e2a\n\tc9",
            "  3e,2a c9 ",
        ] {
            assert_eq!(hex_bytes(text).unwrap(), [0x3e, 42, 0xc9]);
        }
        for text in [
            "", "   ", "100", "GG", "-1", "FF 1", "0x", "00, ,12", "12,", ",34", "??", "円", "$$A",
        ] {
            assert_eq!(hex_bytes(text), None, "{text:?}");
        }
        assert_eq!(hex_bytes("$a").unwrap(), [10]);
    }

    #[test]
    fn hexadecimal_inputs_and_io_aliases_round_trip() {
        for input in ["FF1a", "$ff1a", "0xFF1A", " 0Xff1A ", "NR30", "rNR30"] {
            assert_eq!(address(input), Some(0xff1a));
        }
        for input in ["FF", "$Ff", "0xFF", "0Xff"] {
            assert_eq!(hex_byte(input), Some(255));
        }
        for input in ["", "$", "0x", "$$01", "0x+1", "0xfff", "001", "100"] {
            assert_eq!(hex_byte(input), None);
        }
        for range in [0..=0, 0..=0xffff, 0xff10..=0xff14] {
            assert_eq!(address_range(&address_label(&range)), Some(range));
        }
    }

    #[test]
    fn address_filter_accepts_hex_and_rejects_reversed_ranges() {
        assert_eq!(address_range(" $ff41 "), Some(0xff41..=0xff41));
        assert_eq!(address_range("rSCY-SCX"), Some(0xff42..=0xff43));
        assert_eq!(address_range("0xc000 - $C0ff"), Some(0xc000..=0xc0ff));
        for input in ["", "z", "10000", "ff10-ff01", "1-2-3"] {
            assert!(address_range(input).is_none());
        }
    }
}
