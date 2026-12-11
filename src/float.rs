//! Conversions to and from binary floating point (feature `float`).
//!
//! A float is taken as the exact number its bits stand for, and built from
//! its bits: no floating-point operation runs here, so the conversions are
//! exact where the result is representable, correctly rounded in the mode
//! asked for where it is not, and they need no floating-point support from
//! the target.

use crate::convert::{Reciprocal, to_i32};
use crate::int128::{fit_i64, shr_round_wide};
use crate::{Dec32, Fx32, Rounding};

/// The layout of a binary interchange format: the widths of its fraction
/// and of its exponent.
#[derive(Clone, Copy)]
struct Format {
    frac: u32,
    exp: u32,
}

const F32: Format = Format { frac: 23, exp: 8 };
const F64: Format = Format { frac: 52, exp: 11 };

impl Format {
    /// The largest biased exponent, which marks an infinity or a NaN.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "exp is 8 or 11: the shift is in range and 2^exp - 1 is positive"
    )]
    const fn max(self) -> u64 {
        (1u64 << self.exp) - 1
    }

    /// The bias of the exponent: 127 or 1023.
    #[expect(clippy::cast_possible_truncation, reason = "the bias is at most 1023")]
    const fn bias(self) -> i32 {
        (self.max() >> 1) as i32
    }
}

/// The sign of a finite float, and the integers `m` and `e` with the
/// magnitude `m * 2^e`: `m < 2^53` and `e` in `-1074..=971`. `None` for an
/// infinity or a NaN.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "frac is 23 or 52, so the shifts are in range and 2^frac - 1 is positive; the exponents are below 2^11, far from the ends of an i32"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "a biased exponent is below 2^11 and a fraction width is 23 or 52"
)]
const fn decode(bits: u64, fmt: Format) -> Option<(bool, u64, i32)> {
    let fraction = bits & ((1u64 << fmt.frac) - 1);
    let biased = (bits >> fmt.frac) & fmt.max();
    let negative = (bits >> (fmt.frac + fmt.exp)) & 1 != 0;
    if biased == fmt.max() {
        return None;
    }
    // The exponent of the last bit of the significand.
    let last = 1 - fmt.bias() - fmt.frac as i32;
    if biased == 0 {
        // Zero or a subnormal: no implicit bit.
        Some((negative, fraction, last))
    } else {
        Some((
            negative,
            // The implicit bit, above the fraction.
            fraction + (1u64 << fmt.frac),
            last + biased as i32 - 1,
        ))
    }
}

/// The rounding in `mode` of `±m * mult * 2^e`, when it fits an `i32`.
///
/// `m < 2^53` and `mult <= 2^30`, so the product is exact on 83 bits; only
/// the shift rounds.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "m < 2^53 and mult <= 2^30: the product is below 2^83, and below 2^115 once shifted by at most 31; such a value has a negation"
)]
#[expect(
    clippy::cast_possible_wrap,
    reason = "the magnitude is below 2^115: it keeps its value as an i128"
)]
const fn to_raw(negative: bool, m: u64, e: i32, mult: u64, mode: Rounding) -> Option<i32> {
    let product = m as u128 * mult as u128;
    if product == 0 {
        return Some(0);
    }
    if e >= 32 {
        // The magnitude is at least 2^32.
        return None;
    }
    let up = if e >= 0 { e.unsigned_abs() } else { 0 };
    let wide = (product << up) as i128;
    let signed = if negative { -wide } else { wide };
    let rounded = if e >= 0 {
        signed
    } else {
        // Beyond 126 places the value is below 2^-43 whatever the shift:
        // nearer to zero than to a half, as it is at 126.
        let down = e.unsigned_abs();
        shr_round_wide(signed, if down >= 127 { 126 } else { down }, mode)
    };
    match fit_i64(rounded) {
        Some(v) => to_i32(v),
        None => None,
    }
}

/// Whether the magnitude of a float is rounded up, away from zero.
///
/// `inexact`: the value lies strictly between two floats. `half`: where it
/// lies against their midpoint, negative below, zero on it, positive above.
const fn rounds_up(inexact: bool, half: i8, negative: bool, odd: bool, mode: Rounding) -> bool {
    if !inexact {
        return false;
    }
    match mode {
        Rounding::Floor => negative,
        Rounding::Ceil => !negative,
        Rounding::Trunc => false,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            if half != 0 {
                half == 1
            } else {
                match mode {
                    Rounding::NearestTiesAway => true,
                    Rounding::NearestTiesUp => !negative,
                    _ => odd,
                }
            }
        }
    }
}

