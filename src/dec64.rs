use core::fmt;

use crate::{
    Dec32, Fx64, ParseDecError, Rounding,
    atan64::dec_atan2,
    convert::{Divisor, div_round, div_round_by, div_round_wide_by, div_round_wide_run},
    int128::{fit_i64, sat_i64},
    trig64::dec_sin_cos,
};

/// Exact decimal on 64 bits: `value = raw * 10^-D`, stored in an `i64`.
///
/// `D` is the number of decimal digits and must be at most 18; a larger `D`
/// is a build error as soon as a value is constructed. The range is
/// `i64::MIN * 10^-D ..= i64::MAX * 10^-D`: about 92 233 720 368 547 758.07
/// for `D = 2`.
///
/// It is the wide companion of [`Dec32`], for decimal quantities that
/// 32 bits cannot hold: an odometer in millimetres, an amount, a timestamp.
/// Addition, subtraction and comparison are exact; a product or a quotient
/// goes through a 128-bit integer and is rounded once.
///
/// ```
/// use safenum::{Dec64, Rounding};
/// let price: Dec64<4> = "1234567890.1234".parse().unwrap();
/// let rate: Dec64<4> = "0.0750".parse().unwrap();
/// let tax = price.checked_mul(rate, Rounding::NearestTiesEven).unwrap();
/// assert_eq!(tax.to_string(), "92592591.7593");
/// ```
///
/// ```compile_fail
/// // D = 19 is out of range: 10^19 does not fit an i64.
/// let _ = safenum::Dec64::<19>::from_raw(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dec64<const D: u32>(pub(crate) i64);

