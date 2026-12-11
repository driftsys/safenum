//! Text: the decimal text of the values, written and read.
//!
//! The decimal types print and parse exactly ([`Dec32::parse`],
//! [`Dec64::parse`] and their `Display`). A binary value printed in decimal
//! is a rounding and names its mode ([`Fx32::display`]). The arithmetic of
//! the types is in their own modules; this one holds what turns a value
//! into characters and back.

use core::fmt;

use core::fmt::Write as _;

use crate::{Dec32, Dec64, Fx32, Rounding, convert::shr_round, int128::fit_i64};

/// The number of decimal digits of `x`: 1 for zero, at most 20. It
/// compares `x` with the powers of ten, so the loop ends when they do.
pub(crate) const fn decimal_len(x: u64) -> usize {
    let mut len: usize = 1;
    let mut power: u64 = 10;
    while x >= power {
        len = len.saturating_add(1);
        power = match power.checked_mul(10) {
            Some(next) => next,
            // `power` is 10^19, the largest power of ten of a `u64`.
            None => break,
        };
    }
    len
}

/// Where a number of `len` characters goes in a field of `width`: the fill
/// before it, the zeros between its sign and its digits, and the fill after
/// it, in that order. The three and the number make `width` characters, or
/// nothing is added when the number is already that long.
///
/// This is the rule of `core::fmt` for an integer: the `0` flag puts zeros
/// after the sign and overrides the fill and the alignment; otherwise the
/// number goes to the right unless an alignment is asked, and a centred one
/// has the odd unit of fill after it.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "half of pad is at most pad: the difference does not wrap"
)]
pub(crate) const fn field(
    len: usize,
    width: Option<usize>,
    zero: bool,
    align: Option<fmt::Alignment>,
) -> (usize, usize, usize) {
    let pad = match width {
        Some(width) => width.saturating_sub(len),
        None => 0,
    };
    if zero {
        return (0, pad, 0);
    }
    match align {
        Some(fmt::Alignment::Left) => (0, 0, pad),
        Some(fmt::Alignment::Center) => (pad / 2, 0, pad - pad / 2),
        Some(fmt::Alignment::Right) | None => (pad, 0, 0),
    }
}

/// Write `count` times the character `c`.
fn repeat(f: &mut fmt::Formatter<'_>, c: char, count: usize) -> fmt::Result {
    for _ in 0..count {
        f.write_char(c)?;
    }
    Ok(())
}

