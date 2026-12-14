//! `Serialize` and `Deserialize` for the numeric types, behind the `serde`
//! feature.
//!
//! A decimal value is its exact text in a human-readable format (`"12.34"`
//! in JSON) and its raw integer in a binary one. A binary value is its raw
//! integer in both: its decimal text would be a rounding, and a rounding
//! takes a mode that a data format cannot carry.
//!
//! Nothing here allocates: the text is written through `collect_str`, and
//! read from the `&str` the format hands over.

use core::fmt;
use core::marker::PhantomData;

use ::serde::de::{Deserialize, Deserializer, Error, Visitor};
use ::serde::ser::{Serialize, Serializer};

use crate::{Dec32, Dec64, Fx32, Fx64};

/// Reads a decimal type from text, with its `parse`.
struct TextVisitor<T>(PhantomData<T>);

impl<const D: u32> Visitor<'_> for TextVisitor<Dec32<D>> {
    type Value = Dec32<D>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a decimal number with at most {D} fractional digits, as text"
        )
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Self::Value, E> {
        Dec32::parse(text).map_err(E::custom)
    }
}

impl<const D: u32> Visitor<'_> for TextVisitor<Dec64<D>> {
    type Value = Dec64<D>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a decimal number with at most {D} fractional digits, as text"
        )
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Self::Value, E> {
        Dec64::parse(text).map_err(E::custom)
    }
}

/// The exact decimal text (`"-12.34"`) in a human-readable format, the raw
/// integer as an `i32` in a binary format.
impl<const D: u32> Serialize for Dec32<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.collect_str(self)
        } else {
            serializer.serialize_i32(self.raw())
        }
    }
}

/// From the text that [`Dec32::parse`] reads in a human-readable format,
/// with its three refusals as the error message; from the raw `i32` in a
/// binary format. A number that is not written as text is refused: a format
/// would read it through a float.
impl<'de, const D: u32> Deserialize<'de> for Dec32<D> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        if deserializer.is_human_readable() {
            deserializer.deserialize_str(TextVisitor::<Self>(PhantomData))
        } else {
            i32::deserialize(deserializer).map(Self::from_raw)
        }
    }
}

/// The exact decimal text in a human-readable format, the raw integer as an
/// `i64` in a binary format.
impl<const D: u32> Serialize for Dec64<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.collect_str(self)
        } else {
            serializer.serialize_i64(self.raw())
        }
    }
}

/// From the text that [`Dec64::parse`] reads in a human-readable format,
/// with its three refusals as the error message; from the raw `i64` in a
/// binary format.
impl<'de, const D: u32> Deserialize<'de> for Dec64<D> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        if deserializer.is_human_readable() {
            deserializer.deserialize_str(TextVisitor::<Self>(PhantomData))
        } else {
            i64::deserialize(deserializer).map(Self::from_raw)
        }
    }
}

/// The raw integer as an `i32`, in every format: a decimal text of a binary
/// value would be a rounding.
impl<const F: u32> Serialize for Fx32<F> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.raw())
    }
}

/// From the raw `i32`, in every format.
impl<'de, const F: u32> Deserialize<'de> for Fx32<F> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        i32::deserialize(deserializer).map(Self::from_raw)
    }
}

/// The raw integer as an `i64`, in every format: a decimal text of a binary
/// value would be a rounding.
impl<const F: u32> Serialize for Fx64<F> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.raw())
    }
}

/// From the raw `i64`, in every format.
impl<'de, const F: u32> Deserialize<'de> for Fx64<F> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        i64::deserialize(deserializer).map(Self::from_raw)
    }
}

/// The minimal format of the tests, shared with the proof harnesses.
#[cfg(any(test, kani))]
#[allow(dead_code, reason = "each user takes its own part of the format")]
#[path = "../tests/common/wire.rs"]
pub(crate) mod wire;

#[cfg(test)]
#[allow(
    clippy::result_large_err,
    reason = "the error of the test format keeps its message in a fixed buffer"
)]
mod tests {
    use super::wire::{Wire, WireError, from_wire, from_wire_quiet, to_wire};
    use crate::{Dec32, Dec64, Fx32, Fx64};

    /// Why `text` is refused as a `Dec32<2>` and as a `Dec64<2>`.
    fn reasons(text: &str) -> (Option<WireError>, Option<WireError>) {
        let wire = Wire::text(text);
        let narrow = wire.as_ref().map(|wire| from_wire::<Dec32<2>>(wire, true));
        let wide = wire.as_ref().map(|wire| from_wire::<Dec64<2>>(wire, true));
        (narrow.and_then(Result::err), wide.and_then(Result::err))
    }

    fn message(error: &Option<WireError>) -> Option<&str> {
        error.as_ref().map(WireError::message)
    }

    #[test]
    fn a_decimal_is_text_when_readable_and_raw_otherwise() {
        let x = Dec32::<2>::from_raw(-1234);
        assert_eq!(to_wire(&x, true).ok(), Wire::text("-12.34"));
        assert_eq!(to_wire(&x, false), Ok(Wire::I32(-1234)));
        let x = Dec32::<0>::from_raw(7);
        assert_eq!(to_wire(&x, true).ok(), Wire::text("7"));
        let x = Dec64::<3>::from_raw(5);
        assert_eq!(to_wire(&x, true).ok(), Wire::text("0.005"));
        assert_eq!(to_wire(&x, false), Ok(Wire::I64(5)));
        let x = Dec64::<18>::MIN;
        assert_eq!(to_wire(&x, true).ok(), Wire::text("-9.223372036854775808"));
        assert_eq!(to_wire(&x, false), Ok(Wire::I64(i64::MIN)));
    }

