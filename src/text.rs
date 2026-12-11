//! Text: the decimal text of the values, written and read.
//!
//! The decimal types print and parse exactly ([`Dec32::parse`],
//! [`Dec64::parse`] and their `Display`). A binary value printed in decimal
//! is a rounding and names its mode ([`Fx32::display`]). The arithmetic of
//! the types is in their own modules; this one holds what turns a value
//! into characters and back.

use core::fmt;

use crate::{Dec32, Dec64, Fx32, Rounding, convert::shr_round, int128::fit_i64};

impl<const D: u32> Dec32<D> {
    /// Parse exact decimal text: an optional `-`, at least one digit, then
    /// optionally a `.` followed by one to `D` digits.
    ///
    /// Nothing is rounded: text with more than `D` fractional digits is an
    /// error, fewer are padded with zeros. No `+`, exponent, separator or
    /// surrounding space is accepted. Every string produced by `Display` is
    /// read back to the same value. Leading zeros and a negative zero are
    /// accepted (`"007.5"`, `"-0"`), so a text that parses is not always
    /// the one `Display` would write.
    ///
    /// ```
    /// use safenum::{Dec32, ParseDecError};
    /// const LIMIT: Dec32<2> = match Dec32::parse("130.5") {
    ///     Ok(v) => v,
    ///     Err(_) => panic!(),
    /// };
    /// assert_eq!(LIMIT.raw(), 13050);
    /// assert_eq!("-0.07".parse(), Ok(Dec32::<2>::from_raw(-7)));
    /// assert_eq!(Dec32::<2>::parse("1.234"), Err(ParseDecError::TooManyDigits));
    /// ```
    ///
    /// ```compile_fail
    /// // D = 10 is out of range here too.
    /// let _ = safenum::Dec32::<10>::parse("1");
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "mag <= 2^31 + 1 before each digit, a value in 0..=9, is added: below 2^35; frac_digits <= D after the test above; at most 9 paddings by 10 keep mag below 2^62, and pad > 0 in the loop"
    )]
    pub const fn parse(text: &str) -> Result<Self, ParseDecError> {
        let () = Self::SCALE_OK;
        // Magnitudes above 2^31 never fit; the accumulator stops there so
        // that it cannot overflow, and the syntax check carries on.
        const CAP: i64 = 1 << 31;
        let mut bytes = text.as_bytes();
        let negative = match bytes {
            [b'-', rest @ ..] => {
                bytes = rest;
                true
            }
            _ => false,
        };
        let mut mag: i64 = 0;
        let mut int_digits = false;
        while let [b @ b'0'..=b'9', rest @ ..] = bytes {
            // mag <= 2^31 + 1 here: the next value stays below 2^35.
            mag = mag * 10 + (*b - b'0') as i64;
            if mag > CAP {
                mag = CAP + 1;
            }
            int_digits = true;
            bytes = rest;
        }
        if !int_digits {
            return Err(ParseDecError::Invalid);
        }
        let mut frac_digits: u32 = 0;
        if let [b'.', rest @ ..] = bytes {
            bytes = rest;
            while let [b @ b'0'..=b'9', rest @ ..] = bytes {
                frac_digits = frac_digits.saturating_add(1);
                if frac_digits <= D {
                    mag = mag * 10 + (*b - b'0') as i64;
                    if mag > CAP {
                        mag = CAP + 1;
                    }
                }
                bytes = rest;
            }
            if frac_digits == 0 {
                return Err(ParseDecError::Invalid);
            }
        }
        if !bytes.is_empty() {
            return Err(ParseDecError::Invalid);
        }
        if frac_digits > D {
            return Err(ParseDecError::TooManyDigits);
        }
        // Pad the missing digits: mag <= 2^31 + 1 and the factor is at
        // most 10^9, so the product stays below 2^62 without a cap.
        let mut pad = D - frac_digits;
        while pad > 0 {
            mag *= 10;
            pad -= 1;
        }
        let raw = if negative { -mag } else { mag };
        match Self::from_wide(raw) {
            Some(value) => Ok(value),
            None => Err(ParseDecError::OutOfRange),
        }
    }
}