/// Write the decimal number `-?int.frac`, where `frac` has exactly `digits`
/// digits, with the flags of the formatter.
///
/// Width, fill, alignment, `0` and `+` are those of an integer in
/// `core::fmt`: none of them changes the value. A precision cannot round,
/// since `Display` has no rounding mode: one above `digits` adds zeros, and
/// one below is ignored.
fn write_decimal(
    f: &mut fmt::Formatter<'_>,
    negative: bool,
    int: u64,
    frac: u64,
    digits: u32,
) -> fmt::Result {
    let sign = if negative {
        "-"
    } else if f.sign_plus() {
        "+"
    } else {
        ""
    };
    let digits = digits as usize;
    let more = match f.precision() {
        Some(precision) => precision.saturating_sub(digits),
        None => 0,
    };
    let point = digits > 0 || more > 0;
    // At most 1 + 20 + 1 + 18 characters before the added zeros.
    let len = sign
        .len()
        .saturating_add(decimal_len(int))
        .saturating_add(usize::from(point))
        .saturating_add(digits)
        .saturating_add(more);
    let (before, zeros, after) = field(len, f.width(), f.sign_aware_zero_pad(), f.align());
    let fill = f.fill();
    repeat(f, fill, before)?;
    f.write_str(sign)?;
    repeat(f, '0', zeros)?;
    write!(f, "{int}")?;
    if point {
        f.write_char('.')?;
    }
    if digits > 0 {
        // The zeros that bring the fraction to its `digits` digits, written
        // here: a width passed to `core::fmt` at run time is converted
        // there with a panic path.
        repeat(f, '0', digits.saturating_sub(decimal_len(frac)))?;
        write!(f, "{frac}")?;
    }
    repeat(f, '0', more)?;
    repeat(f, fill, after)
}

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
/// (`-12.34`, `0.05`, `7` for `D = 0`).
///
/// Width, fill, alignment, `0` and `+` are honoured as `core::fmt` honours
/// them for an integer; none of them changes the value, and a text written
/// without them is the one [`Dec32::parse`] reads back.
///
/// A precision never rounds, because `Display` has no rounding mode: one
/// above `D` adds zeros, one below `D` is ignored. To print fewer digits,
/// round first with [`Dec32::checked_rescale`], which takes the mode.
///
/// ```
/// use safenum::{Dec32, Rounding};
/// let x = Dec32::<2>::from_raw(-1234);
/// assert_eq!(format!("{x}"), "-12.34");
/// assert_eq!(format!("[{x:>9}]"), "[   -12.34]");
/// assert_eq!(format!("[{x:<9}]"), "[-12.34   ]");
/// assert_eq!(format!("[{x:*^9}]"), "[*-12.34**]");
/// assert_eq!(format!("{x:09}"), "-00012.34");
/// assert_eq!(format!("{:+}", Dec32::<2>::from_raw(5)), "+0.05");
/// assert_eq!(format!("{x:.4}"), "-12.3400");
/// assert_eq!(format!("{x:.1}"), "-12.34"); // not rounded
/// let tenths: Dec32<1> = x.checked_rescale(Rounding::NearestTiesEven).unwrap();
/// assert_eq!(format!("{tenths}"), "-12.3");
/// ```
impl<const D: u32> fmt::Display for Dec32<D> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the scale is 10^D, at least 1: not zero, and the operands are unsigned"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mag = self.0.unsigned_abs() as u64;
        let scale = Self::SCALE.cast_unsigned();
        write_decimal(f, self.0 < 0, mag / scale, mag % scale, D)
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
/// digits. [`Dec64::parse`] reads it back to the same value.
///
/// The flags are those of [`Dec32`]: width, fill, alignment, `0` and `+`
/// as for an integer; a precision above `D` adds zeros and one below `D`
/// is ignored, because nothing is rounded without a mode
/// ([`Dec64::checked_rescale`] rounds).
///
/// ```
/// use safenum::Dec64;
/// let x = Dec64::<3>::from_raw(-12_345_678_901_500);
/// assert_eq!(format!("{x:>20}"), "    -12345678901.500");
/// assert_eq!(format!("{x:+020}"), "-000012345678901.500");
/// ```
impl<const D: u32> fmt::Display for Dec64<D> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the scale is 10^D, at least 1: not zero, and the operands are unsigned"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mag = self.0.unsigned_abs();
        let scale = Self::SCALE.cast_unsigned();
        write_decimal(f, self.0 < 0, mag / scale, mag % scale, D)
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
///
/// Width, fill, alignment, `0` and `+` are honoured as for an integer. A
/// precision does not round again: one above `DIGITS` adds zeros, one below
/// is ignored. The number of digits and the mode are those given to
/// [`Fx32::display`].
///
/// ```
/// use safenum::{Fx32, Rounding};
/// let third = Fx32::<16>::from_raw(-21_845).display::<4>(Rounding::NearestTiesEven);
/// assert_eq!(format!("[{third:>9}]"), "[  -0.3333]");
/// assert_eq!(format!("[{third:09}]"), "[-000.3333]");
/// ```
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
        write_decimal(f, self.0 < 0, mag / scale, mag % scale, DIGITS)
    }
}

#[cfg(test)]
mod flag_tests {
    extern crate std;
    use std::format;

    use super::*;
    use fmt::Alignment::{Center, Left, Right};

