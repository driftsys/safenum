use crate::exp64::{dec_exp, dec_exp2, dec_exp10};
use crate::int128::Sum;
use crate::log64::{dec_ln, dec_log2, dec_log10};
use crate::pow64::{dec_pow, dec_powi};
use crate::{
    Dec32, Fx64, Rounding,
    angle::{degrees_wide, radians_wide},
    atan64::{dec_atan2, dec_atan2_turns},
    convert::{
        Divisor, Reciprocal, at, clamp_i64, div_nz, div_round, div_round_by, div_round_wide_by,
        div_round_wide_run, midpoint_i64,
    },
    int128::{
        fit_i64, interp_product, interp_round_run, interp_round_wide, round_magnitude_wide,
        sat_i64, sqrt_round_wide,
    },
    trig64::{dec_sin_cos, dec_sin_cos_pair, dec_sin_cos_turns, dec_sin_cos_turns_pair},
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
/// Addition, subtraction and comparison are exact; a product, a quotient,
/// a square root, a reciprocal or a hypotenuse goes through a 128-bit
/// integer and is rounded once.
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
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

    /// [`checked_from_int`](Self::checked_from_int), clamped to `MIN` or
    /// `MAX` when the integer does not fit.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(Some(X::saturating_from_int(2)), X::checked_from_int(2));
    /// assert_eq!(X::saturating_from_int(i64::MAX), X::MAX);
    /// assert_eq!(X::saturating_from_int(i64::MIN), X::MIN);
    /// ```
    #[inline]
    pub const fn saturating_from_int(int: i64) -> Self {
        match Self::checked_from_int(int) {
            Some(v) => v,
            None if int.is_negative() => Self::MIN,
            None => Self::MAX,
        }
    }

    /// The value of a raw integer held in 128 bits, or `None` out of range.
    #[inline]
    const fn from_wide128(raw: i128) -> Option<Self> {
        match fit_i64(raw) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// The exact sum of the values. `None` if it does not fit; a partial sum
    /// that leaves the range and comes back is not refused, unlike a chain
    /// of `checked_add`. The sum of no value is zero.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// let xs = [Dec64::<2>::MAX, Dec64::<2>::ONE, Dec64::<2>::MIN];
    /// // MAX + 1 does not fit, the three together do.
    /// assert_eq!(Dec64::<2>::checked_sum(&xs), Some(Dec64::<2>::from_raw(Dec64::<2>::ONE.raw() - 1)));
    /// assert_eq!(Dec64::<2>::checked_sum(&[Dec64::<2>::MAX, Dec64::<2>::ONE]), None);
    /// assert_eq!(Dec64::<2>::checked_sum(&[]), Some(Dec64::<2>::ZERO));
    /// ```
    pub const fn checked_sum(xs: &[Self]) -> Option<Self> {
        Self::from_wide128(Self::sum_wide(xs))
    }

    /// The exact sum of the values, in 128 bits.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a slice holds fewer than 2^61 values, each below 2^63 in size: the sum stays below 2^124"
    )]
    const fn sum_wide(xs: &[Self]) -> i128 {
        let (mut sum, mut rest) = (0i128, xs);
        while let [x, tail @ ..] = rest {
            sum += x.0 as i128;
            rest = tail;
        }
        sum
    }

    /// [`checked_sum`](Self::checked_sum), clamped to `MIN` or `MAX` when
    /// the exact sum does not fit. Only the total is clamped, once: a
    /// partial sum that leaves the range and comes back costs nothing.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(X::saturating_sum(&[X::MAX, X::ONE]), X::MAX);
    /// assert_eq!(X::saturating_sum(&[X::MIN, X::MIN]), X::MIN);
    /// let xs = [X::MAX, X::ONE, X::MIN];
    /// assert_eq!(Some(X::saturating_sum(&xs)), X::checked_sum(&xs));
    /// ```
    pub const fn saturating_sum(xs: &[Self]) -> Self {
        let sum = Self::sum_wide(xs);
        match Self::from_wide128(sum) {
            Some(v) => v,
            None if sum.is_negative() => Self::MIN,
            None => Self::MAX,
        }
    }

    /// The dot product `xs[0] * ys[0] + xs[1] * ys[1] + ...`, rounded once
    /// per `mode`: every product keeps all its digits, the sum is exact, and
    /// only the total is rounded. The error is that of one rounding whatever
    /// the number of terms, where a sum of `checked_mul` rounds each term.
    /// `None` if the lengths differ or if the rounded total does not fit;
    /// partial sums are never refused.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// // Three terms of 0.004 each: 0.012, where three rounded products give 0.
    /// let x = Dec64::<2>::from_raw(20);
    /// let y = Dec64::<2>::from_raw(2);
    /// let dot = Dec64::<2>::checked_dot(&[x, x, x], &[y, y, y], Rounding::Floor);
    /// assert_eq!(dot, Some(Dec64::<2>::from_raw(1)));
    /// assert_eq!(Dec64::<2>::checked_dot(&[x], &[y, y], Rounding::Floor), None);
    /// // Four products of 2^126: the total passes 128 bits and is refused.
    /// let m = Dec64::<2>::MIN;
    /// assert_eq!(Dec64::<2>::checked_dot(&[m; 4], &[m; 4], Rounding::Floor), None);
    /// ```
    pub const fn checked_dot(xs: &[Self], ys: &[Self], mode: Rounding) -> Option<Self> {
        match Self::dot_wide(xs, ys, mode) {
            Some(total) => Self::from_wide128(total),
            None => None,
        }
    }

    /// The rounded total of the products, in 128 bits; `None` if the lengths
    /// differ.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a product of two raw values is at most 2^126, exact in i128"
    )]
    const fn dot_wide(xs: &[Self], ys: &[Self], mode: Rounding) -> Option<i128> {
        let () = Self::SCALE_OK;
        if xs.len() != ys.len() {
            return None;
        }
        let (mut sum, mut xs, mut ys) = (Sum::ZERO, xs, ys);
        while let ([x, xt @ ..], [y, yt @ ..]) = (xs, ys) {
            sum = sum.add((x.0 as i128) * (y.0 as i128));
            (xs, ys) = (xt, yt);
        }
        // A total outside i128 is far outside the type once divided by ONE:
        // its bound stands for it.
        Some(match sum.total() {
            Some(total) => div_round_wide_by(total, Self::BY_SCALE, mode),
            None => sum.bound(),
        })
    }

    /// [`checked_dot`](Self::checked_dot), clamped to `MIN` or `MAX` when
    /// the rounded total does not fit. `None` only if the lengths differ: a
    /// product of two slices of different lengths has no value to clamp.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// let m = Rounding::Floor;
    /// let two = X::checked_from_int(2).unwrap();
    /// assert_eq!(X::saturating_dot(&[two, two], &[two, X::ONE], m), X::checked_from_int(6));
    /// assert_eq!(X::saturating_dot(&[X::MAX, X::MAX], &[X::MAX, X::MAX], m), Some(X::MAX));
    /// assert_eq!(X::saturating_dot(&[X::MAX], &[X::MIN], m), Some(X::MIN));
    /// assert_eq!(X::saturating_dot(&[two], &[two, two], m), None);
    /// ```
    pub const fn saturating_dot(xs: &[Self], ys: &[Self], mode: Rounding) -> Option<Self> {
        match Self::dot_wide(xs, ys, mode) {
            Some(total) => Some(match Self::from_wide128(total) {
                Some(v) => v,
                None if total.is_negative() => Self::MIN,
                None => Self::MAX,
            }),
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

    /// The sign of the value: `-1`, `0` or `1`.
    ///
    /// It is an integer, so that [`Self::checked_mul_int`] applies it
    /// exactly.
    ///
    /// ```
    /// use safenum::Dec64;
    /// let x = Dec64::<2>::from_raw(-250);
    /// assert_eq!(x.signum(), -1);
    /// assert_eq!(Dec64::<2>::ZERO.signum(), 0);
    /// assert_eq!(x.checked_mul_int(x.signum()), x.checked_abs());
    /// ```
    #[inline]
    pub const fn signum(self) -> i64 {
        self.0.signum()
    }

    /// Whether the value is zero.
    #[inline]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Whether the value is below zero.
    #[inline]
    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// Exact negation, clamped: [`Self::MAX`] for [`Self::MIN`].
    #[inline]
    pub const fn saturating_neg(self) -> Self {
        Self(self.0.saturating_neg())
    }

    /// Exact absolute value, clamped: [`Self::MAX`] for [`Self::MIN`].
    #[inline]
    pub const fn saturating_abs(self) -> Self {
        Self(self.0.saturating_abs())
    }

    /// The exact distance `|self - rhs|`, or `None` if it does not fit.
    ///
    /// The distance between two values of opposite signs can exceed
    /// [`Self::MAX`]; the difference itself is never formed.
    ///
    /// ```
    /// use safenum::Dec64;
    /// let (a, b) = (Dec64::<2>::from_raw(-300), Dec64::<2>::from_raw(200));
    /// assert_eq!(a.checked_abs_diff(b), Some(Dec64::from_raw(500)));
    /// assert_eq!(b.checked_abs_diff(a), a.checked_abs_diff(b));
    /// assert_eq!(Dec64::<2>::MIN.checked_abs_diff(Dec64::MAX), None);
    /// ```
    #[inline]
    pub const fn checked_abs_diff(self, rhs: Self) -> Option<Self> {
        let diff = self.0.abs_diff(rhs.0);
        if diff <= i64::MAX.unsigned_abs() {
            Some(Self(diff.cast_signed()))
        } else {
            None
        }
    }

    /// The exact distance `|self - rhs|`, clamped to [`Self::MAX`].
    #[inline]
    pub const fn saturating_abs_diff(self, rhs: Self) -> Self {
        match self.checked_abs_diff(rhs) {
            Some(diff) => diff,
            None => Self::MAX,
        }
    }

    /// The mean of two values, `(self + rhs) / 2`, rounded once per `mode`.
    ///
    /// The sum is never formed, so nothing overflows, and the result lies
    /// between the operands. The mean is exact unless the raw sum is odd;
    /// it is then half a step from two values, a tie, which `mode` settles.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let (a, b) = (Dec64::<2>::from_raw(10), Dec64::<2>::from_raw(13));
    /// assert_eq!(a.midpoint(b, Rounding::Floor).raw(), 11);
    /// assert_eq!(a.midpoint(b, Rounding::NearestTiesEven).raw(), 12);
    /// let (lo, hi) = (Dec64::<2>::MIN, Dec64::<2>::MAX);
    /// assert_eq!(hi.midpoint(hi, Rounding::Ceil), hi);
    /// assert_eq!(lo.midpoint(hi, Rounding::Floor).raw(), -1);
    /// ```
    #[inline]
    pub const fn midpoint(self, rhs: Self, mode: Rounding) -> Self {
        Self(midpoint_i64(self.0, rhs.0, mode))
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

    /// `self * rhs + addend` rounded per `mode`, before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a * b| <= 2^126 and |c| * 10^D < 2^123: the sum is within i128"
    )]
    const fn mul_add_wide(self, rhs: Self, addend: Self, mode: Rounding) -> i128 {
        // |a * b| <= 2^126 and |c| * 10^D <= 2^63 * 10^18 < 2^123: the
        // sum is exact in i128.
        let sum = (self.0 as i128) * (rhs.0 as i128) + (addend.0 as i128) * (Self::SCALE as i128);
        div_round_wide_by(sum, Self::BY_SCALE, mode)
    }

    /// `self * rhs + addend`, rounded once per `mode`: the product is formed
    /// exactly, the addend is added exactly, and only the sum is rounded.
    /// The mode applies to the sum, which matters for `Trunc` and for the
    /// ties of the nearest modes, and a product that is out of range alone
    /// is not refused when the sum fits. `None` if the rounded sum does not
    /// fit.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// let (a, b, c) = (Dec64::<2>::from_raw(125), Dec64::<2>::from_raw(310), Dec64::<2>::from_raw(7));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Floor), Some(Dec64::<2>::from_raw(394)));
    /// // The mode rounds the sum: -1.25 * 3.10 + 4.00 = 0.125, towards zero.
    /// let (a, c) = (Dec64::<2>::from_raw(-125), Dec64::<2>::from_raw(400));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Trunc), Some(Dec64::<2>::from_raw(12)));
    /// // The product alone is out of range, the sum is not.
    /// let max = Dec64::<2>::MAX;
    /// let two = Dec64::<2>::from_raw(2 * Dec64::<2>::ONE.raw());
    /// assert_eq!(max.checked_mul(two, Rounding::Floor), None);
    /// assert_eq!(max.checked_mul_add(two, Dec64::<2>::MIN, Rounding::Floor), Some(Dec64::<2>::from_raw(max.raw() - 1)));
    /// ```
    #[inline]
    pub const fn checked_mul_add(self, rhs: Self, addend: Self, mode: Rounding) -> Option<Self> {
        match fit_i64(self.mul_add_wide(rhs, addend, mode)) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_mul_add`](Self::checked_mul_add), clamped to `[MIN, MAX]`
    /// when the rounded sum does not fit.
    #[inline]
    pub const fn saturating_mul_add(self, rhs: Self, addend: Self, mode: Rounding) -> Self {
        Self(sat_i64(self.mul_add_wide(rhs, addend, mode)))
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

    /// The product `self * rhs` with `OUT` digits, rounded per `mode`,
    /// before the range check. A result outside the `i64` range has the
    /// right sign but not necessarily the right magnitude.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both factors are i64 values: |a * b| <= 2^126, exact in i128; D and D2 are at most 18; q1 * 10^18 <= |a * b| and q * 10^(k - 18) <= q1; low < 10^(k - 18) <= 10^18 and r < 10^18: low * 10^18 + r < 10^36 < 2^120; a product in the i64 range by at most 10^18 is below 2^123"
    )]
    const fn mul_to_wide<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> i128 {
        let () = Self::SCALE_OK;
        let () = Dec64::<D2>::SCALE_OK;
        let () = Dec64::<OUT>::SCALE_OK;
        // |a * b| <= 2^126, with D + D2 <= 36 decimal digits.
        let prod = (self.0 as i128) * (rhs.0 as i128);
        // With as many digits as the product has, or more, it is exact.
        if OUT >= D + D2 {
            return if fit_i64(prod).is_some() {
                // |prod| <= 2^63 and the factor is at most 10^18: within 2^123.
                prod * const { 10i128.pow(OUT.saturating_sub(D + D2)) }
            } else {
                // Scaling up only moves further out.
                prod
            };
        }
        // The step is 10^k, with k = D + D2 - OUT in 0..=36.
        if (D + D2).saturating_sub(OUT) <= 18 {
            let step = const {
                let k = (D + D2).saturating_sub(OUT);
                Divisor::new(10u64.pow(if k <= 18 { k } else { 18 }))
            };
            return div_round_wide_by(prod, step, mode);
        }
        // The step exceeds 64 bits: divide by 10^18, then by 10^(k - 18),
        // and round on the joined remainder (W6).
        const E18_SMALL: u64 = 1_000_000_000_000_000_000;
        const E18: u128 = E18_SMALL as u128;
        let second = const { 10u64.pow((D + D2).saturating_sub(OUT).saturating_sub(18)) };
        let mag = prod.unsigned_abs();
        // mag <= 2^126 keeps its value as an i128, and so do the quotients.
        let q1 = div_round_wide_by(
            mag.cast_signed(),
            const { Divisor::new(E18_SMALL) },
            Rounding::Floor,
        )
        .unsigned_abs();
        let r = mag - q1 * E18;
        let q = div_round_wide_by(
            q1.cast_signed(),
            const { Divisor::new(10u64.pow((D + D2).saturating_sub(OUT).saturating_sub(18))) },
            Rounding::Floor,
        )
        .unsigned_abs();
        let low = q1 - q * second as u128;
        round_magnitude_wide(
            q,
            low * E18 + r,
            E18 * second as u128,
            prod.is_negative(),
            mode,
        )
    }

    /// Product of two decimals into a third format:
    /// `Dec64<D> * Dec64<D2> -> Dec64<OUT>`, or `None` if it does not fit.
    ///
    /// The product is computed exactly, then rounded once per `mode` to
    /// `OUT` digits. When `OUT >= D + D2` the result is exact and `mode` is
    /// unused.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let price: Dec64<2> = "12345678901.99".parse().unwrap();
    /// let rate: Dec64<6> = "0.072500".parse().unwrap();
    /// let tax: Option<Dec64<2>> = price.checked_mul_to(rate, Rounding::NearestTiesEven);
    /// assert_eq!(tax.unwrap().to_string(), "895061720.39"); // ...720.394275
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 19 is out of range.
    /// use safenum::{Dec64, Rounding};
    /// let a = Dec64::<2>::ONE;
    /// let _: Option<Dec64<19>> = a.checked_mul_to(Dec64::<2>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_mul_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> Option<Dec64<OUT>> {
        match fit_i64(self.mul_to_wide::<D2, OUT>(rhs, mode)) {
            Some(raw) => Some(Dec64(raw)),
            None => None,
        }
    }

    /// Product of two decimals into a third format, rounded once per `mode`
    /// and clamped to the range of the result. See
    /// [`Self::checked_mul_to`].
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let big = Dec64::<2>::MAX;
    /// let p: Dec64<2> = big.saturating_mul_to(Dec64::<6>::from_raw(-3_000_000), Rounding::Floor);
    /// assert_eq!(p, Dec64::MIN);
    /// ```
    pub const fn saturating_mul_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> Dec64<OUT> {
        Dec64(sat_i64(self.mul_to_wide::<D2, OUT>(rhs, mode)))
    }

    /// The quotient `Dec64<D> / Dec64<D2>` rounded per `mode` to `OUT`
    /// digits, before the range check. `None` on a zero divisor only. A
    /// quotient too large for the 128-bit working is returned as
    /// `i128::MAX` or `i128::MIN`, by its sign: it is far outside `i64`
    /// either way. Such a value is a marker to range-check or clamp, not a
    /// number to compute with.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "OUT, D2 and D are at most 18; the power of ten is at least one, so the limit exists, and a <= limit keeps a * 10^e below 2^127, which has an opposite; q * d <= a; low < 10^k <= 10^18, d <= 2^63 and r < d: low * d + r < 2^123, and d * 10^k < 2^123"
    )]
    const fn div_to_wide<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> Option<i128> {
        let () = Self::SCALE_OK;
        let () = Dec64::<D2>::SCALE_OK;
        let () = Dec64::<OUT>::SCALE_OK;
        if rhs.0 == 0 {
            return None;
        }
        // The magnitudes, and the sign of the quotient.
        let (a, d) = (self.0.unsigned_abs(), rhs.0.unsigned_abs());
        let negative = self.0.is_negative() != rhs.0.is_negative();
        // raw_out = a * 10^(OUT + D2 - D) / b, with the exponent in -18..=36.
        if OUT + D2 >= D {
            let up = const { 10u128.pow((OUT + D2).saturating_sub(D)) };
            // From this limit on a * 10^e is above 2^127 - 10^e, which is
            // above 2^126 since e <= 36, and the quotient by d <= 2^63 is
            // above 2^63: out of range whatever the rounding.
            let limit = const { (i128::MAX as u128) / 10u128.pow((OUT + D2).saturating_sub(D)) };
            if a as u128 >= limit {
                return Some(if negative { i128::MIN } else { i128::MAX });
            }
            let num = (a as u128 * up).cast_signed();
            let num = if negative { -num } else { num };
            Some(div_round_wide_run(num, d, mode))
        } else {
            // The divisor d * 10^k exceeds 64 bits: divide by d, then by
            // 10^k, and round on the joined remainder (W6).
            let down = const { 10u64.pow(D.saturating_sub(OUT + D2)) };
            let q = div_nz(a, d);
            let r = a - q * d;
            let (q, low) = const { Divisor::new(10u64.pow(D.saturating_sub(OUT + D2))) }.div_rem(q);
            Some(round_magnitude_wide(
                q as u128,
                (low as u128) * (d as u128) + r as u128,
                (d as u128) * (down as u128),
                negative,
                mode,
            ))
        }
    }

    /// Quotient of two decimals into a third format:
    /// `Dec64<D> / Dec64<D2> -> Dec64<OUT>`, rounded per `mode`. `None` on a
    /// zero divisor or when the rounded quotient does not fit.
    ///
    /// The exact quotient is rounded once to `OUT` digits; there is no
    /// intermediate rounding whatever the three formats are.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let distance: Dec64<3> = "300000012.345".parse().unwrap(); // m
    /// let time: Dec64<6> = "86400.000000".parse().unwrap(); // s
    /// let speed: Option<Dec64<9>> = distance.checked_div_to(time, Rounding::NearestTiesEven);
    /// assert_eq!(speed.unwrap().to_string(), "3472.222365104"); // ...104166
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 19 is out of range.
    /// use safenum::{Dec64, Rounding};
    /// let a = Dec64::<2>::ONE;
    /// let _: Option<Dec64<19>> = a.checked_div_to(Dec64::<2>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_div_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> Option<Dec64<OUT>> {
        match self.div_to_wide::<D2, OUT>(rhs, mode) {
            Some(q) => match fit_i64(q) {
                Some(raw) => Some(Dec64(raw)),
                None => None,
            },
            None => None,
        }
    }

    /// Quotient of two decimals into a third format, rounded once per
    /// `mode` and clamped to the range of the result. `None` on a zero
    /// divisor only: a quotient by zero has no value to clamp to.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let x: Dec64<3> = "300".parse().unwrap();
    /// let tiny = Dec64::<18>::from_raw(1); // 10^-18
    /// let q: Option<Dec64<9>> = x.saturating_div_to(tiny, Rounding::Floor);
    /// assert_eq!(q, Some(Dec64::MAX)); // 3 * 10^20 does not fit
    /// let q: Option<Dec64<9>> = x.saturating_div_to(Dec64::<18>::ZERO, Rounding::Floor);
    /// assert_eq!(q, None);
    /// ```
    pub const fn saturating_div_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec64<D2>,
        mode: Rounding,
    ) -> Option<Dec64<OUT>> {
        match self.div_to_wide::<D2, OUT>(rhs, mode) {
            Some(q) => Some(Dec64(sat_i64(q))),
            None => None,
        }
    }

    /// The square root, correctly rounded per `mode`. `None` for a negative
    /// value; never fails otherwise, since the rounded root of a non-negative
    /// value always fits the format.
    ///
    /// The result is the true root rounded once: `Floor` and `Trunc` give the
    /// largest value not above it, `Ceil` the smallest not below it, and the
    /// three nearest modes agree, because a root is never exactly half-way
    /// between two values.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let two: Dec64<12> = "2".parse().unwrap();
    /// assert_eq!(two.checked_sqrt(Rounding::Floor).unwrap().to_string(), "1.414213562373");
    /// assert_eq!(two.checked_sqrt(Rounding::Ceil).unwrap().to_string(), "1.414213562374");
    /// let x: Dec64<2> = "-0.01".parse().unwrap();
    /// assert_eq!(x.checked_sqrt(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "raw < 2^63 and SCALE <= 10^18: the radicand is below 2^123"
    )]
    pub const fn checked_sqrt(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 < 0 {
            return None;
        }
        // raw < 2^63 and SCALE <= 10^18: the radicand is below 2^123, its
        // root below 2^62 even when rounded up, so the result always fits.
        let radicand = self.0.unsigned_abs() as u128 * Self::SCALE.unsigned_abs() as u128;
        match fit_i64(sqrt_round_wide(radicand, mode).cast_signed()) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// The reciprocal `1 / self`, correctly rounded per `mode`. `None` for
    /// zero, or when the rounded result does not fit.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let four: Dec64<12> = "4".parse().unwrap();
    /// assert_eq!(four.checked_recip(Rounding::Floor).unwrap().to_string(), "0.250000000000");
    /// let three: Dec64<12> = "3".parse().unwrap();
    /// assert_eq!(three.checked_recip(Rounding::Ceil).unwrap().to_string(), "0.333333333334");
    /// assert_eq!(Dec64::<12>::ZERO.checked_recip(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "SCALE <= 10^18, a constant: its square is at most 10^36 < 2^120, and has an opposite"
    )]
    pub const fn checked_recip(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 == 0 {
            return None;
        }
        // The raw result is 10^(2D) / raw, and 10^(2D) <= 10^36 < 2^120. A
        // negative divisor negates both terms: the same rational, over a
        // positive integer.
        let num = (Self::SCALE as i128) * (Self::SCALE as i128);
        let num = if self.0.is_negative() { -num } else { num };
        match fit_i64(div_round_wide_run(num, self.0.unsigned_abs(), mode)) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_recip`](Self::checked_recip), clamped to `MIN` or `MAX`
    /// when the rounded result does not fit. `None` for zero only: the
    /// reciprocal of zero has no value to clamp to.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<12>;
    /// let m = Rounding::Floor;
    /// let four = X::checked_from_int(4).unwrap();
    /// assert_eq!(four.saturating_recip(m), four.checked_recip(m));
    /// assert_eq!(X::from_raw(1).saturating_recip(m), Some(X::MAX));
    /// assert_eq!(X::from_raw(-1).saturating_recip(m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_recip(m), None);
    /// ```
    pub const fn saturating_recip(self, mode: Rounding) -> Option<Self> {
        if self.0 == 0 {
            return None;
        }
        Some(match self.checked_recip(mode) {
            Some(v) => v,
            None if self.0.is_negative() => Self::MIN,
            None => Self::MAX,
        })
    }

    /// The length of the hypotenuse, `sqrt(self^2 + rhs^2)`, correctly
    /// rounded per `mode`. `None` if the rounded result does not fit.
    ///
    /// The sum of squares is formed exactly, so the result is the true
    /// length rounded once, with no intermediate overflow and no loss for
    /// small values. The three nearest modes agree, as for the square root.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// assert_eq!(d("3").checked_hypot(d("-4"), Rounding::Floor), Some(d("5")));
    /// assert_eq!(d("1").checked_hypot(d("1"), Rounding::Ceil), Some(d("1.414213562374")));
    /// assert_eq!(Dec64::<12>::MAX.checked_hypot(Dec64::MAX, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both magnitudes are at most 2^63: each square is at most 2^126 and the sum at most 2^127, in a u128"
    )]
    pub const fn checked_hypot(self, rhs: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        // Each square is at most 2^126: the sum is at most 2^127 and fits
        // u128. The scale cancels: the raw result is the root of the raw sum.
        let (a, b) = (self.0.unsigned_abs() as u128, rhs.0.unsigned_abs() as u128);
        // The root is at most 2^64: it keeps its value as an i128.
        match fit_i64(sqrt_round_wide(a * a + b * b, mode).cast_signed()) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_hypot`](Self::checked_hypot), clamped to `MAX` when the
    /// rounded length does not fit: a length is never negative.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// let q = |i| X::checked_from_int(i).unwrap();
    /// assert_eq!(q(3).saturating_hypot(q(-4), Rounding::Floor), q(5));
    /// assert_eq!(X::MAX.saturating_hypot(X::MAX, Rounding::Floor), X::MAX);
    /// assert_eq!(X::MIN.saturating_hypot(X::ZERO, Rounding::Floor), X::MAX);
    /// ```
    pub const fn saturating_hypot(self, rhs: Self, mode: Rounding) -> Self {
        match self.checked_hypot(rhs, mode) {
            Some(v) => v,
            None => Self::MAX,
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

    /// [`checked_mul_int`](Self::checked_mul_int), clamped to `MIN` or `MAX`
    /// when the product does not fit.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(Some(X::ONE.saturating_mul_int(3)), X::checked_from_int(3));
    /// assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
    /// assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
    /// assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
    /// ```
    #[inline]
    pub const fn saturating_mul_int(self, k: i64) -> Self {
        Self(self.0.saturating_mul(k))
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

    /// [`checked_div_int`](Self::checked_div_int), clamped to `MAX` for
    /// `MIN / -1`, the one quotient that does not fit. `None` for `k == 0`
    /// only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// let m = Rounding::Floor;
    /// let six = X::checked_from_int(6).unwrap();
    /// assert_eq!(six.saturating_div_int(3, m), X::checked_from_int(2));
    /// assert_eq!(X::MIN.saturating_div_int(-1, m), Some(X::MAX));
    /// assert_eq!(six.saturating_div_int(0, m), None);
    /// ```
    pub const fn saturating_div_int(self, k: i64, mode: Rounding) -> Option<Self> {
        if k == 0 {
            return None;
        }
        Some(match self.checked_div_int(k, mode) {
            Some(v) => v,
            None => Self::MAX,
        })
    }

    /// How many whole `rhs` the value holds, as `i64::div_euclid` defines the
    /// quotient: the integer `q` with `self = q * rhs + r` and
    /// `0 <= r < |rhs|`, where `r` is [`checked_rem_euclid`](Self::checked_rem_euclid).
    /// Exact, an integer, with no rounding mode. `None` for `rhs == 0` and
    /// for `MIN / -ULP`, whose quotient does not fit.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// let (a, b) = (Dec64::<2>::from_raw(-700), Dec64::<2>::from_raw(300));
    /// // -7 = -3 * 3 + 2: the remainder is never negative.
    /// assert_eq!(a.checked_div_euclid(b), Some(-3));
    /// assert_eq!(a.checked_rem_euclid(b), Some(Dec64::<2>::from_raw(200)));
    /// assert_eq!(a.checked_div_euclid(Dec64::<2>::ZERO), None);
    /// // The one quotient that does not fit.
    /// assert_eq!(Dec64::<2>::MIN.checked_div_euclid(Dec64::<2>::from_raw(-1)), None);
    /// ```
    #[inline]
    pub const fn checked_div_euclid(self, rhs: Self) -> Option<i64> {
        self.0.checked_div_euclid(rhs.0)
    }

    /// [`checked_div_euclid`](Self::checked_div_euclid), clamped to
    /// `i64::MAX` for `MIN / -ULP`, the one quotient that does not fit.
    /// `None` for a zero divisor only.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// type X = Dec64<4>;
    /// let q = |i| X::checked_from_int(i).unwrap();
    /// assert_eq!(q(7).saturating_div_euclid(q(2)), Some(3));
    /// assert_eq!(X::MIN.saturating_div_euclid(X::from_raw(-1)), Some(i64::MAX));
    /// assert_eq!(q(7).saturating_div_euclid(X::ZERO), None);
    /// ```
    pub const fn saturating_div_euclid(self, rhs: Self) -> Option<i64> {
        if rhs.0 == 0 {
            return None;
        }
        Some(match self.checked_div_euclid(rhs) {
            Some(q) => q,
            None => i64::MAX,
        })
    }

    /// What is left of the value once the whole `rhs` it holds are taken
    /// away, as `i64::rem_euclid` defines the remainder: `0 <= r < |rhs|`,
    /// whatever the signs. Exact, at the scale of the operands. `None` only
    /// for `rhs == 0`.
    ///
    /// It brings a value into `[0, rhs)`, an angle into one turn for example.
    ///
    /// ```
    /// use safenum::Dec64;
    ///
    /// let turn = Dec64::<2>::from_raw(360_00);
    /// assert_eq!(Dec64::<2>::from_raw(-90_00).checked_rem_euclid(turn), Some(Dec64::<2>::from_raw(270_00)));
    /// assert_eq!(Dec64::<2>::from_raw(450_00).checked_rem_euclid(turn), Some(Dec64::<2>::from_raw(90_00)));
    /// assert_eq!(Dec64::<2>::MIN.checked_rem_euclid(Dec64::<2>::from_raw(-1)), Some(Dec64::<2>::ZERO));
    /// // By zero there is no remainder.
    /// assert_eq!(turn.checked_rem_euclid(Dec64::<2>::ZERO), None);
    /// ```
    #[inline]
    pub const fn checked_rem_euclid(self, rhs: Self) -> Option<Self> {
        // The remainder is below |rhs|, so it fits whenever it exists.
        match self.0.checked_rem_euclid(rhs.0) {
            Some(r) => Some(Self(r)),
            // The integer form also refuses `MIN` by `-1`, whose quotient
            // does not fit; every value is a whole number of `-1`.
            None if rhs.0 == -1 => Some(Self::ZERO),
            None => None,
        }
    }

    /// The value rounded to an integer per `mode`. It always fits.
    #[inline]
    pub const fn round_to_int(self, mode: Rounding) -> i64 {
        div_round_by(self.0, Self::BY_SCALE, mode)
    }

    /// The fractional part, exact: what is left of the value once its
    /// integer part, rounded towards zero, is taken away. It has the sign of
    /// the value (or is zero), its magnitude is below 1, and
    /// `round_to_int(Trunc) + fract()` is the value. This is the convention
    /// of `f64::fract`.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// let x = Dec64::<2>::from_raw(1234);
    /// assert_eq!(x.fract(), Dec64::<2>::from_raw(34));
    /// assert_eq!(Dec64::<2>::ONE.fract(), Dec64::<2>::ZERO);
    /// // A negative value has a negative fractional part.
    /// let y = Dec64::<2>::from_raw(-1234);
    /// assert_eq!(y.round_to_int(Rounding::Trunc), -12);
    /// assert_eq!(y.fract(), Dec64::<2>::from_raw(-34));
    /// ```
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the quotient towards zero times 10^D is no further from zero than the value"
    )]
    pub const fn fract(self) -> Self {
        // Through the constant divisor: no 64-bit division on a 32-bit core.
        Self(self.0 - div_round_by(self.0, Self::BY_SCALE, Rounding::Trunc) * Self::SCALE)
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

    /// [`checked_rescale`](Self::checked_rescale), clamped to the `MIN` or
    /// `MAX` of the new format when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// let m = Rounding::Floor;
    /// assert_eq!(Dec64::<4>::ONE.saturating_rescale::<6>(m), Dec64::<6>::ONE);
    /// assert_eq!(Dec64::<4>::MAX.saturating_rescale::<6>(m), Dec64::<6>::MAX);
    /// assert_eq!(Dec64::<4>::MIN.saturating_rescale::<6>(m), Dec64::<6>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_rescale<const D2: u32>(self, mode: Rounding) -> Dec64<D2> {
        match self.checked_rescale::<D2>(mode) {
            Some(v) => v,
            None if self.0.is_negative() => Dec64::<D2>::MIN,
            None => Dec64::<D2>::MAX,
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

    /// [`checked_to_dec32`](Self::checked_to_dec32), clamped to the `MIN` or `MAX`
    /// of the 32-bit type when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Dec32, Dec64};
    ///
    /// assert_eq!(Dec64::<4>::ONE.saturating_to_dec32(), Dec32::<4>::ONE);
    /// assert_eq!(Dec64::<4>::MAX.saturating_to_dec32(), Dec32::<4>::MAX);
    /// assert_eq!(Dec64::<4>::MIN.saturating_to_dec32(), Dec32::<4>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_to_dec32(self) -> Dec32<D> {
        match self.checked_to_dec32() {
            Some(v) => v,
            None if self.0.is_negative() => Dec32::<D>::MIN,
            None => Dec32::<D>::MAX,
        }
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
}

/// The faithful functions.
impl<const D: u32> Dec64<D> {
    /// The exponential `e^self`, faithfully rounded per `mode`. `None` when
    /// the result does not fit.
    ///
    /// Faithful means: a nearest mode returns one of the two values around
    /// the true result, within `(1/2 + 2^-34)` of a step; `Floor` and
    /// `Trunc` never return a value above the true result, `Ceil` never one
    /// below, within `(1 + 2^-33)` of a step. `e^0` is exactly one.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let one = Dec64::<15>::ONE;
    /// // e = 2.718281828459045235...
    /// assert_eq!(one.checked_exp(Rounding::Floor).unwrap().to_string(), "2.718281828459045");
    /// assert_eq!(one.checked_exp(Rounding::Ceil).unwrap().to_string(), "2.718281828459046");
    /// assert_eq!(Dec64::<15>::ZERO.checked_exp(Rounding::Ceil), Some(one));
    /// assert_eq!(Dec64::<15>::MAX.checked_exp(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_exp(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp`](Self::checked_exp), clamped to `MAX` when the
    /// result does not fit: an exponential is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(X::ZERO.saturating_exp(Rounding::Floor), X::ONE);
    /// assert_eq!(X::MAX.saturating_exp(Rounding::Floor), X::MAX);
    /// assert_eq!(X::MIN.saturating_exp(Rounding::Floor), X::ZERO);
    /// ```
    pub const fn saturating_exp(self, mode: Rounding) -> Self {
        match self.checked_exp(mode) {
            Some(v) => v,
            None => Self::MAX,
        }
    }

    /// The power of two `2^self`, with the guarantees of
    /// [`checked_exp`](Self::checked_exp). `None` when the result does not
    /// fit. For an integer argument the result is the exact power, rounded
    /// once.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// assert_eq!(d("10").checked_exp2(Rounding::Floor), Some(d("1024")));
    /// assert_eq!(d("-3").checked_exp2(Rounding::Floor), Some(d("0.125")));
    /// // 2^0.1 = 1.0717734625362931...
    /// assert_eq!(d("0.1").checked_exp2(Rounding::Floor), Some(d("1.071773462536")));
    /// assert_eq!(d("24").checked_exp2(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp2(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_exp2(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp2`](Self::checked_exp2), clamped to `MAX` when the
    /// result does not fit: a power of two is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(X::ZERO.saturating_exp2(Rounding::Floor), X::ONE);
    /// assert_eq!(X::MAX.saturating_exp2(Rounding::Floor), X::MAX);
    /// assert_eq!(X::MIN.saturating_exp2(Rounding::Floor), X::ZERO);
    /// ```
    pub const fn saturating_exp2(self, mode: Rounding) -> Self {
        match self.checked_exp2(mode) {
            Some(v) => v,
            None => Self::MAX,
        }
    }

    /// The power of ten `10^self`, with the guarantees of
    /// [`checked_exp`](Self::checked_exp). `None` when the result does not
    /// fit. A power of ten that the format holds is returned exactly.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// assert_eq!(d("3").checked_exp10(Rounding::Floor), Some(d("1000")));
    /// assert_eq!(d("-12").checked_exp10(Rounding::Ceil), Some(d("0.000000000001")));
    /// // 10^0.5 = 3.16227766016837933...
    /// assert_eq!(d("0.5").checked_exp10(Rounding::Ceil), Some(d("3.162277660169")));
    /// assert_eq!(d("7").checked_exp10(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp10(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_exp10(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp10`](Self::checked_exp10), clamped to `MAX` when the
    /// result does not fit: a power of ten is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// assert_eq!(X::ZERO.saturating_exp10(Rounding::Floor), X::ONE);
    /// assert_eq!(X::MAX.saturating_exp10(Rounding::Floor), X::MAX);
    /// assert_eq!(X::MIN.saturating_exp10(Rounding::Floor), X::ZERO);
    /// ```
    pub const fn saturating_exp10(self, mode: Rounding) -> Self {
        match self.checked_exp10(mode) {
            Some(v) => v,
            None => Self::MAX,
        }
    }

    /// The natural logarithm, faithfully rounded per `mode`. `None` for zero
    /// or a negative value, or when the result does not fit.
    ///
    /// Faithful means: a nearest mode returns one of the two values around
    /// the true result, within `(1/2 + 2^-37)` of a step; `Floor` never
    /// returns a value above the true result and `Ceil` never one below,
    /// within `(1 + 2^-36)` of a step; `Trunc` never exceeds it in
    /// magnitude. `ln 1` is exactly zero.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<15>>().unwrap();
    /// // ln 10 = 2.3025850929940456...
    /// assert_eq!(d("10").checked_ln(Rounding::Floor), Some(d("2.302585092994045")));
    /// assert_eq!(d("10").checked_ln(Rounding::Ceil), Some(d("2.302585092994046")));
    /// // ln 0.5 = -0.69314718055994530...
    /// assert_eq!(d("0.5").checked_ln(Rounding::Floor), Some(d("-0.693147180559946")));
    /// assert_eq!(d("0.5").checked_ln(Rounding::Trunc), Some(d("-0.693147180559945")));
    /// assert_eq!(d("1").checked_ln(Rounding::Ceil), Some(d("0")));
    /// assert_eq!(d("0").checked_ln(Rounding::Floor), None);
    /// ```
    pub const fn checked_ln(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_ln(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_ln`](Self::checked_ln), clamped to `MIN` when the
    /// result does not fit: a logarithm is below its argument, so it leaves
    /// the range downwards only, for a value close to zero. `None` for zero
    /// or a negative value only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<18>;
    /// let m = Rounding::Floor;
    /// assert_eq!(X::ONE.saturating_ln(m), Some(X::ZERO));
    /// assert_eq!(X::from_raw(1).saturating_ln(m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_ln(m), None);
    /// assert_eq!(X::from_raw(-1).saturating_ln(m), None);
    /// ```
    pub const fn saturating_ln(self, mode: Rounding) -> Option<Self> {
        if self.0 <= 0 {
            return None;
        }
        Some(match self.checked_ln(mode) {
            Some(v) => v,
            None => Self::MIN,
        })
    }

    /// The base-2 logarithm, with the guarantees of
    /// [`checked_ln`](Self::checked_ln). The logarithm of a power of two is
    /// the exact integer, or `None` when the format does not hold it.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// assert_eq!(d("1024").checked_log2(Rounding::Floor), Some(d("10")));
    /// assert_eq!(d("0.125").checked_log2(Rounding::Ceil), Some(d("-3")));
    /// // log2 10 = 3.32192809488736234...
    /// assert_eq!(d("10").checked_log2(Rounding::Floor), Some(d("3.321928094887")));
    /// assert_eq!(d("-8").checked_log2(Rounding::Floor), None);
    /// ```
    pub const fn checked_log2(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_log2(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_log2`](Self::checked_log2), clamped to `MIN` when the
    /// result does not fit: a logarithm is below its argument, so it leaves
    /// the range downwards only, for a value close to zero. `None` for zero
    /// or a negative value only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<18>;
    /// let m = Rounding::Floor;
    /// assert_eq!(X::ONE.saturating_log2(m), Some(X::ZERO));
    /// assert_eq!(X::from_raw(1).saturating_log2(m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_log2(m), None);
    /// assert_eq!(X::from_raw(-1).saturating_log2(m), None);
    /// ```
    pub const fn saturating_log2(self, mode: Rounding) -> Option<Self> {
        if self.0 <= 0 {
            return None;
        }
        Some(match self.checked_log2(mode) {
            Some(v) => v,
            None => Self::MIN,
        })
    }

    /// The base-10 logarithm, with the guarantees of
    /// [`checked_ln`](Self::checked_ln). The logarithm of a power of ten is
    /// the exact integer, or `None` when the format does not hold it.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// assert_eq!(d("1000000").checked_log10(Rounding::Floor), Some(d("6")));
    /// assert_eq!(d("0.001").checked_log10(Rounding::Ceil), Some(d("-3")));
    /// // log10 2 = 0.30102999566398119...
    /// assert_eq!(d("2").checked_log10(Rounding::Ceil), Some(d("0.301029995664")));
    /// assert_eq!(d("0").checked_log10(Rounding::Floor), None);
    /// ```
    pub const fn checked_log10(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_log10(self.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_log10`](Self::checked_log10), clamped to `MIN` when the
    /// result does not fit: a logarithm is below its argument, so it leaves
    /// the range downwards only, for a value close to zero. `None` for zero
    /// or a negative value only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<18>;
    /// let m = Rounding::Floor;
    /// assert_eq!(X::ONE.saturating_log10(m), Some(X::ZERO));
    /// assert_eq!(X::from_raw(1).saturating_log10(m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_log10(m), None);
    /// assert_eq!(X::from_raw(-1).saturating_log10(m), None);
    /// ```
    pub const fn saturating_log10(self, mode: Rounding) -> Option<Self> {
        if self.0 <= 0 {
            return None;
        }
        Some(match self.checked_log10(mode) {
            Some(v) => v,
            None => Self::MIN,
        })
    }

    /// The integer power `self^n`. `None` if the result does not fit, and
    /// for zero to a negative power. `x^0` is one, for zero too.
    ///
    /// The result is correctly rounded whenever it is a value of the format
    /// or halfway between two, and whenever the powers of the numerator and
    /// of the denominator of `self`, in lowest terms, are below 2^63. A
    /// square is always correctly rounded: it is the product of the value
    /// by itself.
    /// Otherwise it is faithful, with the guarantees of
    /// [`checked_exp`](Self::checked_exp).
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// // 1.05^100 = 131.5012578463034...
    /// assert_eq!(d("1.05").checked_powi(100, Rounding::Floor), Some(d("131.501257846303")));
    /// assert_eq!(d("1.05").checked_powi(100, Rounding::Ceil), Some(d("131.501257846304")));
    /// // Exact results are exact in every mode.
    /// assert_eq!(d("-0.2").checked_powi(3, Rounding::Floor), Some(d("-0.008")));
    /// assert_eq!(d("-0.2").checked_powi(-3, Rounding::Ceil), Some(d("-125")));
    /// assert_eq!(d("1000").checked_powi(3, Rounding::Floor), None);
    /// assert_eq!(Dec64::<12>::ZERO.checked_powi(-1, Rounding::Floor), None);
    /// ```
    pub const fn checked_powi(self, n: i32, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_powi(self.0, n, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_powi`](Self::checked_powi), clamped to `MIN` or `MAX` when
    /// the result does not fit: `MIN` for an odd power of a negative value,
    /// `MAX` otherwise. `None` for zero to a negative power only.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// let m = Rounding::Floor;
    /// let q = |i| X::checked_from_int(i).unwrap();
    /// assert_eq!(q(2).saturating_powi(3, m), Some(q(8)));
    /// assert_eq!(X::MAX.saturating_powi(2, m), Some(X::MAX));
    /// assert_eq!(X::MIN.saturating_powi(2, m), Some(X::MAX));
    /// assert_eq!(X::MIN.saturating_powi(3, m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_powi(-1, m), None);
    /// ```
    pub const fn saturating_powi(self, n: i32, mode: Rounding) -> Option<Self> {
        if self.0 == 0 && n < 0 {
            return None;
        }
        Some(match self.checked_powi(n, mode) {
            Some(v) => v,
            None if self.0.is_negative() && n & 1 != 0 => Self::MIN,
            None => Self::MAX,
        })
    }

    /// The power `self^exp`, for an exponent of the same format. `None` if
    /// the result does not fit, for zero to a negative power, and for a
    /// negative `self` with an exponent that is not an integer.
    ///
    /// An exponent that is an integer gives the result of
    /// [`checked_powi`](Self::checked_powi). Otherwise the result is
    /// correctly rounded whenever it is a value of the format or halfway
    /// between two (a rational result of small terms, see the book), and
    /// faithful elsewhere, with the guarantees of
    /// [`checked_exp`](Self::checked_exp).
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
    /// // 2^0.5 = 1.4142135623730950...
    /// assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Floor), Some(d("1.414213562373")));
    /// assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Ceil), Some(d("1.414213562374")));
    /// // A rational result is exact: 1.21^0.5 = 1.1 and 0.25^-1.5 = 8.
    /// assert_eq!(d("1.21").checked_pow(d("0.5"), Rounding::Ceil), Some(d("1.1")));
    /// assert_eq!(d("0.25").checked_pow(d("-1.5"), Rounding::Floor), Some(d("8")));
    /// // No real power of a negative number, unless the exponent is an integer.
    /// assert_eq!(d("-2").checked_pow(d("0.5"), Rounding::Floor), None);
    /// assert_eq!(d("-2").checked_pow(d("3"), Rounding::Floor), Some(d("-8")));
    /// ```
    pub const fn checked_pow(self, exp: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_pow(self.0, exp.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_pow`](Self::checked_pow), clamped to `MIN` or `MAX` when
    /// the result does not fit: `MIN` for an odd integer power of a negative
    /// value, `MAX` otherwise. `None` for zero to a negative power and for a
    /// negative `self` with an exponent that is not an integer, which have
    /// no value to clamp to.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    ///
    /// type X = Dec64<4>;
    /// let m = Rounding::Floor;
    /// let q = |i| X::checked_from_int(i).unwrap();
    /// let half = X::from_raw(X::ONE.raw() / 2);
    /// assert_eq!(q(2).saturating_pow(q(3), m), Some(q(8)));
    /// assert_eq!(X::MAX.saturating_pow(q(2), m), Some(X::MAX));
    /// assert_eq!(X::MIN.saturating_pow(q(3), m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_pow(q(-1), m), None);
    /// assert_eq!(q(-2).saturating_pow(half, m), None);
    /// ```
    pub const fn saturating_pow(self, exp: Self, mode: Rounding) -> Option<Self> {
        let whole = exp.fract().is_zero();
        if (self.0 == 0 && exp.0 < 0) || (self.0 < 0 && !whole) {
            return None;
        }
        Some(match self.checked_pow(exp, mode) {
            Some(v) => v,
            // A negative base has a whole exponent here: its parity decides.
            None if self.0.is_negative() && exp.round_to_int(Rounding::Trunc) & 1 != 0 => Self::MIN,
            None => Self::MAX,
        })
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

    /// The sine and the cosine of `self`, an angle in radians, from one
    /// reduction of the argument: the values of [`sin`](Self::sin) and
    /// [`cos`](Self::cos), in that order, for less than the cost of the
    /// two calls.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let x: Dec64<6> = "1".parse().unwrap();
    /// let (sin, cos) = x.sin_cos(Rounding::Floor);
    /// assert_eq!((sin, cos), (x.sin(Rounding::Floor), x.cos(Rounding::Floor)));
    /// assert_eq!((sin.to_string(), cos.to_string()), ("0.841470".to_string(), "0.540302".to_string()));
    /// ```
    pub const fn sin_cos(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = dec_sin_cos_pair(self.0, D, mode);
        (Self(sin), Self(cos))
    }

    /// The sine of `self`, an angle in turns: `sin(2 pi self)`. Never
    /// `None`: the result is within one in magnitude.
    ///
    /// The angle is reduced exactly, with no constant: a whole number of
    /// turns changes nothing, and a whole number of quarter turns gives 0,
    /// 1 or -1 exactly, in every mode. Every other result is faithful,
    /// with the bound of [`sin`](Self::sin), and has no representable
    /// value.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<6>>().unwrap();
    /// // An eighth of a turn: sin(pi / 4) = 0.70710678...
    /// assert_eq!(d("0.125").sin_turns(Rounding::Floor), d("0.707106"));
    /// assert_eq!(d("0.125").sin_turns(Rounding::Ceil), d("0.707107"));
    /// // The quarter turns are exact, in every mode.
    /// assert_eq!(d("0.25").sin_turns(Rounding::Floor), d("1"));
    /// assert_eq!(d("0.5").sin_turns(Rounding::Ceil), d("0"));
    /// assert_eq!(d("-0.25").sin_turns(Rounding::Ceil), d("-1"));
    /// // A whole turn changes nothing.
    /// assert_eq!(d("7.125").sin_turns(Rounding::Floor), d("0.125").sin_turns(Rounding::Floor));
    /// ```
    pub const fn sin_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos_turns(self.0, D, false, mode))
    }

    /// The cosine of `self`, an angle in turns: `cos(2 pi self)`. Never
    /// `None`: the result is within one in magnitude.
    ///
    /// Exact where [`sin_turns`](Self::sin_turns) is, and faithful
    /// elsewhere, with the same bound.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<6>>().unwrap();
    /// // A sixth of a turn: cos(pi / 3) = 0.5, but 1/6 is not a decimal.
    /// assert_eq!(d("0.166667").cos_turns(Rounding::Floor), d("0.499998"));
    /// // The quarter turns are exact, in every mode.
    /// assert_eq!(d("0").cos_turns(Rounding::Floor), d("1"));
    /// assert_eq!(d("0.25").cos_turns(Rounding::Ceil), d("0"));
    /// assert_eq!(d("0.5").cos_turns(Rounding::Floor), d("-1"));
    /// ```
    pub const fn cos_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos_turns(self.0, D, true, mode))
    }

    /// The sine and the cosine of `self`, an angle in turns, from one
    /// reduction: the values of [`sin_turns`](Self::sin_turns) and
    /// [`cos_turns`](Self::cos_turns), in that order.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let x: Dec64<6> = "0.125".parse().unwrap();
    /// let (sin, cos) = x.sin_cos_turns(Rounding::Ceil);
    /// assert_eq!((sin, cos), (x.sin_turns(Rounding::Ceil), x.cos_turns(Rounding::Ceil)));
    /// assert_eq!(sin.to_string(), "0.707107");
    /// ```
    pub const fn sin_cos_turns(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = dec_sin_cos_turns_pair(self.0, D, mode);
        (Self(sin), Self(cos))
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

    /// The angle of the point `(x, self)`, in turns: `atan2(self, x) / (2
    /// pi)`, in `(-1/2, 1/2]`. `None` for `self = x = 0`, which has no
    /// angle; every other result fits.
    ///
    /// On an axis or a diagonal the angle is a whole number of eighths of
    /// a turn and the result is that value rounded once per `mode`: exact
    /// wherever the format holds it. Every other result is faithful, with
    /// the bound of [`checked_atan2`](Self::checked_atan2), and has no
    /// representable value.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<4>>().unwrap();
    /// // The eight directions are exact: (1, 1) is an eighth of a turn.
    /// assert_eq!(d("1").checked_atan2_turns(d("1"), Rounding::Floor), Some(d("0.125")));
    /// assert_eq!(d("2").checked_atan2_turns(d("0"), Rounding::Ceil), Some(d("0.25")));
    /// assert_eq!(d("0").checked_atan2_turns(d("-5"), Rounding::Floor), Some(d("0.5")));
    /// assert_eq!(d("-1").checked_atan2_turns(d("-1"), Rounding::Floor), Some(d("-0.375")));
    /// // The point (4, 3) is at 0.10241638... turn.
    /// assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Floor), Some(d("0.1024")));
    /// assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Ceil), Some(d("0.1025")));
    /// assert_eq!(d("0").checked_atan2_turns(d("0"), Rounding::Floor), None);
    /// ```
    pub const fn checked_atan2_turns(self, x: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_atan2_turns(self.0, x.0, D, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// The arctangent of `self`, in turns, in `(-1/4, 1/4)`: `atan(self) /
    /// (2 pi)`. Never `None`.
    ///
    /// `atan_turns(0)` is zero and `atan_turns(1)` an eighth of a turn,
    /// rounded once; every other result is faithful, with the bound of
    /// [`checked_atan2`](Self::checked_atan2).
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<4>>().unwrap();
    /// assert_eq!(d("1").atan_turns(Rounding::Floor), d("0.125"));
    /// // atan(2) is 0.17620819... turn.
    /// assert_eq!(d("2").atan_turns(Rounding::Floor), d("0.1762"));
    /// assert_eq!(d("-2").atan_turns(Rounding::Floor), d("-0.1763"));
    /// assert_eq!(d("0").atan_turns(Rounding::Ceil), d("0"));
    /// ```
    pub const fn atan_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match dec_atan2_turns(self.0, Self::SCALE, D, mode) {
            Some(raw) => Self(raw),
            None => Self(0),
        }
    }

    /// `self`, an angle in radians, in degrees: `self * 180 / pi`, rounded
    /// once per `mode`. `None` if the result does not fit: it is about 57.3
    /// times `self`.
    ///
    /// The result is correctly rounded: it is the value that `mode` gives
    /// for the exact product, for every input. The factor is irrational,
    /// so no product but that of zero is a value of the format or a tie.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<4>>().unwrap();
    /// // 180 / pi = 57.29577951...
    /// assert_eq!(d("1").checked_to_degrees(Rounding::Floor), Some(d("57.2957")));
    /// assert_eq!(d("1").checked_to_degrees(Rounding::Ceil), Some(d("57.2958")));
    /// assert_eq!(d("-1").checked_to_degrees(Rounding::Floor), Some(d("-57.2958")));
    /// assert_eq!(Dec64::<4>::MAX.checked_to_degrees(Rounding::Floor), None);
    /// assert_eq!(Dec64::<4>::MAX.saturating_to_degrees(Rounding::Floor), Dec64::MAX);
    /// ```
    #[inline]
    pub const fn checked_to_degrees(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fit_i64(degrees_wide(self.0, mode)) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_to_degrees`](Self::checked_to_degrees), clamped to
    /// `[MIN, MAX]` when the result does not fit.
    #[inline]
    pub const fn saturating_to_degrees(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(sat_i64(degrees_wide(self.0, mode)))
    }

    /// `self`, an angle in degrees, in radians: `self * pi / 180`, rounded
    /// once per `mode`. It never fails: the result is smaller than `self`
    /// in magnitude.
    ///
    /// The result is correctly rounded, as that of
    /// [`checked_to_degrees`](Self::checked_to_degrees).
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// let d = |s: &str| s.parse::<Dec64<4>>().unwrap();
    /// // pi = 3.14159265...
    /// assert_eq!(d("180").to_radians(Rounding::Floor), d("3.1415"));
    /// assert_eq!(d("180").to_radians(Rounding::Ceil), d("3.1416"));
    /// assert_eq!(d("-180").to_radians(Rounding::Trunc), d("-3.1415"));
    /// assert_eq!(d("0").to_radians(Rounding::Ceil), d("0"));
    /// ```
    #[inline]
    pub const fn to_radians(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(radians_wide(self.0, mode))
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
    /// instead, use [`saturating_interp`](Self::saturating_interp).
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

    /// [`checked_interp`](Self::checked_interp) with the table held at its
    /// ends: a value below the first point gives the first value of the
    /// table, a value above the last point gives the last one. It is the
    /// argument that is clamped; the result always fits.
    ///
    /// `None` only if the table is empty or the two slices differ in
    /// length, for a table that is strictly increasing.
    ///
    /// ```
    /// use safenum::{Dec64, Rounding};
    /// type X = Dec64<1>;
    /// type Y = Dec64<2>;
    /// let m = Rounding::Floor;
    /// let xs = [X::from_raw(0), X::from_raw(40)];
    /// let ys = [Y::from_raw(100), Y::from_raw(3 * (100))]; // 1, 3
    /// assert_eq!(X::from_raw(20).saturating_interp(&xs, &ys, m), Some(Y::from_raw(2 * (100))));
    /// assert_eq!(X::from_raw(-5).saturating_interp(&xs, &ys, m), Some(ys[0]));
    /// assert_eq!(X::MAX.saturating_interp(&xs, &ys, m), Some(ys[1]));
    /// assert_eq!(X::from_raw(20).saturating_interp(&xs, &ys[..1], m), None);
    /// ```
    pub const fn saturating_interp<const D2: u32>(
        self,
        xs: &[Self],
        ys: &[Dec64<D2>],
        mode: Rounding,
    ) -> Option<Dec64<D2>> {
        let held = match (xs.first(), xs.last()) {
            (Some(first), Some(last)) => Self(clamp_i64(self.0, first.0, last.0)),
            _ => self,
        };
        held.checked_interp(xs, ys, mode)
    }
}

impl<const D: u32> Default for Dec64<D> {
    fn default() -> Self {
        Self::ZERO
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

    type D12 = Dec64<12>;
    const E12: i64 = 1_000_000_000_000;
    const E18: i64 = 1_000_000_000_000_000_000;

    #[test]
    fn sqrt_known_values() {
        // Columns as MODES. Twelve digits: sqrt(2) = 1.4142135623730950,
        // sqrt(3) = 1.7320508075688773.
        for (raw, want) in [
            (0i64, [0i64; 6]),
            (E12, [E12; 6]),
            (4 * E12, [2 * E12; 6]),
            (E12 / 4, [E12 / 2; 6]),
            (
                2 * E12,
                [
                    1_414_213_562_373,
                    1_414_213_562_374,
                    1_414_213_562_373,
                    1_414_213_562_373,
                    1_414_213_562_373,
                    1_414_213_562_373,
                ],
            ),
            (
                3 * E12,
                [
                    1_732_050_807_568,
                    1_732_050_807_569,
                    1_732_050_807_568,
                    1_732_050_807_569,
                    1_732_050_807_569,
                    1_732_050_807_569,
                ],
            ),
            // One raw step: sqrt(10^-12) = 10^-6 exactly.
            (1, [1_000_000; 6]),
            // sqrt(9223372.036854775807) = 3037.0004999760497: ...049.7.
            (
                i64::MAX,
                [
                    3_037_000_499_976_049,
                    3_037_000_499_976_050,
                    3_037_000_499_976_049,
                    3_037_000_499_976_050,
                    3_037_000_499_976_050,
                    3_037_000_499_976_050,
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    D12::from_raw(raw).checked_sqrt(mode),
                    Some(D12::from_raw(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for (k, mode) in MODES.into_iter().enumerate() {
            assert_eq!(D12::from_raw(-1).checked_sqrt(mode), None);
            assert_eq!(D12::MIN.checked_sqrt(mode), None);
            // No digit: the integer square root. sqrt(2^63 - 1) =
            // 3037000499.98.
            assert_eq!(
                Dec64::<0>::from_raw(144).checked_sqrt(mode).map(Dec64::raw),
                Some(12)
            );
            assert_eq!(
                Dec64::<0>::MAX.checked_sqrt(mode).map(Dec64::raw),
                [0i64, 1, 0, 1, 1, 1].get(k).map(|up| 3_037_000_499 + up),
                "{mode:?}"
            );
            // Eighteen digits, the widest radicand: sqrt(9.22...) =
            // 3.037000499976049692 and 0.3 of a step.
            assert_eq!(Dec64::<18>::ONE.checked_sqrt(mode), Some(Dec64::ONE));
            assert_eq!(
                Dec64::<18>::MAX.checked_sqrt(mode).map(Dec64::raw),
                [0i64, 1, 0, 0, 0, 0]
                    .get(k)
                    .map(|up| 3_037_000_499_976_049_692 + up),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn recip_known_values() {
        // Columns as MODES. Twelve digits: 1/3 = 0.333..., 1/7 = 0.142857...
        for (raw, want) in [
            (E12, [E12; 6]),
            (2 * E12, [E12 / 2; 6]),
            (E12 / 2, [2 * E12; 6]),
            (-E12, [-E12; 6]),
            (
                3 * E12,
                [
                    333_333_333_333,
                    333_333_333_334,
                    333_333_333_333,
                    333_333_333_333,
                    333_333_333_333,
                    333_333_333_333,
                ],
            ),
            (
                -3 * E12,
                [
                    -333_333_333_334,
                    -333_333_333_333,
                    -333_333_333_333,
                    -333_333_333_333,
                    -333_333_333_333,
                    -333_333_333_333,
                ],
            ),
            (
                7 * E12,
                [
                    142_857_142_857,
                    142_857_142_858,
                    142_857_142_857,
                    142_857_142_857,
                    142_857_142_857,
                    142_857_142_857,
                ],
            ),
            // 10^24 / MAX = 108420.2 and 10^24 / MIN = -108420.2.
            (
                i64::MAX,
                [108_420, 108_421, 108_420, 108_420, 108_420, 108_420],
            ),
            (
                i64::MIN,
                [-108_421, -108_420, -108_420, -108_420, -108_420, -108_420],
            ),
            // 10^24 / 10^6 = 10^18, and / 8 * 10^6 is a tie: 125 * 10^15.
            (1_000_000, [E18; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    D12::from_raw(raw).checked_recip(mode),
                    Some(D12::from_raw(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for (k, mode) in MODES.into_iter().enumerate() {
            assert_eq!(D12::ZERO.checked_recip(mode), None);
            // 10^24 and 10^24 / 3 are out of range, of each sign.
            assert_eq!(D12::from_raw(1).checked_recip(mode), None);
            assert_eq!(D12::from_raw(3).checked_recip(mode), None);
            assert_eq!(D12::from_raw(-1).checked_recip(mode), None);
            // Ties, with one digit: 100 / 8 = 12.5 and 100 / 40 = 2.5 steps.
            let tie = |raw: i64| {
                Dec64::<1>::from_raw(raw)
                    .checked_recip(mode)
                    .map(Dec64::raw)
            };
            assert_eq!(tie(40), R_2_5.get(k).copied(), "{mode:?}");
            assert_eq!(tie(-40), R_M2_5.get(k).copied(), "{mode:?}");
            assert_eq!(tie(8), [12, 13, 12, 13, 12, 13].get(k).copied(), "{mode:?}");
            // No digit: 1 / 3 is 0 or 1 by rounding.
            let third = Dec64::<0>::from_raw(3).checked_recip(mode).map(Dec64::raw);
            assert_eq!(third, [0, 1, 0, 0, 0, 0].get(k).copied(), "{mode:?}");
            assert_eq!(Dec64::<0>::ONE.checked_recip(mode), Some(Dec64::ONE));
            // Eighteen digits, the widest numerator, 10^36: 1 / 1 = 1;
            // 1 / 0.11 = 9.0909... and 1 / 0.1 = 10 is out of range;
            // 10^36 / (2^63 - 1) = 108420217248550443.4.
            assert_eq!(Dec64::<18>::ONE.checked_recip(mode), Some(Dec64::ONE));
            assert_eq!(
                Dec64::<18>::from_raw(11 * (E18 / 100))
                    .checked_recip(mode)
                    .map(Dec64::raw),
                [0i64, 1, 0, 0, 0, 0]
                    .get(k)
                    .map(|up| 9_090_909_090_909_090_909 + up),
                "{mode:?}"
            );
            assert_eq!(Dec64::<18>::from_raw(E18 / 10).checked_recip(mode), None);
            assert_eq!(Dec64::<18>::from_raw(-E18 / 10).checked_recip(mode), None);
            assert_eq!(
                Dec64::<18>::MAX.checked_recip(mode).map(Dec64::raw),
                [0i64, 1, 0, 0, 0, 0]
                    .get(k)
                    .map(|up| 108_420_217_248_550_443 + up),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn hypot_known_values() {
        let d = |i: i64| D12::from_raw(i * E12);
        let raw = D12::from_raw;
        // The largest leg whose doubled square has a root below 2^63:
        // sqrt(2) * 6521908912666391106 = 9223372036854775807.4.
        let edge = raw(6_521_908_912_666_391_106);
        for (k, mode) in MODES.into_iter().enumerate() {
            for (a, b) in [(3, 4), (-3, 4), (3, -4), (-3, -4), (4, 3)] {
                assert_eq!(d(a).checked_hypot(d(b), mode), Some(d(5)), "{mode:?}");
            }
            assert_eq!(d(0).checked_hypot(d(0), mode), Some(d(0)));
            assert_eq!(d(-7).checked_hypot(d(0), mode), Some(d(7)));
            assert_eq!(D12::MAX.checked_hypot(d(0), mode), Some(D12::MAX));
            // The magnitude of MIN is 2^63: out of range, alone or not.
            assert_eq!(D12::MIN.checked_hypot(d(0), mode), None);
            assert_eq!(d(0).checked_hypot(D12::MIN, mode), None);
            assert_eq!(D12::MIN.checked_hypot(D12::MIN, mode), None);
            assert_eq!(D12::MAX.checked_hypot(D12::MAX, mode), None);
            // The scale cancels: raw legs of 1 and 1 (sqrt(2) = 1.41), 1
            // and 2 (sqrt(5) = 2.24), 1 and 3 (sqrt(10) = 3.16), 5 and 5
            // (sqrt(50) = 7.07), 2 and 3 (sqrt(13) = 3.61).
            for (a, b, want) in [
                (1, 1, [1, 2, 1, 1, 1, 1]),
                (1, 2, [2, 3, 2, 2, 2, 2]),
                (-1, 3, [3, 4, 3, 3, 3, 3]),
                (5, -5, [7, 8, 7, 7, 7, 7]),
                (2, 3, [3, 4, 3, 4, 4, 4]),
            ] {
                let want = want.get(k).copied().map(raw);
                assert_eq!(raw(a).checked_hypot(raw(b), mode), want, "{a} {b} {mode:?}");
                assert_eq!(raw(b).checked_hypot(raw(a), mode), want, "{b} {a} {mode:?}");
                assert_eq!(
                    Dec64::<18>::from_raw(a)
                        .checked_hypot(Dec64::from_raw(b), mode)
                        .map(Dec64::raw),
                    want.map(Dec64::raw)
                );
            }
            // The check is on the rounded result: a length just above MAX
            // fits when rounded down. sqrt(MAX^2 + 1) = MAX + 5e-20.
            let down = matches!(mode, Floor | Trunc);
            assert_eq!(
                D12::MAX.checked_hypot(raw(1), mode),
                (mode != Ceil).then_some(D12::MAX),
                "{mode:?}"
            );
            assert_eq!(
                edge.checked_hypot(edge, mode),
                down.then_some(D12::MAX),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn mul_to_formats() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 19.99 * 0.175 = 3.49825: 349.825 steps of two digits.
            let (price, rate) = (D2::from_raw(1999), Dec64::<3>::from_raw(175));
            let tax: Option<D2> = price.checked_mul_to(rate, mode);
            assert_eq!(
                tax.map(Dec64::raw),
                at([349, 350, 349, 350, 350, 350]),
                "{mode:?}"
            );
            // The same format in and out is checked_mul.
            for (a, b) in [
                (1999i64, 175i64),
                (-7, 50),
                (i64::MAX, 100),
                (i64::MIN, -100),
                (i64::MAX, i64::MAX),
            ] {
                let (a, b) = (D2::from_raw(a), D2::from_raw(b));
                assert_eq!(a.checked_mul_to::<2, 2>(b, mode), a.checked_mul(b, mode));
                assert_eq!(
                    a.saturating_mul_to::<2, 2>(b, mode),
                    a.saturating_mul(b, mode)
                );
            }
            // 0.15 (2 digits) * 0.5 (1 digit) = 0.075: 7.5 steps of two
            // digits, 0.075 of an integer, exact on three digits and on five.
            let mul = |a: i64, b: i64| {
                let (a, b) = (D2::from_raw(a), Dec64::<1>::from_raw(b));
                (
                    a.checked_mul_to::<1, 2>(b, mode).map(Dec64::raw),
                    a.checked_mul_to::<1, 0>(b, mode).map(Dec64::raw),
                    a.checked_mul_to::<1, 3>(b, mode).map(Dec64::raw),
                    a.checked_mul_to::<1, 5>(b, mode).map(Dec64::raw),
                )
            };
            assert_eq!(
                mul(15, 5),
                (
                    at([7, 8, 7, 8, 8, 8]),
                    at([0, 1, 0, 0, 0, 0]),
                    Some(75),
                    Some(7500)
                ),
                "{mode:?}"
            );
            assert_eq!(
                mul(-15, 5),
                (
                    at([-8, -7, -7, -8, -8, -7]),
                    at([-1, 0, 0, 0, 0, 0]),
                    Some(-75),
                    Some(-7500)
                ),
                "{mode:?}"
            );
            assert_eq!(mul(15, -5), mul(-15, 5));
            assert_eq!(mul(-15, -5), mul(15, 5));
            // A step of 10^18, the largest that one division takes:
            // 1.5 * 1 with nine digits each into integers, and 2.5.
            let nine = Dec64::<9>::from_raw;
            let step18 = |a: i64, b: i64| {
                nine(a)
                    .checked_mul_to::<9, 0>(nine(b), mode)
                    .map(Dec64::raw)
            };
            assert_eq!(step18(1_500_000_000, 1_000_000_000), at(R_1_5), "{mode:?}");
            assert_eq!(
                step18(-2_500_000_000, 1_000_000_000),
                at(R_M2_5),
                "{mode:?}"
            );
            // The widest scaling up, by 10^18: integers into eighteen digits.
            let int = Dec64::<0>::from_raw;
            assert_eq!(
                int(3).checked_mul_to::<0, 18>(int(-3), mode),
                Some(Dec64::from_raw(-9 * E18))
            );
        }
    }

    #[test]
    fn mul_to_two_divisions() {
        // A step beyond 10^18: two divisions, and the two remainders joined.
        let wide = Dec64::<18>::from_raw;
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // A step of 10^19, the smallest of them: products in units of
            // 10^-36 into seventeen digits.
            let mul17 = |a: i64, b: i64| {
                wide(a)
                    .checked_mul_to::<18, 17>(wide(b), mode)
                    .map(Dec64::raw)
            };
            // 5 * 10^18 is half a step; one unit above it, where only the
            // first remainder tells; one unit below.
            assert_eq!(mul17(5 * E18, 1), at([0, 1, 0, 1, 0, 1]), "{mode:?}");
            assert_eq!(mul17(5 * E18 + 1, 1), at([0, 1, 0, 1, 1, 1]), "{mode:?}");
            assert_eq!(mul17(5 * E18 - 1, 1), at([0, 1, 0, 0, 0, 0]), "{mode:?}");
            assert_eq!(mul17(-5 * E18, 1), at([-1, 0, 0, -1, 0, 0]), "{mode:?}");
            assert_eq!(
                mul17(5 * E18 + 1, -1),
                at([-1, 0, 0, -1, -1, -1]),
                "{mode:?}"
            );
            // 1.5, 2.5 and 2.25 steps; 3 steps exactly.
            assert_eq!(mul17(5 * E18, 3), at(R_1_5), "{mode:?}");
            assert_eq!(mul17(-5 * E18, 3), at(R_M1_5), "{mode:?}");
            assert_eq!(mul17(5 * E18, 5), at(R_2_5), "{mode:?}");
            assert_eq!(mul17(5 * E18, -5), at(R_M2_5), "{mode:?}");
            assert_eq!(mul17(E18 / 4, 90), at(R_2_25), "{mode:?}");
            assert_eq!(mul17(-E18 / 4, 90), at(R_M2_25), "{mode:?}");
            assert_eq!(mul17(6 * E18, 5), Some(3), "{mode:?}");
            assert_eq!(mul17(6 * E18, -5), Some(-3), "{mode:?}");
            assert_eq!(mul17(0, -5), Some(0), "{mode:?}");
            // 0.123456789012345678 * 0.987654321098765432 =
            // 0.12193263113702179522...: sixteen digits.
            let (a, b) = (123_456_789_012_345_678, 987_654_321_098_765_432);
            assert_eq!(
                wide(a)
                    .checked_mul_to::<18, 16>(wide(b), mode)
                    .map(Dec64::raw),
                at([0, 1, 0, 1, 1, 1]).map(|up| 1_219_326_311_370_217 + up),
                "{mode:?}"
            );
            assert_eq!(
                wide(-a)
                    .checked_mul_to::<18, 16>(wide(b), mode)
                    .map(Dec64::raw),
                at([-1, 0, 0, -1, -1, -1]).map(|up| -1_219_326_311_370_217 + up),
                "{mode:?}"
            );
            // A step of 10^36, the largest: eighteen digits each into
            // integers. 1.5 * 1 and 2.5 * 1 are ties, 1.5 * 1.5 = 2.25.
            let mul0 = |a: i64, b: i64| {
                wide(a)
                    .checked_mul_to::<18, 0>(wide(b), mode)
                    .map(Dec64::raw)
            };
            assert_eq!(mul0(3 * E18 / 2, E18), at(R_1_5), "{mode:?}");
            assert_eq!(mul0(-3 * E18 / 2, E18), at(R_M1_5), "{mode:?}");
            assert_eq!(mul0(5 * E18 / 2, E18), at(R_2_5), "{mode:?}");
            assert_eq!(mul0(5 * E18 / 2, -E18), at(R_M2_5), "{mode:?}");
            assert_eq!(mul0(3 * E18 / 2, 3 * E18 / 2), at(R_2_25), "{mode:?}");
            assert_eq!(mul0(3 * E18 / 2, -3 * E18 / 2), at(R_M2_25), "{mode:?}");
            // One unit of 10^-36 beside the tie of 1.5.
            assert_eq!(
                mul0(3 * E18 / 2 + 1, E18),
                at([1, 2, 1, 2, 2, 2]),
                "{mode:?}"
            );
            assert_eq!(
                mul0(3 * E18 / 2 - 1, E18),
                at([1, 2, 1, 1, 1, 1]),
                "{mode:?}"
            );
            // The widest products: 9.22 * 9.22 = 85.07 and 9.22 * -9.22.
            assert_eq!(
                mul0(i64::MAX, i64::MAX),
                at([85, 86, 85, 85, 85, 85]),
                "{mode:?}"
            );
            assert_eq!(
                mul0(i64::MAX, i64::MIN),
                at([-86, -85, -85, -85, -85, -85]),
                "{mode:?}"
            );
            assert_eq!(
                wide(i64::MIN).saturating_mul_to::<18, 0>(wide(i64::MIN), mode),
                Dec64::from_raw(at([85, 86, 85, 85, 85, 85]).unwrap_or(0))
            );
            // On 10^19: MAX^2 / 10^19 = 8507059173023461584.5 and a little.
            assert_eq!(
                mul17(i64::MAX, i64::MAX),
                at([0, 1, 0, 1, 1, 1]).map(|up| 8_507_059_173_023_461_584 + up),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn mul_to_range() {
        let int = Dec64::<0>::from_raw;
        for mode in MODES {
            // Eighteen digits: 9.22 * 9.22 = 85.07 does not fit.
            let (min, max) = (Dec64::<18>::MIN, Dec64::<18>::MAX);
            assert_eq!(min.checked_mul_to::<18, 18>(min, mode), None);
            assert_eq!(min.saturating_mul_to::<18, 18>(min, mode), Dec64::MAX);
            assert_eq!(min.checked_mul_to::<18, 18>(max, mode), None);
            assert_eq!(min.saturating_mul_to::<18, 18>(max, mode), Dec64::MIN);
            // On seventeen digits, through two divisions, as well: 8.5e18
            // fits and ten times as much does not.
            assert_eq!(max.checked_mul_to::<18, 18>(max, mode), None);
            // Scaling up a product that already left 64 bits, of each sign.
            assert_eq!(int(i64::MAX).checked_mul_to::<0, 1>(int(2), mode), None);
            assert_eq!(
                int(i64::MAX).saturating_mul_to::<0, 1>(int(2), mode),
                Dec64::MAX
            );
            assert_eq!(int(i64::MIN).checked_mul_to::<0, 1>(int(2), mode), None);
            assert_eq!(
                int(i64::MIN).saturating_mul_to::<0, 1>(int(2), mode),
                Dec64::MIN
            );
            assert_eq!(
                int(i64::MIN).saturating_mul_to::<0, 18>(int(-1), mode),
                Dec64::MAX
            );
            // ... and one that leaves by the scaling: 10^18 * 10, and far out.
            assert_eq!(int(E18).checked_mul_to::<0, 1>(int(1), mode), None);
            assert_eq!(int(E18).saturating_mul_to::<0, 1>(int(1), mode), Dec64::MAX);
            assert_eq!(
                int(-E18).saturating_mul_to::<0, 1>(int(1), mode),
                Dec64::MIN
            );
            assert_eq!(
                int(E18 / 10).checked_mul_to::<0, 1>(int(-9), mode),
                Some(Dec64::from_raw(-9 * E18))
            );
            assert_eq!(int(E12).checked_mul_to::<0, 18>(int(E12), mode), None);
            assert_eq!(
                int(E12).saturating_mul_to::<0, 18>(int(-E12), mode),
                Dec64::MIN
            );
        }
    }

    #[test]
    fn div_to_formats() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 123.4 / 8.75 = 14.102857...: three digits.
            let (distance, fuel) = (Dec64::<1>::from_raw(1234), D2::from_raw(875));
            let per: Option<Dec64<3>> = distance.checked_div_to(fuel, mode);
            assert_eq!(
                per.map(Dec64::raw),
                at([14_102, 14_103, 14_102, 14_103, 14_103, 14_103]),
                "{mode:?}"
            );
            // The same format in and out is checked_div.
            for (a, b) in [
                (100i64, 300i64),
                (-100, 300),
                (100, 1),
                (i64::MIN, -100),
                (i64::MIN, i64::MIN),
                (i64::MAX, -7),
                (5, 0),
            ] {
                let (a, b) = (D2::from_raw(a), D2::from_raw(b));
                assert_eq!(a.checked_div_to::<2, 2>(b, mode), a.checked_div(b, mode));
                assert_eq!(
                    a.saturating_div_to::<2, 2>(b, mode),
                    a.saturating_div(b, mode)
                );
            }
            // A zero divisor, on each path.
            assert_eq!(D2::ONE.checked_div_to::<0, 18>(Dec64::ZERO, mode), None);
            assert_eq!(D2::ONE.saturating_div_to::<0, 18>(Dec64::ZERO, mode), None);
            assert_eq!(D2::ONE.checked_div_to::<0, 0>(Dec64::ZERO, mode), None);
            assert_eq!(D2::ONE.saturating_div_to::<0, 0>(Dec64::ZERO, mode), None);

            // Scaling up. Integers: 1 / 2 and 3 / -2 are ties.
            let int = Dec64::<0>::from_raw;
            let div0 = |a: i64, b: i64| int(a).checked_div_to::<0, 0>(int(b), mode).map(Dec64::raw);
            assert_eq!(div0(1, 2), at([0, 1, 0, 1, 0, 1]), "{mode:?}");
            assert_eq!(div0(-1, 2), at([-1, 0, 0, -1, 0, 0]), "{mode:?}");
            assert_eq!(div0(3, -2), at(R_M1_5), "{mode:?}");
            assert_eq!(div0(-3, -2), at(R_1_5), "{mode:?}");
            // 1 / 7 into eighteen digits: 0.142857142857142857 and 0.14.
            assert_eq!(
                int(1).checked_div_to::<0, 18>(int(7), mode).map(Dec64::raw),
                at([0, 1, 0, 0, 0, 0]).map(|up| 142_857_142_857_142_857 + up)
            );
            assert_eq!(
                int(-1)
                    .checked_div_to::<0, 18>(int(7), mode)
                    .map(Dec64::raw),
                at([-1, 0, 0, 0, 0, 0]).map(|up| -142_857_142_857_142_857 + up)
            );
            // The widest scaling up, by 10^36: an integer by a value near
            // 9.22 with eighteen digits. 10^36 / (2^63 - 1) =
            // 108420217248550443.4, and 85 * 10^36 over it is
            // 9215718466126787690 and less than a half.
            let near9 = Dec64::<18>::MAX;
            assert_eq!(
                int(1).checked_div_to::<18, 18>(near9, mode).map(Dec64::raw),
                at([0, 1, 0, 0, 0, 0]).map(|up| 108_420_217_248_550_443 + up)
            );
            assert_eq!(
                int(-85)
                    .checked_div_to::<18, 18>(near9, mode)
                    .map(Dec64::raw),
                at([-1, 0, 0, 0, 0, 0]).map(|up| -9_215_718_466_126_787_690 + up)
            );

            // Scaling down: the divisor is b * 10^k, beyond 64 bits. With
            // k = 2, by 1: 250 / 100 = 2.5, 225 / 100 = 2.25, 150 / 100.
            let down = |a: i64, b: i64| {
                D2::from_raw(a)
                    .checked_div_to::<0, 0>(int(b), mode)
                    .map(Dec64::raw)
            };
            assert_eq!(down(250, 1), at(R_2_5), "{mode:?}");
            assert_eq!(down(-250, 1), at(R_M2_5), "{mode:?}");
            assert_eq!(down(250, -1), at(R_M2_5), "{mode:?}");
            assert_eq!(down(-250, -1), at(R_2_5), "{mode:?}");
            assert_eq!(down(225, 1), at(R_2_25), "{mode:?}");
            assert_eq!(down(-225, 1), at(R_M2_25), "{mode:?}");
            assert_eq!(down(150, 1), at(R_1_5), "{mode:?}");
            assert_eq!(down(150, -1), at(R_M1_5), "{mode:?}");
            // By 3: 750 / 300 = 2.5 is a tie that the two remainders give
            // together; 749 / 300 and 751 / 300 lie one unit beside it,
            // where only the first remainder tells; 600 / 300 is exact;
            // 500 / 700 = 0.71.
            assert_eq!(down(750, 3), at(R_2_5), "{mode:?}");
            assert_eq!(down(-750, 3), at(R_M2_5), "{mode:?}");
            assert_eq!(down(749, 3), at([2, 3, 2, 2, 2, 2]), "{mode:?}");
            assert_eq!(down(751, 3), at([2, 3, 2, 3, 3, 3]), "{mode:?}");
            assert_eq!(down(751, -3), at([-3, -2, -2, -3, -3, -3]), "{mode:?}");
            assert_eq!(down(600, 3), Some(2), "{mode:?}");
            assert_eq!(down(-600, 3), Some(-2), "{mode:?}");
            assert_eq!(down(500, 7), at([0, 1, 0, 1, 1, 1]), "{mode:?}");
            assert_eq!(down(0, -7), Some(0), "{mode:?}");
            // The widest scaling down, by 10^18: eighteen digits by an
            // integer into integers. 1 / 2 is a tie; 9.22 / 1; -9.22 /
            // -2^63 = 10^-18; 9.22 / -2^63 is just below zero.
            let wide =
                |a: Dec64<18>, b: i64| a.checked_div_to::<0, 0>(int(b), mode).map(Dec64::raw);
            assert_eq!(wide(Dec64::ONE, 2), at([0, 1, 0, 1, 0, 1]), "{mode:?}");
            assert_eq!(wide(Dec64::MAX, 1), at([9, 10, 9, 9, 9, 9]), "{mode:?}");
            assert_eq!(
                wide(Dec64::MIN, 1),
                at([-10, -9, -9, -9, -9, -9]),
                "{mode:?}"
            );
            assert_eq!(
                wide(Dec64::MIN, i64::MIN),
                at([0, 1, 0, 0, 0, 0]),
                "{mode:?}"
            );
            assert_eq!(
                wide(Dec64::MAX, i64::MIN),
                at([-1, 0, 0, 0, 0, 0]),
                "{mode:?}"
            );
            // The saturating form has the same value: nothing leaves the
            // range when scaling down.
            assert_eq!(
                Dec64::<18>::MIN
                    .saturating_div_to::<0, 0>(int(1), mode)
                    .map(Dec64::raw),
                wide(Dec64::MIN, 1)
            );
        }
    }

    #[test]
    fn div_to_range() {
        let int = Dec64::<0>::from_raw;
        let (near9, min9) = (Dec64::<18>::MAX, Dec64::<18>::MIN);
        for mode in MODES {
            // Scaling up by 10^36, over a value near 9.22. 86 * 10^36 /
            // (2^63 - 1) is above 2^63; 170 * 10^36 still fits 127 bits;
            // 171 * 10^36 is beyond the working, like every larger numerator.
            for a in [86, 170, 171, 172, 1000, E12, i64::MAX] {
                let q: Option<Dec64<18>> = int(a).checked_div_to(near9, mode);
                assert_eq!(q, None, "{a} {mode:?}");
                let q: Option<Dec64<18>> = int(a).saturating_div_to(near9, mode);
                assert_eq!(q, Some(Dec64::MAX), "{a} {mode:?}");
                let q: Option<Dec64<18>> = int(-a).saturating_div_to(near9, mode);
                assert_eq!(q, Some(Dec64::MIN), "-{a} {mode:?}");
                let q: Option<Dec64<18>> = int(a).saturating_div_to(min9, mode);
                assert_eq!(q, Some(Dec64::MIN), "{a} / MIN {mode:?}");
                let q: Option<Dec64<18>> = int(-a).saturating_div_to(min9, mode);
                assert_eq!(q, Some(Dec64::MAX), "-{a} / MIN {mode:?}");
                let q: Option<Dec64<18>> = int(-a).checked_div_to(min9, mode);
                assert_eq!(q, None, "-{a} / MIN {mode:?}");
            }
            let q: Option<Dec64<18>> = int(i64::MIN).saturating_div_to(min9, mode);
            assert_eq!(q, Some(Dec64::MAX), "{mode:?}");
            let q: Option<Dec64<18>> = int(i64::MIN).saturating_div_to(near9, mode);
            assert_eq!(q, Some(Dec64::MIN), "{mode:?}");
            // Scaling up by 10^19, where every numerator fits 127 bits, and
            // by 10^20, where the largest do not: 2^63 * 10^e / 2^63.
            let end = Dec64::<1>::MIN;
            assert_eq!(int(i64::MIN).checked_div_to::<1, 18>(end, mode), None);
            assert_eq!(
                int(i64::MIN).saturating_div_to::<1, 18>(end, mode),
                Some(Dec64::MAX)
            );
            // 2^62 * 10^19 / -2^63 = -5 * 10^18.
            assert_eq!(
                int(1 << 62).checked_div_to::<1, 18>(end, mode),
                Some(Dec64::from_raw(-5 * E18))
            );
            let end = Dec64::<2>::MIN;
            assert_eq!(int(i64::MIN).checked_div_to::<2, 18>(end, mode), None);
            assert_eq!(
                int(i64::MIN).saturating_div_to::<2, 18>(end, mode),
                Some(Dec64::MAX)
            );
            assert_eq!(
                int(i64::MAX).saturating_div_to::<2, 18>(end, mode),
                Some(Dec64::MIN)
            );
            assert_eq!(int(1 << 62).checked_div_to::<2, 18>(end, mode), None);
            // 2^56 * 10^20 / -2^63 = -10^20 / 128.
            assert_eq!(
                int(1 << 56).checked_div_to::<2, 18>(end, mode),
                Some(Dec64::from_raw(-781_250_000_000_000_000))
            );
            // MIN / -1 in any format, and MIN / 1.
            let q: Option<D2> = D2::MIN.checked_div_to(Dec64::<5>::from_raw(-100_000), mode);
            assert_eq!(q, None);
            let q: Option<D2> = D2::MIN.saturating_div_to(Dec64::<5>::from_raw(-100_000), mode);
            assert_eq!(q, Some(D2::MAX));
            let q: Option<D2> = D2::MIN.checked_div_to(Dec64::<5>::ONE, mode);
            assert_eq!(q, Some(D2::MIN));
        }
    }

    /// Known values of a faithful function: for each raw argument, the
    /// floor of the true result in steps and whether the nearest value is
    /// the next one, from an independent high-precision computation. Every
    /// true result here is far from a rounding boundary, so each mode has
    /// one right answer, or `None` when that answer is not an `i64`.
    fn known(what: &str, rows: &[(i64, i128, bool)], call: impl Fn(i64, Rounding) -> Option<i64>) {
        use Rounding::*;
        for &(raw, floor, up) in rows {
            let trunc = if floor >= 0 { floor } else { floor + 1 };
            let near = floor + up as i128;
            for (mode, want) in [
                (Floor, floor),
                (Ceil, floor + 1),
                (Trunc, trunc),
                (NearestTiesAway, near),
                (NearestTiesEven, near),
                (NearestTiesUp, near),
            ] {
                assert_eq!(
                    call(raw, mode),
                    i64::try_from(want).ok(),
                    "{what} {raw} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn exp_known_values() {
        // exp, Dec64<9>
        let rows: &[(i64, i128, bool)] = &[
            (1_000_000_000, 2_718_281_828, false),
            (-1_000_000_000, 367_879_441, false),
            (500_000_000, 1_648_721_270, true),
            (20_250_000_000, 622_964_442_198_445_483, true),
            (-20_700_000_000, 1, false),
            (22_800_000_000, 7_978_370_264_144_276_936, false),
            (23_000_000_000, 9_744_803_446_248_902_600, false),
        ];
        known("exp Dec64<9>", rows, |r, m| {
            Dec64::<9>::from_raw(r).checked_exp(m).map(Dec64::raw)
        });
        // exp, Dec64<18>
        let rows: &[(i64, i128, bool)] = &[
            (500_000_000_000_000_000, 1_648_721_270_700_128_146, true),
            (-1_750_000_000_000_000_000, 173_773_943_450_445_126, true),
            (2_200_000_000_000_000_000, 9_025_013_499_434_120_926, false),
            (2_300_000_000_000_000_000, 9_974_182_454_814_720_739, true),
        ];
        known("exp Dec64<18>", rows, |r, m| {
            Dec64::<18>::from_raw(r).checked_exp(m).map(Dec64::raw)
        });
        // exp, Dec64<0>
        let rows: &[(i64, i128, bool)] = &[
            (1, 2, true),
            (5, 148, false),
            (43, 4_727_839_468_229_346_561, false),
            (44, 12_851_600_114_359_308_275, true),
        ];
        known("exp Dec64<0>", rows, |r, m| {
            Dec64::<0>::from_raw(r).checked_exp(m).map(Dec64::raw)
        });
        // exp2, Dec64<12>
        let rows: &[(i64, i128, bool)] = &[
            (500_000_000_000, 1_414_213_562_373, false),
            (-500_000_000_000, 707_106_781_186, true),
            (22_900_000_000_000, 7_826_848_017_069_594_984, false),
            (-39_500_000_000_000, 1, false),
            (-41_500_000_000_000, 0, false),
        ];
        known("exp2 Dec64<12>", rows, |r, m| {
            Dec64::<12>::from_raw(r).checked_exp2(m).map(Dec64::raw)
        });
        // exp10, Dec64<6>
        let rows: &[(i64, i128, bool)] = &[
            (500_000, 3_162_277, true),
            (-2_500_000, 3_162, false),
            (12_250_000, 1_778_279_410_038_922_801, false),
            (12_970_000, 9_332_543_007_969_910_435, false),
        ];
        known("exp10 Dec64<6>", rows, |r, m| {
            Dec64::<6>::from_raw(r).checked_exp10(m).map(Dec64::raw)
        });
    }

    #[test]
    fn log_known_values() {
        // ln, Dec64<9>
        let rows: &[(i64, i128, bool)] = &[
            (2_000_000_000, 693_147_180, true),
            (500_000_000, -693_147_181, false),
            (10_000_000_000, 2_302_585_092, true),
            (1_000_000_700_000_000, 13_815_511_257, true),
            (1_000, -13_815_510_558, false),
            (3, -19_624_653_549, true),
            (9_223_372_036_854_775_807, 22_945_006_538, false),
        ];
        known("ln Dec64<9>", rows, |r, m| {
            Dec64::<9>::from_raw(r).checked_ln(m).map(Dec64::raw)
        });
        // ln, Dec64<18>
        let rows: &[(i64, i128, bool)] = &[
            (1_500_000_000_000_000_000, 405_465_108_108_164_381, true),
            (300_000_000_000_000_000, -1_203_972_804_325_935_993, false),
            (100_000_000_000_000, -9_210_340_371_976_182_737, true),
            (90_000_000_000_000, -9_315_700_887_634_009_038, true),
            (3, -40_347_919_385_224_712_621, false),
        ];
        known("ln Dec64<18>", rows, |r, m| {
            Dec64::<18>::from_raw(r).checked_ln(m).map(Dec64::raw)
        });
        // log2, Dec64<12>
        let rows: &[(i64, i128, bool)] = &[
            (3_000_000_000_000, 1_584_962_500_721, false),
            (300_000_000_000, -1_736_965_594_167, true),
            (10_000_000_000_000, 3_321_928_094_887, false),
            (1_000_000_000_001, 1, false),
        ];
        known("log2 Dec64<12>", rows, |r, m| {
            Dec64::<12>::from_raw(r).checked_log2(m).map(Dec64::raw)
        });
        // log10, Dec64<6>
        let rows: &[(i64, i128, bool)] = &[
            (2_000_000, 301_029, true),
            (500_000, -301_030, false),
            (8_000_000_000_000, 6_903_089, true),
            (7, -5_154_902, false),
        ];
        known("log10 Dec64<6>", rows, |r, m| {
            Dec64::<6>::from_raw(r).checked_log10(m).map(Dec64::raw)
        });
    }

    #[test]
    fn exp_exact_points_and_ends() {
        use Rounding::*;
        let d = |i: i64| Dec64::<9>::from_raw(i * 1_000_000_000);
        for m in [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ] {
            assert_eq!(Dec64::<9>::ZERO.checked_exp(m), Some(Dec64::ONE));
            assert_eq!(Dec64::<18>::ZERO.checked_exp(m), Some(Dec64::ONE));
            assert_eq!(d(33).checked_exp2(m), Some(d(8589934592)));
            assert_eq!(d(34).checked_exp2(m), None);
            assert_eq!(d(-9).checked_exp2(m), Some(Dec64::<9>::from_raw(1953125)));
            assert_eq!(d(9).checked_exp10(m), Some(d(1000000000)));
            assert_eq!(d(10).checked_exp10(m), None);
            assert_eq!(d(-9).checked_exp10(m), Some(Dec64::<9>::from_raw(1)));
            assert_eq!(
                Dec64::<0>::from_raw(18).checked_exp10(m).map(Dec64::raw),
                Some(10i64.pow(18))
            );
            assert_eq!(Dec64::<0>::from_raw(19).checked_exp10(m), None);
            assert_eq!(
                Dec64::<18>::from_raw(-9 * 10i64.pow(18))
                    .checked_exp10(m)
                    .map(Dec64::raw),
                Some(10i64.pow(9))
            );
            // Far below one step: zero, or one step upward.
            let tiny = Some(Dec64::from_raw((m == Ceil) as i64));
            assert_eq!(Dec64::<9>::MIN.checked_exp(m), tiny);
            assert_eq!(Dec64::<9>::MIN.checked_exp2(m), tiny);
            assert_eq!(Dec64::<9>::MIN.checked_exp10(m), tiny);
            assert_eq!(d(-200).checked_exp2(m), tiny);
            assert_eq!(d(-10).checked_exp10(m), tiny);
            assert_eq!(Dec64::<9>::MAX.checked_exp(m), None);
            assert_eq!(Dec64::<9>::MAX.checked_exp2(m), None);
            assert_eq!(Dec64::<9>::MAX.checked_exp10(m), None);
        }
        // 2^-10 = 0.0009765625: an integer argument is rounded once, so a
        // tie is a tie.
        assert_eq!(
            d(-10).checked_exp2(NearestTiesEven),
            Some(Dec64::<9>::from_raw(976562))
        );
        assert_eq!(
            d(-10).checked_exp2(NearestTiesAway),
            Some(Dec64::<9>::from_raw(976563))
        );
        assert_eq!(
            d(-10).checked_exp2(Floor),
            Some(Dec64::<9>::from_raw(976562))
        );
        assert_eq!(
            d(-10).checked_exp2(Ceil),
            Some(Dec64::<9>::from_raw(976563))
        );
        // Beside zero in the finest format, e^x exceeds 1 + x by less than
        // the allowance: Floor steps outward, within the bound.
        let one = 10i64.pow(18);
        let x = Dec64::<18>::from_raw(1);
        assert_eq!(x.checked_exp(Floor).map(Dec64::raw), Some(one));
        assert_eq!(x.checked_exp(Ceil).map(Dec64::raw), Some(one + 2));
        assert_eq!(
            x.checked_exp(NearestTiesEven).map(Dec64::raw),
            Some(one + 1)
        );
    }

    #[test]
    fn log_exact_points_and_ends() {
        use Rounding::*;
        let d = |i: i64| Dec64::<9>::from_raw(i * 1_000_000_000);
        for m in [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ] {
            assert_eq!(Dec64::<9>::ONE.checked_ln(m), Some(Dec64::ZERO));
            assert_eq!(d(1073741824).checked_log2(m), Some(d(30)));
            assert_eq!(Dec64::<9>::from_raw(1953125).checked_log2(m), Some(d(-9)));
            assert_eq!(d(1000000000).checked_log10(m), Some(d(9)));
            assert_eq!(Dec64::<9>::from_raw(1).checked_log10(m), Some(d(-9)));
            assert_eq!(Dec64::<18>::from_raw(1).checked_log10(m), None); // -18
            for x in [Dec64::<9>::ZERO, d(-1), Dec64::MIN] {
                assert_eq!(x.checked_ln(m), None);
                assert_eq!(x.checked_log2(m), None);
                assert_eq!(x.checked_log10(m), None);
            }
        }
        // ln of the smallest value of Dec64<18> is about -41.4: outside the
        // range of the format, which ends near -9.22.
        assert_eq!(Dec64::<18>::from_raw(1).checked_ln(Floor), None);
        assert_eq!(Dec64::<18>::from_raw(1).checked_ln(Ceil), None);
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

    /// [`known`] for a function of two arguments.
    fn known2(
        what: &str,
        rows: &[((i64, i64), i128, bool)],
        call: impl Fn(i64, i64, Rounding) -> Option<i64>,
    ) {
        for &((raw, exp), floor, up) in rows {
            known(
                &std::format!("{what} {raw}^{exp}"),
                &[(raw, floor, up)],
                |r, m| call(r, exp, m),
            );
        }
    }

    // Values from an independent computation with 150 digits: no result is
    // within 2^-28 of a value of the format or of a tie, unless it is far
    // below one step.
    #[test]
    fn powi_known_values() {
        // Dec64<9>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((1_050_000_000, 100), 131_501_257_846, false),
            ((-1_050_000_000, 101), -138_076_320_739, false),
            ((1_050_000_000, -100), 7_604_489, true),
            ((1_050_000_000, 460), 5_585_699_556_519_629_430, true),
            ((1_050_000_000, 480), 14_820_523_814_939_738_033, true),
            ((1_000_000_001, 2_147_483_647), 8_563_283_010, true),
            ((999_999_999, 2_147_483_647), 116_777_642, false),
            ((999_999_999, -2_147_483_648), 8_563_283_037, true),
            ((3_700_000_000, 17), 4_564_879_408_260_351_554, false),
            ((3_700_000_000, 18), 16_890_053_810_563_300_749, true),
            ((300_000_000, 30), 0, false),
            ((9_223_372_036_854_775_807, -1), 0, false),
            ((9_223_372_036_854_775_807, -2), 0, false),
            ((7, -2), 20_408_163_265_306_122_448_979_591, true),
        ];
        known2("powi Dec64<9>", rows, |r, n, m| {
            Dec64::<9>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Dec64::raw)
        });
        // Dec64<18>
        let rows: &[((i64, i64), i128, bool)] = &[
            (
                (1_130_000_000_000_000_000, 12),
                4_334_523_100_191_686_738,
                false,
            ),
            (
                (1_100_000_000_000_000_000, 22),
                8_140_274_938_683_976_111,
                false,
            ),
            (
                (1_100_000_000_000_000_000, 23),
                8_954_302_432_552_373_722,
                false,
            ),
            (
                (-1_100_000_000_000_000_000, 21),
                -7_400_249_944_258_160_102,
                true,
            ),
            ((700_000_000_000_000_000, 100), 323, false),
            ((700_000_000_000_000_000, 130), 0, false),
            (
                (1_000_000_000_000_000_001, 1_000_003),
                1_000_000_000_001_000_003,
                false,
            ),
            (
                (999_999_999_999_999_999, -1_000_003),
                1_000_000_000_001_000_003,
                false,
            ),
            (
                (1_000_000_000_000_012_345, 2_147_483_647),
                1_000_026_511_037_033_546,
                false,
            ),
            ((3, 2), 0, false),
            (
                (3, -1),
                333_333_333_333_333_333_333_333_333_333_333_333,
                false,
            ),
        ];
        known2("powi Dec64<18>", rows, |r, n, m| {
            Dec64::<18>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Dec64::raw)
        });
        // Dec64<1>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((15, 100), 4_065_611_775_352_152_373, true),
            ((15, 110), 234_443_661_838_641_841_338, true),
            ((-15, 101), -6_098_417_663_028_228_561, false),
            ((7, -1), 14, false),
            ((3, 30), 0, false),
        ];
        known2("powi Dec64<1>", rows, |r, n, m| {
            Dec64::<1>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Dec64::raw)
        });
    }

    #[test]
    fn pow_known_values() {
        // Dec64<9>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((2_000_000_000, 500_000_000), 1_414_213_562, false),
            ((3_000_000_000, 500_000_000), 1_732_050_807, true),
            ((10_000_000_000, 250_000_000), 1_778_279_410, false),
            ((500_000_000, 500_000_000), 707_106_781, false),
            ((2_000_000_000, -500_000_000), 707_106_781, false),
            ((1_500_000_000, 20_300_000_000), 3_755_368_497_722, true),
            (
                (1_500_000_000, 55_500_000_000),
                5_930_139_060_409_652_501,
                true,
            ),
            (
                (1_500_000_000, 56_500_000_000),
                8_895_208_590_614_478_752,
                false,
            ),
            ((1_500_000_000, -51_300_000_000), 0, true),
            (
                (7_000_000_000, 11_010_000_000),
                2_016_180_548_834_337_144,
                true,
            ),
            ((1_000_000, 3_300_000_000), 0, false),
            ((1_000_000, 3_700_000_000), 0, false),
            (
                (1_000_000_001, 1_000_000_000_500_000_000),
                2_718_281_828,
                false,
            ),
            (
                (999_999_999, -1_000_000_000_500_000_000),
                2_718_281_831,
                false,
            ),
            (
                (9_223_372_036_854_775_807, 990_000_000),
                7_332_310_194_321_929_713,
                true,
            ),
            (
                (9_223_372_036_854_775_807, 1_000_000_001),
                9_223_372_248_485_109_926,
                false,
            ),
            ((3, 500_000_000), 54_772, false),
            ((3, -31_000_000), 1_837_423_392, false),
        ];
        known2("pow Dec64<9>", rows, |r, e, m| {
            Dec64::<9>::from_raw(r)
                .checked_pow(Dec64::from_raw(e), m)
                .map(Dec64::raw)
        });
        // Dec64<18>
        let rows: &[((i64, i64), i128, bool)] = &[
            (
                (1_500_000_000_000_000_000, 500_000_000_000_000_000),
                1_224_744_871_391_589_049,
                false,
            ),
            (
                (1_500_000_000_000_000_000, 1_700_000_000_000_000_000),
                1_992_301_859_915_001_260,
                true,
            ),
            (
                (9_000_000_000_000_000_000, 990_000_000_000_000_000),
                8_804_406_471_562_540_522,
                true,
            ),
            (
                (9_000_000_000_000_000_000, 1_010_000_000_000_000_000),
                9_199_938_719_506_293_187,
                false,
            ),
            (
                (300_000_000_000_000_000, 1_900_000_000_000_000_000),
                101_515_038_570_494_943,
                false,
            ),
            (
                (300_000_000_000_000_000, -500_000_000_000_000_000),
                1_825_741_858_350_553_711,
                true,
            ),
            (
                (1_000_000_000_000_000_001, 1_700_000_000_000_000_000),
                1_000_000_000_000_000_001,
                true,
            ),
            (
                (999_999_999_999_999_999, -1_300_000_000_000_000_000),
                1_000_000_000_000_000_001,
                false,
            ),
            ((3, 250_000_000_000_000_000), 41_617_914_502_878, false),
            ((3, 1_000_000_000_000_000), 960_455_220_025_350_906, true),
        ];
        known2("pow Dec64<18>", rows, |r, e, m| {
            Dec64::<18>::from_raw(r)
                .checked_pow(Dec64::from_raw(e), m)
                .map(Dec64::raw)
        });
        // Dec64<1>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((15, 1_001), 4_233_845_749_788_754_341, true),
            ((15, 1_071), 72_339_223_865_531_294_882, true),
            ((20, 5), 14, false),
            ((20, -5), 7, false),
            ((3, 7), 4, false),
            ((1_099_511_627_776, 3), 20_528, true),
        ];
        known2("pow Dec64<1>", rows, |r, e, m| {
            Dec64::<1>::from_raw(r)
                .checked_pow(Dec64::from_raw(e), m)
                .map(Dec64::raw)
        });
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

    #[test]
    fn saturating_forms_clamp_on_the_side_of_the_true_result() {
        type X = Dec64<4>;
        let three = X::from_raw(3 * X::ONE.raw());
        // In range, the saturating form is the checked one.
        assert_eq!(X::saturating_from_int(3), three);
        assert_eq!(X::ONE.saturating_mul_int(3), three);
        assert_eq!(X::saturating_sum(&[X::ONE, X::ONE, X::ONE]), three);
        assert_eq!(
            X::saturating_sum(&[X::MAX, X::ONE, X::MIN]).raw(),
            X::ONE.raw() - 1
        );
        assert_eq!(X::saturating_sum(&[]), X::ZERO);
        assert_eq!(X::ONE.saturating_rescale::<6>(Floor), Dec64::<6>::ONE);
        // Out of range, the bound has the sign of the true result.
        assert_eq!(X::saturating_from_int(i64::MAX), X::MAX);
        assert_eq!(X::saturating_from_int(i64::MIN), X::MIN);
        assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
        assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MAX, X::ONE]), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MIN, X::from_raw(-1)]), X::MIN);
        assert_eq!(X::MAX.saturating_rescale::<6>(Floor), Dec64::<6>::MAX);
        assert_eq!(X::MIN.saturating_rescale::<6>(Floor), Dec64::<6>::MIN);
        assert_eq!(X::MAX.saturating_to_dec32(), Dec32::<4>::MAX);
        assert_eq!(X::MIN.saturating_to_dec32(), Dec32::<4>::MIN);
        assert_eq!(
            X::from_raw(-7).saturating_to_dec32(),
            Dec32::<4>::from_raw(-7)
        );
        for m in MODES {
            // A length and an exponential leave the range upwards only.
            assert_eq!(X::MAX.saturating_hypot(X::MAX, m), X::MAX);
            assert_eq!(X::MIN.saturating_hypot(X::MIN, m), X::MAX);
            assert_eq!(
                three
                    .saturating_hypot(X::from_raw(-4 * X::ONE.raw()), m)
                    .raw(),
                5 * X::ONE.raw()
            );
            assert_eq!(X::MAX.saturating_exp(m), X::MAX);
            assert_eq!(X::MAX.saturating_exp2(m), X::MAX);
            assert_eq!(X::MAX.saturating_exp10(m), X::MAX);
            assert_eq!(X::ZERO.saturating_exp(m), X::ONE);
            assert_eq!(X::ZERO.saturating_exp2(m), X::ONE);
            assert_eq!(X::ZERO.saturating_exp10(m), X::ONE);
        }
    }

    #[test]
    fn saturating_forms_keep_none_for_an_operation_without_a_value() {
        type X = Dec64<4>;
        type Y = Dec64<18>;
        let m = Floor;
        let q = |i: i64| X::from_raw(i * X::ONE.raw());
        let half = X::from_raw(X::ONE.raw() / 2);
        // The reciprocal: zero has none, a value near zero is clamped on its side.
        assert_eq!(X::ZERO.saturating_recip(m), None);
        assert_eq!(q(4).saturating_recip(m), q(4).checked_recip(m));
        assert_eq!(Y::from_raw(1).saturating_recip(m), Some(Y::MAX));
        assert_eq!(Y::from_raw(-1).saturating_recip(m), Some(Y::MIN));
        // The quotients: a zero divisor has none, MIN by -1 is clamped upwards.
        assert_eq!(q(6).saturating_div_int(0, m), None);
        assert_eq!(q(6).saturating_div_int(3, m), Some(q(2)));
        assert_eq!(X::MIN.saturating_div_int(-1, m), Some(X::MAX));
        assert_eq!(q(7).saturating_div_euclid(X::ZERO), None);
        assert_eq!(q(7).saturating_div_euclid(q(2)), Some(3));
        assert_eq!(q(-7).saturating_div_euclid(q(2)), Some(-4));
        assert_eq!(
            X::MIN.saturating_div_euclid(X::from_raw(-1)),
            Some(i64::MAX)
        );
        // The logarithms: none at zero and below, clamped downwards near zero.
        for x in [Y::ZERO, Y::from_raw(-1), Y::MIN] {
            assert_eq!(x.saturating_ln(m), None);
            assert_eq!(x.saturating_log2(m), None);
            assert_eq!(x.saturating_log10(m), None);
        }
        assert_eq!(Y::from_raw(1).saturating_ln(m), Some(Y::MIN));
        assert_eq!(Y::from_raw(1).saturating_log2(m), Some(Y::MIN));
        assert_eq!(Y::from_raw(1).saturating_log10(m), Some(Y::MIN));
        assert_eq!(Y::ONE.saturating_ln(m), Some(Y::ZERO));
        assert_eq!(Y::ONE.saturating_log2(m), Some(Y::ZERO));
        assert_eq!(Y::ONE.saturating_log10(m), Some(Y::ZERO));
        // The powers: the bound has the sign of the result.
        assert_eq!(X::ZERO.saturating_powi(-1, m), None);
        assert_eq!(X::ZERO.saturating_powi(0, m), Some(X::ONE));
        assert_eq!(q(2).saturating_powi(3, m), Some(q(8)));
        assert_eq!(X::MAX.saturating_powi(3, m), Some(X::MAX));
        assert_eq!(X::MIN.saturating_powi(2, m), Some(X::MAX));
        assert_eq!(X::MIN.saturating_powi(3, m), Some(X::MIN));
        assert_eq!(Y::from_raw(-1).saturating_powi(-3, m), Some(Y::MIN));
        assert_eq!(Y::from_raw(-1).saturating_powi(-2, m), Some(Y::MAX));
        assert_eq!(X::ZERO.saturating_pow(q(-1), m), None);
        assert_eq!(X::ZERO.saturating_pow(X::from_raw(-1), m), None);
        assert_eq!(q(-2).saturating_pow(half, m), None);
        assert_eq!(X::ZERO.saturating_pow(X::ZERO, m), Some(X::ONE));
        assert_eq!(X::ZERO.saturating_pow(half, m), Some(X::ZERO));
        assert_eq!(q(2).saturating_pow(q(3), m), Some(q(8)));
        assert_eq!(X::MAX.saturating_pow(q(2), m), Some(X::MAX));
        assert_eq!(X::MIN.saturating_pow(q(2), m), Some(X::MAX));
        assert_eq!(X::MIN.saturating_pow(q(3), m), Some(X::MIN));
        // The dot product: none for two lengths, clamped on the side of the total.
        assert_eq!(X::saturating_dot(&[q(2)], &[q(2), q(2)], m), None);
        assert_eq!(
            X::saturating_dot(&[q(2), q(2)], &[q(2), X::ONE], m),
            Some(q(6))
        );
        assert_eq!(X::saturating_dot(&[X::MAX], &[X::MAX], m), Some(X::MAX));
        assert_eq!(X::saturating_dot(&[X::MAX], &[X::MIN], m), Some(X::MIN));
        assert_eq!(
            X::saturating_dot(&[X::MIN; 5], &[X::MIN; 5], m),
            Some(X::MAX)
        );
        assert_eq!(
            X::saturating_dot(&[X::MIN; 5], &[X::MAX; 5], m),
            Some(X::MIN)
        );
    }

    #[test]
    fn saturating_interp_holds_the_table_at_its_ends() {
        type X = Dec64<3>;
        type Y = Dec64<5>;
        let m = Floor;
        let xs = [X::from_raw(-100), X::from_raw(0), X::from_raw(40)];
        let ys = [Y::from_raw(7), Y::from_raw(10), Y::from_raw(30)];
        // Inside the table: the checked lookup.
        for raw in [-100, -50, 0, 20, 40] {
            let x = X::from_raw(raw);
            assert_eq!(
                x.saturating_interp(&xs, &ys, m),
                x.checked_interp(&xs, &ys, m)
            );
        }
        assert_eq!(
            X::from_raw(20).saturating_interp(&xs, &ys, m),
            Some(Y::from_raw(20))
        );
        // Outside it: the first and the last value.
        assert_eq!(
            X::from_raw(-101).saturating_interp(&xs, &ys, m),
            Some(ys[0])
        );
        assert_eq!(X::MIN.saturating_interp(&xs, &ys, m), Some(ys[0]));
        assert_eq!(X::from_raw(41).saturating_interp(&xs, &ys, m), Some(ys[2]));
        assert_eq!(X::MAX.saturating_interp(&xs, &ys, m), Some(ys[2]));
        // A table of one point holds its value everywhere.
        assert_eq!(X::MIN.saturating_interp(&xs[..1], &ys[..1], m), Some(ys[0]));
        assert_eq!(X::MAX.saturating_interp(&xs[..1], &ys[..1], m), Some(ys[0]));
        // No table, or two lengths: no value.
        assert_eq!(X::ZERO.saturating_interp(&[], &ys[..0], m), None);
        assert_eq!(X::ZERO.saturating_interp(&xs, &ys[..2], m), None);
        assert_eq!(X::MAX.saturating_interp(&xs[..2], &ys, m), None);
    }
}
