use super::*;
use crate::{Model, hardware::CgbRevision, save_state::test_bytes};

#[test]
fn text_matches_json_for_unicode_and_every_ascii_control() {
    let mut title = String::from("Pokémon / 金銀 🎮 \"\\");
    title.extend('\0'..='\x1f');
    let encoded = test_bytes(&title);
    assert_eq!(encoded, serde_json::to_vec(&title).unwrap());
    assert_eq!(decode::<String>(&encoded).unwrap(), title);
    assert_eq!(
        decode::<String>(br#"  "\u00e9\/\ud83c\udfae"  "#).unwrap(),
        "é/🎮"
    );
    let bad: &[&[u8]] = &[
        b"\"\xff\"",
        b"\"no end",
        b"\"abc\\",
        b"\"\t\"",
        br#""\x00""#,
        br#""\u12""#,
        br#""\u00g0""#,
        br#""\udc00""#,
        br#""\ud800""#,
        br#""\ud800\u0041""#,
        "\"\\u000日\"".as_bytes(),
    ];
    for bytes in bad {
        assert!(decode::<String>(bytes).is_err(), "{bytes:?}");
    }
}

#[test]
fn numbers_preserve_float_bits_and_check_integer_limits() {
    for value in [
        0.0,
        -0.0,
        f32::MIN,
        f32::MAX,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        0.999958,
    ] {
        let encoded = test_bytes(&value);
        assert_eq!(decode::<f32>(&encoded).unwrap().to_bits(), value.to_bits());
        assert_eq!(
            serde_json::from_slice::<f32>(&encoded).unwrap().to_bits(),
            value.to_bits()
        );
    }
    assert_eq!(decode::<f32>(b"\n-1.23E+3\r").unwrap(), -1230.0);
    assert_eq!(decode::<f32>(b"1e-2").unwrap(), 0.01);
    for input in [
        "NaN", "-inf", ".", "1.", "+2", "1e", "1E-", "1e300", "1a", "01", "-01",
    ] {
        assert!(decode::<f32>(input.as_bytes()).is_err(), "{input}");
    }
    assert_eq!(
        decode::<u64>(u64::MAX.to_string().as_bytes()).unwrap(),
        u64::MAX
    );
    assert_eq!(decode::<i32>(b"-2147483648").unwrap(), i32::MIN);
    for n in ["256", "-1", "127.0", "001", "1e2"] {
        assert!(decode::<u8>(n.as_bytes()).is_err(), "{n}");
    }
}

#[test]
fn enum_shape_and_field_names_are_unambiguous() {
    let model = Model::Cgb(CgbRevision::RevD);
    let bytes = test_bytes(&model);
    assert_eq!(bytes, br#"{"Cgb":"RevD"}"#);
    assert_eq!(decode::<Model>(&bytes).unwrap(), model);
    for invalid in [
        r#""Cgb""#,
        r#""Unknown""#,
        r#"{"Cgb":"RevF"}"#,
        r#"{"Mgb":true}"#,
        r#"{"Dmg":"RevA","Dmg":"RevB"}"#,
    ] {
        assert!(decode::<Model>(invalid.as_bytes()).is_err(), "{invalid}");
    }

    struct Record {
        current: Option<u8>,
        required: u16,
    }
    state_fields!(Record { current | "old" = default, required });
    let record: Record = decode(br#"{"old":31,"req\u0075ired":4}"#).unwrap();
    assert_eq!(test_bytes(&record), br#"{"current":31,"required":4}"#);
    assert!(
        decode::<Record>(br#"{"required":0}"#)
            .unwrap()
            .current
            .is_none()
    );
    for invalid in [
        r#"{}"#,
        r#"{"required":1,"required":2}"#,
        r#"{"current":null,"old":1,"required":3}"#,
        r#"{"required":1,}"#,
    ] {
        assert!(decode::<Record>(invalid.as_bytes()).is_err(), "{invalid}");
    }
}

#[test]
fn unknown_fields_obey_json_syntax_and_nesting_bound() {
    struct Record {
        known: bool,
    }
    state_fields!(Record { known });
    let input = br#"{"future": [true, false, null, "text", {}, [], {"x":-0.1e+7}], "known":true}"#;
    assert!(decode::<Record>(input).unwrap().known);
    for extra in ["[1,]", "[,]", r#"{"x" 3}"#, "1.", "nul", "truth", "-"] {
        let bytes = format!(r#"{{"known":false,"extra":{extra}}}"#);
        assert!(decode::<Record>(bytes.as_bytes()).is_err(), "{extra}");
    }
    for (depth, valid) in [(31, true), (32, false), (4096, false)] {
        let nested = format!(
            r#"{{"known":false,"extra":{}0{}}}"#,
            "[".repeat(depth),
            "]".repeat(depth)
        );
        assert_eq!(decode::<Record>(nested.as_bytes()).is_ok(), valid);
    }
}

#[test]
fn vectors_share_the_allocation_budget_and_fixed_arrays_require_exact_lengths() {
    let mut input = Reader {
        rest: "[[1,2],[3,4]]",
        allocation_left: 12,
    };
    assert!(<(Vec<u32>, Vec<u32>)>::read(&mut input).is_err());
    assert_eq!(input.allocation_left, 0);
    let values: [[u8; 2]; 2] = decode(b"[[1,2],[3,4]]").unwrap();
    assert_eq!(values, [[1, 2], [3, 4]]);
    assert!(decode::<[[u8; 2]; 2]>(b"[[1,2],[3]]").is_err());
    assert!(decode::<[[u8; 2]; 2]>(b"[[1,2],[3,4,5]]").is_err());
}