/// Why a text was rejected by [`Dec32::parse`],
/// [`Dec64::parse`](crate::Dec64::parse), [`Fx32::parse`](crate::Fx32::parse)
/// or [`Fx64::parse`](crate::Fx64::parse).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseDecError {
    /// Not of the form `-?digits(.digits)?`.
    Invalid,
    /// More fractional digits than the format holds; parsing a decimal
    /// type never rounds. The binary types round with a mode and do not
    /// return this.
    TooManyDigits,
    /// Well formed, but outside the range of the format.
    OutOfRange,
}

impl fmt::Display for ParseDecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid decimal syntax",
            Self::TooManyDigits => "more fractional digits than the format holds",
            Self::OutOfRange => "decimal out of range",
        })
    }
}

impl core::error::Error for ParseDecError {}

impl<const D: u32> core::str::FromStr for Dec32<D> {
    type Err = ParseDecError;

    /// Same grammar as [`Dec32::parse`].
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// Exact decimal text: sign, integer part, and exactly `D` fractional digits
/// (`-12.34`, `0.05`, `7` for `D = 0`). Every formatter flag is ignored:
/// width, fill, precision and `+`.
impl<const D: u32> fmt::Display for Dec32<D> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the scale is 10^D, at least 1: not zero, and the operands are unsigned"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mag = self.0.unsigned_abs() as u64;
        let scale = Self::SCALE.cast_unsigned();
        let (int, frac) = (mag / scale, mag % scale);
        let sign = if self.0 < 0 { "-" } else { "" };
        if D == 0 {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{frac:0width$}", width = D as usize)
        }
    }
}

impl<const D: u32> Dec64<D> {
    /// Parse exact decimal text, with the grammar of [`Dec32::parse`]: an
    /// optional `-`, at least one digit, then optionally a `.` followed by
    /// one to `D` digits. Nothing is rounded.
    ///
    /// ```
    /// use safenum::{Dec64, ParseDecError};
    /// assert_eq!(Dec64::<3>::parse("-12345678901.5"), Ok(Dec64::from_raw(-12_345_678_901_500)));
    /// assert_eq!(Dec64::<3>::parse("0.0001"), Err(ParseDecError::TooManyDigits));
    /// assert_eq!(Dec64::<0>::parse("9223372036854775808"), Err(ParseDecError::OutOfRange));
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "mag <= 2^63 + 1 before each digit, a value in 0..=9, is added: below 2^67; frac_digits <= D <= 18 after the test above, so the padded value is below 2^124"
    )]
    pub const fn parse(text: &str) -> Result<Self, ParseDecError> {
        let () = Self::SCALE_OK;
        // Magnitudes above 2^63 never fit; the accumulator stops there so
        // that it cannot overflow, and the syntax check carries on.
        const CAP: i128 = 1 << 63;
        let mut bytes = text.as_bytes();
        let negative = match bytes {
            [b'-', rest @ ..] => {
                bytes = rest;
                true
            }
            _ => false,
        };
        let mut mag: i128 = 0;
        let mut int_digits = false;
        while let [b @ b'0'..=b'9', rest @ ..] = bytes {
            // mag <= 2^63 + 1 here: the next value stays below 2^67.
            mag = mag * 10 + (*b - b'0') as i128;
            if mag > CAP {
                mag = CAP + 1;
            }
            int_digits = true;
            bytes = rest;
        }
        if !int_digits {
            return Err(ParseDecError::Invalid);
        }
        let mut frac_digits: u32 = 0;
        if let [b'.', rest @ ..] = bytes {
            bytes = rest;
            while let [b @ b'0'..=b'9', rest @ ..] = bytes {
                frac_digits = frac_digits.saturating_add(1);
                if frac_digits <= D {
                    mag = mag * 10 + (*b - b'0') as i128;
                    if mag > CAP {
                        mag = CAP + 1;
                    }
                }
                bytes = rest;
            }
            if frac_digits == 0 {
                return Err(ParseDecError::Invalid);
            }
        }
        if !bytes.is_empty() {
            return Err(ParseDecError::Invalid);
        }
        if frac_digits > D {
            return Err(ParseDecError::TooManyDigits);
        }
        // Pad the missing digits: mag <= 2^63 + 1 and the factor is at
        // most 10^18, so the product stays below 2^124 without a cap.
        mag *= 10i128.pow(D - frac_digits);
        match fit_i64(if negative { -mag } else { mag }) {
            Some(raw) => Ok(Self(raw)),
            None => Err(ParseDecError::OutOfRange),
        }
    }
}