    #[test]
    fn a_binary_value_is_raw_in_both() {
        let x = Fx32::<16>::from_raw(98_304); // 1.5
        assert_eq!(to_wire(&x, true), Ok(Wire::I32(98_304)));
        assert_eq!(to_wire(&x, false), Ok(Wire::I32(98_304)));
        let x = Fx64::<32>::from_raw(-6_442_450_944); // -1.5
        assert_eq!(to_wire(&x, true), Ok(Wire::I64(-6_442_450_944)));
        assert_eq!(to_wire(&x, false), Ok(Wire::I64(-6_442_450_944)));
    }

    #[test]
    fn a_decimal_is_read_from_its_form_only() {
        let text = Wire::text("-12.34");
        assert!(text.is_some());
        let text = text.unwrap_or(Wire::I32(0));
        assert_eq!(from_wire(&text, true), Ok(Dec32::<2>::from_raw(-1234)));
        assert_eq!(from_wire(&text, true), Ok(Dec64::<2>::from_raw(-1234)));
        // Text where the raw integer is expected, and the converse.
        assert!(from_wire::<Dec32<2>>(&text, false).is_err());
        assert!(from_wire::<Dec64<2>>(&text, false).is_err());
        assert!(from_wire::<Dec32<2>>(&Wire::I32(-1234), true).is_err());
        assert!(from_wire::<Dec64<2>>(&Wire::I64(-1234), true).is_err());
        assert_eq!(
            from_wire(&Wire::I32(-1234), false),
            Ok(Dec32::<2>::from_raw(-1234))
        );
        assert_eq!(
            from_wire(&Wire::I64(-1234), false),
            Ok(Dec64::<2>::from_raw(-1234))
        );
    }

    #[test]
    fn a_binary_value_is_read_from_its_raw_integer() {
        let text = Wire::text("1.5");
        assert!(text.is_some());
        let text = text.unwrap_or(Wire::I32(0));
        for human in [true, false] {
            assert_eq!(
                from_wire(&Wire::I32(-7), human),
                Ok(Fx32::<16>::from_raw(-7))
            );
            assert_eq!(
                from_wire(&Wire::I64(-7), human),
                Ok(Fx64::<32>::from_raw(-7))
            );
            assert!(from_wire::<Fx32<16>>(&text, human).is_err());
            assert!(from_wire::<Fx64<32>>(&text, human).is_err());
            // An integer outside the width is refused, not wrapped.
            assert!(from_wire::<Fx32<16>>(&Wire::I64(1 << 31), human).is_err());
            assert_eq!(
                from_wire(&Wire::I64((1 << 31) - 1), human),
                Ok(Fx32::<16>::MAX)
            );
        }
    }

    /// The three refusals of `parse`, word for word, for both widths.
    #[test]
    fn a_refused_text_carries_its_reason() {
        let cases = [
            ("1.234", "more fractional digits than the format holds"),
            ("99999999999999999999", "decimal out of range"),
            ("1e3", "invalid decimal syntax"),
            ("", "invalid decimal syntax"),
        ];
        for (text, reason) in cases {
            let (narrow, wide) = reasons(text);
            assert_eq!(message(&narrow), Some(reason), "{text}");
            assert_eq!(message(&wide), Some(reason), "{text}");
        }
        // Out of range for the narrow type only.
        let (narrow, wide) = reasons("21474836.48");
        assert_eq!(message(&narrow), Some("decimal out of range"));
        assert_eq!(wide, None);
        let wire = Wire::text("21474836.48");
        let value = wire.as_ref().map(|wire| from_wire(wire, true));
        assert_eq!(value, Some(Ok(Dec64::<2>::from_raw(1 << 31))));
    }

    /// What the visitor says it expects, in the error of a wrong type.
    #[test]
    fn a_wrong_type_names_what_was_expected() {
        let error = from_wire::<Dec32<2>>(&Wire::I32(1), true).err();
        assert_eq!(
            message(&error),
            Some(
                "invalid type: integer `1`, expected a decimal number with at most 2 fractional digits, as text"
            )
        );
        let error = from_wire::<Dec64<18>>(&Wire::I64(1), true).err();
        assert_eq!(
            message(&error),
            Some(
                "invalid type: integer `1`, expected a decimal number with at most 18 fractional digits, as text"
            )
        );
    }

    /// The error of the test format prints the message it kept, and the
    /// variant that formats nothing keeps none.
    #[test]
    fn the_error_of_the_format_shows_what_it_kept() {
        let error = from_wire::<Dec32<2>>(&Wire::I32(1), true).err();
        let kept = message(&error).map(std::string::String::from);
        assert_eq!(error.map(|e| std::format!("{e}")), kept);
        assert!(kept.is_some_and(|text| text.starts_with("invalid type")));
        let quiet = from_wire_quiet::<Dec32<2>>(&Wire::I32(1), true).err();
        assert_eq!(
            quiet.map(|e| std::format!("[{}]", e.message())),
            Some("[]".into())
        );
    }
}
