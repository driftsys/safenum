//! The `serde` feature against two real formats, JSON for the text and
//! Postcard for the binary, and against the minimal format of
//! `common/wire.rs`, which shows what each type hands to a format.
#![cfg(feature = "serde")]

#[allow(
    dead_code,
    reason = "the quiet form is for the proofs and the link check"
)]
#[path = "common/wire.rs"]
mod wire;

use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64};
use wire::{Wire, from_wire, to_wire};

/// JSON and back, Postcard and back.
fn round_trip<T>(value: T) -> (String, Vec<u8>)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + core::fmt::Debug,
{
    let json = serde_json::to_string(&value).unwrap();
    assert_eq!(serde_json::from_str::<T>(&json).unwrap(), value, "{json}");
    let bytes = postcard::to_allocvec(&value).unwrap();
    assert_eq!(postcard::from_bytes::<T>(&bytes).unwrap(), value);
    (json, bytes)
}

#[test]
fn decimal_is_its_text_in_json() {
    let (json, _) = round_trip(Dec32::<2>::from_raw(-1234));
    assert_eq!(json, "\"-12.34\"");
    let (json, _) = round_trip(Dec32::<2>::from_raw(5));
    assert_eq!(json, "\"0.05\"");
    let (json, _) = round_trip(Dec32::<0>::from_raw(7));
    assert_eq!(json, "\"7\"");
    let (json, _) = round_trip(Dec64::<3>::from_raw(-12_345_678_901_500));
    assert_eq!(json, "\"-12345678901.500\"");
    let (json, _) = round_trip(Dec64::<18>::MIN);
    assert_eq!(json, "\"-9.223372036854775808\"");
}

#[test]
fn decimal_is_its_raw_integer_in_postcard() {
    // Postcard writes an integer as a zigzag varint: -1234 is 2467.
    let (_, bytes) = round_trip(Dec32::<2>::from_raw(-1234));
    assert_eq!(bytes, postcard::to_allocvec(&-1234i32).unwrap());
    assert_eq!(bytes, [0xA3, 0x13]);
    let (_, bytes) = round_trip(Dec64::<3>::from_raw(-12_345_678_901_500));
    assert_eq!(
        bytes,
        postcard::to_allocvec(&-12_345_678_901_500i64).unwrap()
    );
}

#[test]
fn binary_is_its_raw_integer_in_both() {
    let (json, bytes) = round_trip(Fx32::<16>::from_raw(98_304)); // 1.5
    assert_eq!(json, "98304");
    assert_eq!(bytes, postcard::to_allocvec(&98_304i32).unwrap());
    let (json, bytes) = round_trip(Fx32::<16>::from_raw(-1));
    assert_eq!(json, "-1");
    assert_eq!(bytes, [0x01]);
    let (json, bytes) = round_trip(Fx64::<32>::from_raw(-6_442_450_944)); // -1.5
    assert_eq!(json, "-6442450944");
    assert_eq!(bytes, postcard::to_allocvec(&-6_442_450_944i64).unwrap());
    let (json, _) = round_trip(Fx64::<62>::MIN);
    assert_eq!(json, "-9223372036854775808");
}

#[test]
fn extremes_survive() {
    for raw in [i32::MIN, -1, 0, 1, i32::MAX] {
        round_trip(Dec32::<0>::from_raw(raw));
        round_trip(Dec32::<9>::from_raw(raw));
        round_trip(Fx32::<0>::from_raw(raw));
        round_trip(Fx32::<30>::from_raw(raw));
    }
    for raw in [i64::MIN, -1, 0, 1, i64::MAX] {
        round_trip(Dec64::<0>::from_raw(raw));
        round_trip(Dec64::<18>::from_raw(raw));
        round_trip(Fx64::<0>::from_raw(raw));
        round_trip(Fx64::<62>::from_raw(raw));
    }
}