impl<const D: u32> core::str::FromStr for Dec64<D> {
    type Err = ParseDecError;

    /// Same grammar as [`Dec64::parse`].
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// The sign, the integer part and, for `D > 0`, a point and exactly `D`
/// digits. Formatter flags are ignored. [`Dec64::parse`] reads it back to
/// the same value.
impl<const D: u32> fmt::Display for Dec64<D> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the scale is 10^D, at least 1: not zero, and the operands are unsigned"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mag = self.0.unsigned_abs();
        let scale = Self::SCALE.cast_unsigned();
        let (int, frac) = (mag / scale, mag % scale);
        let sign = if self.0 < 0 { "-" } else { "" };
        if D == 0 {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{frac:0width$}", width = D as usize)
        }
    }
}

impl<const F: u32> Fx32<F> {
    /// The value rounded per `mode` to `DIGITS` decimal digits, ready to
    /// print: the result implements [`core::fmt::Display`].
    ///
    /// A binary value has no `Display` of its own, because printing it in
    /// decimal is a rounding, and a rounding takes a mode. `DIGITS` must be
    /// at most 9 (compile-time check). The text is exact when
    /// `DIGITS >= F`, since `2^-F` has `F` decimal digits. Unlike
    /// [`Self::checked_to_dec`], this cannot fail: the rounded value is
    /// held on 64 bits.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let third = Fx32::<16>::from_raw(21_845); // 0.33332824...
    /// assert_eq!(third.display::<4>(Rounding::NearestTiesEven).to_string(), "0.3333");
    /// assert_eq!(third.display::<4>(Rounding::Ceil).to_string(), "0.3334");
    /// let eighth = Fx32::<3>::from_raw(-5); // -0.625, exact with three digits
    /// assert_eq!(eighth.display::<3>(Rounding::Floor).to_string(), "-0.625");
    /// assert_eq!(eighth.display::<0>(Rounding::Floor).to_string(), "-1");
    /// ```
    ///
    /// ```compile_fail
    /// // DIGITS = 10 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let _ = Fx32::<16>::ONE.display::<10>(Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|raw| <= 2^31 and the scale 10^DIGITS is at most 10^9: the product is below 2^61"
    )]
    pub const fn display<const DIGITS: u32>(self, mode: Rounding) -> FxDisplay<DIGITS> {
        let () = Self::SCALE_OK;
        // |raw * 10^DIGITS| <= 2^31 * 10^9 < 2^61.
        FxDisplay(shr_round(
            (self.0 as i64) * FxDisplay::<DIGITS>::SCALE,
            F,
            mode,
        ))
    }
}

/// A binary value rounded to `DIGITS` decimal digits, made by
/// [`Fx32::display`]. Its `Display` writes the sign, the integer part and
/// exactly `DIGITS` fractional digits (`-12.34`, `0.05`, `7` for
/// `DIGITS = 0`); a value that rounds to zero is written without a sign.
/// Every formatter flag is ignored: width, fill, precision and `+`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FxDisplay<const DIGITS: u32>(i64);

impl<const DIGITS: u32> FxDisplay<DIGITS> {
    const SCALE: i64 = {
        assert!(DIGITS <= 9, "FxDisplay<DIGITS>: DIGITS must be at most 9");
        10i64.pow(DIGITS)
    };

    /// The rounded value in units of `10^-DIGITS`.
    pub const fn scaled(self) -> i64 {
        self.0
    }
}

impl<const DIGITS: u32> core::fmt::Display for FxDisplay<DIGITS> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the scale is 10^DIGITS, at least 1: not zero, and the operands are unsigned"
    )]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mag = self.0.unsigned_abs();
        let scale = Self::SCALE.cast_unsigned();
        let (int, frac) = (mag / scale, mag % scale);
        let sign = if self.0 < 0 { "-" } else { "" };
        if DIGITS == 0 {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{frac:0width$}", width = DIGITS as usize)
        }
    }
}

#[cfg(test)]
mod dec32_tests {
    extern crate std;
    use std::format;

    use super::*;

