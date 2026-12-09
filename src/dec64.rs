use core::fmt;

use crate::{
    Dec32, Fx64, ParseDecError, Rounding,
    convert::{
        Divisor, Reciprocal, at, div_round, div_round_by, div_round_wide_by, div_round_wide_run,
    },
    int128::{fit_i64, interp_product, interp_round_run, interp_round_wide, sat_i64},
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

/// Interpolation.
impl<const D: u32> Dec64<D> {
    /// Linear interpolation from `self` (at `t = 0`) to `to` (at `t = 1`):
    /// `self + (to - self) * t`, rounded once per `mode`. `None` if `t` is
    /// outside `[0, 1]`.
    ///
    /// The result is the exact interpolated value rounded once. It lies
    /// between the two ends, so it always fits, and it does not decrease
    /// when `t` moves towards the larger end. The weight has its own format.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let a: Dec64<1> = "10.0".parse().unwrap();
    /// let b: Dec64<1> = "20.0".parse().unwrap();
    /// let t: Dec64<12> = "0.125".parse().unwrap();
    /// let x = a.checked_lerp(b, t, Rounding::NearestTiesEven).unwrap();
    /// assert_eq!(x.to_string(), "11.2"); // 11.25, tie to even
    /// let t: Dec64<12> = "1.000000000001".parse().unwrap();
    /// assert_eq!(a.checked_lerp(b, t, Rounding::Floor), None);
    /// ```
    pub const fn checked_lerp<const T: u32>(
        self,
        to: Self,
        t: Dec64<T>,
        mode: Rounding,
    ) -> Option<Self> {
        let () = Self::SCALE_OK;
        let () = Dec64::<T>::SCALE_OK;
        if t.0 < 0 || t.0 > Dec64::<T>::SCALE {
            return None;
        }
        // 0 <= t <= 1: both are their own magnitude. The division by 10^T
        // is done with the reciprocal prepared at compile time.
        let den = Dec64::<T>::SCALE.unsigned_abs();
        let m = interp_product(self.0, to.0, t.0.unsigned_abs());
        let (q, r) = const { Reciprocal::exact(10u64.pow(T)) }.div_rem_wide(m);
        Some(Self(interp_round_wide(self.0, to.0, q, r, den, mode)))
    }

    /// Piecewise-linear table lookup: the value at `self` of the function
    /// that takes the values `ys` at the points `xs`, rounded once per
    /// `mode`.
    ///
    /// `xs` must be strictly increasing. Returns `None` if the table is
    /// empty, if the two slices differ in length, or if `self` is outside
    /// `[xs[0], xs[last]]`: there is no extrapolation. To hold the end values
    /// instead, clamp the input to the table's range first.
    ///
    /// The result is the exact value on the segment, rounded once; at a
    /// point of the table it is the table's value. The segment is found by
    /// bisection. If `xs` is not increasing the call still cannot panic, and
    /// returns an interpolation between two adjacent entries whose points
    /// bracket `self`. In a non-decreasing table with repeated points, the
    /// last of the equal points gives the value at that abscissa.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// type X = Dec64<1>;
    /// type Y = Dec64<12>;
    /// let p = |s: &str| s.parse::<Y>().unwrap();
    /// let xs = [X::from_raw(0), X::from_raw(10), X::from_raw(40)]; // 0, 1, 4
    /// let ys = [p("0"), p("1"), p("2")];
    /// let y = X::from_raw(25).checked_interp(&xs, &ys, Rounding::Floor).unwrap(); // x = 2.5
    /// assert_eq!(y, p("1.5"));
    /// assert_eq!(X::from_raw(41).checked_interp(&xs, &ys, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n >= 1 after the test above; lo + bit < 2^(k + 1) with 2^k <= n, a slice length, below half the range of usize; lo is an index below n"
    )]
    pub const fn checked_interp<const D2: u32>(
        self,
        xs: &[Self],
        ys: &[Dec64<D2>],
        mode: Rounding,
    ) -> Option<Dec64<D2>> {
        let () = Self::SCALE_OK;
        let () = Dec64::<D2>::SCALE_OK;
        let n = xs.len();
        if n == 0 || ys.len() != n {
            return None;
        }
        let (Some(first), Some(last)) = (at(xs, 0), at(xs, n - 1)) else {
            return None;
        };
        if self.0 < first.0 || self.0 > last.0 {
            return None;
        }
        // The last index whose point is not above `self`, built one binary
        // digit at a time from the top: a fixed number of steps for a given
        // table length. `xs[lo] <= self` holds throughout.
        let mut lo = 0;
        let mut bit = match n.checked_ilog2() {
            Some(k) => 1usize << k,
            None => 0,
        };
        while bit != 0 {
            if let Some(p) = at(xs, lo + bit)
                && p.0 <= self.0
            {
                lo += bit;
            }
            bit >>= 1;
        }
        let (Some(x0), Some(y0)) = (at(xs, lo), at(ys, lo)) else {
            return None;
        };
        if self.0 == x0.0 {
            return Some(y0);
        }
        // `self` is above xs[lo], so lo is not the last index. Index lo + 1
        // is the candidate the search rejected at the lowest zero bit of lo:
        // xs[lo + 1] > self, whatever the order of the table, and den > 0.
        let (Some(x1), Some(y1)) = (at(xs, lo + 1), at(ys, lo + 1)) else {
            return None;
        };
        // x0 <= self < x1: both differences are distances, below 2^64.
        let den = x1.0.abs_diff(x0.0);
        let num = self.0.abs_diff(x0.0);
        Some(Dec64(interp_round_run(y0.0, y1.0, num, den, mode)))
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

    #[test]
    fn lerp_known_values() {
        let modes = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        // Ends 10.00 and 20.00; weight with three digits.
        let (a, b) = (Dec64::<2>::from_raw(1000), Dec64::<2>::from_raw(2000));
        let w = |raw| Dec64::<3>::from_raw(raw);
        for mode in modes {
            assert_eq!(a.checked_lerp(b, w(0), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(1000), mode), Some(b));
            assert_eq!(
                a.checked_lerp(b, w(500), mode),
                Some(Dec64::<2>::from_raw(1500))
            );
            assert_eq!(
                b.checked_lerp(a, w(250), mode),
                Some(Dec64::<2>::from_raw(1750))
            );
            assert_eq!(
                a.checked_lerp(b, w(1), mode),
                Some(Dec64::<2>::from_raw(1001))
            );
            assert_eq!(a.checked_lerp(a, w(77), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(-1), mode), None);
            assert_eq!(a.checked_lerp(b, w(1001), mode), None);
            assert_eq!(a.checked_lerp(b, w(i64::MIN), mode), None);
            assert_eq!(a.checked_lerp(b, w(i64::MAX), mode), None);
            let (lo, hi) = (
                Dec64::<2>::from_raw(i64::MIN),
                Dec64::<2>::from_raw(i64::MAX),
            );
            assert_eq!(lo.checked_lerp(hi, w(1000), mode), Some(hi));
            assert_eq!(hi.checked_lerp(lo, w(1000), mode), Some(lo));
        }
        // Ends 0.00 and 0.01: 0.25, 0.5 and 0.75 of a step. Columns follow
        // `modes`.
        for (t, want) in [
            (250, [0, 1, 0, 0, 0, 0]),
            (500, [0, 1, 0, 1, 0, 1]),
            (750, [0, 1, 0, 1, 1, 1]),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(
                    Dec64::<2>::from_raw(0).checked_lerp(Dec64::<2>::from_raw(1), w(t), mode),
                    Some(Dec64::<2>::from_raw(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // Ends 0.00 and -0.01.
        for (t, want) in [
            (250, [-1, 0, 0, 0, 0, 0]),
            (500, [-1, 0, 0, -1, 0, 0]),
            (750, [-1, 0, 0, -1, -1, -1]),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(
                    Dec64::<2>::from_raw(0).checked_lerp(Dec64::<2>::from_raw(-1), w(t), mode),
                    Some(Dec64::<2>::from_raw(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // The finest weight format: 10^9 is the value 1.
        let w9 = |raw| Dec64::<9>::from_raw(raw);
        assert_eq!(a.checked_lerp(b, w9(1_000_000_000), Floor), Some(b));
        assert_eq!(a.checked_lerp(b, w9(1_000_000_001), Floor), None);
        assert_eq!(
            a.checked_lerp(b, w9(500_000_000), Floor),
            Some(Dec64::<2>::from_raw(1500))
        );
    }

    #[test]
    fn interp_known_values() {
        let modes = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        // x with one digit at 0.0, 1.0, 4.0; y at 0.00, 0.03, -0.03.
        let xs = [
            Dec64::<1>::from_raw(0),
            Dec64::from_raw(10),
            Dec64::from_raw(40),
        ];
        let ys = [
            Dec64::<2>::from_raw(0),
            Dec64::<2>::from_raw(3),
            Dec64::<2>::from_raw(-3),
        ];
        let at = |x: i64, mode| Dec64::<1>::from_raw(x).checked_interp(&xs, &ys, mode);
        for mode in modes {
            assert_eq!(at(0, mode), Some(Dec64::<2>::from_raw(0)));
            assert_eq!(at(10, mode), Some(Dec64::<2>::from_raw(3)));
            assert_eq!(at(40, mode), Some(Dec64::<2>::from_raw(-3)));
            assert_eq!(at(25, mode), Some(Dec64::<2>::from_raw(0)));
            assert_eq!(at(-1, mode), None);
            assert_eq!(at(41, mode), None);
            assert_eq!(at(i64::MIN, mode), None);
            assert_eq!(at(i64::MAX, mode), None);
            assert_eq!(
                Dec64::<1>::from_raw(0).checked_interp(&xs[..0], &ys[..0], mode),
                None
            );
            assert_eq!(
                Dec64::<1>::from_raw(0).checked_interp(&xs, &ys[..2], mode),
                None
            );
            assert_eq!(
                Dec64::<1>::from_raw(0).checked_interp(&xs[..2], &ys, mode),
                None
            );
            assert_eq!(
                Dec64::<1>::from_raw(0).checked_interp(&xs[..1], &ys[..1], mode),
                Some(Dec64::<2>::from_raw(0))
            );
            assert_eq!(
                Dec64::<1>::from_raw(1).checked_interp(&xs[..1], &ys[..1], mode),
                None
            );
        }
        // x = 0.5: 1.5 steps. x = 1.1: 3 - 0.2 = 2.8 steps. x = 3.9: -2.8.
        for (x, want) in [
            (5, [1, 2, 1, 2, 2, 2]),
            (11, [2, 3, 2, 3, 3, 3]),
            (39, [-3, -2, -2, -3, -3, -3]),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(
                    at(x, mode),
                    Some(Dec64::<2>::from_raw(want)),
                    "{x} {mode:?}"
                );
            }
        }
        let xs = [Dec64::<1>::from_raw(i64::MIN), Dec64::from_raw(i64::MAX)];
        let ys = [
            Dec64::<2>::from_raw(i64::MAX),
            Dec64::<2>::from_raw(i64::MIN),
        ];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(ys[0]));
        assert_eq!(xs[1].checked_interp(&xs, &ys, Floor), Some(ys[1]));
        assert_eq!(
            Dec64::<1>::from_raw(i64::MAX - 1).checked_interp(&xs, &ys, Floor),
            Some(Dec64::<2>::from_raw(i64::MIN + 1))
        );
        let xs = [Dec64::<1>::from_raw(5), Dec64::from_raw(5)];
        let ys = [Dec64::<2>::from_raw(1), Dec64::<2>::from_raw(9)];
        assert_eq!(
            xs[0].checked_interp(&xs, &ys, Floor),
            Some(Dec64::<2>::from_raw(9))
        );
        // Points out of order: two adjacent entries that bracket the abscissa.
        let xs = [0, 9, 4, 10].map(Dec64::<1>::from_raw);
        let ys = [
            Dec64::<2>::from_raw(0),
            Dec64::<2>::from_raw(90),
            Dec64::<2>::from_raw(40),
            Dec64::<2>::from_raw(100),
        ];
        assert_eq!(
            Dec64::<1>::from_raw(6).checked_interp(&xs, &ys, Floor),
            Some(Dec64::<2>::from_raw(60))
        );
        assert_eq!(
            Dec64::<1>::from_raw(2).checked_interp(&xs, &ys, Floor),
            Some(Dec64::<2>::from_raw(20))
        );
    }

    #[test]
    fn lerp_beyond_32_bits() {
        // Ends beyond 32 bits and the finest weight format, where the
        // product needs 128 bits. Columns as MODES.
        let w = |raw| Dec64::<18>::from_raw(raw);
        let x = |raw| Dec64::<9>::from_raw(raw);
        const HALF: i64 = 500_000_000_000_000_000;
        let big = 1i64 << 50;
        for (a, b, t, want) in [
            (0, 1, HALF, [0, 1, 0, 1, 0, 1]),
            (0, 1, HALF + 1, [0, 1, 0, 1, 1, 1]),
            (0, 1, HALF - 1, [0, 1, 0, 0, 0, 0]),
            (0, -1, HALF, [-1, 0, 0, -1, 0, 0]),
            (
                big,
                big + 3,
                HALF,
                [big + 1, big + 2, big + 1, big + 2, big + 2, big + 2],
            ),
            (
                -big,
                -big - 3,
                HALF,
                [-big - 2, -big - 1, -big - 1, -big - 2, -big - 2, -big - 1],
            ),
            (i64::MIN, i64::MAX, HALF, [-1, 0, 0, -1, 0, 0]),
            (i64::MAX, i64::MIN, HALF, [-1, 0, 0, -1, 0, 0]),
            (i64::MIN, i64::MAX, 2 * HALF, [i64::MAX; 6]),
            (i64::MAX, i64::MIN, 2 * HALF, [i64::MIN; 6]),
            (i64::MIN, i64::MAX, 0, [i64::MIN; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    x(a).checked_lerp(x(b), w(t), mode),
                    Some(x(want)),
                    "{a} {b} {t} {mode:?}"
                );
            }
        }
        assert_eq!(x(0).checked_lerp(x(1), w(2 * HALF + 1), Floor), None);
        assert_eq!(x(0).checked_lerp(x(1), w(i64::MAX), Floor), None);
    }

    #[test]
    fn interp_beyond_32_bits() {
        // A segment whose length does not fit an i64, on both axes: the
        // table is the line y = -x - 1 (the complement of x), so every point
        // is exact.
        let xs = [Dec64::<1>::from_raw(i64::MIN), Dec64::from_raw(i64::MAX)];
        let ys = [Dec64::<12>::from_raw(i64::MAX), Dec64::from_raw(i64::MIN)];
        for mode in MODES {
            for x in [
                i64::MIN,
                i64::MIN + 1,
                -(1 << 40),
                -1,
                0,
                1,
                1 << 40,
                i64::MAX - 1,
                i64::MAX,
            ] {
                assert_eq!(
                    Dec64::<1>::from_raw(x).checked_interp(&xs, &ys, mode),
                    Some(Dec64::from_raw(!x)),
                    "{x} {mode:?}"
                );
            }
        }
        // A third of a step on a segment of 3 * 2^40 points. Columns as
        // MODES.
        let xs = [Dec64::<1>::from_raw(0), Dec64::from_raw(3 << 40)];
        let ys = [Dec64::<12>::from_raw(0), Dec64::from_raw(1)];
        for (x, want) in [
            (1i64 << 40, [0, 1, 0, 0, 0, 0]),
            (2 << 40, [0, 1, 0, 1, 1, 1]),
            (3 << 39, [0, 1, 0, 1, 0, 1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Dec64::<1>::from_raw(x).checked_interp(&xs, &ys, mode),
                    Some(Dec64::from_raw(want)),
                    "{x} {mode:?}"
                );
            }
        }
    }
}