    #[test]
    fn decimal_len_counts_digits() {
        assert_eq!(decimal_len(0), 1);
        assert_eq!(decimal_len(1), 1);
        assert_eq!(decimal_len(9), 1);
        assert_eq!(decimal_len(10), 2);
        assert_eq!(decimal_len(99), 2);
        assert_eq!(decimal_len(100), 3);
        assert_eq!(decimal_len(u32::MAX as u64), 10);
        assert_eq!(decimal_len(i64::MAX as u64), 19);
        assert_eq!(decimal_len(u64::MAX), 20);
        // Both sides of every power of ten.
        let mut p: u64 = 10;
        for len in 2..=20 {
            assert_eq!(decimal_len(p - 1), len - 1, "{p} - 1");
            assert_eq!(decimal_len(p), len, "{p}");
            p = p.saturating_mul(10);
        }
    }

    #[test]
    fn field_places_the_number() {
        // No width, or a number that fills the field: nothing is added.
        for zero in [false, true] {
            for align in [None, Some(Left), Some(Center), Some(Right)] {
                assert_eq!(field(5, None, zero, align), (0, 0, 0));
                assert_eq!(field(5, Some(0), zero, align), (0, 0, 0));
                assert_eq!(field(5, Some(4), zero, align), (0, 0, 0));
                assert_eq!(field(5, Some(5), zero, align), (0, 0, 0));
                assert_eq!(field(usize::MAX, Some(7), zero, align), (0, 0, 0));
                // The zero flag overrides the alignment.
                if zero {
                    assert_eq!(field(5, Some(8), zero, align), (0, 3, 0));
                }
            }
        }
        // To the right when nothing is asked.
        assert_eq!(field(5, Some(8), false, None), (3, 0, 0));
        assert_eq!(field(5, Some(8), false, Some(Right)), (3, 0, 0));
        assert_eq!(field(5, Some(8), false, Some(Left)), (0, 0, 3));
        // An odd remainder puts the extra fill after the number.
        assert_eq!(field(5, Some(8), false, Some(Center)), (1, 0, 2));
        assert_eq!(field(5, Some(9), false, Some(Center)), (2, 0, 2));
        assert_eq!(field(5, Some(6), false, Some(Center)), (0, 0, 1));
        assert_eq!(field(0, Some(7), false, Some(Center)), (3, 0, 4));
        let max = usize::MAX;
        assert_eq!(
            field(0, Some(max), false, Some(Center)),
            (max / 2, 0, max / 2 + 1)
        );
        assert_eq!(field(1, Some(max), false, None), (max - 1, 0, 0));
        assert_eq!(field(1, Some(max), true, Some(Left)), (0, max - 1, 0));
    }

    /// One row per flag, for a negative and a positive value of two digits.
    #[test]
    fn dec32_flags() {
        let (n, p) = (Dec32::<2>::from_raw(-1234), Dec32::<2>::from_raw(5));
        assert_eq!(format!("{n}|{p}"), "-12.34|0.05");
        // Width: to the right, as a number.
        assert_eq!(format!("{n:9}|{p:9}"), "   -12.34|     0.05");
        assert_eq!(format!("{n:>9}|{p:>9}"), "   -12.34|     0.05");
        assert_eq!(format!("{n:<9}|{p:<9}"), "-12.34   |0.05     ");
        assert_eq!(format!("{n:^9}|{p:^9}"), " -12.34  |  0.05   ");
        assert_eq!(format!("{n:^10}|{p:^10}"), "  -12.34  |   0.05   ");
        // A width that the text already fills, or exceeds.
        assert_eq!(
            format!("{n:6}|{n:5}|{n:0}|{p:4}|{p:1}"),
            "-12.34|-12.34|-12.34|0.05|0.05"
        );
        assert_eq!(format!("{n:7}|{p:5}"), " -12.34| 0.05");
        // Fill.
        assert_eq!(
            format!("{n:*>9}|{p:_<7}|{p:#^8}"),
            "***-12.34|0.05___|##0.05##"
        );
        // Zeros go between the sign and the digits, whatever the alignment
        // and the fill.
        assert_eq!(format!("{n:09}|{p:09}"), "-00012.34|000000.05");
        assert_eq!(format!("{n:<09}|{n:*^09}"), "-00012.34|-00012.34");
        assert_eq!(format!("{n:06}|{n:07}"), "-12.34|-012.34");
        // The plus sign, counted in the width.
        assert_eq!(format!("{n:+}|{p:+}"), "-12.34|+0.05");
        assert_eq!(format!("{p:+7}|{p:<+7}|{p:+07}"), "  +0.05|+0.05  |+000.05");
        assert_eq!(format!("{:+}", Dec32::<2>::ZERO), "+0.00");
        // The alternate flag means nothing for a decimal.
        assert_eq!(format!("{n:#}|{n:#9}"), "-12.34|   -12.34");
    }