impl<const D: u32> Dec64<D> {
    pub(crate) const SCALE_OK: () = assert!(D <= 18, "Dec64<D>: D must be at most 18");
    /// `10^D`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        10i64.pow(D)
    };
    /// The value 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// The value 1.
    pub const ONE: Self = Self::from_raw(Self::SCALE);

    /// The multiplier that divides by [`SCALE`](Self::SCALE).
    const BY_SCALE: Divisor = Divisor::new(Self::SCALE.cast_unsigned());
    /// The smallest value, `i64::MIN * 10^-D`.
    pub const MIN: Self = Self::from_raw(i64::MIN);
    /// The largest value, `i64::MAX * 10^-D`.
    pub const MAX: Self = Self::from_raw(i64::MAX);

    /// Build from the raw scaled integer: `from_raw(1234)` is 12.34 for
    /// `D = 2`.
    #[inline]
    pub const fn from_raw(raw: i64) -> Self {
        let () = Self::SCALE_OK;
        Self(raw)
    }

    /// The raw scaled integer.
    #[inline]
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// The decimal equal to the integer `int`, or `None` if `int * 10^D`
    /// does not fit.
    pub const fn checked_from_int(int: i64) -> Option<Self> {
        match int.checked_mul(Self::SCALE) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// Exact sum, or `None` on overflow.
    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Exact difference, or `None` on overflow.
    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Exact negation; `None` for [`Self::MIN`].
    #[inline]
    pub const fn checked_neg(self) -> Option<Self> {
        match self.0.checked_neg() {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Exact absolute value; `None` for [`Self::MIN`].
    #[inline]
    pub const fn checked_abs(self) -> Option<Self> {
        match self.0.checked_abs() {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Sum clamped to `[MIN, MAX]`.
    #[inline]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    /// Difference clamped to `[MIN, MAX]`.
    #[inline]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }

    /// The exact product rounded to `D` digits, before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both factors are i64 values: |a * b| <= 2^126, exact in i128"
    )]
    const fn mul_wide(self, rhs: Self, mode: Rounding) -> i128 {
        // |a * b| <= 2^126: exact in i128.
        div_round_wide_by((self.0 as i128) * (rhs.0 as i128), Self::BY_SCALE, mode)
    }

    /// Product rounded once per `mode`, or `None` if it does not fit.
    #[inline]
    pub const fn checked_mul(self, rhs: Self, mode: Rounding) -> Option<Self> {
        match fit_i64(self.mul_wide(rhs, mode)) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// Product rounded once per `mode` and clamped to `[MIN, MAX]`.
    #[inline]
    pub const fn saturating_mul(self, rhs: Self, mode: Rounding) -> Self {
        Self(sat_i64(self.mul_wide(rhs, mode)))
    }

    /// The rounded quotient before the range check; `None` for a zero
    /// divisor.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a| <= 2^63 and SCALE <= 10^18: the product is below 2^123, and so is its opposite"
    )]
    const fn div_wide(self, rhs: Self, mode: Rounding) -> Option<i128> {
        if rhs.0 == 0 {
            return None;
        }
        // |a * 10^D| <= 2^63 * 10^18 < 2^123. A negative divisor negates
        // both terms: the same rational, over a positive integer.
        let num = (self.0 as i128) * (Self::SCALE as i128);
        let num = if rhs.0.is_negative() { -num } else { num };
        // The divisor is |rhs|, at most 2^63: the magnitude of the i64.
        Some(div_round_wide_run(num, rhs.0.unsigned_abs(), mode))
    }

    /// Quotient rounded once per `mode`; `None` for a zero divisor or a
    /// result that does not fit.
    pub const fn checked_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        match self.div_wide(rhs, mode) {
            Some(q) => match fit_i64(q) {
                Some(raw) => Some(Self(raw)),
                None => None,
            },
            None => None,
        }
    }

    /// Quotient rounded once per `mode` and clamped to `[MIN, MAX]`;
    /// `None` for a zero divisor only.
    pub const fn saturating_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        match self.div_wide(rhs, mode) {
            Some(q) => Some(Self(sat_i64(q))),
            None => None,
        }
    }

    /// Exact product by an integer, or `None` on overflow.
    #[inline]
    pub const fn checked_mul_int(self, k: i64) -> Option<Self> {
        match self.0.checked_mul(k) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Quotient by an integer, rounded per `mode`; `None` for `k == 0` and
    /// for `MIN / -1`.
    #[inline]
    pub const fn checked_div_int(self, k: i64, mode: Rounding) -> Option<Self> {
        match div_round(self.0, k, mode) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// The value rounded to an integer per `mode`. It always fits.
    #[inline]
    pub const fn round_to_int(self, mode: Rounding) -> i64 {
        div_round_by(self.0, Self::BY_SCALE, mode)
    }

    /// The same value with `D2` digits: exact towards more digits, rounded
    /// per `mode` towards fewer. `None` if it does not fit; towards fewer
    /// digits it always fits.
    pub const fn checked_rescale<const D2: u32>(self, mode: Rounding) -> Option<Dec64<D2>> {
        let () = Self::SCALE_OK;
        let () = Dec64::<D2>::SCALE_OK;
        if D2 >= D {
            match self
                .0
                .checked_mul(const { 10i64.pow(D2.saturating_sub(D)) })
            {
                Some(raw) => Some(Dec64(raw)),
                None => None,
            }
        } else {
            Some(Dec64(div_round_by(
                self.0,
                const { Divisor::new(10u64.pow(D.saturating_sub(D2))) },
                mode,
            )))
        }
    }

    /// The same value as a [`Dec32`] with the same number of digits, or
    /// `None` if it does not fit 32 bits. Exact: to change the number of
    /// digits as well, rescale first. A build error for `D > 9`, which
    /// `Dec32` does not have.
    ///
    /// ```compile_fail
    /// let _ = safenum::Dec64::<12>::ZERO.checked_to_dec32();
    /// ```
    #[inline]
    pub const fn checked_to_dec32(self) -> Option<Dec32<D>> {
        Dec32::from_wide(self.0)
    }

    /// The exact numerator of the binary conversion, rounded per `mode`,
    /// before the range check.
    #[inline]
    const fn to_fx_wide<const F: u32>(self, mode: Rounding) -> i128 {
        let () = Fx64::<F>::SCALE_OK;
        // |raw| * 2^F <= 2^125.
        div_round_wide_by((self.0 as i128) << F, Self::BY_SCALE, mode)
    }

    /// The nearest binary value per `mode`: `round(raw * 2^F / 10^D)`, or
    /// `None` if it does not fit.
    pub const fn checked_to_fx<const F: u32>(self, mode: Rounding) -> Option<Fx64<F>> {
        match fit_i64(self.to_fx_wide::<F>(mode)) {
            Some(raw) => Some(Fx64(raw)),
            None => None,
        }
    }

    /// The nearest binary value per `mode`, clamped to the range of
    /// `Fx64<F>`.
    pub const fn saturating_to_fx<const F: u32>(self, mode: Rounding) -> Fx64<F> {
        Fx64(sat_i64(self.to_fx_wide::<F>(mode)))
    }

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

/// Trigonometry.
impl<const D: u32> Dec64<D> {
    /// The sine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-45)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-44)` of a step. `sin(0)` is
    /// zero, and the magnitude never exceeds one nor that of `self`.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let x: Dec64<15> = "1".parse().unwrap();
    /// // sin(1) = 0.841470984807896506...
    /// assert_eq!(x.sin(Rounding::Floor).to_string(), "0.841470984807896");
    /// assert_eq!(x.sin(Rounding::Ceil).to_string(), "0.841470984807897");
    /// assert_eq!(Dec64::<15>::ZERO.sin(Rounding::Floor), Dec64::ZERO);
    /// ```
    pub const fn sin(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos(self.0, D, false, mode))
    }

    /// The cosine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful, with the bound of [`sin`](Self::sin).
    /// `cos(0)` is one, and the magnitude never exceeds one.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let x: Dec64<15> = "1".parse().unwrap();
    /// // cos(1) = 0.540302305868139717...
    /// assert_eq!(x.cos(Rounding::Floor).to_string(), "0.540302305868139");
    /// assert_eq!(x.cos(Rounding::NearestTiesEven).to_string(), "0.540302305868140");
    /// assert_eq!(Dec64::<15>::ZERO.cos(Rounding::Floor), Dec64::ONE);
    /// ```
    pub const fn cos(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos(self.0, D, true, mode))
    }

    /// The angle of the point `(x, self)`, in radians: `atan2(self, x)`, in
    /// `(-pi, pi]`, with `self` the ordinate. `None` when both are zero,
    /// and when the angle does not fit (never: every
    /// `Dec64<D>` holds `pi`).
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-59)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-58)` of a step. The angle of
    /// a point of the positive `x` axis is zero, exactly.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<15>>().unwrap();
    /// // The angle of the point (x, y) = (1, 1) is pi / 4 = 0.785398163397448309...
    /// assert_eq!(d("1").checked_atan2(d("1"), Rounding::Floor), Some(d("0.785398163397448")));
    /// assert_eq!(d("1").checked_atan2(d("1"), Rounding::Ceil), Some(d("0.785398163397449")));
    /// // Below the x axis the angle is negative: (-1, -1) is at
    /// // -3 pi / 4 = -2.356194490192344928...
    /// assert_eq!(d("-1").checked_atan2(d("-1"), Rounding::Floor), Some(d("-2.356194490192345")));
    /// assert_eq!(d("0").checked_atan2(d("0"), Rounding::Floor), None);
    /// ```
    pub const fn checked_atan2(self, x: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_atan2(self.0, x.0, D, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// The arctangent of `self`, in radians, in `(-pi/2, pi/2)`. Never
    /// `None`: the result is below `pi / 2` in magnitude, which fits in
    /// every format.
    ///
    /// The result is faithful, with the bound of
    /// [`checked_atan2`](Self::checked_atan2). `atan(0)` is zero, and the
    /// magnitude never exceeds that of `self`.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<15>>().unwrap();
    /// // atan(1) = pi / 4 = 0.785398163397448309...
    /// assert_eq!(d("1").atan(Rounding::Floor), d("0.785398163397448"));
    /// assert_eq!(d("-1").atan(Rounding::Floor), d("-0.785398163397449"));
    /// assert_eq!(d("0").atan(Rounding::Ceil), d("0"));
    /// ```
    pub const fn atan(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match dec_atan2(self.0, Self::SCALE, D, mode) {
            Some(raw) => Self(raw),
            None => Self(0),
        }
    }
}

impl<const D: u32> Default for Dec64<D> {
    fn default() -> Self {
        Self::ZERO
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

impl<const D: u32> Dec32<D> {
    /// The same value on 64 bits, with the same number of digits. Exact,
    /// and it always fits.
    ///
    /// ```
    /// use safenum::{Dec32, Dec64};
    /// let x = Dec32::<2>::from_raw(-1999);
    /// assert_eq!(x.to_dec64(), Dec64::<2>::from_raw(-1999));
    /// assert_eq!(x.to_dec64().checked_to_dec32(), Some(x));
    /// ```
    #[inline]
    pub const fn to_dec64(self) -> Dec64<D> {
        Dec64::from_raw(self.raw() as i64)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::format;
    use std::string::ToString;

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
    /// 1.5 and -1.5, 2.5, 2.25 and -2.25 rounded to an integer. Columns as
    /// MODES.
    const R_1_5: [i64; 6] = [1, 2, 1, 2, 2, 2];
    const R_M1_5: [i64; 6] = [-2, -1, -1, -2, -2, -1];
    const R_2_5: [i64; 6] = [2, 3, 2, 3, 2, 3];
    const R_M2_5: [i64; 6] = [-3, -2, -2, -3, -2, -2];
    const R_2_25: [i64; 6] = [2, 3, 2, 2, 2, 2];
    const R_M2_25: [i64; 6] = [-3, -2, -2, -2, -2, -2];

    type D2 = Dec64<2>;

    #[test]
    fn constants_and_integers() {
        assert_eq!(D2::SCALE, 100);
        assert_eq!(D2::ONE.raw(), 100);
        assert_eq!(Dec64::<18>::ONE.raw(), 1_000_000_000_000_000_000);
        assert_eq!(Dec64::<0>::ONE.raw(), 1);
        assert_eq!(D2::ZERO, D2::default());
        assert_eq!((D2::MIN.raw(), D2::MAX.raw()), (i64::MIN, i64::MAX));
        assert_eq!(D2::checked_from_int(5), Some(D2::from_raw(500)));
        assert_eq!(D2::checked_from_int(-5), Some(D2::from_raw(-500)));
        let top = i64::MAX / 100;
        assert_eq!(D2::checked_from_int(top), Some(D2::from_raw(top * 100)));
        assert_eq!(D2::checked_from_int(top + 1), None);
        assert_eq!(D2::checked_from_int(-top), Some(D2::from_raw(-top * 100)));
        assert_eq!(D2::checked_from_int(-top - 1), None);
        assert_eq!(D2::checked_from_int(i64::MIN), None);
        assert_eq!(Dec64::<0>::checked_from_int(i64::MIN), Some(Dec64::MIN));
        assert_eq!(
            Dec64::<18>::checked_from_int(9),
            Some(Dec64::from_raw(9 * Dec64::<18>::SCALE))
        );
        assert_eq!(Dec64::<18>::checked_from_int(10), None);
    }

    #[test]
    fn sums_are_exact_or_refused() {
        let (a, b) = (D2::from_raw(5), D2::from_raw(-7));
        assert_eq!(a.checked_add(b), Some(D2::from_raw(-2)));
        assert_eq!(a.checked_sub(b), Some(D2::from_raw(12)));
        assert_eq!(D2::MAX.checked_add(D2::from_raw(1)), None);
        assert_eq!(D2::MIN.checked_sub(D2::from_raw(1)), None);
        assert_eq!(D2::MAX.saturating_add(D2::from_raw(1)), D2::MAX);
        assert_eq!(D2::MIN.saturating_add(D2::from_raw(-1)), D2::MIN);
        assert_eq!(D2::MIN.saturating_sub(D2::from_raw(1)), D2::MIN);
        assert_eq!(D2::MAX.saturating_sub(D2::from_raw(-1)), D2::MAX);
        assert_eq!(a.saturating_add(b), D2::from_raw(-2));
        assert_eq!(a.saturating_sub(b), D2::from_raw(12));
        assert_eq!(a.checked_neg(), Some(D2::from_raw(-5)));
        assert_eq!(D2::MIN.checked_neg(), None);
        assert_eq!(b.checked_abs(), Some(D2::from_raw(7)));
        assert_eq!(a.checked_abs(), Some(a));
        assert_eq!(D2::MIN.checked_abs(), None);
        assert!(b < a && D2::MIN < D2::MAX);
    }

    #[test]
    fn mul_rounds_once() {
        // In Dec64<1>: 1.5 * 0.1 = 0.15 = 1.5 steps; 1.5 * 1.5 = 22.5 steps.
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let mul = |a: i64, b: i64| {
                let (a, b) = (Dec64::<1>::from_raw(a), Dec64::<1>::from_raw(b));
                assert_eq!(a.checked_mul(b, mode), Some(a.saturating_mul(b, mode)));
                a.checked_mul(b, mode).map(Dec64::raw)
            };
            assert_eq!(mul(15, 1), at(R_1_5), "{mode:?}");
            assert_eq!(mul(-15, 1), at(R_M1_5), "{mode:?}");
            assert_eq!(mul(15, -1), at(R_M1_5), "{mode:?}");
            assert_eq!(mul(-15, -1), at(R_1_5), "{mode:?}");
            assert_eq!(mul(25, 1), at(R_2_5), "{mode:?}");
            assert_eq!(mul(20, 30), Some(60), "{mode:?}");
            // In Dec64<2>: 0.15 * 0.15 = 0.0225 = 2.25 steps.
            let mul2 = |a: i64, b: i64| {
                D2::from_raw(a)
                    .checked_mul(D2::from_raw(b), mode)
                    .map(D2::raw)
            };
            assert_eq!(mul2(15, 15), at(R_2_25), "{mode:?}");
            assert_eq!(mul2(-15, 15), at(R_M2_25), "{mode:?}");
        }
    }

    #[test]
    fn mul_range() {
        for mode in MODES {
            let one = D2::ONE;
            let above = D2::from_raw(101);
            let neg = D2::from_raw(-100);
            assert_eq!(D2::MAX.checked_mul(one, mode), Some(D2::MAX));
            assert_eq!(D2::MIN.checked_mul(one, mode), Some(D2::MIN));
            assert_eq!(D2::MAX.checked_mul(above, mode), None);
            assert_eq!(D2::MIN.checked_mul(above, mode), None);
            assert_eq!(D2::MAX.saturating_mul(above, mode), D2::MAX);
            assert_eq!(D2::MIN.saturating_mul(above, mode), D2::MIN);
            assert_eq!(D2::MIN.checked_mul(neg, mode), None);
            assert_eq!(D2::MIN.saturating_mul(neg, mode), D2::MAX);
            assert_eq!(
                D2::MAX.checked_mul(neg, mode),
                Some(D2::from_raw(-i64::MAX))
            );
            // The widest products there are.
            let (lo, hi) = (Dec64::<0>::MIN, Dec64::<0>::MAX);
            assert_eq!(lo.checked_mul(lo, mode), None);
            assert_eq!(lo.saturating_mul(lo, mode), hi);
            assert_eq!(lo.saturating_mul(hi, mode), lo);
            let (lo, hi) = (Dec64::<18>::MIN, Dec64::<18>::MAX);
            // About 9.22 squared, 85.07: out of a range that ends at 9.22.
            assert_eq!(lo.checked_mul(lo, mode), None);
            assert_eq!(hi.saturating_mul(lo, mode), lo);
            assert_eq!(lo.checked_mul(Dec64::ONE, mode), Some(lo));
            assert_eq!(
                Dec64::<18>::ONE.checked_mul(Dec64::ONE, mode),
                Some(Dec64::ONE)
            );
        }
    }

    #[test]
    fn div_rounds_once() {
        // In Dec64<1>: 0.3 / 2.0 = 0.15 = 1.5 steps; 0.9 / 4.0 = 2.25 steps.
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let div = |a: i64, b: i64| {
                Dec64::<1>::from_raw(a)
                    .checked_div(Dec64::from_raw(b), mode)
                    .map(Dec64::raw)
            };
            assert_eq!(div(3, 20), at(R_1_5), "{mode:?}");
            assert_eq!(div(-3, 20), at(R_M1_5), "{mode:?}");
            assert_eq!(div(3, -20), at(R_M1_5), "{mode:?}");
            assert_eq!(div(-3, -20), at(R_1_5), "{mode:?}");
            assert_eq!(div(5, 20), at(R_2_5), "{mode:?}");
            assert_eq!(div(9, 40), at(R_2_25), "{mode:?}");
            assert_eq!(div(-9, 40), at(R_M2_25), "{mode:?}");
            assert_eq!(div(9, -40), at(R_M2_25), "{mode:?}");
            assert_eq!(div(10, 4), Some(25), "{mode:?}");
            assert_eq!(div(0, -4), Some(0), "{mode:?}");
        }
        // 1 / 3 in Dec64<2>: 33.33 steps.
        let third = |mode| D2::ONE.checked_div(D2::from_raw(300), mode).map(D2::raw);
        assert_eq!(MODES.map(third), [33, 34, 33, 33, 33, 33].map(Some));
    }

    #[test]
    fn div_range() {
        for mode in MODES {
            let one = D2::ONE;
            let neg = D2::from_raw(-100);
            assert_eq!(one.checked_div(D2::ZERO, mode), None);
            assert_eq!(D2::ZERO.checked_div(D2::ZERO, mode), None);
            assert_eq!(D2::MAX.checked_div(one, mode), Some(D2::MAX));
            assert_eq!(D2::MIN.checked_div(one, mode), Some(D2::MIN));
            assert_eq!(D2::MIN.checked_div(neg, mode), None);
            assert_eq!(
                D2::MAX.checked_div(neg, mode),
                Some(D2::from_raw(-i64::MAX))
            );
            assert_eq!(D2::MAX.checked_div(D2::from_raw(1), mode), None);
            assert_eq!(D2::MIN.checked_div(D2::MIN, mode), Some(one));
            // The clamped form: the same value where it fits, the end of
            // the range on the side of the sign elsewhere.
            assert_eq!(one.saturating_div(D2::ZERO, mode), None);
            assert_eq!(D2::MIN.saturating_div(neg, mode), Some(D2::MAX));
            assert_eq!(D2::MAX.saturating_div(D2::from_raw(1), mode), Some(D2::MAX));
            assert_eq!(D2::MIN.saturating_div(D2::from_raw(1), mode), Some(D2::MIN));
            assert_eq!(
                D2::MAX.saturating_div(D2::from_raw(-1), mode),
                Some(D2::MIN)
            );
            assert_eq!(
                D2::MAX.saturating_div(neg, mode),
                D2::MAX.checked_div(neg, mode)
            );
            assert_eq!(
                D2::from_raw(7).saturating_div(D2::from_raw(3), mode),
                D2::from_raw(7).checked_div(D2::from_raw(3), mode)
            );
            // The widest numerator, MIN * 10^18.
            let (lo, hi) = (Dec64::<18>::MIN, Dec64::<18>::MAX);
            assert_eq!(lo.checked_div(lo, mode), Some(Dec64::ONE));
            assert_eq!(hi.checked_div(hi, mode), Some(Dec64::ONE));
            assert_eq!(lo.checked_div(Dec64::ONE, mode), Some(lo));
            assert_eq!(lo.checked_div(Dec64::from_raw(1), mode), None);
            assert_eq!(hi.checked_div(Dec64::from_raw(-1), mode), None);
        }
    }

    #[test]
    fn integer_factors_and_round_to_int() {
        let a = D2::from_raw(7);
        assert_eq!(a.checked_mul_int(-3), Some(D2::from_raw(-21)));
        assert_eq!(D2::MAX.checked_mul_int(2), None);
        assert_eq!(D2::MIN.checked_mul_int(-1), None);
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let div = |raw: i64, by: i64| D2::from_raw(raw).checked_div_int(by, mode).map(D2::raw);
            assert_eq!(div(3, 2), at(R_1_5));
            assert_eq!(div(-3, 2), at(R_M1_5));
            assert_eq!(div(3, -2), at(R_M1_5));
            assert_eq!(div(9, 4), at(R_2_25));
            // 2.5 and -2.5 tell the three nearest modes apart.
            assert_eq!(div(5, 2), at(R_2_5));
            assert_eq!(div(-5, 2), at(R_M2_5));
            assert_eq!(div(7, 0), None);
            assert_eq!(div(i64::MIN, -1), None);
            assert_eq!(div(i64::MIN, 1), Some(i64::MIN));
            assert_eq!(Some(D2::from_raw(150).round_to_int(mode)), at(R_1_5));
            assert_eq!(Some(D2::from_raw(-150).round_to_int(mode)), at(R_M1_5));
            assert_eq!(Some(D2::from_raw(250).round_to_int(mode)), at(R_2_5));
            assert_eq!(Some(D2::from_raw(-250).round_to_int(mode)), at(R_M2_5));
            assert_eq!(Some(D2::from_raw(225).round_to_int(mode)), at(R_2_25));
            assert_eq!(Some(D2::from_raw(-225).round_to_int(mode)), at(R_M2_25));
            assert_eq!(Dec64::<0>::MIN.round_to_int(mode), i64::MIN);
            assert_eq!(
                Dec64::<18>::from_raw(-9 * Dec64::<18>::SCALE).round_to_int(mode),
                -9
            );
        }
        // The ends of the finest format: -9.22... and 9.22...
        let ends = |mode| {
            (
                Dec64::<18>::MIN.round_to_int(mode),
                Dec64::<18>::MAX.round_to_int(mode),
            )
        };
        assert_eq!(
            MODES.map(ends),
            [(-10, 9), (-9, 10), (-9, 9), (-9, 9), (-9, 9), (-9, 9)]
        );
    }

    #[test]
    fn rescale() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let down = |raw: i64| D2::from_raw(raw).checked_rescale::<0>(mode).map(Dec64::raw);
            assert_eq!(down(150), at(R_1_5));
            assert_eq!(down(-150), at(R_M1_5));
            assert_eq!(down(250), at(R_2_5));
            assert_eq!(down(225), at(R_2_25));
            assert_eq!(down(-225), at(R_M2_25));
            let up = |raw: i64| {
                Dec64::<0>::from_raw(raw)
                    .checked_rescale::<18>(mode)
                    .map(Dec64::raw)
            };
            assert_eq!(up(9), Some(9_000_000_000_000_000_000));
            assert_eq!(up(-9), Some(-9_000_000_000_000_000_000));
            assert_eq!(up(10), None);
            assert_eq!(up(-10), None);
            assert_eq!(up(i64::MIN), None);
            assert_eq!(D2::MAX.checked_rescale::<2>(mode), Some(D2::MAX));
            assert_eq!(
                D2::from_raw(-7).checked_rescale::<4>(mode),
                Some(Dec64::from_raw(-700))
            );
        }
    }

    #[test]
    fn between_32_and_64_bits() {
        for raw in [0, 1, -1, i32::MAX, i32::MIN] {
            let narrow = Dec32::<9>::from_raw(raw);
            assert_eq!(narrow.to_dec64().raw(), raw as i64);
            assert_eq!(narrow.to_dec64().checked_to_dec32(), Some(narrow));
        }
        let fits = |raw: i64| D2::from_raw(raw).checked_to_dec32().map(Dec32::raw);
        assert_eq!(fits(i32::MAX as i64), Some(i32::MAX));
        assert_eq!(fits(i32::MIN as i64), Some(i32::MIN));
        assert_eq!(fits(i32::MAX as i64 + 1), None);
        assert_eq!(fits(i32::MIN as i64 - 1), None);
        assert_eq!(fits(i64::MAX), None);
        assert_eq!(fits(i64::MIN), None);
    }

    #[test]
    fn to_fx_rounds_once() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 1.5 to no bit; 0.75 to one bit; 2.25 to no bit.
            let to = |raw: i64| {
                let x = Dec64::<2>::from_raw(raw);
                assert_eq!(x.checked_to_fx::<0>(mode), Some(x.saturating_to_fx(mode)));
                x.checked_to_fx::<0>(mode).map(Fx64::raw)
            };
            assert_eq!(to(150), at(R_1_5));
            assert_eq!(to(-150), at(R_M1_5));
            assert_eq!(to(250), at(R_2_5));
            assert_eq!(to(225), at(R_2_25));
            assert_eq!(to(-225), at(R_M2_25));
            let half = |raw: i64| D2::from_raw(raw).checked_to_fx::<1>(mode).map(Fx64::raw);
            assert_eq!(half(75), at(R_1_5));
            assert_eq!(half(-75), at(R_M1_5));
            // 0.25 is exact from two bits on.
            assert_eq!(
                D2::from_raw(25).checked_to_fx::<2>(mode),
                Some(Fx64::from_raw(1))
            );
            assert_eq!(
                D2::from_raw(25).checked_to_fx::<62>(mode),
                Some(Fx64::from_raw(1 << 60))
            );
            // Out of the binary range.
            let (lo, hi) = (Dec64::<0>::MIN, Dec64::<0>::MAX);
            assert_eq!(hi.checked_to_fx::<1>(mode), None);
            assert_eq!(hi.saturating_to_fx::<1>(mode), Fx64::MAX);
            assert_eq!(lo.checked_to_fx::<62>(mode), None);
            assert_eq!(lo.saturating_to_fx::<62>(mode), Fx64::MIN);
            assert_eq!(hi.checked_to_fx::<0>(mode), Some(Fx64::MAX));
            assert_eq!(lo.checked_to_fx::<0>(mode), Some(Fx64::MIN));
        }
        // 0.1 in 62 bits: 461168601842738790.4 steps.
        let tenth = |mode| {
            Dec64::<1>::from_raw(1)
                .checked_to_fx::<62>(mode)
                .map(Fx64::raw)
        };
        let f = 461_168_601_842_738_790;
        assert_eq!(MODES.map(tenth), [f, f + 1, f, f, f, f].map(Some));
    }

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

    /// The sine and the cosine through the type: values from an independent
    /// computation with 760 bits, one column per mode. The last rows are the
    /// raw values beside a multiple of pi / 2 and the ends of the range.
    #[test]
    fn trig_known_values() {
        type T = Dec64<12>;
        let rows: &[(i64, [i64; 6], [i64; 6])] = &[
            (
                1,
                [0, 1, 0, 1, 1, 1],
                [
                    999_999_999_999,
                    1_000_000_000_000,
                    999_999_999_999,
                    1_000_000_000_000,
                    1_000_000_000_000,
                    1_000_000_000_000,
                ],
            ),
            (
                100,
                [99, 100, 99, 100, 100, 100],
                [
                    999_999_999_999,
                    1_000_000_000_000,
                    999_999_999_999,
                    1_000_000_000_000,
                    1_000_000_000_000,
                    1_000_000_000_000,
                ],
            ),
            (
                500_000_000_000,
                [
                    479_425_538_604,
                    479_425_538_605,
                    479_425_538_604,
                    479_425_538_604,
                    479_425_538_604,
                    479_425_538_604,
                ],
                [
                    877_582_561_890,
                    877_582_561_891,
                    877_582_561_890,
                    877_582_561_890,
                    877_582_561_890,
                    877_582_561_890,
                ],
            ),
            (
                1_000_000_000_000,
                [
                    841_470_984_807,
                    841_470_984_808,
                    841_470_984_807,
                    841_470_984_808,
                    841_470_984_808,
                    841_470_984_808,
                ],
                [
                    540_302_305_868,
                    540_302_305_869,
                    540_302_305_868,
                    540_302_305_868,
                    540_302_305_868,
                    540_302_305_868,
                ],
            ),
            (
                1_500_000_000_000,
                [
                    997_494_986_604,
                    997_494_986_605,
                    997_494_986_604,
                    997_494_986_604,
                    997_494_986_604,
                    997_494_986_604,
                ],
                [
                    70_737_201_667,
                    70_737_201_668,
                    70_737_201_667,
                    70_737_201_668,
                    70_737_201_668,
                    70_737_201_668,
                ],
            ),
            (
                -1_000_000_000_000,
                [
                    -841_470_984_808,
                    -841_470_984_807,
                    -841_470_984_807,
                    -841_470_984_808,
                    -841_470_984_808,
                    -841_470_984_808,
                ],
                [
                    540_302_305_868,
                    540_302_305_869,
                    540_302_305_868,
                    540_302_305_868,
                    540_302_305_868,
                    540_302_305_868,
                ],
            ),
            (
                3_142_857_142_857,
                [
                    -1_264_488_931,
                    -1_264_488_930,
                    -1_264_488_930,
                    -1_264_488_930,
                    -1_264_488_930,
                    -1_264_488_930,
                ],
                [
                    -999_999_200_534,
                    -999_999_200_533,
                    -999_999_200_533,
                    -999_999_200_534,
                    -999_999_200_534,
                    -999_999_200_534,
                ],
            ),
            (
                4_494_847_826_290_537_830,
                [
                    999_999_999_999,
                    1_000_000_000_000,
                    999_999_999_999,
                    1_000_000_000_000,
                    1_000_000_000_000,
                    1_000_000_000_000,
                ],
                [0, 1, 0, 0, 0, 0],
            ),
            (
                4_494_847_826_290_537_831,
                [
                    999_999_999_999,
                    1_000_000_000_000,
                    999_999_999_999,
                    1_000_000_000_000,
                    1_000_000_000_000,
                    1_000_000_000_000,
                ],
                [-1, 0, 0, -1, -1, -1],
            ),
            (
                -4_494_847_826_290_537_830,
                [
                    -1_000_000_000_000,
                    -999_999_999_999,
                    -999_999_999_999,
                    -1_000_000_000_000,
                    -1_000_000_000_000,
                    -1_000_000_000_000,
                ],
                [0, 1, 0, 0, 0, 0],
            ),
            (
                9_223_372_036_854_775_807,
                [
                    999_946_845_090,
                    999_946_845_091,
                    999_946_845_090,
                    999_946_845_091,
                    999_946_845_091,
                    999_946_845_091,
                ],
                [
                    -10_310_528_253,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                [
                    -999_946_845_091,
                    -999_946_845_090,
                    -999_946_845_090,
                    -999_946_845_091,
                    -999_946_845_091,
                    -999_946_845_091,
                ],
                [
                    -10_310_528_254,
                    -10_310_528_253,
                    -10_310_528_253,
                    -10_310_528_253,
                    -10_310_528_253,
                    -10_310_528_253,
                ],
            ),
        ];
        for &(raw, sin, cos) in rows {
            let x = T::from_raw(raw);
            for ((mode, s), c) in MODES.into_iter().zip(sin).zip(cos) {
                assert_eq!(x.sin(mode).raw(), s, "sin {raw} {mode:?}");
                assert_eq!(x.cos(mode).raw(), c, "cos {raw} {mode:?}");
            }
        }
    }

    /// The arctangent through the type: values from an independent
    /// computation with 400 bits, one column per mode; every quadrant, the
    /// axes and the ends of the range.
    #[test]
    fn atan_known_values() {
        type T = Dec64<12>;
        let rows: &[(i64, i64, [Option<i64>; 6])] = &[
            (
                1_000_000_000_000,
                1_000_000_000_000,
                [
                    Some(785_398_163_397),
                    Some(785_398_163_398),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                ],
            ),
            (
                -1_000_000_000_000,
                1_000_000_000_000,
                [
                    Some(-785_398_163_398),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                ],
            ),
            (
                1_000_000_000_000,
                -1_000_000_000_000,
                [
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_193),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                ],
            ),
            (
                -1_000_000_000_000,
                -1_000_000_000_000,
                [
                    Some(-2_356_194_490_193),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                ],
            ),
            (
                1_000_000_000_000,
                0,
                [
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                ],
            ),
            (
                -1_000_000_000_000,
                0,
                [
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_794),
                    Some(-1_570_796_326_794),
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_795),
                ],
            ),
            (
                0,
                -1_000_000_000_000,
                [
                    Some(3_141_592_653_589),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_589),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_590),
                ],
            ),
            (
                1,
                1_000_000_000_000,
                [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_193),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                1,
                [
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_794),
                    Some(-1_570_796_326_794),
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_795),
                    Some(-1_570_796_326_795),
                ],
            ),
        ];
        for &(y, x, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                let got = T::from_raw(y).checked_atan2(T::from_raw(x), mode);
                assert_eq!(got.map(|v| v.raw()), w, "atan2({y}, {x}) {mode:?}");
            }
        }
        for mode in MODES {
            assert_eq!(T::ZERO.checked_atan2(T::ZERO, mode), None);
            assert_eq!(T::ZERO.checked_atan2(T::ONE, mode), Some(T::ZERO));
            assert_eq!(T::ZERO.atan(mode), T::ZERO);
        }
        // atan(x) is the angle of the point (1, x).
        let rows: &[(i64, [i64; 6])] = &[
            (1, [0, 1, 0, 1, 1, 1]),
            (-1, [-1, 0, 0, -1, -1, -1]),
            (1_000, [999, 1_000, 999, 1_000, 1_000, 1_000]),
            (
                500_000_000_000,
                [
                    463_647_609_000,
                    463_647_609_001,
                    463_647_609_000,
                    463_647_609_001,
                    463_647_609_001,
                    463_647_609_001,
                ],
            ),
            (
                1_000_000_000_000,
                [
                    785_398_163_397,
                    785_398_163_398,
                    785_398_163_397,
                    785_398_163_397,
                    785_398_163_397,
                    785_398_163_397,
                ],
            ),
            (
                -1_000_000_000_000,
                [
                    -785_398_163_398,
                    -785_398_163_397,
                    -785_398_163_397,
                    -785_398_163_397,
                    -785_398_163_397,
                    -785_398_163_397,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                [
                    1_570_796_218_374,
                    1_570_796_218_375,
                    1_570_796_218_374,
                    1_570_796_218_375,
                    1_570_796_218_375,
                    1_570_796_218_375,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                [
                    -1_570_796_218_375,
                    -1_570_796_218_374,
                    -1_570_796_218_374,
                    -1_570_796_218_375,
                    -1_570_796_218_375,
                    -1_570_796_218_375,
                ],
            ),
        ];
        for &(raw, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(T::from_raw(raw).atan(mode).raw(), w, "atan({raw}) {mode:?}");
            }
        }
    }
}