    type D2 = Dec32<2>;
    const fn d2(raw: i32) -> D2 {
        D2::from_raw(raw)
    }

    #[test]
    fn display() {
        assert_eq!(format!("{}", d2(1234)), "12.34");
        assert_eq!(format!("{}", d2(-1234)), "-12.34");
        assert_eq!(format!("{}", d2(5)), "0.05");
        assert_eq!(format!("{}", d2(-5)), "-0.05");
        assert_eq!(format!("{}", d2(0)), "0.00");
        assert_eq!(format!("{}", d2(100)), "1.00");
        assert_eq!(format!("{}", D2::MAX), "21474836.47");
        assert_eq!(format!("{}", D2::MIN), "-21474836.48");
        assert_eq!(format!("{}", Dec32::<0>::from_raw(-7)), "-7");
        assert_eq!(format!("{}", Dec32::<0>::MIN), "-2147483648");
        assert_eq!(format!("{}", Dec32::<9>::from_raw(1)), "0.000000001");
        assert_eq!(format!("{}", Dec32::<9>::MIN), "-2.147483648");
        assert_eq!(format!("{}", Dec32::<9>::MAX), "2.147483647");
        assert_eq!(format!("{}", Dec32::<3>::from_raw(-1_050)), "-1.050");
    }

    #[test]
    fn parse_accepts() {
        assert_eq!(D2::parse("12.34"), Ok(d2(1234)));
        assert_eq!(D2::parse("12.3"), Ok(d2(1230)));
        assert_eq!(D2::parse("12"), Ok(d2(1200)));
        assert_eq!(D2::parse("-0.07"), Ok(d2(-7)));
        assert_eq!(D2::parse("0"), Ok(d2(0)));
        assert_eq!(D2::parse("-0"), Ok(d2(0)));
        assert_eq!(D2::parse("-0.00"), Ok(d2(0)));
        assert_eq!(D2::parse("007.50"), Ok(d2(750)));
        assert_eq!(D2::parse("0000000000000000000000000000000.01"), Ok(d2(1)));
        assert_eq!(D2::parse("21474836.47"), Ok(D2::MAX));
        assert_eq!(D2::parse("-21474836.48"), Ok(D2::MIN));
        assert_eq!(Dec32::<0>::parse("7"), Ok(Dec32::from_raw(7)));
        assert_eq!(Dec32::<0>::parse("2147483647"), Ok(Dec32::MAX));
        assert_eq!(Dec32::<0>::parse("-2147483648"), Ok(Dec32::MIN));
        assert_eq!(Dec32::<9>::parse("2.147483647"), Ok(Dec32::MAX));
        assert_eq!(Dec32::<9>::parse("-2.147483648"), Ok(Dec32::MIN));
        assert_eq!(Dec32::<9>::parse("0.000000001"), Ok(Dec32::from_raw(1)));
        assert_eq!(Dec32::<9>::parse("2"), Ok(Dec32::from_raw(2_000_000_000)));
        assert_eq!(Dec32::<9>::parse("-0.5"), Ok(Dec32::from_raw(-500_000_000)));
        // FromStr is the same function.
        assert_eq!("12.34".parse(), Ok(d2(1234)));
        assert_eq!("x".parse::<D2>(), Err(ParseDecError::Invalid));
        // Usable in a constant.
        const LIMIT: D2 = match D2::parse("130") {
            Ok(v) => v,
            Err(_) => D2::ZERO,
        };
        assert_eq!(LIMIT, d2(13_000));
    }