/// The bits of the float that rounds `±(q + s) * 2^e` in `mode`, where `s`
/// is a fraction in `[0, 1)` that is not zero exactly when `sticky`.
///
/// The callers keep the result in the normal range of the format: its
/// exponent is between -64 and 32. A caller that sets `sticky` gives a `q`
/// of more bits than the significand, so that `s` lies below the bits that
/// are cut; a `q` that fits the significand is exact.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q != 0, so bits is in 1..=128 and each shift count is below 128; the mantissa is below 2^53, so it can take one more; e and the widths are small, far from the ends of an i32; the sign, the exponent and the fraction fill disjoint bits of a u64"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the mantissa is cut to at most 53 bits; a shift count is below 128; the carry is 0 or 1; the biased exponent is positive for every caller"
)]
const fn encode(negative: bool, q: u128, e: i32, sticky: bool, mode: Rounding, fmt: Format) -> u64 {
    let sign = (negative as u64) << (fmt.frac + fmt.exp);
    if q == 0 {
        return sign;
    }
    // The precision: the fraction and the implicit bit.
    let precision = fmt.frac + 1;
    let bits = 128 - q.leading_zeros();
    let (mantissa, exponent, inexact, half) = if bits > precision {
        let shift = bits - precision;
        let rest = q & ((1u128 << shift) - 1);
        let mid = 1u128 << (shift - 1);
        let half = if rest > mid || (rest == mid && sticky) {
            1
        } else if rest < mid {
            -1
        } else {
            0
        };
        (
            (q >> shift) as u64,
            e + shift as i32,
            rest != 0 || sticky,
            half,
        )
    } else {
        let shift = precision - bits;
        ((q as u64) << shift, e - shift as i32, false, 0)
    };
    let up = rounds_up(inexact, half, negative, mantissa & 1 != 0, mode);
    // Rounded up from all ones, the significand is the next power of two:
    // its fraction is zero and the carry goes to the exponent.
    let rounded = mantissa + up as u64;
    let carry = (rounded >> precision) as i32;
    // The exponent of the leading bit, biased. The three fields do not
    // overlap, so their sum joins them.
    let biased = (exponent + carry + fmt.frac as i32 + fmt.bias()) as u64;
    sign + (biased << fmt.frac) + (rounded & ((1u64 << fmt.frac) - 1))
}

impl<const F: u32> Fx32<F> {
    /// The value of a binary number on 128 bits and its exponent.
    #[expect(clippy::cast_possible_wrap, reason = "F <= 30")]
    const fn float_bits(self, mode: Rounding, fmt: Format) -> u64 {
        let () = Self::SCALE_OK;
        encode(
            self.0 < 0,
            self.0.unsigned_abs() as u128,
            0i32.wrapping_sub(F as i32),
            false,
            mode,
            fmt,
        )
    }

    /// Converts to an `f64`. The result is always exact: the integer of an
    /// `Fx32` has 31 bits and an `f64` holds 53.
    ///
    /// ```
    /// use safenum::Fx32;
    ///
    /// let x = Fx32::<8>::from_raw(-384); // -1.5
    /// assert_eq!(x.to_f64(), -1.5);
    /// ```
    #[must_use]
    pub const fn to_f64(self) -> f64 {
        f64::from_bits(self.float_bits(Rounding::Trunc, F64))
    }