/// The three refusals of `parse`, with their reasons in the error.
#[test]
fn a_refused_text_is_an_error_with_its_reason() {
    let error = |json: &str| {
        serde_json::from_str::<Dec32<2>>(json)
            .unwrap_err()
            .to_string()
    };
    assert!(error("\"1.234\"").starts_with("more fractional digits than the format holds"));
    assert!(error("\"21474836.48\"").starts_with("decimal out of range"));
    assert!(error("\"1e3\"").starts_with("invalid decimal syntax"));
    assert!(error("\"\"").starts_with("invalid decimal syntax"));
    assert!(error("\" 1\"").starts_with("invalid decimal syntax"));
    assert_eq!(
        serde_json::from_str::<Dec32<2>>("\"21474836.47\"").unwrap(),
        Dec32::MAX
    );

    let error = |json: &str| {
        serde_json::from_str::<Dec64<3>>(json)
            .unwrap_err()
            .to_string()
    };
    assert!(error("\"0.0001\"").starts_with("more fractional digits than the format holds"));
    assert!(error("\"9223372036854775.808\"").starts_with("decimal out of range"));
    assert!(error("\"+1\"").starts_with("invalid decimal syntax"));
}

/// A decimal written as a JSON number would be read through a float, or
/// would hide its scale: only the text is accepted.
#[test]
fn a_decimal_is_not_read_from_a_number() {
    let error = serde_json::from_str::<Dec32<2>>("12.34")
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(
            "invalid type: floating point `12.34`, expected a decimal number with at most 2 fractional digits, as text"
        ),
        "{error}"
    );
    let error = serde_json::from_str::<Dec32<2>>("12")
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("invalid type: integer `12`, expected a decimal number"),
        "{error}"
    );
    let error = serde_json::from_str::<Dec64<18>>("1")
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(
            "invalid type: integer `1`, expected a decimal number with at most 18 fractional digits, as text"
        ),
        "{error}"
    );
}

/// A binary value is an integer of its width: a text, a fraction or an
/// integer that does not fit is refused.
#[test]
fn a_binary_value_is_read_from_its_integer_only() {
    assert!(serde_json::from_str::<Fx32<16>>("\"1.5\"").is_err());
    assert!(serde_json::from_str::<Fx32<16>>("1.5").is_err());
    assert!(serde_json::from_str::<Fx32<16>>("2147483648").is_err());
    assert_eq!(
        serde_json::from_str::<Fx32<16>>("2147483647").unwrap(),
        Fx32::MAX
    );
    assert!(serde_json::from_str::<Fx64<32>>("9223372036854775808").is_err());
    assert!(serde_json::from_str::<Fx64<32>>("\"1\"").is_err());
}

/// In a struct, as a configuration file carries them.
#[test]
fn inside_a_struct() {
    #[derive(Debug, PartialEq)]
    struct Limits {
        high: Dec32<1>,
        gain: Fx32<16>,
    }
    // Written by hand: the crate has no derive macro among its test tools.
    impl serde::Serialize for Limits {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeStruct;
            let mut out = s.serialize_struct("Limits", 2)?;
            out.serialize_field("high", &self.high)?;
            out.serialize_field("gain", &self.gain)?;
            out.end()
        }
    }
    let limits = Limits {
        high: Dec32::from_raw(1305),
        gain: Fx32::from_raw(6554),
    };
    assert_eq!(
        serde_json::to_string(&limits).unwrap(),
        r#"{"high":"130.5","gain":6554}"#
    );
    let map: std::collections::BTreeMap<String, Dec32<1>> =
        serde_json::from_str(r#"{"high":"130.5","low":"-40.0"}"#).unwrap();
    assert_eq!(map["high"], limits.high);
    assert_eq!(map["low"], Dec32::from_raw(-400));
}

/// What each type hands to a format, without a format's own encoding in
/// between, and without an allocation.
#[test]
fn the_wire_form_of_each_type() {
    let x = Dec32::<2>::from_raw(-1234);
    assert_eq!(to_wire(&x, true).unwrap().as_str(), Some("-12.34"));
    assert_eq!(to_wire(&x, false), Ok(Wire::I32(-1234)));
    let x = Dec64::<2>::from_raw(-1234);
    assert_eq!(to_wire(&x, true).unwrap().as_str(), Some("-12.34"));
    assert_eq!(to_wire(&x, false), Ok(Wire::I64(-1234)));
    let x = Fx32::<16>::from_raw(-1234);
    assert_eq!(to_wire(&x, true), Ok(Wire::I32(-1234)));
    assert_eq!(to_wire(&x, false), Ok(Wire::I32(-1234)));
    let x = Fx64::<16>::from_raw(-1234);
    assert_eq!(to_wire(&x, true), Ok(Wire::I64(-1234)));
    assert_eq!(to_wire(&x, false), Ok(Wire::I64(-1234)));
}

