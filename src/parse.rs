//! Decimal text into a binary value: [`Fx32::parse`] and [`Fx64::parse`].
//!
//! A decimal text is rarely a multiple of `2^-F`, so reading it into a
//! binary type is a rounding, and takes a [`Rounding`] mode. The whole text
//! is rounded once: no digit is dropped before the rounding, whatever the
//! length of the fraction.

use crate::{
    Fx32, Fx64, ParseDecError, Rounding,
    convert::shr_round,
    int128::{fit_i64, shr_round_wide},
};

/// A decimal text of the grammar `-?digits(.digits)?`, read for a binary
/// type: its sign, its integer part and its fractional digits.
struct Decimal<'a> {
    negative: bool,
    /// The integer part, or `cap + 1` for every larger one.
    int: u128,
    /// The digits after the point, all in `b'0'..=b'9'`; empty without a
    /// point.
    frac: &'a [u8],
}

/// Read `text` with the grammar of [`Dec32::parse`], for any number of
/// fractional digits. The integer part stops growing above `cap`, so that
/// it cannot overflow, and the syntax is still checked to the end.
/// Precondition: `cap <= 2^63`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "int <= cap + 1 <= 2^63 + 1 before each digit, a value in 0..=9, is added: below 2^67"
)]
const fn read_decimal(text: &str, cap: u128) -> Result<Decimal<'_>, ParseDecError> {
    let mut bytes = text.as_bytes();
    let negative = match bytes {
        [b'-', rest @ ..] => {
            bytes = rest;
            true
        }
        _ => false,
    };
    let mut int: u128 = 0;
    let mut int_digits = false;
    while let [b @ b'0'..=b'9', rest @ ..] = bytes {
        int = int * 10 + (*b - b'0') as u128;
        if int > cap {
            int = cap + 1;
        }
        int_digits = true;
        bytes = rest;
    }
    if !int_digits {
        return Err(ParseDecError::Invalid);
    }
    let frac = match bytes {
        [] => bytes,
        [b'.', frac @ ..] => {
            let mut rest = frac;
            while let [b'0'..=b'9', tail @ ..] = rest {
                rest = tail;
            }
            if frac.is_empty() || !rest.is_empty() {
                return Err(ParseDecError::Invalid);
            }
            frac
        }
        _ => return Err(ParseDecError::Invalid),
    };
    Ok(Decimal {
        negative,
        int,
        frac,
    })
}

/// How the part of a product below the unit compares with a half, in
/// quarters: 0 when it is zero, 1 below a half, 2 for a half, 3 above.
/// Added to four times the integer part, it gives a number whose rounded
/// quarter is the rounding of the exact product, in every mode.
const fn quarters(first: u8, rest_is_zero: bool) -> u8 {
    if first > 5 || (first == 5 && !rest_is_zero) {
        3
    } else if first == 5 {
        2
    } else if first != 0 || !rest_is_zero {
        1
    } else {
        0
    }
}

/// The decimal fraction `0.d1 d2 .. dn` times `2^bits`, exactly: the
/// integer part of the product, and its fractional part in
/// [`quarters`]. Precondition: `bits <= 30`, and every byte is a digit.
///
/// It is the written multiplication of the fraction by `2^bits`, from the
/// last digit to the first, with a carry that stays below `2^bits`. The
/// digits it produces are the fractional part of the product; only the
/// first one, and whether the others are all zero, decide the rounding.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "carry < 2^bits <= 2^30 and a digit is at most 9: t < 10 * 2^30 < 2^34; t % 10 is below 10"
)]
pub(crate) const fn scale_fraction(mut digits: &[u8], bits: u32) -> (u64, u8) {
    let mut carry: u64 = 0;
    let mut first: u8 = 0;
    let mut rest_is_zero = true;
    while let [head @ .., d @ b'0'..=b'9'] = digits {
        rest_is_zero = rest_is_zero && first == 0;
        let t = (((*d - b'0') as u64) << bits) + carry;
        first = (t % 10) as u8;
        carry = t / 10;
        digits = head;
    }
    (carry, quarters(first, rest_is_zero))
}