    #[test]
    fn parse_rejects() {
        use ParseDecError::{Invalid, OutOfRange, TooManyDigits};
        for text in [
            "",
            "-",
            ".",
            "-.",
            "1.",
            ".5",
            "-.5",
            "+1",
            " 1",
            "1 ",
            "1e3",
            "1.2.3",
            "--1",
            "1,5",
            "1.-2",
            "1-",
            "0x10",
            "1_000",
            "\u{663}",
            "1.2x",
            "1.234x",
            "x1.234",
            "99999999999999999999x",
        ] {
            assert_eq!(D2::parse(text), Err(Invalid), "{text:?}");
        }
        // Never rounds, not even trailing zeros.
        for text in [
            "1.234",
            "0.000",
            "-0.001",
            "1.230",
            "99999999999999999999.123",
        ] {
            assert_eq!(D2::parse(text), Err(TooManyDigits), "{text:?}");
        }
        assert_eq!(Dec32::<0>::parse("7.0"), Err(TooManyDigits));
        assert_eq!(Dec32::<9>::parse("0.0000000001"), Err(TooManyDigits));
        for text in [
            "21474836.48",
            "-21474836.49",
            "21474837",
            "-21474837",
            "21474836.5",
            "100000000",
            "99999999999999999999999999999999999999999999",
            "-99999999999999999999999999999999999999999999.99",
        ] {
            assert_eq!(D2::parse(text), Err(OutOfRange), "{text:?}");
        }
        assert_eq!(Dec32::<0>::parse("2147483648"), Err(OutOfRange));
        assert_eq!(Dec32::<0>::parse("-2147483649"), Err(OutOfRange));
        assert_eq!(Dec32::<9>::parse("2.147483648"), Err(OutOfRange));
        assert_eq!(Dec32::<9>::parse("-2.147483649"), Err(OutOfRange));
        assert_eq!(Dec32::<9>::parse("3"), Err(OutOfRange));
        assert_eq!(Dec32::<9>::parse("2.2"), Err(OutOfRange));
        assert_eq!(format!("{Invalid}"), "invalid decimal syntax");
        assert_eq!(
            format!("{TooManyDigits}"),
            "more fractional digits than the format holds"
        );
        assert_eq!(format!("{OutOfRange}"), "decimal out of range");
    }

    #[test]
    fn parse_reads_display_back() {
        for raw in [
            i32::MIN,
            i32::MIN + 1,
            -12_345,
            -100,
            -99,
            -1,
            0,
            1,
            5,
            99,
            100,
            12_345,
            i32::MAX,
        ] {
            assert_eq!(D2::parse(&format!("{}", d2(raw))), Ok(d2(raw)));
            let (zero, nine) = (Dec32::<0>::from_raw(raw), Dec32::<9>::from_raw(raw));
            assert_eq!(Dec32::parse(&format!("{zero}")), Ok(zero));
            assert_eq!(Dec32::parse(&format!("{nine}")), Ok(nine));
        }
    }
}

#[cfg(test)]
mod dec64_tests {
    extern crate std;
    use std::format;
    use std::string::ToString;

    use super::*;

    type D2 = Dec64<2>;

    #[test]
    fn display() {
        assert_eq!(D2::from_raw(1234).to_string(), "12.34");
        assert_eq!(D2::from_raw(-5).to_string(), "-0.05");
        assert_eq!(D2::from_raw(5).to_string(), "0.05");
        assert_eq!(D2::ZERO.to_string(), "0.00");
        assert_eq!(D2::from_raw(-100).to_string(), "-1.00");
        assert_eq!(Dec64::<0>::from_raw(-42).to_string(), "-42");
        assert_eq!(Dec64::<0>::MIN.to_string(), "-9223372036854775808");
        assert_eq!(Dec64::<0>::MAX.to_string(), "9223372036854775807");
        assert_eq!(D2::MIN.to_string(), "-92233720368547758.08");
        assert_eq!(Dec64::<18>::MAX.to_string(), "9.223372036854775807");
        assert_eq!(Dec64::<18>::MIN.to_string(), "-9.223372036854775808");
        assert_eq!(Dec64::<18>::from_raw(1).to_string(), "0.000000000000000001");
        // Formatter flags are ignored.
        assert_eq!(format!("{:>12.1}", D2::from_raw(1234)), "12.34");
        assert_eq!(format!("{:+}", D2::from_raw(1234)), "12.34");
    }

    #[test]
    fn parse_reads_back_display() {
        for raw in [
            0,
            1,
            -1,
            5,
            -5,
            99,
            100,
            -100,
            1234,
            i64::MAX,
            i64::MIN,
            i64::MIN + 1,
        ] {
            assert_eq!(D2::from_raw(raw).to_string().parse(), Ok(D2::from_raw(raw)));
            let x = Dec64::<18>::from_raw(raw);
            assert_eq!(Dec64::parse(&x.to_string()), Ok(x));
            let x = Dec64::<0>::from_raw(raw);
            assert_eq!(Dec64::parse(&x.to_string()), Ok(x));
        }
    }