/// Each type reads its own wire form and refuses the others.
#[test]
fn the_wire_form_is_read_back_and_no_other() {
    let text = Wire::text("-12.34").unwrap();
    assert_eq!(from_wire(&text, true), Ok(Dec32::<2>::from_raw(-1234)));
    assert_eq!(from_wire(&text, true), Ok(Dec64::<2>::from_raw(-1234)));
    assert!(from_wire::<Dec32<2>>(&text, false).is_err());
    assert!(from_wire::<Dec64<2>>(&text, false).is_err());
    assert!(from_wire::<Fx32<16>>(&text, true).is_err());
    assert!(from_wire::<Fx64<16>>(&text, false).is_err());

    let int = Wire::I32(-1234);
    assert_eq!(from_wire(&int, false), Ok(Dec32::<2>::from_raw(-1234)));
    assert!(from_wire::<Dec32<2>>(&int, true).is_err());
    assert_eq!(from_wire(&int, true), Ok(Fx32::<16>::from_raw(-1234)));
    assert_eq!(from_wire(&int, false), Ok(Fx32::<16>::from_raw(-1234)));
    // An i32 widens to an i64 exactly; the converse is refused out of range.
    assert_eq!(from_wire(&int, false), Ok(Dec64::<2>::from_raw(-1234)));
    assert_eq!(from_wire(&int, true), Ok(Fx64::<16>::from_raw(-1234)));
    let wide = Wire::I64(1 << 31);
    assert!(from_wire::<Fx32<16>>(&wide, true).is_err());
    assert!(from_wire::<Dec32<2>>(&wide, false).is_err());
    assert_eq!(from_wire(&Wire::I64(7), false), Ok(Dec32::<2>::from_raw(7)));

    // The reasons of `ParseDecError`, as the format receives them.
    let reason = |text: &str| {
        let wire = Wire::text(text).unwrap();
        let error = from_wire::<Dec32<2>>(&wire, true).unwrap_err();
        error.message().to_string()
    };
    assert_eq!(
        reason("1.234"),
        "more fractional digits than the format holds"
    );
    assert_eq!(reason("21474836.48"), "decimal out of range");
    assert_eq!(reason("x"), "invalid decimal syntax");
}

fn any_raw() -> impl Strategy<Value = i32> {
    prop_oneof![any::<i32>(), -1000i32..1000]
}

fn any_raw64() -> impl Strategy<Value = i64> {
    prop_oneof![
        any::<i64>(),
        -1000i64..1000,
        any::<i32>().prop_map(i64::from)
    ]
}

/// The oracle: every value survives both formats, the JSON of a decimal is
/// its `Display` text in quotes, the JSON of a binary value is its raw
/// integer, and Postcard holds the raw integer for all four.
macro_rules! formats {
    ($name:ident, $d:literal, $f:literal, $wide_d:literal, $wide_f:literal) => {
        mod $name {
            use super::*;

            proptest! {
                #[test]
                fn dec32(raw in any_raw()) {
                    let x = Dec32::<$d>::from_raw(raw);
                    let (json, bytes) = round_trip(x);
                    prop_assert_eq!(json, format!("\"{x}\""));
                    prop_assert_eq!(bytes, postcard::to_allocvec(&raw).unwrap());
                    prop_assert_eq!(to_wire(&x, false), Ok(Wire::I32(raw)));
                    prop_assert_eq!(from_wire(&to_wire(&x, true).unwrap(), true), Ok(x));
                }

                #[test]
                fn dec64(raw in any_raw64()) {
                    let x = Dec64::<$wide_d>::from_raw(raw);
                    let (json, bytes) = round_trip(x);
                    prop_assert_eq!(json, format!("\"{x}\""));
                    prop_assert_eq!(bytes, postcard::to_allocvec(&raw).unwrap());
                    prop_assert_eq!(to_wire(&x, false), Ok(Wire::I64(raw)));
                    prop_assert_eq!(from_wire(&to_wire(&x, true).unwrap(), true), Ok(x));
                }

                #[test]
                fn fx32(raw in any_raw()) {
                    let x = Fx32::<$f>::from_raw(raw);
                    let (json, bytes) = round_trip(x);
                    prop_assert_eq!(json, raw.to_string());
                    prop_assert_eq!(bytes, postcard::to_allocvec(&raw).unwrap());
                    prop_assert_eq!(to_wire(&x, true), Ok(Wire::I32(raw)));
                }

                #[test]
                fn fx64(raw in any_raw64()) {
                    let x = Fx64::<$wide_f>::from_raw(raw);
                    let (json, bytes) = round_trip(x);
                    prop_assert_eq!(json, raw.to_string());
                    prop_assert_eq!(bytes, postcard::to_allocvec(&raw).unwrap());
                    prop_assert_eq!(to_wire(&x, true), Ok(Wire::I64(raw)));
                }

                /// Any text: JSON gives the value or the refusal of `parse`.
                #[test]
                fn text(text in "-?[0-9]{0,12}(\\.[0-9]{0,11})?|[-+0-9.e ]{0,6}") {
                    let json = format!("\"{text}\"");
                    let got = serde_json::from_str::<Dec32<$d>>(&json);
                    match Dec32::<$d>::parse(&text) {
                        Ok(value) => prop_assert_eq!(got.unwrap(), value),
                        Err(reason) => {
                            let error = got.unwrap_err().to_string();
                            prop_assert!(error.starts_with(&reason.to_string()), "{}", error);
                        }
                    }
                    let got = serde_json::from_str::<Dec64<$wide_d>>(&json);
                    match Dec64::<$wide_d>::parse(&text) {
                        Ok(value) => prop_assert_eq!(got.unwrap(), value),
                        Err(reason) => {
                            let error = got.unwrap_err().to_string();
                            prop_assert!(error.starts_with(&reason.to_string()), "{}", error);
                        }
                    }
                }
            }
        }
    };
}
formats!(formats_low, 0u32, 0u32, 0u32, 0u32);
formats!(formats_work, 2u32, 16u32, 4u32, 32u32);
formats!(formats_high, 9u32, 30u32, 18u32, 62u32);