    /// A precision adds zeros beyond the digits of the format and never
    /// removes a digit.
    #[test]
    fn precision_never_rounds() {
        let x = Dec32::<2>::from_raw(-1299);
        assert_eq!(format!("{x:.0}|{x:.1}|{x:.2}"), "-12.99|-12.99|-12.99");
        assert_eq!(format!("{x:.3}|{x:.5}"), "-12.990|-12.99000");
        // The added zeros count in the width.
        assert_eq!(
            format!("{x:11.4}|{x:<11.4}|{x:011.4}"),
            "   -12.9900|-12.9900   |-00012.9900"
        );
        assert_eq!(format!("{x:9.1}|{x:+.3}"), "   -12.99|-12.990");
        // Without digits a precision brings the point with it.
        let seven = Dec32::<0>::from_raw(7);
        assert_eq!(format!("{seven:.0}|{seven:.1}|{seven:.3}"), "7|7.0|7.000");
        assert_eq!(
            format!("{seven:6.2}|{seven:06.2}|{seven:+.1}"),
            "  7.00|007.00|+7.0"
        );
        let nine = Dec32::<9>::from_raw(-1);
        assert_eq!(
            format!("{nine:.8}|{nine:.9}|{nine:.10}"),
            "-0.000000001|-0.000000001|-0.0000000010"
        );
        // A long one.
        let long = format!("{:.300}", Dec32::<2>::from_raw(5));
        assert_eq!(long.len(), 302);
        assert!(long.starts_with("0.05000") && long.ends_with("000"));
        assert_eq!(long.trim_end_matches('0'), "0.05");
    }

    /// With no fractional digit the text is that of the raw integer, with
    /// every flag: the rule of `core::fmt` is the reference.
    #[test]
    fn without_digits_the_flags_are_those_of_an_integer() {
        macro_rules! same {
            ($($spec:literal),* $(,)?) => {
                for raw in [0i32, 7, -7, 10, -10, 12_345, -12_345, i32::MAX, i32::MIN] {
                    let (x, wide) = (Dec32::<0>::from_raw(raw), Dec64::<0>::from_raw(raw as i64));
                    $(
                        assert_eq!(format!($spec, x), format!($spec, raw), "{} {raw}", $spec);
                        assert_eq!(format!($spec, wide), format!($spec, raw), "{} {raw}", $spec);
                    )*
                }
                for raw in [i64::MIN, i64::MAX, -1, 9_999_999_999, -10_000_000_000] {
                    let x = Dec64::<0>::from_raw(raw);
                    $(assert_eq!(format!($spec, x), format!($spec, raw), "{} {raw}", $spec);)*
                }
            };
        }
        same!(
            "{}", "{:0}", "{:1}", "{:2}", "{:3}", "{:8}", "{:<8}", "{:^8}", "{:>8}", "{:^9}",
            "{:*<9}", "{:*^9}", "{:#>9}", "{:0>9}", "{:+}", "{:+2}", "{:+8}", "{:<+8}", "{:^+8}",
            "{:08}", "{:+08}", "{:<08}", "{:*^+09}", "{:^12}", "{:^13}", "{:+013}", "{:x<+14}",
            "{:011}", "{:012}", "{:+012}", "{:020}", "{:021}", "{:+021}", "{:^22}", "{:30}",
            "{:030}", "{:-^31}", "{:#}", "{:#12}",
        );
    }