/// [`scale_fraction`] for the 64-bit type. Precondition: `bits <= 62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "carry < 2^bits <= 2^62 and a digit is at most 9: t < 10 * 2^62 < 2^66; t % 10 is below 10"
)]
pub(crate) const fn scale_fraction_wide(mut digits: &[u8], bits: u32) -> (u128, u8) {
    let mut carry: u128 = 0;
    let mut first: u8 = 0;
    let mut rest_is_zero = true;
    while let [head @ .., d @ b'0'..=b'9'] = digits {
        rest_is_zero = rest_is_zero && first == 0;
        let t = (((*d - b'0') as u128) << bits) + carry;
        first = (t % 10) as u8;
        carry = t / 10;
        digits = head;
    }
    (carry, quarters(first, rest_is_zero))
}

impl<const F: u32> Fx32<F> {
    /// Parse decimal text into a binary value, rounded once per `mode`:
    /// the exact decimal value of the text, rounded to a multiple of
    /// `2^-F`.
    ///
    /// The grammar is that of [`Dec32::parse`]: an optional `-`, at least
    /// one digit, then optionally a `.` followed by at least one digit. No
    /// `+`, exponent, separator or surrounding space. Any number of
    /// fractional digits is read, and every one of them counts: the result
    /// is the correct rounding of the whole text, not of a prefix.
    ///
    /// Reading decimal text into binary is a rounding, so the mode is
    /// explicit and there is no `FromStr`. A text whose rounded value does
    /// not fit is `OutOfRange`; [`ParseDecError::TooManyDigits`] is never
    /// returned. The text written by [`Self::display`] with `DIGITS >= F`
    /// is read back to the same value in every mode.
    ///
    /// ```
    /// use safenum::{Fx32, ParseDecError, Rounding};
    /// const GAIN: Fx32<16> = match Fx32::parse("0.1", Rounding::NearestTiesEven) {
    ///     Ok(v) => v,
    ///     Err(_) => panic!(),
    /// };
    /// assert_eq!(GAIN.raw(), 6554); // 0.1 * 65536 = 6553.6
    /// assert_eq!(Fx32::<16>::parse("0.1", Rounding::Floor), Ok(Fx32::from_raw(6553)));
    /// assert_eq!(Fx32::<3>::parse("-0.625", Rounding::Floor), Ok(Fx32::from_raw(-5))); // exact
    /// assert_eq!(Fx32::<16>::parse("32768", Rounding::Floor), Err(ParseDecError::OutOfRange));
    /// assert_eq!(Fx32::<16>::parse("1e3", Rounding::Floor), Err(ParseDecError::Invalid));
    /// ```
    ///
    /// ```compile_fail
    /// // F = 31 is out of range here too.
    /// use safenum::{Fx32, Rounding};
    /// let _ = Fx32::<31>::parse("1", Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        reason = "F <= 30; int <= 2^(31-F) after the range test, so int << F <= 2^31; the carry is below 2^30: four times their sum, plus 3, is below 2^34, and so is its opposite"
    )]
    pub const fn parse(text: &str, mode: Rounding) -> Result<Self, ParseDecError> {
        let () = Self::SCALE_OK;
        // An integer part above 2^(31-F) never fits, whatever follows.
        let cap: u128 = 1 << (31 - F);
        let decimal = match read_decimal(text, cap) {
            Ok(decimal) => decimal,
            Err(error) => return Err(error),
        };
        if decimal.int > cap {
            return Err(ParseDecError::OutOfRange);
        }
        let (carry, quarters) = scale_fraction(decimal.frac, F);
        // The magnitude in quarters of a step, rounded to a step by the
        // kernel: the quarters stand for the exact fractional part.
        let mag = ((((decimal.int as u64) << F) + carry) * 4 + quarters as u64).cast_signed();
        let wide = shr_round(if decimal.negative { -mag } else { mag }, 2, mode);
        match Self::from_wide(wide) {
            Some(value) => Ok(value),
            None => Err(ParseDecError::OutOfRange),
        }
    }
}