    /// Converts to an `f32`, rounded in `mode`.
    ///
    /// The result is exact when the integer of the value fits 24 bits once
    /// its trailing zeros are removed, and always when `|raw| <= 2^24`.
    /// Otherwise it is the neighbouring `f32` that `mode` selects.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let x = Fx32::<0>::from_raw((1 << 24) + 1); // 16_777_217
    /// assert_eq!(x.to_f32(Rounding::Floor), 16_777_216.0);
    /// assert_eq!(x.to_f32(Rounding::Ceil), 16_777_218.0);
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the bits of an f32 are built in the low half"
    )]
    pub const fn to_f32(self, mode: Rounding) -> f32 {
        f32::from_bits(self.float_bits(mode, F32) as u32)
    }

    /// Converts an `f64`, rounded in `mode` to a multiple of `2^-F`.
    ///
    /// The float is taken as the exact number it stands for. Returns `None`
    /// for a NaN, an infinity, and a value whose rounding is out of range.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let x = Fx32::<8>::checked_from_f64(0.1, Rounding::NearestTiesEven);
    /// assert_eq!(x, Some(Fx32::from_raw(26))); // 25.6 rounds to 26
    /// assert_eq!(Fx32::<8>::checked_from_f64(f64::NAN, Rounding::Floor), None);
    /// assert_eq!(Fx32::<8>::checked_from_f64(1e10, Rounding::Floor), None);
    /// ```
    #[must_use]
    pub const fn checked_from_f64(x: f64, mode: Rounding) -> Option<Self> {
        Self::from_float_bits(x.to_bits(), mode, F64)
    }

    /// Converts an `f32`, rounded in `mode` to a multiple of `2^-F`.
    ///
    /// The float is taken as the exact number it stands for. Returns `None`
    /// for a NaN, an infinity, and a value whose rounding is out of range.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let x = Fx32::<8>::checked_from_f32(-1.5, Rounding::Trunc);
    /// assert_eq!(x, Some(Fx32::from_raw(-384)));
    /// ```
    #[must_use]
    pub const fn checked_from_f32(x: f32, mode: Rounding) -> Option<Self> {
        Self::from_float_bits(x.to_bits() as u64, mode, F32)
    }

    #[expect(clippy::cast_possible_wrap, reason = "F <= 30")]
    const fn from_float_bits(bits: u64, mode: Rounding, fmt: Format) -> Option<Self> {
        let () = Self::SCALE_OK;
        let Some((negative, m, e)) = decode(bits, fmt) else {
            return None;
        };
        // e >= -1074 and F <= 30: the sum is far from the ends of an i32.
        match to_raw(negative, m, e.wrapping_add(F as i32), 1, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }
}

impl<const D: u32> Dec32<D> {
    /// The quotient of the raw value by the scale, on 96 fractional bits,
    /// rounded to a float: the last bit of the quotient is the sticky one.
    const fn float_bits(self, mode: Rounding, fmt: Format) -> u64 {
        let () = Self::SCALE_OK;
        let by = const { Reciprocal::exact(Self::SCALE.cast_unsigned()) };
        // |raw| <= 2^31: shifted by 96 it is at most 2^127.
        let (q, r) = by.div_rem_wide((self.0.unsigned_abs() as u128) << 96);
        encode(self.0 < 0, q, -96, r != 0, mode, fmt)
    }

    /// Converts to an `f64`, rounded in `mode`.
    ///
    /// The result is exact only when the value is a binary fraction, as
    /// `0.5` or `12.25` are and `0.1` is not. Otherwise it is the
    /// neighbouring `f64` that `mode` selects: with
    /// [`Rounding::NearestTiesEven`], the float that the literal of the
    /// value denotes.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let x = Dec32::<2>::from_raw(1234); // 12.34
    /// assert_eq!(x.to_f64(Rounding::NearestTiesEven), 12.34);
    /// assert!(x.to_f64(Rounding::Floor) < x.to_f64(Rounding::Ceil));
    /// let exact = Dec32::<2>::from_raw(1225); // 12.25
    /// assert_eq!(exact.to_f64(Rounding::Floor), exact.to_f64(Rounding::Ceil));
    /// ```
    #[must_use]
    pub const fn to_f64(self, mode: Rounding) -> f64 {
        f64::from_bits(self.float_bits(mode, F64))
    }

