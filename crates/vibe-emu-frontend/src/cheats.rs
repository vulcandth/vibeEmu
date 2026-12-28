//! The two players share grouping, validation and disk format. Libretro uses
//! the same group parser and lets its host own the list.

use vibe_emu_core::cheats::CheatCode;

#[cfg(feature = "cheat-files")]
mod library;
#[cfg(feature = "cheat-files")]
pub use library::*;

/// A pasted group is all-or-nothing. RetroArch joins codes with `+`.
pub fn parse_group(input: &str) -> Result<Vec<CheatCode>, String> {
    if input.len() > 4096 {
        return Err("The code is too long.".into());
    }
    if input.trim().is_empty() {
        return Err("Enter a Game Genie or GameShark code.".into());
    }
    let mut codes = Vec::new();
    for group in input.split('+') {
        if group.trim().is_empty() {
            return Err("Enter a code on each side of +.".into());
        }
        for word in group.split_whitespace() {
            if codes.len() == 64 {
                return Err("Use up to 64 codes per cheat.".into());
            }
            let code = word.parse::<CheatCode>().map_err(|e| {
                if codes.is_empty() {
                    e.to_string()
                } else {
                    format!("Code {}. {e}", codes.len() + 1)
                }
            })?;
            codes.push(code);
        }
    }
    Ok(codes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_groups_are_validated_as_a_unit() {
        let codes = parse_group("  12a-bcf + 01ff23c1\r\n\t911100d0  ").unwrap();
        assert_eq!(codes.len(), 3);
        assert_eq!(codes[0].to_string(), "12A-BCF");
        assert_eq!(codes[2].bank(), Some(1));
        for s in [
            "",
            "   ",
            "010020c0+",
            "+010020c0",
            "010020c0 + + 010020c0",
            "010020c0 bad",
        ] {
            assert!(parse_group(s).is_err());
        }
        assert!(parse_group(&"010020c0 ".repeat(64)).is_ok());
        assert!(parse_group(&"010020c0 ".repeat(65)).is_err());
        assert!(parse_group(&" ".repeat(4097)).is_err());
    }
}