impl<const F: u32> Fx64<F> {
    /// Parse decimal text into a 64-bit binary value, rounded once per
    /// `mode`, with the grammar and the contract of [`Fx32::parse`]: the
    /// exact decimal value of the whole text, rounded to a multiple of
    /// `2^-F`.
    ///
    /// ```
    /// use safenum::{Fx64, ParseDecError, Rounding};
    /// let x = Fx64::<32>::parse("-1234567.000000000116415321826934814453125", Rounding::Floor);
    /// assert_eq!(x, Ok(Fx64::from_raw(-((1_234_567 << 32) + 1)))); // -(1234567 + 2^-33), down
    /// assert_eq!(Fx64::<62>::parse("2", Rounding::Floor), Err(ParseDecError::OutOfRange));
    /// ```
    ///
    /// ```compile_fail
    /// // F = 63 is out of range here too.
    /// use safenum::{Fx64, Rounding};
    /// let _ = Fx64::<63>::parse("1", Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "F <= 62; int <= 2^(63-F) after the range test, so int << F <= 2^63; the carry is below 2^62: four times their sum, plus 3, is below 2^66, and so is its opposite"
    )]
    pub const fn parse(text: &str, mode: Rounding) -> Result<Self, ParseDecError> {
        let () = Self::SCALE_OK;
        // An integer part above 2^(63-F) never fits, whatever follows.
        let cap: u128 = 1 << (63 - F);
        let decimal = match read_decimal(text, cap) {
            Ok(decimal) => decimal,
            Err(error) => return Err(error),
        };
        if decimal.int > cap {
            return Err(ParseDecError::OutOfRange);
        }
        let (carry, quarters) = scale_fraction_wide(decimal.frac, F);
        let mag = (((decimal.int << F) + carry) * 4 + quarters as u128).cast_signed();
        let wide = shr_round_wide(if decimal.negative { -mag } else { mag }, 2, mode);
        match fit_i64(wide) {
            Some(raw) => Ok(Self::from_raw(raw)),
            None => Err(ParseDecError::OutOfRange),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::format;
    use std::string::ToString;

    use super::*;
    use crate::ParseDecError::{Invalid, OutOfRange};
    use crate::Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    #[test]
    fn quarters_compare_with_a_half() {
        // Zero only when every digit is zero.
        assert_eq!(quarters(0, true), 0);
        assert_eq!(quarters(0, false), 1);
        for first in 1..=4 {
            assert_eq!(quarters(first, true), 1);
            assert_eq!(quarters(first, false), 1);
        }
        // A half exactly, or just above it.
        assert_eq!(quarters(5, true), 2);
        assert_eq!(quarters(5, false), 3);
        for first in 6..=9 {
            assert_eq!(quarters(first, true), 3);
            assert_eq!(quarters(first, false), 3);
        }
    }

    #[test]
    fn scale_fraction_multiplies_exactly() {
        // No digit: nothing.
        assert_eq!(scale_fraction(b"", 30), (0, 0));
        assert_eq!(scale_fraction_wide(b"", 62), (0, 0));
        // 0.5 * 2 = 1; 0.25 * 2 = 0.5; 0.75 * 2 = 1.5; 0.3 * 2 = 0.6.
        assert_eq!(scale_fraction(b"5", 1), (1, 0));
        assert_eq!(scale_fraction(b"25", 1), (0, 2));
        assert_eq!(scale_fraction(b"75", 1), (1, 2));
        assert_eq!(scale_fraction(b"3", 1), (0, 3));
        assert_eq!(scale_fraction(b"2", 1), (0, 1));
        // 0.1 * 65536 = 6553.6; 0.625 * 8 = 5; 0.0625 * 8 = 0.5.
        assert_eq!(scale_fraction(b"1", 16), (6553, 3));
        assert_eq!(scale_fraction(b"625", 3), (5, 0));
        assert_eq!(scale_fraction(b"0625", 3), (0, 2));
        // A digit far away decides between a half and more, or zero and more.
        assert_eq!(scale_fraction(b"2500000000000000000000000000", 1), (0, 2));
        assert_eq!(scale_fraction(b"2500000000000000000000000001", 1), (0, 3));
        assert_eq!(scale_fraction(b"2499999999999999999999999999", 1), (0, 1));
        assert_eq!(scale_fraction(b"5000000000000000000000000000", 1), (1, 0));
        assert_eq!(scale_fraction(b"5000000000000000000000000001", 1), (1, 1));
        assert_eq!(scale_fraction(b"0000000000000000000000000000", 30), (0, 0));
        // The largest carry: 0.999.. * 2^30 is just below 2^30.
        assert_eq!(
            scale_fraction(b"99999999999999999999", 30),
            ((1 << 30) - 1, 3)
        );
        assert_eq!(scale_fraction(b"9", 30), (966_367_641, 3)); // 0.9 * 2^30 = 966367641.6
        // Without a shift the fraction itself is the part below the unit.
        assert_eq!(scale_fraction(b"5", 0), (0, 2));
        assert_eq!(scale_fraction(b"49", 0), (0, 1));
        assert_eq!(scale_fraction(b"51", 0), (0, 3));
        // The wide one is the same function on more bits.
        assert_eq!(scale_fraction_wide(b"25", 1), (0, 2));
        assert_eq!(scale_fraction_wide(b"1", 16), (6553, 3));
        assert_eq!(scale_fraction_wide(b"1", 62), (461_168_601_842_738_790, 1)); // ...790.4
        assert_eq!(scale_fraction_wide(b"5", 62), (1 << 61, 0));
        assert_eq!(
            scale_fraction_wide(b"2500000000000000000000000001", 1),
            (0, 3)
        );
        assert_eq!(
            scale_fraction_wide(b"99999999999999999999999999", 62),
            ((1 << 62) - 1, 3)
        );
        assert_eq!(scale_fraction_wide(b"51", 0), (0, 3));
    }

    /// One column per mode, in the order of `MODES`.
    #[test]
    fn parse_rounds_once() {
        // One fractional bit: the raw value counts halves.
        for (text, want) in [
            ("0.25", [0, 1, 0, 1, 0, 1]),
            ("-0.25", [-1, 0, 0, -1, 0, 0]),
            ("0.75", [1, 2, 1, 2, 2, 2]),
            ("-0.75", [-2, -1, -1, -2, -2, -1]),
            ("0.2", [0, 1, 0, 0, 0, 0]),
            ("-0.2", [-1, 0, 0, 0, 0, 0]),
            ("0.3", [0, 1, 0, 1, 1, 1]),
            ("-0.3", [-1, 0, 0, -1, -1, -1]),
            ("0.5", [1; 6]),
            ("-0.5", [-1; 6]),
            ("3", [6; 6]),
            ("-3.0", [-6; 6]),
            ("1.25", [2, 3, 2, 3, 2, 3]),
            ("-1.25", [-3, -2, -2, -3, -2, -2]),
            // A digit far away breaks the tie, or makes the value inexact.
            ("0.25000000000000000000000000000001", [0, 1, 0, 1, 1, 1]),
            ("0.24999999999999999999999999999999", [0, 1, 0, 0, 0, 0]),
            ("0.25000000000000000000000000000000", [0, 1, 0, 1, 0, 1]),
            (
                "-0.25000000000000000000000000000001",
                [-1, 0, 0, -1, -1, -1],
            ),
            ("0.50000000000000000000000000000001", [1, 2, 1, 1, 1, 1]),
            ("0.00000000000000000000000000000001", [0, 1, 0, 0, 0, 0]),
            ("-0.00000000000000000000000000000001", [-1, 0, 0, 0, 0, 0]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Fx32::<1>::parse(text, mode).map(Fx32::raw),
                    Ok(want),
                    "{text} {mode:?}"
                );
                let wide = Fx64::<1>::parse(text, mode).map(Fx64::raw);
                assert_eq!(wide, Ok(want as i64), "{text} {mode:?}");
            }
        }
        // No fractional bit: rounding to an integer.
        for (text, want) in [
            ("2.5", [2, 3, 2, 3, 2, 3]),
            ("-2.5", [-3, -2, -2, -3, -2, -2]),
            ("1.5", [1, 2, 1, 2, 2, 2]),
            ("0.5", [0, 1, 0, 1, 0, 1]),
            ("-0.5", [-1, 0, 0, -1, 0, 0]),
            ("2.49", [2, 3, 2, 2, 2, 2]),
            ("2.51", [2, 3, 2, 3, 3, 3]),
            ("7", [7; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Fx32::<0>::parse(text, mode).map(Fx32::raw),
                    Ok(want),
                    "{text} {mode:?}"
                );
                let wide = Fx64::<0>::parse(text, mode).map(Fx64::raw);
                assert_eq!(wide, Ok(want as i64), "{text} {mode:?}");
            }
        }
        // 0.1 * 2^16 = 6553.6, and its opposite.
        for (text, want) in [
            ("0.1", [6553, 6554, 6553, 6554, 6554, 6554]),
            ("-0.1", [-6554, -6553, -6553, -6554, -6554, -6554]),
            ("1.1", [72_089, 72_090, 72_089, 72_090, 72_090, 72_090]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Fx32::<16>::parse(text, mode).map(Fx32::raw),
                    Ok(want),
                    "{text} {mode:?}"
                );
            }
        }
        // 0.1 * 2^62 = 461168601842738790.4.
        let f = 461_168_601_842_738_790;
        for (mode, want) in MODES.into_iter().zip([f, f + 1, f, f, f, f]) {
            assert_eq!(
                Fx64::<62>::parse("0.1", mode).map(Fx64::raw),
                Ok(want),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn parse_is_exact_when_the_text_is_a_binary_fraction() {
        for mode in MODES {
            assert_eq!(Fx32::<3>::parse("0.625", mode), Ok(Fx32::from_raw(5)));
            assert_eq!(Fx32::<3>::parse("-0.125", mode), Ok(Fx32::from_raw(-1)));
            assert_eq!(Fx32::<3>::parse("-0.1250000", mode), Ok(Fx32::from_raw(-1)));
            assert_eq!(Fx32::<24>::parse("0.5", mode), Ok(Fx32::from_raw(1 << 23)));
            assert_eq!(
                Fx32::<24>::parse("-127.5", mode),
                Ok(Fx32::from_raw(-255 << 23))
            );
            assert_eq!(Fx32::<16>::parse("0", mode), Ok(Fx32::ZERO));
            assert_eq!(Fx32::<16>::parse("-0", mode), Ok(Fx32::ZERO));
            assert_eq!(Fx32::<16>::parse("-0.000", mode), Ok(Fx32::ZERO));
            assert_eq!(
                Fx32::<16>::parse("007.50", mode),
                Ok(Fx32::from_raw(15 << 15))
            );
            assert_eq!(Fx32::<16>::parse("1", mode), Ok(Fx32::ONE));
            // 2^-16 written out in full.
            assert_eq!(
                Fx32::<16>::parse("0.0000152587890625", mode),
                Ok(Fx32::from_raw(1))
            );
            assert_eq!(Fx64::<32>::parse("0.5", mode), Ok(Fx64::from_raw(1 << 31)));
            assert_eq!(Fx64::<32>::parse("-3", mode), Ok(Fx64::from_raw(-3 << 32)));
            // 2^-33 is half a step of 32 bits: exact with 33.
            let text = "0.000000000116415321826934814453125";
            assert_eq!(Fx64::<33>::parse(text, mode), Ok(Fx64::from_raw(1)));
        }
        // ... and a tie with 32.
        let text = "0.000000000116415321826934814453125";
        for (mode, want) in MODES.into_iter().zip([0, 1, 0, 1, 0, 1]) {
            assert_eq!(
                Fx64::<32>::parse(text, mode).map(Fx64::raw),
                Ok(want),
                "{mode:?}"
            );
        }
    }

    /// The ends of the range. Columns as `MODES`; `None` is `OutOfRange`.
    #[test]
    fn parse_range() {
        const MAX: Option<i32> = Some(i32::MAX);
        const MIN: Option<i32> = Some(i32::MIN);
        // Q16.16: MAX is 32767.9999847412109375, one step is 0.0000152587890625.
        for (text, want) in [
            ("32767.9999847412109375", [MAX; 6]),
            ("32767.99999", [MAX, None, MAX, MAX, MAX, MAX]),
            ("32767.999995", [MAX, None, MAX, None, None, None]),
            // Half a step above MAX: a tie between MAX, which is odd, and 2^31.
            (
                "32767.99999237060546875",
                [MAX, None, MAX, None, None, None],
            ),
            ("32768", [None; 6]),
            ("32768.0", [None; 6]),
            ("32769", [None; 6]),
            ("99999999999999999999999999999999999999", [None; 6]),
            ("-32768", [MIN; 6]),
            ("-32768.000000", [MIN; 6]),
            ("-32768.000001", [None, MIN, MIN, MIN, MIN, MIN]),
            ("-32768.00001", [None, MIN, MIN, None, None, None]),
            // Half a step below MIN: a tie between MIN, which is even, and
            // a value out of range; towards plus infinity it is MIN.
            ("-32768.00000762939453125", [None, MIN, MIN, None, MIN, MIN]),
            ("-32769", [None; 6]),
            ("-99999999999999999999999999999999999999.5", [None; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx32::<16>::parse(text, mode).map(Fx32::raw);
                assert_eq!(got, want.ok_or(OutOfRange), "{text} {mode:?}");
            }
        }
        for mode in MODES {
            // Every format, at its ends.
            assert_eq!(Fx32::<0>::parse("2147483647", mode), Ok(Fx32::MAX));
            assert_eq!(Fx32::<0>::parse("2147483648", mode), Err(OutOfRange));
            assert_eq!(Fx32::<0>::parse("-2147483648", mode), Ok(Fx32::MIN));
            assert_eq!(Fx32::<0>::parse("-2147483649", mode), Err(OutOfRange));
            let max = "1.999999999068677425384521484375";
            assert_eq!(Fx32::<30>::parse(max, mode), Ok(Fx32::MAX));
            assert_eq!(Fx32::<30>::parse("2", mode), Err(OutOfRange));
            assert_eq!(Fx32::<30>::parse("-2", mode), Ok(Fx32::MIN));
            assert_eq!(Fx32::<30>::parse("-3", mode), Err(OutOfRange));
            assert_eq!(Fx32::<30>::parse("-2.5", mode), Err(OutOfRange));
            assert_eq!(Fx64::<0>::parse("9223372036854775807", mode), Ok(Fx64::MAX));
            assert_eq!(
                Fx64::<0>::parse("9223372036854775808", mode),
                Err(OutOfRange)
            );
            assert_eq!(
                Fx64::<0>::parse("-9223372036854775808", mode),
                Ok(Fx64::MIN)
            );
            assert_eq!(
                Fx64::<0>::parse("-9223372036854775809", mode),
                Err(OutOfRange)
            );
            let max = "1.99999999999999999978315956550289911319850943982601165771484375";
            assert_eq!(Fx64::<62>::parse(max, mode), Ok(Fx64::MAX));
            assert_eq!(Fx64::<62>::parse("2", mode), Err(OutOfRange));
            assert_eq!(Fx64::<62>::parse("-2", mode), Ok(Fx64::MIN));
            assert_eq!(Fx64::<62>::parse("-3", mode), Err(OutOfRange));
            let max = "2147483647.99999999976716935634613037109375";
            assert_eq!(Fx64::<32>::parse(max, mode), Ok(Fx64::MAX));
            assert_eq!(Fx64::<32>::parse("2147483648", mode), Err(OutOfRange));
            assert_eq!(Fx64::<32>::parse("-2147483648", mode), Ok(Fx64::MIN));
        }
        // Rounding up from just below the end of an integer format.
        for (mode, want) in MODES.into_iter().zip([MAX, None, MAX, None, None, None]) {
            let got = Fx32::<0>::parse("2147483647.5", mode).map(Fx32::raw);
            assert_eq!(got, want.ok_or(OutOfRange), "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip([None, MIN, MIN, None, MIN, MIN]) {
            let got = Fx32::<0>::parse("-2147483648.5", mode).map(Fx32::raw);
            assert_eq!(got, want.ok_or(OutOfRange), "{mode:?}");
        }
        let (max, min) = (Some(i64::MAX), Some(i64::MIN));
        for (mode, want) in MODES.into_iter().zip([max, None, max, None, None, None]) {
            let got = Fx64::<0>::parse("9223372036854775807.5", mode).map(Fx64::raw);
            assert_eq!(got, want.ok_or(OutOfRange), "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip([None, min, min, None, min, min]) {
            let got = Fx64::<0>::parse("-9223372036854775808.5", mode).map(Fx64::raw);
            assert_eq!(got, want.ok_or(OutOfRange), "{mode:?}");
        }
    }

    #[test]
    fn parse_rejects() {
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
            "x1.2",
            "1.2 ",
            "1..2",
            "-1.x",
            "99999999999999999999999999999999x",
            "99999999999999999999999999999999.",
            "99999999999999999999999999999999.5x",
        ] {
            for mode in MODES {
                assert_eq!(Fx32::<16>::parse(text, mode), Err(Invalid), "{text:?}");
                assert_eq!(Fx64::<32>::parse(text, mode), Err(Invalid), "{text:?}");
            }
        }
        // Far beyond the range: no overflow, and the syntax is still read
        // to the end.
        let long = "9".repeat(200);
        assert_eq!(Fx32::<16>::parse(&long, Floor), Err(OutOfRange));
        assert_eq!(Fx64::<32>::parse(&long, Floor), Err(OutOfRange));
        assert_eq!(
            Fx32::<16>::parse(&format!("-{long}.{long}"), Ceil),
            Err(OutOfRange)
        );
        assert_eq!(
            Fx64::<32>::parse(&format!("-{long}.{long}"), Ceil),
            Err(OutOfRange)
        );
        assert_eq!(Fx32::<16>::parse(&format!("{long}x"), Floor), Err(Invalid));
        assert_eq!(
            Fx64::<32>::parse(&format!("{long}.{long}x"), Floor),
            Err(Invalid)
        );
        // Any number of digits is read, on either side of the point.
        let zeros = "0".repeat(200);
        assert_eq!(
            Fx32::<16>::parse(&format!("{zeros}1.5{zeros}"), Floor),
            Ok(Fx32::from_raw(3 << 15))
        );
        assert_eq!(
            Fx64::<32>::parse(&format!("0.{long}"), Floor),
            Ok(Fx64::from_raw((1 << 32) - 1))
        );
        assert_eq!(Fx64::<32>::parse(&format!("0.{long}"), Ceil), Ok(Fx64::ONE));
        assert_eq!(
            Fx32::<16>::parse(&format!("0.{long}"), NearestTiesEven),
            Ok(Fx32::ONE)
        );
        assert_eq!(
            Fx32::<16>::parse(&format!("0.{zeros}1"), Ceil),
            Ok(Fx32::from_raw(1))
        );
        assert_eq!(
            Fx32::<16>::parse(&format!("-0.{zeros}1"), Floor),
            Ok(Fx32::from_raw(-1))
        );
        assert_eq!(
            Fx32::<16>::parse(&format!("-0.{zeros}1"), Trunc),
            Ok(Fx32::ZERO)
        );
        // Usable in a constant.
        const HALF: Fx32<24> = match Fx32::parse("0.5", NearestTiesAway) {
            Ok(v) => v,
            Err(_) => Fx32::ZERO,
        };
        assert_eq!(HALF.raw(), 1 << 23);
        const WIDE: Fx64<40> = match Fx64::parse("-0.5", NearestTiesUp) {
            Ok(v) => v,
            Err(_) => Fx64::ZERO,
        };
        assert_eq!(WIDE.raw(), -(1 << 39));
    }

    /// The text of `display` with at least as many digits as fractional
    /// bits is exact: `parse` gives the value back, whatever the two modes.
    #[test]
    fn parse_reads_display_back() {
        for raw in [
            i32::MIN,
            i32::MIN + 1,
            -12_345,
            -256,
            -1,
            0,
            1,
            255,
            256,
            12_345,
            i32::MAX,
        ] {
            for shown in MODES {
                for read in MODES {
                    let x = Fx32::<9>::from_raw(raw);
                    let text = x.display::<9>(shown).to_string();
                    assert_eq!(Fx32::parse(&text, read), Ok(x), "{text}");
                    let x = Fx32::<3>::from_raw(raw);
                    let text = x.display::<3>(shown).to_string();
                    assert_eq!(Fx32::parse(&text, read), Ok(x), "{text}");
                    let text = x.display::<7>(shown).to_string();
                    assert_eq!(Fx32::parse(&text, read), Ok(x), "{text}");
                    let x = Fx32::<0>::from_raw(raw);
                    let text = x.display::<0>(shown).to_string();
                    assert_eq!(Fx32::parse(&text, read), Ok(x), "{text}");
                }
            }
        }
    }
}