/// The grid: every `D` and every `F`, on the edges of the range.
fn dec32_chk<const D: u32>() {
    for raw in [
        i32::MIN,
        i32::MIN + 1,
        -10,
        -1,
        0,
        1,
        9,
        10,
        99_999,
        i32::MAX,
    ] {
        let x = Dec32::<D>::from_raw(raw);
        let (json, _) = round_trip(x);
        assert_eq!(json, format!("\"{x}\""), "D={D}");
        assert_eq!(to_wire(&x, false), Ok(Wire::I32(raw)));
    }
}
fn fx32_chk<const F: u32>() {
    for raw in [i32::MIN, -1, 0, 1, 1 << 16, i32::MAX] {
        let (json, _) = round_trip(Fx32::<F>::from_raw(raw));
        assert_eq!(json, raw.to_string(), "F={F}");
    }
}
fn dec64_chk<const D: u32>() {
    for raw in [
        i64::MIN,
        i64::MIN + 1,
        -10,
        -1,
        0,
        1,
        9,
        10,
        1 << 40,
        i64::MAX,
    ] {
        let x = Dec64::<D>::from_raw(raw);
        let (json, _) = round_trip(x);
        assert_eq!(json, format!("\"{x}\""), "D={D}");
        assert_eq!(to_wire(&x, false), Ok(Wire::I64(raw)));
    }
}
fn fx64_chk<const F: u32>() {
    for raw in [i64::MIN, -1, 0, 1, 1 << 40, i64::MAX] {
        let (json, _) = round_trip(Fx64::<F>::from_raw(raw));
        assert_eq!(json, raw.to_string(), "F={F}");
    }
}
macro_rules! each { ($f:ident, [$($a:literal),*]) => { $( $f::<$a>(); )* }; }

#[test]
fn grid_serde() {
    each!(dec32_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    each!(
        fx32_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(
        dec64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    each!(
        fx64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

/// Exhaustive on a small range: every 16-bit raw value of the four types,
/// through both forms of the wire format.
#[test]
fn every_small_value_survives() {
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        for human in [true, false] {
            let x = Dec32::<2>::from_raw(raw);
            assert_eq!(from_wire(&to_wire(&x, human).unwrap(), human), Ok(x));
            let x = Dec64::<2>::from_raw(raw as i64);
            assert_eq!(from_wire(&to_wire(&x, human).unwrap(), human), Ok(x));
            let x = Fx32::<8>::from_raw(raw);
            assert_eq!(from_wire(&to_wire(&x, human).unwrap(), human), Ok(x));
            let x = Fx64::<8>::from_raw(raw as i64);
            assert_eq!(from_wire(&to_wire(&x, human).unwrap(), human), Ok(x));
        }
    }
}