    #[test]
    fn dec64_flags() {
        let x = Dec64::<3>::from_raw(-12_345_678_901_500);
        assert_eq!(format!("{x}"), "-12345678901.500");
        assert_eq!(
            format!("{x:20}|{x:<20}"),
            "    -12345678901.500|-12345678901.500    "
        );
        assert_eq!(
            format!("{x:^19}|{x:=^20}"),
            " -12345678901.500  |==-12345678901.500=="
        );
        assert_eq!(
            format!("{x:020}|{x:+}"),
            "-000012345678901.500|-12345678901.500"
        );
        assert_eq!(
            format!("{x:.5}|{x:.2}"),
            "-12345678901.50000|-12345678901.500"
        );
        let small = Dec64::<18>::from_raw(1);
        assert_eq!(
            format!("{small:+}|{small:23}"),
            "+0.000000000000000001|   0.000000000000000001"
        );
        assert_eq!(format!("{small:.19}"), "0.0000000000000000010");
        assert_eq!(
            format!("{:+25}", Dec64::<18>::MIN),
            "    -9.223372036854775808"
        );
        assert_eq!(
            format!("{:<+25}|", Dec64::<18>::MAX),
            "+9.223372036854775807    |"
        );
        assert_eq!(
            format!("{:+024}", Dec64::<0>::MAX),
            "+00009223372036854775807"
        );
        assert_eq!(
            format!("{:024}", Dec64::<0>::MIN),
            "-00009223372036854775808"
        );
    }

    #[test]
    fn fx_display_flags() {
        use crate::Rounding::{Ceil, Floor};
        let third = Fx32::<16>::from_raw(-21_845);
        let down = third.display::<4>(Floor);
        assert_eq!(
            format!("{down}|{down:9}|{down:<9}|"),
            "-0.3334|  -0.3334|-0.3334  |"
        );
        assert_eq!(format!("{down:^9}|{down:*^10}"), " -0.3334 |*-0.3334**");
        assert_eq!(
            format!("{down:09}|{down:+}|{down:.6}|{down:.2}"),
            "-000.3334|-0.3334|-0.333400|-0.3334"
        );
        // A value that rounds to zero has no minus sign, and takes the plus.
        let zero = Fx32::<16>::from_raw(-5).display::<2>(Ceil);
        assert_eq!(
            format!("{zero}|{zero:+}|{zero:+07}|{zero:6}"),
            "0.00|+0.00|+000.00|  0.00"
        );
        let whole = Fx32::<1>::from_raw(-3).display::<0>(Floor);
        assert_eq!(
            format!("{whole}|{whole:4}|{whole:04}|{whole:.2}|{whole:<4}|"),
            "-2|  -2|-002|-2.00|-2  |"
        );
        assert_eq!(
            format!("{:+014}", Fx32::<0>::MIN.display::<9>(Floor)),
            "-2147483648.000000000"
        );
        assert_eq!(
            format!("{:+024}", Fx32::<0>::MAX.display::<9>(Floor)),
            "+0002147483647.000000000"
        );
    }

    /// The flags never change the digits: without the fill and the added
    /// zeros and sign, the text is the plain one, which `parse` reads back.
    #[test]
    fn flags_keep_the_value() {
        for raw in [
            i32::MIN,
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
            let x = Dec32::<2>::from_raw(raw);
            let plain = format!("{x}");
            assert_eq!(Dec32::parse(&plain), Ok(x));
            assert_eq!(format!("{x:>16}").trim_start(), plain);
            assert_eq!(format!("{x:<16}").trim_end(), plain);
            assert_eq!(format!("{x:^17}").trim(), plain);
            assert_eq!(format!("{x:*^17}").trim_matches('*'), plain);
            assert_eq!(format!("{x:.2}"), plain);
            assert_eq!(format!("{x:.1}"), plain);
            assert_eq!(format!("{x:+}").trim_start_matches('+'), plain);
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
        // A precision below the digits is ignored: nothing is rounded.
        assert_eq!(format!("{:>12.1}", D2::from_raw(1234)), "       12.34");
        assert_eq!(format!("{:+}", D2::from_raw(1234)), "+12.34");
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
            // The flags place the text and never change the digits.
            let d = Q24::ONE.display::<2>(mode);
            assert_eq!(
                std::format!("{d:>9}|{d:+}|{d:.5}|{d:07}|{d:.1}"),
                "     1.00|+1.00|1.00000|0001.00|1.00"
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