    #[test]
    fn parse_grammar() {
        use ParseDecError::{Invalid, OutOfRange, TooManyDigits};
        let p = D2::parse;
        assert_eq!(p("12.34"), Ok(D2::from_raw(1234)));
        assert_eq!(p("12.3"), Ok(D2::from_raw(1230)));
        assert_eq!(p("12"), Ok(D2::from_raw(1200)));
        assert_eq!(p("-0.07"), Ok(D2::from_raw(-7)));
        assert_eq!(p("-0"), Ok(D2::ZERO));
        assert_eq!(p("007.50"), Ok(D2::from_raw(750)));
        for bad in [
            "", "-", ".", "1.", ".5", "+1", "1e3", " 1", "1 ", "1.2.3", "--1", "1,5", "1.-5", "٣",
        ] {
            assert_eq!(p(bad), Err(Invalid), "{bad:?}");
        }
        assert_eq!(p("1.234"), Err(TooManyDigits));
        assert_eq!(p("1.230"), Err(TooManyDigits));
        assert_eq!(Dec64::<0>::parse("1.0"), Err(TooManyDigits));
        // A text with too many digits that is also invalid is invalid.
        assert_eq!(p("1.234x"), Err(Invalid));
        // The ends of the range, and one beyond.
        assert_eq!(p("92233720368547758.07"), Ok(D2::MAX));
        assert_eq!(p("-92233720368547758.08"), Ok(D2::MIN));
        assert_eq!(p("92233720368547758.08"), Err(OutOfRange));
        assert_eq!(p("-92233720368547758.09"), Err(OutOfRange));
        assert_eq!(p("92233720368547759"), Err(OutOfRange));
        assert_eq!(p("92233720368547758.1"), Err(OutOfRange));
        assert_eq!(Dec64::<0>::parse("9223372036854775808"), Err(OutOfRange));
        assert_eq!(Dec64::<0>::parse("-9223372036854775808"), Ok(Dec64::MIN));
        // One beyond each end, where the accumulator is capped: in the
        // integer digits and in the fractional ones.
        assert_eq!(Dec64::<0>::parse("9223372036854775807"), Ok(Dec64::MAX));
        assert_eq!(Dec64::<0>::parse("9223372036854775809"), Err(OutOfRange));
        assert_eq!(Dec64::<0>::parse("-9223372036854775809"), Err(OutOfRange));
        assert_eq!(Dec64::<0>::parse("-99999999999999999999"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("9.223372036854775807"), Ok(Dec64::MAX));
        assert_eq!(Dec64::<18>::parse("9.223372036854775808"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("9.223372036854775809"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("-9.223372036854775809"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("-9.999999999999999999"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("9.3"), Err(OutOfRange));
        assert_eq!(Dec64::<18>::parse("-9.223372036854775808"), Ok(Dec64::MIN));
        // Far beyond: the accumulator does not overflow, and the syntax is
        // still checked to the end.
        let long = "9".repeat(200);
        assert_eq!(p(&long), Err(OutOfRange));
        assert_eq!(p(&format!("-{long}.99")), Err(OutOfRange));
        assert_eq!(p(&format!("{long}x")), Err(Invalid));
        assert_eq!(p(&format!("{long}.999")), Err(TooManyDigits));
        assert_eq!(Dec64::<18>::parse(&format!("0.{long}")), Err(TooManyDigits));
        // A const context.
        const LIMIT: D2 = match D2::parse("130.5") {
            Ok(v) => v,
            Err(_) => D2::ZERO,
        };
        assert_eq!(LIMIT.raw(), 13050);
    }
}

#[cfg(test)]
mod fx_tests {
    use super::*;
    use crate::Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    type Q24 = Fx32<24>;
    type Q16 = Fx32<16>;
    const fn q16(raw: i32) -> Q16 {
        Q16::from_raw(raw)
    }

    #[test]
    fn display_rounds_once() {
        extern crate std;
        use std::string::ToString;
        // Halves into whole numbers are ties. Columns as MODES.
        for (raw, want) in [
            (1, ["0", "1", "0", "1", "0", "1"]),
            (-1, ["-1", "0", "0", "-1", "0", "0"]),
            (3, ["1", "2", "1", "2", "2", "2"]),
            (-3, ["-2", "-1", "-1", "-2", "-2", "-1"]),
            (4, ["2"; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx32::<1>::from_raw(raw).display::<0>(mode).to_string();
                assert_eq!(got, want, "{raw} {mode:?}");
            }
        }
        // 21845 / 65536 = 0.333328247..., and its opposite.
        for (raw, want) in [
            (
                21_845,
                ["0.3333", "0.3334", "0.3333", "0.3333", "0.3333", "0.3333"],
            ),
            (
                -21_845,
                [
                    "-0.3334", "-0.3333", "-0.3333", "-0.3333", "-0.3333", "-0.3333",
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(q16(raw).display::<4>(mode).to_string(), want, "{mode:?}");
            }
        }
        // 5 / 2^16 = 0.0000763: the sign survives only if a digit does.
        for (mode, want) in MODES.into_iter().zip([
            "-0.0001", "0.0000", "0.0000", "-0.0001", "-0.0001", "-0.0001",
        ]) {
            assert_eq!(q16(-5).display::<4>(mode).to_string(), want, "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip(["-1", "0", "0", "0", "0", "0"]) {
            assert_eq!(q16(-5).display::<0>(mode).to_string(), want, "{mode:?}");
        }
        for mode in MODES {
            // Exact when DIGITS >= F: 2^-F has F decimal digits.
            assert_eq!(
                Fx32::<3>::from_raw(5).display::<3>(mode).to_string(),
                "0.625"
            );
            assert_eq!(
                Fx32::<3>::from_raw(-5).display::<5>(mode).to_string(),
                "-0.62500"
            );
            assert_eq!(
                Fx32::<9>::from_raw(1).display::<9>(mode).to_string(),
                "0.001953125"
            );
            assert_eq!(Fx32::<0>::from_raw(-7).display::<0>(mode).to_string(), "-7");
            assert_eq!(
                Fx32::<0>::from_raw(7).display::<2>(mode).to_string(),
                "7.00"
            );
            assert_eq!(Q24::ZERO.display::<3>(mode).to_string(), "0.000");
            // The ends of the widest range, with the most digits: no failure.
            assert_eq!(
                Fx32::<0>::MIN.display::<9>(mode).to_string(),
                "-2147483648.000000000"
            );
            assert_eq!(
                Fx32::<0>::MAX.display::<9>(mode).to_string(),
                "2147483647.000000000"
            );
            assert_eq!(
                Fx32::<30>::MIN.display::<9>(mode).to_string(),
                "-2.000000000"
            );
            assert_eq!(
                Fx32::<0>::MIN.display::<9>(mode).scaled(),
                -2_147_483_648_000_000_000
            );
            // Formatter flags are ignored.
            let d = Q24::ONE.display::<2>(mode);
            assert_eq!(
                std::format!("{d:>9}|{d:+}|{d:.5}|{d:07}"),
                "1.00|1.00|1.00|1.00"
            );
        }
        // MAX of Q2.30 is 2 - 2^-30 = 1.999999999068...: the carry reaches
        // the integer part.
        let max = Fx32::<30>::MAX;
        assert_eq!(max.display::<9>(Floor).to_string(), "1.999999999");
        assert_eq!(max.display::<9>(Ceil).to_string(), "2.000000000");
        assert_eq!(max.display::<9>(NearestTiesEven).to_string(), "1.999999999");
        assert_eq!(max.display::<8>(NearestTiesEven).to_string(), "2.00000000");
        // Leading zeros of the fraction are kept: 1 / 1024 = 0.0009765625.
        let small = Fx32::<10>::from_raw(1);
        assert_eq!(small.display::<9>(Floor).to_string(), "0.000976562");
        assert_eq!(small.display::<9>(Ceil).to_string(), "0.000976563");
        assert_eq!(
            small.display::<9>(NearestTiesEven).to_string(),
            "0.000976562"
        );
        assert_eq!(
            small.display::<9>(NearestTiesAway).to_string(),
            "0.000976563"
        );
        assert_eq!(small.display::<9>(NearestTiesUp).to_string(), "0.000976563");
        assert_eq!(small.display::<3>(NearestTiesEven).to_string(), "0.001");
    }
}