    /// Converts to an `f32`, rounded in `mode`.
    ///
    /// The result is exact only when the value is a binary fraction that 24
    /// bits hold. Otherwise it is the neighbouring `f32` that `mode`
    /// selects, rounded once from the exact value.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let x = Dec32::<2>::from_raw(1234); // 12.34
    /// assert_eq!(x.to_f32(Rounding::NearestTiesEven), 12.34);
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the bits of an f32 are built in the low half"
    )]
    pub const fn to_f32(self, mode: Rounding) -> f32 {
        f32::from_bits(self.float_bits(mode, F32) as u32)
    }

    /// Converts an `f64`, rounded in `mode` to a multiple of `10^-D`.
    ///
    /// The float is taken as the exact number it stands for, which is
    /// seldom the decimal that was written: `0.285` is stored slightly
    /// below 0.285, and rounds down to two places. Returns `None` for a
    /// NaN, an infinity, and a value whose rounding is out of range.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let x = Dec32::<2>::checked_from_f64(12.34, Rounding::NearestTiesEven);
    /// assert_eq!(x, Some(Dec32::from_raw(1234)));
    /// let y = Dec32::<2>::checked_from_f64(0.285, Rounding::NearestTiesAway);
    /// assert_eq!(y, Some(Dec32::from_raw(28)));
    /// assert_eq!(Dec32::<2>::checked_from_f64(f64::INFINITY, Rounding::Floor), None);
    /// ```
    #[must_use]
    pub const fn checked_from_f64(x: f64, mode: Rounding) -> Option<Self> {
        Self::from_float_bits(x.to_bits(), mode, F64)
    }

    /// Converts an `f32`, rounded in `mode` to a multiple of `10^-D`.
    ///
    /// The float is taken as the exact number it stands for. Returns `None`
    /// for a NaN, an infinity, and a value whose rounding is out of range.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let x = Dec32::<2>::checked_from_f32(-0.5, Rounding::Trunc);
    /// assert_eq!(x, Some(Dec32::from_raw(-50)));
    /// ```
    #[must_use]
    pub const fn checked_from_f32(x: f32, mode: Rounding) -> Option<Self> {
        Self::from_float_bits(x.to_bits() as u64, mode, F32)
    }

    const fn from_float_bits(bits: u64, mode: Rounding, fmt: Format) -> Option<Self> {
        let () = Self::SCALE_OK;
        let Some((negative, m, e)) = decode(bits, fmt) else {
            return None;
        };
        match to_raw(negative, m, e, Self::SCALE.cast_unsigned(), mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Rounding::*;

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    #[test]
    fn decode_reads_the_three_fields() {
        // 1.0 = 2^52 * 2^-52; -1.5 = 3 * 2^51 * 2^-52.
        assert_eq!(decode(1.0f64.to_bits(), F64), Some((false, 1 << 52, -52)));
        assert_eq!(decode((-1.5f64).to_bits(), F64), Some((true, 3 << 51, -52)));
        assert_eq!(
            decode(1.0f32.to_bits() as u64, F32),
            Some((false, 1 << 23, -23))
        );
        // Zero, both signs, and the smallest subnormals: no implicit bit.
        assert_eq!(decode(0, F64), Some((false, 0, -1074)));
        assert_eq!(decode((-0.0f64).to_bits(), F64), Some((true, 0, -1074)));
        assert_eq!(decode(1, F64), Some((false, 1, -1074)));
        assert_eq!(decode(1, F32), Some((false, 1, -149)));
        // The smallest normal and the largest finite value.
        assert_eq!(
            decode(f64::MIN_POSITIVE.to_bits(), F64),
            Some((false, 1 << 52, -1074))
        );
        assert_eq!(
            decode(f64::MAX.to_bits(), F64),
            Some((false, (1 << 53) - 1, 971))
        );
        assert_eq!(
            decode(f32::MAX.to_bits() as u64, F32),
            Some((false, (1 << 24) - 1, 104))
        );
        // Infinities and NaNs, of both signs and both formats.
        for x in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -f64::NAN] {
            assert_eq!(decode(x.to_bits(), F64), None);
        }
        for x in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert_eq!(decode(x.to_bits() as u64, F32), None);
        }
        assert_eq!((F32.bias(), F64.bias()), (127, 1023));
    }

    /// `2^24 + 1` is the first integer an `f32` cannot hold: it lies midway
    /// between 16_777_216 (even significand) and 16_777_218.
    #[test]
    fn fx_to_f32_rounds_in_each_mode() {
        //            Floor         Ceil          Trunc         Away          Even          Up
        let table: [(i32, [f32; 6]); 6] = [
            (
                (1 << 24) + 1,
                [
                    16_777_216.0,
                    16_777_218.0,
                    16_777_216.0,
                    16_777_218.0,
                    16_777_216.0,
                    16_777_218.0,
                ],
            ),
            (
                -(1 << 24) - 1,
                [
                    -16_777_218.0,
                    -16_777_216.0,
                    -16_777_216.0,
                    -16_777_218.0,
                    -16_777_216.0,
                    -16_777_216.0,
                ],
            ),
            // Midway between 16_777_218 (odd significand) and 16_777_220.
            (
                (1 << 24) + 3,
                [
                    16_777_218.0,
                    16_777_220.0,
                    16_777_218.0,
                    16_777_220.0,
                    16_777_220.0,
                    16_777_220.0,
                ],
            ),
            // 2^25 - 1, midway between 33_554_430 (odd) and 2^25: the
            // rounding up carries into the next power of two.
            (
                (1 << 25) - 1,
                [
                    33_554_430.0,
                    33_554_432.0,
                    33_554_430.0,
                    33_554_432.0,
                    33_554_432.0,
                    33_554_432.0,
                ],
            ),
            // 2^26 + 3: a quarter above 67_108_864, below the midpoint.
            (
                (1 << 26) + 3,
                [
                    67_108_864.0,
                    67_108_872.0,
                    67_108_864.0,
                    67_108_864.0,
                    67_108_864.0,
                    67_108_864.0,
                ],
            ),
            // 2^26 + 5: above the midpoint.
            (
                (1 << 26) + 5,
                [
                    67_108_864.0,
                    67_108_872.0,
                    67_108_864.0,
                    67_108_872.0,
                    67_108_872.0,
                    67_108_872.0,
                ],
            ),
        ];
        for (raw, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx32::<0>::from_raw(raw).to_f32(mode);
                assert_eq!(got.to_bits(), want.to_bits(), "{raw} {mode:?}");
            }
        }
    }

    #[test]
    fn fx_to_float_is_exact_where_it_fits() {
        for mode in MODES {
            // Up to 24 significant bits, an f32 holds the value.
            assert_eq!(Fx32::<8>::from_raw(-384).to_f32(mode), -1.5);
            assert_eq!(Fx32::<0>::from_raw(1 << 24).to_f32(mode), 16_777_216.0);
            // 2^-30.
            assert_eq!(Fx32::<30>::from_raw(1).to_f32(mode).to_bits(), 0x3080_0000);
            assert_eq!(Fx32::<0>::from_raw(i32::MIN).to_f32(mode), -2_147_483_648.0);
            assert_eq!(Fx32::<4>::from_raw(0).to_f32(mode).to_bits(), 0);
        }
        assert_eq!(Fx32::<8>::from_raw(-384).to_f64(), -1.5);
        assert_eq!(Fx32::<0>::from_raw(i32::MAX).to_f64(), 2_147_483_647.0);
        assert_eq!(Fx32::<0>::from_raw(i32::MIN).to_f64(), -2_147_483_648.0);
        assert_eq!(
            Fx32::<30>::from_raw(i32::MAX).to_f64(),
            1.999_999_999_068_677_4
        );
        assert_eq!(Fx32::<30>::from_raw(1).to_f64(), 9.313_225_746_154_785e-10);
        // Zero is the positive zero.
        assert_eq!(Fx32::<16>::from_raw(0).to_f64().to_bits(), 0);
    }

    /// One tenth is not a binary fraction: in an `f64` its neighbours are
    /// `0x3FB9_9999_9999_9999` below and `..999A` above, the nearer.
    #[test]
    fn dec_to_float_rounds_in_each_mode() {
        const LO: u64 = 0x3FB9_9999_9999_9999;
        const HI: u64 = 0x3FB9_9999_9999_999A;
        const NEG: u64 = 1 << 63;
        //                 Floor      Ceil       Trunc      Away       Even       Up
        let table: [(i32, [u64; 6]); 2] = [
            (1, [LO, HI, LO, HI, HI, HI]),
            (
                -1,
                [NEG | HI, NEG | LO, NEG | LO, NEG | HI, NEG | HI, NEG | HI],
            ),
        ];
        for (raw, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Dec32::<1>::from_raw(raw).to_f64(mode);
                assert_eq!(got.to_bits(), want, "{raw} {mode:?}");
            }
        }
        // In an f32 the neighbours are 0x3DCC_CCCC and 0x3DCC_CCCD, the nearer.
        let want32: [u32; 6] = [
            0x3DCC_CCCC,
            0x3DCC_CCCD,
            0x3DCC_CCCC,
            0x3DCC_CCCD,
            0x3DCC_CCCD,
            0x3DCC_CCCD,
        ];
        for (mode, want) in MODES.into_iter().zip(want32) {
            assert_eq!(Dec32::<1>::from_raw(1).to_f32(mode).to_bits(), want);
        }
    }

    #[test]
    fn dec_to_float_is_exact_for_a_binary_fraction() {
        for mode in MODES {
            assert_eq!(Dec32::<2>::from_raw(1225).to_f64(mode), 12.25);
            assert_eq!(Dec32::<2>::from_raw(-1225).to_f32(mode), -12.25);
            assert_eq!(
                Dec32::<0>::from_raw(i32::MIN).to_f64(mode),
                -2_147_483_648.0
            );
            assert_eq!(Dec32::<9>::from_raw(500_000_000).to_f64(mode), 0.5);
            assert_eq!(Dec32::<3>::from_raw(0).to_f64(mode).to_bits(), 0);
            assert_eq!(Dec32::<3>::from_raw(0).to_f32(mode).to_bits(), 0);
        }
        // The nearest float of a decimal is the one its literal denotes.
        assert_eq!(Dec32::<2>::from_raw(1234).to_f64(NearestTiesEven), 12.34);
        assert_eq!(Dec32::<9>::from_raw(1).to_f64(NearestTiesEven), 1e-9);
        assert_eq!(
            Dec32::<9>::from_raw(i32::MAX).to_f64(NearestTiesEven),
            2.147_483_647
        );
        assert_eq!(Dec32::<2>::from_raw(1234).to_f32(NearestTiesEven), 12.34);
    }

    /// A float on a midpoint of the target: 0.125 is 12.5 hundredths, and
    /// 0.25 is half a unit of `Fx32<1>`.
    #[test]
    fn from_float_rounds_in_each_mode() {
        //                    Floor Ceil Trunc Away Even Up
        let dec: [(f64, [i32; 6]); 4] = [
            (0.125, [12, 13, 12, 13, 12, 13]),
            (-0.125, [-13, -12, -12, -13, -12, -12]),
            (0.375, [37, 38, 37, 38, 38, 38]),
            // 0.285 is stored below 0.285: 28.499... hundredths.
            (0.285, [28, 29, 28, 28, 28, 28]),
        ];
        for (x, want) in dec {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Dec32::<2>::checked_from_f64(x, mode);
                assert_eq!(got, Some(Dec32::from_raw(want)), "{x} {mode:?}");
            }
        }
        let fx: [(f32, [i32; 6]); 4] = [
            (0.25, [0, 1, 0, 1, 0, 1]),
            (-0.25, [-1, 0, 0, -1, 0, 0]),
            (0.75, [1, 2, 1, 2, 2, 2]),
            (0.625, [1, 2, 1, 1, 1, 1]),
        ];
        for (x, want) in fx {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx32::<1>::checked_from_f32(x, mode);
                assert_eq!(got, Some(Fx32::from_raw(want)), "{x} {mode:?}");
                let got = Fx32::<1>::checked_from_f64(x as f64, mode);
                assert_eq!(got, Some(Fx32::from_raw(want)), "{x} {mode:?}");
            }
        }
        // Exact values, in every mode.
        for mode in MODES {
            assert_eq!(
                Dec32::<2>::checked_from_f32(-0.5, mode),
                Some(Dec32::from_raw(-50))
            );
            assert_eq!(
                Fx32::<8>::checked_from_f64(-1.5, mode),
                Some(Fx32::from_raw(-384))
            );
            assert_eq!(
                Fx32::<8>::checked_from_f64(-0.0, mode),
                Some(Fx32::from_raw(0))
            );
        }
    }

    /// The edges of the range: half a unit beyond each end fits or not by
    /// the direction of the mode.
    #[test]
    fn from_float_tests_the_range_after_rounding() {
        let max = Some(Fx32::<0>::from_raw(i32::MAX));
        let min = Some(Fx32::<0>::from_raw(i32::MIN));
        //                              Floor Ceil  Trunc Away  Even  Up
        let table: [(f64, [Option<Fx32<0>>; 6]); 4] = [
            (2_147_483_647.5, [max, None, max, None, None, None]),
            (-2_147_483_648.5, [None, min, min, None, min, min]),
            (2_147_483_648.0, [None; 6]),
            (-2_147_483_648.0, [min; 6]),
        ];
        for (x, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(Fx32::<0>::checked_from_f64(x, mode), want, "{x} {mode:?}");
            }
        }
        // The same edge in a decimal format: 21_474_836.475 is stored
        // 16_777_221 / 2^25 of a hundredth above 21_474_836.47, a little
        // over the midpoint, so every nearest mode leaves the range.
        let top = Some(Dec32::<2>::from_raw(i32::MAX));
        let want = [top, None, top, None, None, None];
        for (mode, want) in MODES.into_iter().zip(want) {
            let got = Dec32::<2>::checked_from_f64(21_474_836.475, mode);
            assert_eq!(got, want, "{mode:?}");
        }
    }

    #[test]
    fn from_float_refuses_what_is_not_a_number_in_range() {
        for mode in MODES {
            for x in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MAX,
                -1e300,
                1e10,
            ] {
                assert_eq!(Fx32::<8>::checked_from_f64(x, mode), None, "{x}");
                assert_eq!(Dec32::<2>::checked_from_f64(x, mode), None, "{x}");
            }
            for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, -1e30] {
                assert_eq!(Fx32::<8>::checked_from_f32(x, mode), None, "{x}");
                assert_eq!(Dec32::<2>::checked_from_f32(x, mode), None, "{x}");
            }
            // 2^31 and 2^32 in Fx32<0>, the first exponents out of range.
            assert_eq!(Fx32::<0>::checked_from_f64(4_294_967_296.0, mode), None);
            assert_eq!(Fx32::<0>::checked_from_f32(2_147_483_648.0, mode), None);
        }
    }

    /// The smallest floats are nearer to zero than to any unit: only a
    /// directed mode moves away from zero.
    #[test]
    fn from_float_rounds_the_smallest_values() {
        //                     Floor Ceil Trunc Away Even Up
        let table: [(f64, [i32; 6]); 6] = [
            (5e-324, [0, 1, 0, 0, 0, 0]),
            (-5e-324, [-1, 0, 0, 0, 0, 0]),
            (f64::MIN_POSITIVE, [0, 1, 0, 0, 0, 0]),
            (-f64::MIN_POSITIVE, [-1, 0, 0, 0, 0, 0]),
            // 2^-127 and 2^-126: on both sides of the widest rounded shift.
            (5.877_471_754_111_438e-39, [0, 1, 0, 0, 0, 0]),
            (-1.175_494_350_822_287_5e-38, [-1, 0, 0, 0, 0, 0]),
        ];
        for (x, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx32::<0>::checked_from_f64(x, mode);
                assert_eq!(got, Some(Fx32::from_raw(want)), "{x:e} {mode:?}");
                let got = Dec32::<9>::checked_from_f64(x, mode);
                assert_eq!(got, Some(Dec32::from_raw(want)), "{x:e} {mode:?}");
            }
        }
        for mode in MODES {
            let tiny = f32::from_bits(1);
            let want = if matches!(mode, Ceil) { 1 } else { 0 };
            assert_eq!(
                Fx32::<30>::checked_from_f32(tiny, mode),
                Some(Fx32::from_raw(want))
            );
        }
    }

    #[test]
    fn a_value_survives_the_trip_through_an_f64() {
        for raw in [0, 1, -1, 1234, -1234, i32::MAX, i32::MIN, 999_999_999] {
            for mode in MODES {
                let x = Fx32::<24>::from_raw(raw);
                assert_eq!(Fx32::<24>::checked_from_f64(x.to_f64(), mode), Some(x));
                let d = Dec32::<2>::from_raw(raw);
                let back = Dec32::<2>::checked_from_f64(d.to_f64(mode), NearestTiesEven);
                assert_eq!(back, Some(d), "{raw} {mode:?}");
            }
        }
    }
}
