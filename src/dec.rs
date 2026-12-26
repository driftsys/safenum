use crate::convert::div_round_wide_by;
use crate::int128::fit_i64;
use crate::{
    Fx32, Rounding,
    angle::{degrees, radians},
    atan::{dec_atan2, dec_atan2_turns},
    convert::{
        Divisor, at, clamp_i32, div_round, div_round_by, div_round_pos, fits_i32, interp_round,
        midpoint_i32, sat_i32, sqrt_round, to_i32,
    },
    exp::{dec_exp, dec_exp2, dec_exp10},
    log::{dec_ln, dec_log2, dec_log10},
    pow::{dec_pow, dec_powi},
    trig::{dec_sin_cos, dec_sin_cos_pair, dec_sin_cos_turns, dec_sin_cos_turns_pair},
};

/// Exact decimal on 32 bits: `value = raw * 10^-D`, stored in an `i32`.
///
/// `D` is the number of decimal digits and must be at most 9; a larger `D`
/// is a build error as soon as a value is constructed. Example:
/// `Dec32::<2>::from_raw(1234)` is 12.34.
///
/// Addition, subtraction and comparison are exact. The product of two
/// decimals is exact in the integers and rounded once into the result
/// format ([`Self::checked_mul_to`]), and so is their quotient
/// ([`Self::checked_div_to`]).
///
/// Convention: `raw` is a two's-complement `i32` that carries the sign, and
/// `D` counts only the digits after the decimal point, so the range is
/// `i32::MIN * 10^-D ..= i32::MAX * 10^-D` (about +-21 474 836.47 for
/// `D = 2`).
///
/// The range check on `D` is evaluated when the code is generated: `cargo
/// build` and `cargo test` report it, `cargo check` alone does not.
///
/// ```compile_fail
/// // D = 10 is out of range: 10^10 does not fit the conversions' i64 budget.
/// let _ = safenum::Dec32::<10>::from_raw(1);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dec32<const D: u32>(pub(crate) i32);

impl<const D: u32> Dec32<D> {
    pub(crate) const SCALE_OK: () = assert!(D <= 9, "Dec32<D>: D must be at most 9");
    /// `10^D`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        10i64.pow(D)
    };
    /// The value 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// The value 1 (`10^D` always fits in an `i32` for `D <= 9`).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "SCALE is 10^D <= 10^9 < 2^31, for D <= 9"
    )]
    pub const ONE: Self = Self::from_raw(Self::SCALE as i32);

    /// The multiplier that divides by [`SCALE`](Self::SCALE).
    const BY_SCALE: Divisor = Divisor::new(Self::SCALE.cast_unsigned());
    /// The smallest value, `i32::MIN * 10^-D`.
    pub const MIN: Self = Self::from_raw(i32::MIN);
    /// The largest value, `i32::MAX * 10^-D`.
    pub const MAX: Self = Self::from_raw(i32::MAX);

    /// The value of raw integer `wide`, or `None` if it does not fit 32 bits.
    #[inline]
    pub(crate) const fn from_wide(wide: i64) -> Option<Self> {
        let () = Self::SCALE_OK;
        match to_i32(wide) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// Build from the raw scaled integer: `from_raw(1234)` is 12.34 for
    /// `D = 2`.
    #[inline]
    pub const fn from_raw(raw: i32) -> Self {
        let () = Self::SCALE_OK;
        Self(raw)
    }

    /// The raw scaled integer.
    #[inline]
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// The decimal equal to the integer `int`, or `None` if `int * 10^D`
    /// does not fit.
    ///
    /// ```compile_fail
    /// let _ = safenum::Dec32::<10>::checked_from_int(0);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|int| <= 2^31 and SCALE <= 10^9: the product stays below 2^61"
    )]
    pub const fn checked_from_int(int: i32) -> Option<Self> {
        // |int| <= 2^31 and SCALE <= 10^9: the product stays below 2^61.
        let wide = (int as i64) * Self::SCALE;
        Self::from_wide(wide)
    }

    /// [`checked_from_int`](Self::checked_from_int), clamped to `MIN` or
    /// `MAX` when the integer does not fit.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// type X = Dec32<4>;
    /// assert_eq!(Some(X::saturating_from_int(2)), X::checked_from_int(2));
    /// assert_eq!(X::saturating_from_int(i32::MAX), X::MAX);
    /// assert_eq!(X::saturating_from_int(i32::MIN), X::MIN);
    /// ```
    #[inline]
    pub const fn saturating_from_int(int: i32) -> Self {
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
            Some(v) => Self::from_wide(v),
            None => None,
        }
    }

    /// The exact sum of the values. `None` if it does not fit; a partial sum
    /// that leaves the range and comes back is not refused, unlike a chain
    /// of `checked_add`. The sum of no value is zero.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// let xs = [Dec32::<2>::MAX, Dec32::<2>::ONE, Dec32::<2>::MIN];
    /// // MAX + 1 does not fit, the three together do.
    /// assert_eq!(Dec32::<2>::checked_sum(&xs), Some(Dec32::<2>::from_raw(Dec32::<2>::ONE.raw() - 1)));
    /// assert_eq!(Dec32::<2>::checked_sum(&[Dec32::<2>::MAX, Dec32::<2>::ONE]), None);
    /// assert_eq!(Dec32::<2>::checked_sum(&[]), Some(Dec32::<2>::ZERO));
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
    /// use safenum::Dec32;
    ///
    /// type X = Dec32<4>;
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// // Three terms of 0.004 each: 0.012, where three rounded products give 0.
    /// let x = Dec32::<2>::from_raw(20);
    /// let y = Dec32::<2>::from_raw(2);
    /// let dot = Dec32::<2>::checked_dot(&[x, x, x], &[y, y, y], Rounding::Floor);
    /// assert_eq!(dot, Some(Dec32::<2>::from_raw(1)));
    /// assert_eq!(Dec32::<2>::checked_dot(&[x], &[y, y], Rounding::Floor), None);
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
        reason = "a slice holds fewer than 2^61 values and a product of two raw values is at most 2^62: the sum stays below 2^123"
    )]
    const fn dot_wide(xs: &[Self], ys: &[Self], mode: Rounding) -> Option<i128> {
        let () = Self::SCALE_OK;
        if xs.len() != ys.len() {
            return None;
        }
        let (mut sum, mut xs, mut ys) = (0i128, xs, ys);
        while let ([x, xt @ ..], [y, yt @ ..]) = (xs, ys) {
            sum += (x.0 as i128) * (y.0 as i128);
            (xs, ys) = (xt, yt);
        }
        Some(div_round_wide_by(sum, Self::BY_SCALE, mode))
    }

    /// [`checked_dot`](Self::checked_dot), clamped to `MIN` or `MAX` when
    /// the rounded total does not fit. `None` only if the lengths differ: a
    /// product of two slices of different lengths has no value to clamp.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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
    /// use safenum::Dec32;
    /// let x = Dec32::<2>::from_raw(-250);
    /// assert_eq!(x.signum(), -1);
    /// assert_eq!(Dec32::<2>::ZERO.signum(), 0);
    /// assert_eq!(x.checked_mul_int(x.signum()), x.checked_abs());
    /// ```
    #[inline]
    pub const fn signum(self) -> i32 {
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
    /// use safenum::Dec32;
    /// let (a, b) = (Dec32::<2>::from_raw(-300), Dec32::<2>::from_raw(200));
    /// assert_eq!(a.checked_abs_diff(b), Some(Dec32::from_raw(500)));
    /// assert_eq!(b.checked_abs_diff(a), a.checked_abs_diff(b));
    /// assert_eq!(Dec32::<2>::MIN.checked_abs_diff(Dec32::MAX), None);
    /// ```
    #[inline]
    pub const fn checked_abs_diff(self, rhs: Self) -> Option<Self> {
        let diff = self.0.abs_diff(rhs.0);
        if diff <= i32::MAX.unsigned_abs() {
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
    /// use safenum::{Dec32, Rounding};
    /// let (a, b) = (Dec32::<2>::from_raw(10), Dec32::<2>::from_raw(13));
    /// assert_eq!(a.midpoint(b, Rounding::Floor).raw(), 11);
    /// assert_eq!(a.midpoint(b, Rounding::NearestTiesEven).raw(), 12);
    /// let (lo, hi) = (Dec32::<2>::MIN, Dec32::<2>::MAX);
    /// assert_eq!(hi.midpoint(hi, Rounding::Ceil), hi);
    /// assert_eq!(lo.midpoint(hi, Rounding::Floor).raw(), -1);
    /// ```
    #[inline]
    pub const fn midpoint(self, rhs: Self, mode: Rounding) -> Self {
        Self(midpoint_i32(self.0, rhs.0, mode))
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

    /// `self * rhs + addend` rounded per `mode`, before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a * b| <= 2^62 and |c| * 10^D < 2^61: the sum is within i64"
    )]
    const fn mul_add_wide(self, rhs: Self, addend: Self, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^62 and |c| * 10^D <= 2^31 * 10^9 < 2^61: the sum,
        // exact with 2D digits, stays within i64.
        let sum = (self.0 as i64) * (rhs.0 as i64) + (addend.0 as i64) * Self::SCALE;
        div_round_by(sum, Self::BY_SCALE, mode)
    }

    /// `self * rhs + addend`, rounded once per `mode`: the product is formed
    /// exactly, the addend is added exactly, and only the sum is rounded.
    /// The mode applies to the sum, which matters for `Trunc` and for the
    /// ties of the nearest modes, and a product that is out of range alone
    /// is not refused when the sum fits. `None` if the rounded sum does not
    /// fit.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let (a, b, c) = (Dec32::<2>::from_raw(125), Dec32::<2>::from_raw(310), Dec32::<2>::from_raw(7));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Floor), Some(Dec32::<2>::from_raw(394)));
    /// // The mode rounds the sum: -1.25 * 3.10 + 4.00 = 0.125, towards zero.
    /// let (a, c) = (Dec32::<2>::from_raw(-125), Dec32::<2>::from_raw(400));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Trunc), Some(Dec32::<2>::from_raw(12)));
    /// // The product alone is out of range, the sum is not.
    /// let max = Dec32::<2>::MAX;
    /// let two = Dec32::<2>::from_raw(2 * Dec32::<2>::ONE.raw());
    /// assert_eq!(max.checked_mul_to::<2, 2>(two, Rounding::Floor), None);
    /// assert_eq!(max.checked_mul_add(two, Dec32::<2>::MIN, Rounding::Floor), Some(Dec32::<2>::from_raw(max.raw() - 1)));
    /// ```
    #[inline]
    pub const fn checked_mul_add(self, rhs: Self, addend: Self, mode: Rounding) -> Option<Self> {
        Self::from_wide(self.mul_add_wide(rhs, addend, mode))
    }

    /// [`checked_mul_add`](Self::checked_mul_add), clamped to `[MIN, MAX]`
    /// when the rounded sum does not fit.
    #[inline]
    pub const fn saturating_mul_add(self, rhs: Self, addend: Self, mode: Rounding) -> Self {
        Self(sat_i32(self.mul_add_wide(rhs, addend, mode)))
    }

    /// Exact product with an integer, or `None` on overflow.
    #[inline]
    pub const fn checked_mul_int(self, k: i32) -> Option<Self> {
        match self.0.checked_mul(k) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// [`checked_mul_int`](Self::checked_mul_int), clamped to `MIN` or `MAX`
    /// when the product does not fit.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// type X = Dec32<4>;
    /// assert_eq!(Some(X::ONE.saturating_mul_int(3)), X::checked_from_int(3));
    /// assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
    /// assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
    /// assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
    /// ```
    #[inline]
    pub const fn saturating_mul_int(self, k: i32) -> Self {
        Self(self.0.saturating_mul(k))
    }

    /// The exact product rounded to `D` digits, before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both factors are i32 values: |a * b| <= 2^62, exact in i64"
    )]
    const fn mul_wide(self, rhs: Self, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^62: exact in i64. The divisor is a constant.
        div_round_by((self.0 as i64) * (rhs.0 as i64), Self::BY_SCALE, mode)
    }

    /// Product of two decimals at the same scale, rounded once per `mode`,
    /// or `None` if it does not fit.
    ///
    /// The product is formed exactly on 64 bits and divided by `10^D` once.
    /// It is [`Self::checked_mul_to`] with the three scales equal.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let price: Dec32<2> = "19.99".parse().unwrap();
    /// let rate: Dec32<2> = "0.17".parse().unwrap();
    /// // 3.3983 rounds to 3.40.
    /// let tax = price.checked_mul(rate, Rounding::NearestTiesEven).unwrap();
    /// assert_eq!(tax.to_string(), "3.40");
    /// assert_eq!(Dec32::<2>::MAX.checked_mul(Dec32::MAX, Rounding::Floor), None);
    /// ```
    #[inline]
    pub const fn checked_mul(self, rhs: Self, mode: Rounding) -> Option<Self> {
        Self::from_wide(self.mul_wide(rhs, mode))
    }

    /// Product of two decimals at the same scale, rounded once per `mode`
    /// and clamped to `[MIN, MAX]`.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let big = Dec32::<2>::MAX;
    /// assert_eq!(big.saturating_mul(big, Rounding::Floor), Dec32::MAX);
    /// assert_eq!(big.saturating_mul(Dec32::MIN, Rounding::Floor), Dec32::MIN);
    /// ```
    #[inline]
    pub const fn saturating_mul(self, rhs: Self, mode: Rounding) -> Self {
        Self(sat_i32(self.mul_wide(rhs, mode)))
    }

    /// Quotient by an integer, rounded per `mode`. `None` if `k == 0` or if
    /// the result does not fit (only `MIN / -1`).
    pub const fn checked_div_int(self, k: i32, mode: Rounding) -> Option<Self> {
        match div_round(self.0 as i64, k as i64, mode) {
            Some(v) => Self::from_wide(v),
            _ => None,
        }
    }

    /// [`checked_div_int`](Self::checked_div_int), clamped to `MAX` for
    /// `MIN / -1`, the one quotient that does not fit. `None` for `k == 0`
    /// only.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
    /// let m = Rounding::Floor;
    /// let six = X::checked_from_int(6).unwrap();
    /// assert_eq!(six.saturating_div_int(3, m), X::checked_from_int(2));
    /// assert_eq!(X::MIN.saturating_div_int(-1, m), Some(X::MAX));
    /// assert_eq!(six.saturating_div_int(0, m), None);
    /// ```
    pub const fn saturating_div_int(self, k: i32, mode: Rounding) -> Option<Self> {
        if k == 0 {
            return None;
        }
        Some(match self.checked_div_int(k, mode) {
            Some(v) => v,
            None => Self::MAX,
        })
    }

    /// How many whole `rhs` the value holds, as `i32::div_euclid` defines the
    /// quotient: the integer `q` with `self = q * rhs + r` and
    /// `0 <= r < |rhs|`, where `r` is [`checked_rem_euclid`](Self::checked_rem_euclid).
    /// Exact, an integer, with no rounding mode. `None` for `rhs == 0` and
    /// for `MIN / -ULP`, whose quotient does not fit.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// let (a, b) = (Dec32::<2>::from_raw(-700), Dec32::<2>::from_raw(300));
    /// // -7 = -3 * 3 + 2: the remainder is never negative.
    /// assert_eq!(a.checked_div_euclid(b), Some(-3));
    /// assert_eq!(a.checked_rem_euclid(b), Some(Dec32::<2>::from_raw(200)));
    /// assert_eq!(a.checked_div_euclid(Dec32::<2>::ZERO), None);
    /// // The one quotient that does not fit.
    /// assert_eq!(Dec32::<2>::MIN.checked_div_euclid(Dec32::<2>::from_raw(-1)), None);
    /// ```
    #[inline]
    pub const fn checked_div_euclid(self, rhs: Self) -> Option<i32> {
        self.0.checked_div_euclid(rhs.0)
    }

    /// [`checked_div_euclid`](Self::checked_div_euclid), clamped to
    /// `i32::MAX` for `MIN / -ULP`, the one quotient that does not fit.
    /// `None` for a zero divisor only.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// type X = Dec32<4>;
    /// let q = |i| X::checked_from_int(i).unwrap();
    /// assert_eq!(q(7).saturating_div_euclid(q(2)), Some(3));
    /// assert_eq!(X::MIN.saturating_div_euclid(X::from_raw(-1)), Some(i32::MAX));
    /// assert_eq!(q(7).saturating_div_euclid(X::ZERO), None);
    /// ```
    pub const fn saturating_div_euclid(self, rhs: Self) -> Option<i32> {
        if rhs.0 == 0 {
            return None;
        }
        Some(match self.checked_div_euclid(rhs) {
            Some(q) => q,
            None => i32::MAX,
        })
    }

    /// What is left of the value once the whole `rhs` it holds are taken
    /// away, as `i32::rem_euclid` defines the remainder: `0 <= r < |rhs|`,
    /// whatever the signs. Exact, at the scale of the operands. `None` only
    /// for `rhs == 0`.
    ///
    /// It brings a value into `[0, rhs)`, an angle into one turn for example.
    ///
    /// ```
    /// use safenum::Dec32;
    ///
    /// let turn = Dec32::<2>::from_raw(360_00);
    /// assert_eq!(Dec32::<2>::from_raw(-90_00).checked_rem_euclid(turn), Some(Dec32::<2>::from_raw(270_00)));
    /// assert_eq!(Dec32::<2>::from_raw(450_00).checked_rem_euclid(turn), Some(Dec32::<2>::from_raw(90_00)));
    /// assert_eq!(Dec32::<2>::MIN.checked_rem_euclid(Dec32::<2>::from_raw(-1)), Some(Dec32::<2>::ZERO));
    /// // By zero there is no remainder.
    /// assert_eq!(turn.checked_rem_euclid(Dec32::<2>::ZERO), None);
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
    /// use safenum::{Dec32, Rounding};
    /// let two: Dec32<4> = "2".parse().unwrap();
    /// assert_eq!(two.checked_sqrt(Rounding::Floor).unwrap().to_string(), "1.4142");
    /// assert_eq!(two.checked_sqrt(Rounding::Ceil).unwrap().to_string(), "1.4143");
    /// let x: Dec32<2> = "-0.01".parse().unwrap();
    /// assert_eq!(x.checked_sqrt(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "raw < 2^31 and SCALE <= 10^9: the radicand is below 2^61"
    )]
    pub const fn checked_sqrt(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 < 0 {
            return None;
        }
        // raw < 2^31 and SCALE <= 10^9: the radicand is below 2^61, its root
        // below 2^31 even when rounded up, so the result always fits.
        let radicand = self.0.unsigned_abs() as u64 * Self::SCALE.cast_unsigned();
        Self::from_wide(sqrt_round(radicand, mode).cast_signed())
    }

    /// The reciprocal `1 / self`, correctly rounded per `mode`. `None` for
    /// zero, or when the rounded result does not fit.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let four: Dec32<3> = "4".parse().unwrap();
    /// assert_eq!(four.checked_recip(Rounding::Floor).unwrap().to_string(), "0.250");
    /// let three: Dec32<3> = "3".parse().unwrap();
    /// assert_eq!(three.checked_recip(Rounding::Ceil).unwrap().to_string(), "0.334");
    /// assert_eq!(Dec32::<3>::ZERO.checked_recip(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "SCALE <= 10^9, a constant: its square is at most 10^18 < 2^63"
    )]
    pub const fn checked_recip(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        // The raw result is 10^(2D) / raw, and 10^(2D) <= 10^18 < 2^63.
        match div_round(Self::SCALE * Self::SCALE, self.0 as i64, mode) {
            Some(v) => Self::from_wide(v),
            _ => None,
        }
    }

    /// [`checked_recip`](Self::checked_recip), clamped to `MIN` or `MAX`
    /// when the rounded result does not fit. `None` for zero only: the
    /// reciprocal of zero has no value to clamp to.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<6>;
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<2>>().unwrap();
    /// assert_eq!(d("3").checked_hypot(d("-4"), Rounding::Floor), Some(d("5")));
    /// assert_eq!(d("1").checked_hypot(d("1"), Rounding::Ceil), Some(d("1.42")));
    /// assert_eq!(Dec32::<2>::MAX.checked_hypot(Dec32::MAX, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both magnitudes are at most 2^31: each square is at most 2^62 and the sum at most 2^63, in a u64"
    )]
    pub const fn checked_hypot(self, rhs: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        // Each square is at most 2^62: the sum is at most 2^63 and fits u64.
        // The scale cancels: the raw result is the root of the raw sum.
        let (a, b) = (
            (self.0 as i64).unsigned_abs(),
            (rhs.0 as i64).unsigned_abs(),
        );
        let r = sqrt_round(a * a + b * b, mode);
        // r < 2^32: it keeps its value as an i64.
        Self::from_wide(r.cast_signed())
    }

    /// [`checked_hypot`](Self::checked_hypot), clamped to `MAX` when the
    /// rounded length does not fit: a length is never negative.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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

    /// The exponential `e^self`, faithfully rounded per `mode`. `None` when
    /// the result does not fit.
    ///
    /// Faithful means: a nearest mode returns one of the two values around
    /// the true result, within `(1/2 + 2^-25)` of a step; `Floor` and
    /// `Trunc` never return a value above the true result, `Ceil` never one
    /// below, within `(1 + 2^-24)` of a step. `e^0` is exactly one.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let one = Dec32::<6>::ONE;
    /// // e = 2.718281828...
    /// assert_eq!(one.checked_exp(Rounding::Floor).unwrap().to_string(), "2.718281");
    /// assert_eq!(one.checked_exp(Rounding::Ceil).unwrap().to_string(), "2.718282");
    /// assert_eq!(Dec32::<6>::ZERO.checked_exp(Rounding::Ceil), Some(one));
    /// assert_eq!(Dec32::<6>::MAX.checked_exp(Rounding::Floor), None);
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<3>>().unwrap();
    /// assert_eq!(d("10").checked_exp2(Rounding::Floor), Some(d("1024")));
    /// assert_eq!(d("-3").checked_exp2(Rounding::Floor), Some(d("0.125")));
    /// // 2^-4 = 0.0625
    /// assert_eq!(d("-4").checked_exp2(Rounding::NearestTiesEven), Some(d("0.062")));
    /// // 2^0.5 = 1.41421356...
    /// assert_eq!(d("0.5").checked_exp2(Rounding::Ceil), Some(d("1.415")));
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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
    /// fit. For an integer argument the result is exact whenever it is
    /// representable.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<3>>().unwrap();
    /// assert_eq!(d("2").checked_exp10(Rounding::Ceil), Some(d("100")));
    /// assert_eq!(d("-3").checked_exp10(Rounding::Ceil), Some(d("0.001")));
    /// // 10^0.5 = 3.16227766...
    /// assert_eq!(d("0.5").checked_exp10(Rounding::Floor), Some(d("3.162")));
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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
    /// the true result, within `(1/2 + 2^-26)` of a step; `Floor` never
    /// returns a value above the true result and `Ceil` never one below,
    /// within `(1 + 2^-25)` of a step; `Trunc` never exceeds it in
    /// magnitude. For `D <= 4`, where a shorter computation is enough, the
    /// two bounds are `(1/2 + 2^-19)` and `(1 + 2^-18)`. `ln 1` is exactly
    /// zero.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// // ln 10 = 2.302585...
    /// assert_eq!(d("10").checked_ln(Rounding::Floor), Some(d("2.3025")));
    /// assert_eq!(d("10").checked_ln(Rounding::Ceil), Some(d("2.3026")));
    /// // ln 0.5 = -0.693147...
    /// assert_eq!(d("0.5").checked_ln(Rounding::Floor), Some(d("-0.6932")));
    /// assert_eq!(d("0.5").checked_ln(Rounding::Trunc), Some(d("-0.6931")));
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<9>;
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
    /// [`checked_ln`](Self::checked_ln). `None` for zero or a negative
    /// value, or when the result does not fit. The logarithm of a power of
    /// two is exact.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// assert_eq!(d("1024").checked_log2(Rounding::Floor), Some(d("10")));
    /// assert_eq!(d("0.125").checked_log2(Rounding::Ceil), Some(d("-3")));
    /// // log2(10) = 3.321928...
    /// assert_eq!(d("10").checked_log2(Rounding::NearestTiesEven), Some(d("3.3219")));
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<9>;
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
    /// [`checked_ln`](Self::checked_ln). `None` for zero or a negative
    /// value, or when the result does not fit. The logarithm of a power of
    /// ten is exact.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// assert_eq!(d("1000").checked_log10(Rounding::Floor), Some(d("3")));
    /// assert_eq!(d("0.001").checked_log10(Rounding::Ceil), Some(d("-3")));
    /// // log10(2) = 0.301029...
    /// assert_eq!(d("2").checked_log10(Rounding::Floor), Some(d("0.3010")));
    /// assert_eq!(d("-1").checked_log10(Rounding::Floor), None);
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<9>;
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
    /// of the denominator of `self`, in lowest terms, are below 2^33.
    /// Otherwise it is faithful: a nearest mode is within
    /// `(1/2 + 2^-25)` of a step of the true value; `Floor` never returns a
    /// value above it and `Ceil` never one below, within `(1 + 2^-24)` of a
    /// step.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// assert_eq!(d("1.1").checked_powi(2, Rounding::Floor), Some(d("1.21")));
    /// assert_eq!(d("-2").checked_powi(3, Rounding::Floor), Some(d("-8")));
    /// // 4^-1 = 0.25
    /// assert_eq!(d("4").checked_powi(-1, Rounding::Floor), Some(d("0.25")));
    /// // 1.05^100 = 131.50125...
    /// assert_eq!(d("1.05").checked_powi(100, Rounding::Floor), Some(d("131.5012")));
    /// assert_eq!(d("1.05").checked_powi(100, Rounding::Ceil), Some(d("131.5013")));
    /// assert_eq!(d("0").checked_powi(-1, Rounding::Floor), None);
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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
    /// An exponent that is an integer gives the result of `checked_powi`.
    /// Otherwise the result is correctly rounded whenever it is a value of
    /// the format or halfway between two (a rational result of small
    /// terms, see the book), and faithful elsewhere: a nearest mode is
    /// within `(1/2 + 2^-25)` of a step of the true value; `Floor` never
    /// returns a value above it and `Ceil` never one below, within
    /// `(1 + 2^-24)` of a step.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// // Exact roots are exact: 1.21^0.5 = 1.1, 32^0.2 = 2, 0.25^-1.5 = 8.
    /// assert_eq!(d("1.21").checked_pow(d("0.5"), Rounding::Floor), Some(d("1.1")));
    /// assert_eq!(d("32").checked_pow(d("0.2"), Rounding::Ceil), Some(d("2")));
    /// assert_eq!(d("0.25").checked_pow(d("-1.5"), Rounding::Floor), Some(d("8")));
    /// // 2^0.5 = 1.41421356...
    /// assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Floor), Some(d("1.4142")));
    /// assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Ceil), Some(d("1.4143")));
    /// // An integer exponent is `checked_powi`.
    /// assert_eq!(d("-2").checked_pow(d("3"), Rounding::Floor), Some(d("-8")));
    /// assert_eq!(d("-2").checked_pow(d("0.5"), Rounding::Floor), None);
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
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<4>;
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

    /// The sine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-25)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-24)` of a step. For
    /// `D <= 4`, where a shorter computation is enough, the two bounds are
    /// `(1/2 + 2^-19)` and `(1 + 2^-18)`. `sin(0)` is zero, and the
    /// magnitude never exceeds one nor that of `self`.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<6>>().unwrap();
    /// // sin(1) = 0.8414709848...
    /// assert_eq!(d("1").sin(Rounding::Floor), d("0.841470"));
    /// assert_eq!(d("1").sin(Rounding::Ceil), d("0.841471"));
    /// assert_eq!(d("-1").sin(Rounding::Floor), d("-0.841471"));
    /// assert_eq!(d("0").sin(Rounding::Ceil), d("0"));
    /// ```
    pub const fn sin(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos(self.0, D as usize, false, mode))
    }

    /// The cosine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful, with the bound of [`sin`](Self::sin).
    /// `cos(0)` is one, and the result never exceeds one, in any mode.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<6>>().unwrap();
    /// // cos(1) = 0.5403023058...
    /// assert_eq!(d("1").cos(Rounding::Floor), d("0.540302"));
    /// assert_eq!(d("1").cos(Rounding::Ceil), d("0.540303"));
    /// assert_eq!(d("0").cos(Rounding::Floor), d("1"));
    /// // Never above one: the cosine of one raw step.
    /// assert_eq!(d("0.000001").cos(Rounding::Ceil), d("1"));
    /// ```
    pub const fn cos(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos(self.0, D as usize, true, mode))
    }

    /// The sine and the cosine of `self`, an angle in radians, from one
    /// reduction of the argument: the values of [`sin`](Self::sin) and
    /// [`cos`](Self::cos), in that order, for less than the cost of the
    /// two calls.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let x: Dec32<6> = "1".parse().unwrap();
    /// let (sin, cos) = x.sin_cos(Rounding::Floor);
    /// assert_eq!((sin, cos), (x.sin(Rounding::Floor), x.cos(Rounding::Floor)));
    /// assert_eq!((sin.to_string(), cos.to_string()), ("0.841470".to_string(), "0.540302".to_string()));
    /// ```
    pub const fn sin_cos(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = dec_sin_cos_pair(self.0, D as usize, mode);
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<6>>().unwrap();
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
        Self(dec_sin_cos_turns(self.0, D as usize, false, mode))
    }

    /// The cosine of `self`, an angle in turns: `cos(2 pi self)`. Never
    /// `None`: the result is within one in magnitude.
    ///
    /// Exact where [`sin_turns`](Self::sin_turns) is, and faithful
    /// elsewhere, with the same bound.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<6>>().unwrap();
    /// // A sixth of a turn: cos(pi / 3) = 0.5, but 1/6 is not a decimal.
    /// assert_eq!(d("0.166667").cos_turns(Rounding::Floor), d("0.499998"));
    /// // The quarter turns are exact, in every mode.
    /// assert_eq!(d("0").cos_turns(Rounding::Floor), d("1"));
    /// assert_eq!(d("0.25").cos_turns(Rounding::Ceil), d("0"));
    /// assert_eq!(d("0.5").cos_turns(Rounding::Floor), d("-1"));
    /// ```
    pub const fn cos_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(dec_sin_cos_turns(self.0, D as usize, true, mode))
    }

    /// The sine and the cosine of `self`, an angle in turns, from one
    /// reduction: the values of [`sin_turns`](Self::sin_turns) and
    /// [`cos_turns`](Self::cos_turns), in that order.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let x: Dec32<6> = "0.125".parse().unwrap();
    /// let (sin, cos) = x.sin_cos_turns(Rounding::Ceil);
    /// assert_eq!((sin, cos), (x.sin_turns(Rounding::Ceil), x.cos_turns(Rounding::Ceil)));
    /// assert_eq!(sin.to_string(), "0.707107");
    /// ```
    pub const fn sin_cos_turns(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = dec_sin_cos_turns_pair(self.0, D as usize, mode);
        (Self(sin), Self(cos))
    }

    /// The angle of the point `(x, self)`, in radians: `atan2(self, x)`, in
    /// `(-pi, pi]`, with `self` the ordinate. `None` when both are zero,
    /// and when the angle does not fit (only in `Dec32<9>`, beyond 2.147
    /// radians).
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-25)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-24)` of a step. The angle of
    /// a point of the positive `x` axis is zero, exactly.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// // pi / 4 = 0.78539816...
    /// assert_eq!(d("1").checked_atan2(d("1"), Rounding::Floor), Some(d("0.7853")));
    /// assert_eq!(d("1").checked_atan2(d("1"), Rounding::Ceil), Some(d("0.7854")));
    /// // pi = 3.14159265...
    /// assert_eq!(d("0").checked_atan2(d("-2"), Rounding::Floor), Some(d("3.1415")));
    /// assert_eq!(d("0").checked_atan2(d("5"), Rounding::Ceil), Some(d("0")));
    /// assert_eq!(d("0").checked_atan2(d("0"), Rounding::Floor), None);
    /// ```
    pub const fn checked_atan2(self, x: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match dec_atan2(self.0, x.0, D as usize, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_atan2`](Self::checked_atan2), clamped to `MIN` or `MAX`
    /// when the angle does not fit, which only the formats whose range ends
    /// below `pi` allow. `None` when both are zero only: the origin has no
    /// angle.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// type X = Dec32<9>;
    /// let m = Rounding::Floor;
    /// assert_eq!(X::ONE.saturating_atan2(X::ONE, m), X::ONE.checked_atan2(X::ONE, m));
    /// // pi and -pi are outside the range of this format.
    /// assert_eq!(X::ZERO.saturating_atan2(X::from_raw(-1), m), Some(X::MAX));
    /// assert_eq!(X::from_raw(-1).saturating_atan2(X::MIN, m), Some(X::MIN));
    /// assert_eq!(X::ZERO.saturating_atan2(X::ZERO, m), None);
    /// ```
    pub const fn saturating_atan2(self, x: Self, mode: Rounding) -> Option<Self> {
        if self.0 == 0 && x.0 == 0 {
            return None;
        }
        Some(match self.checked_atan2(x, mode) {
            Some(v) => v,
            // The angle has the sign of the ordinate, and is pi on the
            // negative half of the horizontal axis.
            None if self.0.is_negative() => Self::MIN,
            None => Self::MAX,
        })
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// assert_eq!(d("1").atan(Rounding::Floor), d("0.7853"));
    /// assert_eq!(d("1").atan(Rounding::Ceil), d("0.7854"));
    /// assert_eq!(d("0").atan(Rounding::Ceil), d("0"));
    /// ```
    pub const fn atan(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match dec_atan2(self.0, Self::ONE.0, D as usize, mode) {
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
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
        match dec_atan2_turns(self.0, x.0, D as usize, mode) {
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// assert_eq!(d("1").atan_turns(Rounding::Floor), d("0.125"));
    /// // atan(2) is 0.17620819... turn.
    /// assert_eq!(d("2").atan_turns(Rounding::Floor), d("0.1762"));
    /// assert_eq!(d("-2").atan_turns(Rounding::Floor), d("-0.1763"));
    /// assert_eq!(d("0").atan_turns(Rounding::Ceil), d("0"));
    /// ```
    pub const fn atan_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match dec_atan2_turns(self.0, Self::ONE.0, D as usize, mode) {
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
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// // 180 / pi = 57.29577951...
    /// assert_eq!(d("1").checked_to_degrees(Rounding::Floor), Some(d("57.2957")));
    /// assert_eq!(d("1").checked_to_degrees(Rounding::Ceil), Some(d("57.2958")));
    /// assert_eq!(d("-1").checked_to_degrees(Rounding::Floor), Some(d("-57.2958")));
    /// assert_eq!(Dec32::<4>::MAX.checked_to_degrees(Rounding::Floor), None);
    /// assert_eq!(Dec32::<4>::MAX.saturating_to_degrees(Rounding::Floor), Dec32::MAX);
    /// ```
    #[inline]
    pub const fn checked_to_degrees(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        Self::from_wide(degrees(self.0, mode))
    }

    /// [`checked_to_degrees`](Self::checked_to_degrees), clamped to
    /// `[MIN, MAX]` when the result does not fit.
    #[inline]
    pub const fn saturating_to_degrees(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(sat_i32(degrees(self.0, mode)))
    }

    /// `self`, an angle in degrees, in radians: `self * pi / 180`, rounded
    /// once per `mode`. It never fails: the result is smaller than `self`
    /// in magnitude.
    ///
    /// The result is correctly rounded, as that of
    /// [`checked_to_degrees`](Self::checked_to_degrees).
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
    /// // pi = 3.14159265...
    /// assert_eq!(d("180").to_radians(Rounding::Floor), d("3.1415"));
    /// assert_eq!(d("180").to_radians(Rounding::Ceil), d("3.1416"));
    /// assert_eq!(d("-180").to_radians(Rounding::Trunc), d("-3.1415"));
    /// assert_eq!(d("0").to_radians(Rounding::Ceil), d("0"));
    /// ```
    #[inline]
    pub const fn to_radians(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(radians(self.0, mode))
    }

    /// Linear interpolation from `self` (at `t = 0`) to `to` (at `t = 1`):
    /// `self + (to - self) * t`, rounded once per `mode`. `None` if `t` is
    /// outside `[0, 1]`.
    ///
    /// The result is the exact interpolated value rounded once. It lies
    /// between the two ends, so it always fits, and it does not decrease
    /// when `t` moves towards the larger end. The weight has its own format.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let a: Dec32<1> = "10.0".parse().unwrap();
    /// let b: Dec32<1> = "20.0".parse().unwrap();
    /// let t: Dec32<3> = "0.125".parse().unwrap();
    /// let x = a.checked_lerp(b, t, Rounding::NearestTiesEven).unwrap();
    /// assert_eq!(x.to_string(), "11.2"); // 11.25, tie to even
    /// let t: Dec32<3> = "1.001".parse().unwrap();
    /// assert_eq!(a.checked_lerp(b, t, Rounding::Floor), None);
    /// ```
    pub const fn checked_lerp<const T: u32>(
        self,
        to: Self,
        t: Dec32<T>,
        mode: Rounding,
    ) -> Option<Self> {
        let () = Self::SCALE_OK;
        let () = Dec32::<T>::SCALE_OK;
        if t.0 < 0 || t.0 as i64 > Dec32::<T>::SCALE {
            return None;
        }
        // 0 <= t <= 1: both are their own magnitude.
        let den = Dec32::<T>::ONE.0.unsigned_abs();
        Some(Self(interp_round(
            self.0,
            to.0,
            t.0.unsigned_abs(),
            den,
            mode,
        )))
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
    /// use safenum::{Dec32, Rounding};
    /// type X = Dec32<1>;
    /// type Y = Dec32<2>;
    /// let xs = [X::from_raw(0), X::from_raw(10), X::from_raw(40)]; // 0, 1, 4
    /// let ys = [Y::from_raw(0), Y::from_raw(100), Y::from_raw(200)]; // 0, 1, 2
    /// let y = X::from_raw(25).checked_interp(&xs, &ys, Rounding::Floor).unwrap(); // x = 2.5
    /// assert_eq!(y.to_string(), "1.50");
    /// assert_eq!(X::from_raw(41).checked_interp(&xs, &ys, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n >= 1 after the test above; lo + bit < 2^(k + 1) with 2^k <= n, a slice length, below half the range of usize; lo is an index below n"
    )]
    pub const fn checked_interp<const D2: u32>(
        self,
        xs: &[Self],
        ys: &[Dec32<D2>],
        mode: Rounding,
    ) -> Option<Dec32<D2>> {
        let () = Self::SCALE_OK;
        let () = Dec32::<D2>::SCALE_OK;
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
        // x0 <= self < x1: both differences are distances, below 2^32.
        let den = x1.0.abs_diff(x0.0);
        let num = self.0.abs_diff(x0.0);
        Some(Dec32(interp_round(y0.0, y1.0, num, den, mode)))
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
    /// use safenum::{Dec32, Rounding};
    /// type X = Dec32<1>;
    /// type Y = Dec32<2>;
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
        ys: &[Dec32<D2>],
        mode: Rounding,
    ) -> Option<Dec32<D2>> {
        let held = match (xs.first(), xs.last()) {
            (Some(first), Some(last)) => Self(clamp_i32(self.0, first.0, last.0)),
            _ => self,
        };
        held.checked_interp(xs, ys, mode)
    }

    /// Round to an integer number of units (for display), per `mode`.
    /// Never fails: the magnitude of the result cannot exceed that of `raw`.
    pub const fn round_to_int(self, mode: Rounding) -> i32 {
        // SCALE >= 1, so the quotient's magnitude is at most |raw|.
        sat_i32(div_round_pos(self.0 as i64, Self::SCALE, mode))
    }

    /// The fractional part, exact: what is left of the value once its
    /// integer part, rounded towards zero, is taken away. It has the sign of
    /// the value (or is zero), its magnitude is below 1, and
    /// `round_to_int(Trunc) + fract()` is the value. This is the convention
    /// of `f64::fract`.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let x = Dec32::<2>::from_raw(1234);
    /// assert_eq!(x.fract(), Dec32::<2>::from_raw(34));
    /// assert_eq!(Dec32::<2>::ONE.fract(), Dec32::<2>::ZERO);
    /// // A negative value has a negative fractional part.
    /// let y = Dec32::<2>::from_raw(-1234);
    /// assert_eq!(y.round_to_int(Rounding::Trunc), -12);
    /// assert_eq!(y.fract(), Dec32::<2>::from_raw(-34));
    /// ```
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the divisor is ONE = 10^D >= 1: never zero, never -1"
    )]
    pub const fn fract(self) -> Self {
        Self(self.0 % Self::ONE.0)
    }

    /// Change the number of decimal digits.
    ///
    /// To more digits (`D2 >= D`) the result is exact and `mode` is unused;
    /// `None` if it does not fit. To fewer digits the value is rounded per
    /// `mode` and always fits.
    ///
    /// ```compile_fail
    /// // The target is checked too: D2 = 10 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let _ = Dec32::<2>::from_raw(1).checked_rescale::<10>(Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|raw| <= 2^31 and the factor is at most 10^9, D2 being at most 9: the product stays below 2^61"
    )]
    pub const fn checked_rescale<const D2: u32>(self, mode: Rounding) -> Option<Dec32<D2>> {
        let () = Dec32::<D2>::SCALE_OK;
        if D2 >= D {
            // Factor <= 10^9 and |raw| <= 2^31: the product stays below 2^61.
            // The power is a compile-time constant of this instantiation.
            let wide = (self.0 as i64) * const { 10i64.pow(D2.saturating_sub(D)) };
            Dec32::<D2>::from_wide(wide)
        } else {
            // A 32-bit dividend: the plain division is already short.
            let step = const { 10i64.pow(D.saturating_sub(D2)) };
            let v = div_round_pos(self.0 as i64, step, mode);
            Some(Dec32(sat_i32(v)))
        }
    }

    /// [`checked_rescale`](Self::checked_rescale), clamped to the `MIN` or
    /// `MAX` of the new format when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    ///
    /// let m = Rounding::Floor;
    /// assert_eq!(Dec32::<4>::ONE.saturating_rescale::<6>(m), Dec32::<6>::ONE);
    /// assert_eq!(Dec32::<4>::MAX.saturating_rescale::<6>(m), Dec32::<6>::MAX);
    /// assert_eq!(Dec32::<4>::MIN.saturating_rescale::<6>(m), Dec32::<6>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_rescale<const D2: u32>(self, mode: Rounding) -> Dec32<D2> {
        match self.checked_rescale::<D2>(mode) {
            Some(v) => v,
            None if self.0.is_negative() => Dec32::<D2>::MIN,
            None => Dec32::<D2>::MAX,
        }
    }

    /// Product of two decimals into a third format:
    /// `Dec32<D> * Dec32<D2> -> Dec32<OUT>`, or `None` if it does not fit.
    ///
    /// The product is computed exactly, then rounded once per `mode` to
    /// `OUT` digits. When `OUT >= D + D2` the result is exact and `mode` is
    /// unused.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let price = Dec32::<2>::from_raw(1999); // 19.99
    /// let rate = Dec32::<3>::from_raw(175); // 0.175
    /// let tax: Option<Dec32<2>> = price.checked_mul_to(rate, Rounding::NearestTiesEven);
    /// assert_eq!(tax, Some(Dec32::from_raw(350))); // 3.49825 -> 3.50
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 10 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let a = Dec32::<2>::ONE;
    /// let _: Option<Dec32<10>> = a.checked_mul_to(Dec32::<2>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_mul_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> Option<Dec32<OUT>> {
        Dec32::<OUT>::from_wide(self.mul_to_wide::<D2, OUT>(rhs, mode))
    }

    /// The product in the format `OUT`, rounded per `mode`, in 64 bits. A
    /// product that leaves them is far outside the type: the end of the
    /// 64-bit range on its side stands for it.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a|, |b| <= 2^31: the product is within 2^62; D and D2 are at most 9; the second product is of an i32 value by at most 10^9"
    )]
    const fn mul_to_wide<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> i64 {
        let () = Self::SCALE_OK;
        let () = Dec32::<D2>::SCALE_OK;
        let () = Dec32::<OUT>::SCALE_OK;
        // |a * b| <= 2^62, with D + D2 <= 18 decimal digits.
        let prod = (self.0 as i64) * (rhs.0 as i64);
        if OUT <= D + D2 {
            // The step is at most 10^18 < 2^63.
            let step = const { Divisor::new(10u64.pow((D + D2).saturating_sub(OUT))) };
            div_round_by(prod, step, mode)
        } else if fits_i32(prod) {
            // |prod| <= 2^31 and the factor is at most 10^9: within 2^61.
            prod * const { 10i64.pow(OUT.saturating_sub(D + D2)) }
        } else if prod.is_negative() {
            // Scaling up by at least 10 only moves further out.
            i64::MIN
        } else {
            i64::MAX
        }
    }

    /// [`checked_mul_to`](Self::checked_mul_to), clamped to the `MIN` or
    /// `MAX` of the result format when the rounded product does not fit.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let m = Rounding::NearestTiesEven;
    /// let price = Dec32::<2>::from_raw(1999); // 19.99
    /// let rate = Dec32::<3>::from_raw(175); // 0.175
    /// let tax: Dec32<2> = price.saturating_mul_to(rate, m);
    /// assert_eq!(tax, Dec32::from_raw(350)); // 3.49825 -> 3.50
    /// let big: Dec32<2> = Dec32::<2>::MAX.saturating_mul_to(Dec32::<3>::MAX, m);
    /// assert_eq!(big, Dec32::MAX);
    /// let low: Dec32<9> = Dec32::<0>::MAX.saturating_mul_to(Dec32::<0>::MIN, m);
    /// assert_eq!(low, Dec32::MIN);
    /// ```
    pub const fn saturating_mul_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> Dec32<OUT> {
        Dec32(sat_i32(self.mul_to_wide::<D2, OUT>(rhs, mode)))
    }

    /// Quotient of two decimals into a third format:
    /// `Dec32<D> / Dec32<D2> -> Dec32<OUT>`, rounded per `mode`. `None` on a
    /// zero divisor or when the rounded quotient does not fit.
    ///
    /// The exact quotient is rounded once to `OUT` digits; there is no
    /// intermediate rounding whatever the three formats are. A quotient of
    /// decimals is rarely a decimal (`1 / 3`), so `mode` matters here in a
    /// way it does not for a product.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let distance = Dec32::<1>::from_raw(1234); // 123.4 km
    /// let fuel = Dec32::<2>::from_raw(875); // 8.75 l
    /// let per_litre: Option<Dec32<3>> = distance.checked_div_to(fuel, Rounding::NearestTiesEven);
    /// assert_eq!(per_litre, Some(Dec32::from_raw(14_103))); // 14.102857... -> 14.103
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 10 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let a = Dec32::<2>::ONE;
    /// let _: Option<Dec32<10>> = a.checked_div_to(Dec32::<2>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_div_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> Option<Dec32<OUT>> {
        match self.div_to_wide::<D2, OUT>(rhs, mode) {
            Some(v) => Dec32::<OUT>::from_wide(v),
            None => None,
        }
    }

    /// The quotient in the format `OUT`, rounded per `mode`, in 64 bits;
    /// `None` on a zero divisor. A quotient whose numerator leaves the 64
    /// bits is far outside the type: the end of the 64-bit range on its side
    /// stands for it.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "OUT and D2 are at most 9; |b| <= 2^31 and the factor is at most 10^9: the product stays below 2^61"
    )]
    const fn div_to_wide<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> Option<i64> {
        let () = Self::SCALE_OK;
        let () = Dec32::<D2>::SCALE_OK;
        let () = Dec32::<OUT>::SCALE_OK;
        if rhs.0 == 0 {
            return None;
        }
        // raw_out = a * 10^(OUT + D2 - D) / b, with the exponent in -9..=18.
        if OUT + D2 >= D {
            let up = const { 10i64.pow((OUT + D2).saturating_sub(D)) };
            match (self.0 as i64).checked_mul(up) {
                Some(num) => div_round(num, rhs.0 as i64, mode),
                // If a * 10^e leaves i64 its magnitude is at least 2^63, and
                // dividing by |b| <= 2^31 leaves at least 2^32: out of range,
                // on the side of the sign of the quotient.
                None if self.0.is_negative() != rhs.0.is_negative() => Some(i64::MIN),
                None => Some(i64::MAX),
            }
        } else {
            // |b| <= 2^31 and the factor is at most 10^9 < 2^30: within 2^61.
            let down = const { 10i64.pow(D.saturating_sub(OUT + D2)) };
            div_round(self.0 as i64, (rhs.0 as i64) * down, mode)
        }
    }

    /// [`checked_div_to`](Self::checked_div_to), clamped to the `MIN` or
    /// `MAX` of the result format when the rounded quotient does not fit.
    /// `None` on a zero divisor only: a quotient by zero has no value to
    /// clamp to.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let m = Rounding::NearestTiesEven;
    /// let distance = Dec32::<1>::from_raw(1234); // 123.4 km
    /// let fuel = Dec32::<2>::from_raw(875); // 8.75 l
    /// let per_litre: Option<Dec32<3>> = distance.saturating_div_to(fuel, m);
    /// assert_eq!(per_litre, Some(Dec32::from_raw(14_103))); // 14.102857... -> 14.103
    /// let cent = Dec32::<2>::from_raw(1);
    /// let big: Option<Dec32<3>> = Dec32::<1>::MAX.saturating_div_to(cent, m);
    /// assert_eq!(big, Some(Dec32::MAX));
    /// let low: Option<Dec32<3>> = Dec32::<1>::MIN.saturating_div_to(cent, m);
    /// assert_eq!(low, Some(Dec32::MIN));
    /// let none: Option<Dec32<3>> = distance.saturating_div_to(Dec32::<2>::ZERO, m);
    /// assert_eq!(none, None);
    /// ```
    pub const fn saturating_div_to<const D2: u32, const OUT: u32>(
        self,
        rhs: Dec32<D2>,
        mode: Rounding,
    ) -> Option<Dec32<OUT>> {
        match self.div_to_wide::<D2, OUT>(rhs, mode) {
            Some(v) => Some(Dec32(sat_i32(v))),
            None => None,
        }
    }

    /// Quotient rounded per `mode` to the same `D` digits. `None` on a zero
    /// divisor or when the rounded quotient does not fit.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// type Money = Dec32<2>;
    /// let third = Money::from_raw(100).checked_div(Money::from_raw(300), Rounding::Floor);
    /// assert_eq!(third, Some(Money::from_raw(33))); // 0.33
    /// assert_eq!(Money::ONE.checked_div(Money::ZERO, Rounding::Floor), None);
    /// ```
    pub const fn checked_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        self.checked_div_to::<D, D>(rhs, mode)
    }

    /// [`checked_div`](Self::checked_div), clamped to `[MIN, MAX]`. `None`
    /// on a zero divisor only.
    ///
    /// ```
    /// use safenum::{Dec32, Rounding};
    /// let m = Rounding::Floor;
    /// let x = Dec32::<2>::from_raw(700); // 7.00
    /// assert_eq!(x.saturating_div(Dec32::from_raw(200), m), Some(Dec32::from_raw(350)));
    /// assert_eq!(Dec32::<2>::MAX.saturating_div(Dec32::from_raw(1), m), Some(Dec32::MAX));
    /// assert_eq!(Dec32::<2>::MAX.saturating_div(Dec32::from_raw(-1), m), Some(Dec32::MIN));
    /// assert_eq!(x.saturating_div(Dec32::ZERO, m), None);
    /// ```
    pub const fn saturating_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        self.saturating_div_to::<D, D>(rhs, mode)
    }

    /// The value as an `F`-bit binary fraction, before the range check:
    /// `round(raw * 2^F / 10^D)`.
    #[inline]
    const fn to_fx_wide<const F: u32>(self, mode: Rounding) -> i64 {
        let () = Fx32::<F>::SCALE_OK;
        // |raw| <= 2^31 and F <= 30, so the shift stays within 2^61.
        let num = (self.0 as i64) << F;
        div_round_by(num, Self::BY_SCALE, mode)
    }

    /// Convert to binary fixed point with `F` fractional bits, clamping to
    /// the range of the result.
    ///
    /// `F` must be at most 30 (compile-time check). The result is the value
    /// rounded to a multiple of `2^-F` per `mode`, saturating at the `i32`
    /// range. When not saturated, the directed modes (`Floor`, `Ceil`,
    /// `Trunc`) err by less than `2^-F` and the nearest modes by at most
    /// `2^-(F+1)`.
    ///
    /// ```compile_fail
    /// // F = 31 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let _ = Dec32::<2>::from_raw(1).saturating_to_fx::<31>(Rounding::Floor);
    /// ```
    pub const fn saturating_to_fx<const F: u32>(self, mode: Rounding) -> Fx32<F> {
        Fx32(sat_i32(self.to_fx_wide::<F>(mode)))
    }

    /// Convert to binary fixed point with `F` fractional bits, or `None` if
    /// the rounded value does not fit.
    ///
    /// Same rounding and error bounds as [`Self::saturating_to_fx`].
    ///
    /// ```compile_fail
    /// // F = 31 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let _ = Dec32::<2>::from_raw(1).checked_to_fx::<31>(Rounding::Floor);
    /// ```
    pub const fn checked_to_fx<const F: u32>(self, mode: Rounding) -> Option<Fx32<F>> {
        let wide = self.to_fx_wide::<F>(mode);
        Fx32::<F>::from_wide(wide)
    }
}

impl<const D: u32> Default for Dec32<D> {
    fn default() -> Self {
        Self::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};

    type D2 = Dec32<2>;
    const fn d2(raw: i32) -> D2 {
        D2::from_raw(raw)
    }

    #[test]
    fn recip_known_values() {
        let modes = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        // Two digits: the raw result is 10^4 / raw. Columns follow `modes`.
        for (raw, want) in [
            (100, [100; 6]),
            (200, [50; 6]),
            (50, [200; 6]),
            (-100, [-100; 6]),
            (1, [10_000; 6]),
            (-1, [-10_000; 6]),
            // 1/3 = 33.33 steps, 1/8 = 12.5 steps, 1/7 = 14.29, 1/6 = 16.67.
            (300, [33, 34, 33, 33, 33, 33]),
            (-300, [-34, -33, -33, -33, -33, -33]),
            (800, [12, 13, 12, 13, 12, 13]),
            (-800, [-13, -12, -12, -13, -12, -12]),
            (700, [14, 15, 14, 14, 14, 14]),
            (600, [16, 17, 16, 17, 17, 17]),
            // 10^4 / MAX = 0.0000047: one step only by rounding up.
            (i32::MAX, [0, 1, 0, 0, 0, 0]),
            (i32::MIN, [-1, 0, 0, 0, 0, 0]),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(
                    d2(raw).checked_recip(mode),
                    Some(d2(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for mode in modes {
            assert_eq!(d2(0).checked_recip(mode), None);
            // Nine digits: 10^18 / raw leaves the range for small values.
            let d9 = Dec32::<9>::from_raw;
            assert_eq!(d9(1).checked_recip(mode), None);
            assert_eq!(d9(-1).checked_recip(mode), None);
            assert_eq!(d9(465_661_287).checked_recip(mode), None);
            assert_eq!(Dec32::<9>::ONE.checked_recip(mode), Some(Dec32::<9>::ONE));
            // No digit: 1 / n.
            assert_eq!(
                Dec32::<0>::from_raw(1).checked_recip(mode),
                Some(Dec32::from_raw(1))
            );
            assert_eq!(
                Dec32::<0>::from_raw(-1).checked_recip(mode),
                Some(Dec32::from_raw(-1))
            );
        }
        // 10^18 / 465661288 = 2147483644.8: the first positive value that fits.
        let d9 = Dec32::<9>::from_raw;
        assert_eq!(
            d9(465_661_288).checked_recip(Floor),
            Some(d9(2_147_483_644))
        );
        assert_eq!(d9(465_661_288).checked_recip(Ceil), Some(d9(2_147_483_645)));
        assert_eq!(
            Dec32::<0>::from_raw(2).checked_recip(NearestTiesEven),
            Some(Dec32::from_raw(0))
        );
        assert_eq!(
            Dec32::<0>::from_raw(2).checked_recip(NearestTiesAway),
            Some(Dec32::from_raw(1))
        );
    }

    #[test]
    fn hypot_known_values() {
        let modes = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        for mode in modes {
            for (a, b) in [
                (300, 400),
                (-300, 400),
                (300, -400),
                (-300, -400),
                (400, 300),
            ] {
                assert_eq!(d2(a).checked_hypot(d2(b), mode), Some(d2(500)));
            }
            assert_eq!(d2(0).checked_hypot(d2(0), mode), Some(d2(0)));
            assert_eq!(d2(-7).checked_hypot(d2(0), mode), Some(d2(7)));
            assert_eq!(d2(0).checked_hypot(d2(i32::MAX), mode), Some(d2(i32::MAX)));
            assert_eq!(d2(i32::MIN).checked_hypot(d2(0), mode), None);
            assert_eq!(d2(i32::MIN).checked_hypot(d2(i32::MIN), mode), None);
            assert_eq!(d2(i32::MAX).checked_hypot(d2(i32::MAX), mode), None);
            assert_eq!(d2(i32::MAX).checked_hypot(d2(65_536), mode), None);
        }
        // Columns follow `modes`. sqrt(2) = 1.4142, sqrt(0.0005) = 0.0224.
        for (a, b, want) in [
            (
                100,
                100,
                [
                    Some(141),
                    Some(142),
                    Some(141),
                    Some(141),
                    Some(141),
                    Some(141),
                ],
            ),
            (1, 2, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
            (
                -1,
                -1,
                [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)],
            ),
            (
                1_518_500_249,
                1_518_500_249,
                [
                    Some(2_147_483_646),
                    Some(i32::MAX),
                    Some(2_147_483_646),
                    Some(i32::MAX),
                    Some(i32::MAX),
                    Some(i32::MAX),
                ],
            ),
            (
                1_518_500_250,
                -1_518_500_249,
                [
                    Some(i32::MAX),
                    None,
                    Some(i32::MAX),
                    Some(i32::MAX),
                    Some(i32::MAX),
                    Some(i32::MAX),
                ],
            ),
            (
                i32::MAX,
                1,
                [
                    Some(i32::MAX),
                    None,
                    Some(i32::MAX),
                    Some(i32::MAX),
                    Some(i32::MAX),
                    Some(i32::MAX),
                ],
            ),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(
                    d2(a).checked_hypot(d2(b), mode),
                    want.map(d2),
                    "{a} {b} {mode:?}"
                );
            }
        }
        assert_eq!(
            Dec32::<0>::from_raw(3)
                .checked_hypot(Dec32::from_raw(4), Floor)
                .map(Dec32::raw),
            Some(5)
        );
        assert_eq!(
            Dec32::<9>::from_raw(3)
                .checked_hypot(Dec32::from_raw(4), Floor)
                .map(Dec32::raw),
            Some(5)
        );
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
        let (a, b) = (d2(1000), d2(2000));
        let w = |raw| Dec32::<3>::from_raw(raw);
        for mode in modes {
            assert_eq!(a.checked_lerp(b, w(0), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(1000), mode), Some(b));
            assert_eq!(a.checked_lerp(b, w(500), mode), Some(d2(1500)));
            assert_eq!(b.checked_lerp(a, w(250), mode), Some(d2(1750)));
            assert_eq!(a.checked_lerp(b, w(1), mode), Some(d2(1001)));
            assert_eq!(a.checked_lerp(a, w(77), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(-1), mode), None);
            assert_eq!(a.checked_lerp(b, w(1001), mode), None);
            assert_eq!(a.checked_lerp(b, w(i32::MIN), mode), None);
            assert_eq!(a.checked_lerp(b, w(i32::MAX), mode), None);
            let (lo, hi) = (d2(i32::MIN), d2(i32::MAX));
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
                    d2(0).checked_lerp(d2(1), w(t), mode),
                    Some(d2(want)),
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
                    d2(0).checked_lerp(d2(-1), w(t), mode),
                    Some(d2(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // The finest weight format: 10^9 is the value 1.
        let w9 = |raw| Dec32::<9>::from_raw(raw);
        assert_eq!(a.checked_lerp(b, w9(1_000_000_000), Floor), Some(b));
        assert_eq!(a.checked_lerp(b, w9(1_000_000_001), Floor), None);
        assert_eq!(a.checked_lerp(b, w9(500_000_000), Floor), Some(d2(1500)));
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
            Dec32::<1>::from_raw(0),
            Dec32::from_raw(10),
            Dec32::from_raw(40),
        ];
        let ys = [d2(0), d2(3), d2(-3)];
        let at = |x: i32, mode| Dec32::<1>::from_raw(x).checked_interp(&xs, &ys, mode);
        for mode in modes {
            assert_eq!(at(0, mode), Some(d2(0)));
            assert_eq!(at(10, mode), Some(d2(3)));
            assert_eq!(at(40, mode), Some(d2(-3)));
            assert_eq!(at(25, mode), Some(d2(0)));
            assert_eq!(at(-1, mode), None);
            assert_eq!(at(41, mode), None);
            assert_eq!(at(i32::MIN, mode), None);
            assert_eq!(at(i32::MAX, mode), None);
            assert_eq!(
                Dec32::<1>::from_raw(0).checked_interp(&xs[..0], &ys[..0], mode),
                None
            );
            assert_eq!(
                Dec32::<1>::from_raw(0).checked_interp(&xs, &ys[..2], mode),
                None
            );
            assert_eq!(
                Dec32::<1>::from_raw(0).checked_interp(&xs[..2], &ys, mode),
                None
            );
            assert_eq!(
                Dec32::<1>::from_raw(0).checked_interp(&xs[..1], &ys[..1], mode),
                Some(d2(0))
            );
            assert_eq!(
                Dec32::<1>::from_raw(1).checked_interp(&xs[..1], &ys[..1], mode),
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
                assert_eq!(at(x, mode), Some(d2(want)), "{x} {mode:?}");
            }
        }
        let xs = [Dec32::<1>::from_raw(i32::MIN), Dec32::from_raw(i32::MAX)];
        let ys = [d2(i32::MAX), d2(i32::MIN)];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(ys[0]));
        assert_eq!(xs[1].checked_interp(&xs, &ys, Floor), Some(ys[1]));
        assert_eq!(
            Dec32::<1>::from_raw(i32::MAX - 1).checked_interp(&xs, &ys, Floor),
            Some(d2(i32::MIN + 1))
        );
        let xs = [Dec32::<1>::from_raw(5), Dec32::from_raw(5)];
        let ys = [d2(1), d2(9)];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(d2(9)));
        // Points out of order: two adjacent entries that bracket the abscissa.
        let xs = [0, 9, 4, 10].map(Dec32::<1>::from_raw);
        let ys = [d2(0), d2(90), d2(40), d2(100)];
        assert_eq!(
            Dec32::<1>::from_raw(6).checked_interp(&xs, &ys, Floor),
            Some(d2(60))
        );
        assert_eq!(
            Dec32::<1>::from_raw(2).checked_interp(&xs, &ys, Floor),
            Some(d2(20))
        );
    }

    #[test]
    fn sqrt_known_values() {
        // Columns: Floor, Ceil, Trunc, NearestTiesAway, NearestTiesEven,
        // NearestTiesUp. Two digits: sqrt(2) = 1.4142, sqrt(3) = 1.7320,
        // sqrt(0.25) = 0.5, sqrt(0.01) = 0.1.
        let modes = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        for (raw, want) in [
            (0, [0; 6]),
            (100, [100; 6]),
            (400, [200; 6]),
            (25, [50; 6]),
            (1, [10; 6]),
            (200, [141, 142, 141, 141, 141, 141]),
            (300, [173, 174, 173, 173, 173, 173]),
            // sqrt(0.08) = 0.2828: nearer 0.28. sqrt(0.07) = 0.2646: nearer 0.26.
            (8, [28, 29, 28, 28, 28, 28]),
            (7, [26, 27, 26, 26, 26, 26]),
            // sqrt(0.03) = 0.1732: below the midpoint. sqrt(0.24) = 0.4899: above.
            (3, [17, 18, 17, 17, 17, 17]),
            (24, [48, 49, 48, 49, 49, 49]),
            // sqrt(21474836.47) = 4634.0950.
            (
                i32::MAX,
                [463_409, 463_410, 463_409, 463_410, 463_410, 463_410],
            ),
        ] {
            for (mode, want) in modes.into_iter().zip(want) {
                assert_eq!(d2(raw).checked_sqrt(mode), Some(d2(want)), "{raw} {mode:?}");
            }
        }
        for mode in modes {
            assert_eq!(d2(-1).checked_sqrt(mode), None);
            assert_eq!(d2(i32::MIN).checked_sqrt(mode), None);
            assert_eq!(
                Dec32::<0>::from_raw(144).checked_sqrt(mode).map(Dec32::raw),
                Some(12)
            );
            assert_eq!(Dec32::<9>::ONE.checked_sqrt(mode), Some(Dec32::<9>::ONE));
        }
        // The largest result: sqrt(2.147483647) with nine digits = 1.4654295093.
        let top = Dec32::<9>::from_raw(i32::MAX);
        assert_eq!(top.checked_sqrt(Floor).map(Dec32::raw), Some(1_465_429_509));
        assert_eq!(top.checked_sqrt(Ceil).map(Dec32::raw), Some(1_465_429_510));
    }

    #[test]
    fn constants() {
        assert_eq!(Dec32::<0>::SCALE, 1);
        assert_eq!(D2::SCALE, 100);
        assert_eq!(Dec32::<9>::SCALE, 1_000_000_000);
        assert_eq!(D2::ZERO.raw(), 0);
        assert_eq!(D2::ONE.raw(), 100);
        assert_eq!(Dec32::<0>::ONE.raw(), 1);
        assert_eq!(Dec32::<9>::ONE.raw(), 1_000_000_000);
        assert_eq!(D2::MIN.raw(), i32::MIN);
        assert_eq!(D2::MAX.raw(), i32::MAX);
        assert_eq!(D2::default(), D2::ZERO);
    }

    #[test]
    fn raw_round_trip() {
        for raw in [i32::MIN, -1, 0, 1, 1234, i32::MAX] {
            assert_eq!(d2(raw).raw(), raw);
        }
    }

    #[test]
    fn from_int() {
        assert_eq!(D2::checked_from_int(0), Some(D2::ZERO));
        assert_eq!(D2::checked_from_int(1), Some(D2::ONE));
        assert_eq!(D2::checked_from_int(-12), Some(d2(-1200)));
        // Largest and smallest integers that fit with two digits.
        assert_eq!(D2::checked_from_int(21_474_836), Some(d2(2_147_483_600)));
        assert_eq!(D2::checked_from_int(21_474_837), None);
        assert_eq!(D2::checked_from_int(-21_474_836), Some(d2(-2_147_483_600)));
        assert_eq!(D2::checked_from_int(-21_474_837), None);
        assert_eq!(D2::checked_from_int(i32::MAX), None);
        assert_eq!(D2::checked_from_int(i32::MIN), None);
        // D = 0 is the identity; D = 9 only holds -2..=2.
        assert_eq!(Dec32::<0>::checked_from_int(i32::MIN), Some(Dec32::MIN));
        assert_eq!(
            Dec32::<9>::checked_from_int(2),
            Some(Dec32::from_raw(2_000_000_000))
        );
        assert_eq!(Dec32::<9>::checked_from_int(3), None);
        assert_eq!(
            Dec32::<9>::checked_from_int(-2),
            Some(Dec32::from_raw(-2_000_000_000))
        );
        assert_eq!(Dec32::<9>::checked_from_int(-3), None);
    }

    #[test]
    fn add_sub() {
        assert_eq!(d2(1234).checked_add(d2(66)), Some(d2(1300)));
        assert_eq!(d2(1234).checked_sub(d2(1300)), Some(d2(-66)));
        assert_eq!(D2::MAX.checked_add(d2(1)), None);
        assert_eq!(D2::MAX.checked_add(d2(0)), Some(D2::MAX));
        assert_eq!(D2::MIN.checked_sub(d2(1)), None);
        assert_eq!(D2::MIN.checked_add(D2::MAX), Some(d2(-1)));
        assert_eq!(d2(0).checked_sub(D2::MIN), None);
        assert_eq!(d2(-1).checked_sub(D2::MIN), Some(D2::MAX));
        assert_eq!(D2::MAX.saturating_add(d2(1)), D2::MAX);
        assert_eq!(D2::MIN.saturating_sub(d2(1)), D2::MIN);
        assert_eq!(D2::MIN.saturating_add(d2(-1)), D2::MIN);
        assert_eq!(D2::MAX.saturating_sub(d2(-1)), D2::MAX);
        assert_eq!(d2(5).saturating_add(d2(-7)), d2(-2));
        assert_eq!(d2(5).saturating_sub(d2(7)), d2(-2));
    }

    #[test]
    fn neg_abs() {
        assert_eq!(d2(5).checked_neg(), Some(d2(-5)));
        assert_eq!(d2(-5).checked_neg(), Some(d2(5)));
        assert_eq!(d2(0).checked_neg(), Some(d2(0)));
        assert_eq!(D2::MAX.checked_neg(), Some(d2(i32::MIN + 1)));
        assert_eq!(D2::MIN.checked_neg(), None);
        assert_eq!(d2(-5).checked_abs(), Some(d2(5)));
        assert_eq!(d2(5).checked_abs(), Some(d2(5)));
        assert_eq!(D2::MIN.checked_abs(), None);
    }

    #[test]
    fn ordering_and_thresholds() {
        assert!(d2(-1) < d2(0));
        assert!(d2(1299) < d2(1300));
        assert!(d2(1300) >= d2(1300));
        assert!(D2::MIN < D2::MAX);
        assert_eq!(d2(7).max(d2(9)), d2(9));
        assert_eq!(d2(7).clamp(d2(8), d2(9)), d2(8));
        // Hysteresis: on above 13.00, off below 12.50.
        let (on, off) = (d2(1300), d2(1250));
        let step = |lit: bool, v: D2| if lit { v >= off } else { v > on };
        assert!(!step(false, d2(1300)));
        assert!(step(false, d2(1301)));
        assert!(step(true, d2(1250)));
        assert!(!step(true, d2(1249)));
    }

    #[test]
    fn mul_int() {
        assert_eq!(d2(1234).checked_mul_int(3), Some(d2(3702)));
        assert_eq!(d2(1234).checked_mul_int(-1), Some(d2(-1234)));
        assert_eq!(d2(1234).checked_mul_int(0), Some(d2(0)));
        assert_eq!(D2::MAX.checked_mul_int(2), None);
        assert_eq!(D2::MIN.checked_mul_int(-1), None);
        assert_eq!(D2::MIN.checked_mul_int(1), Some(D2::MIN));
        assert_eq!(d2(1_073_741_824).checked_mul_int(2), None);
        assert_eq!(d2(-1_073_741_824).checked_mul_int(2), Some(D2::MIN));
    }

    #[test]
    fn div_int() {
        // 0.05 / 2 = 0.025: a tie at two digits.
        assert_eq!(d2(5).checked_div_int(2, Floor), Some(d2(2)));
        assert_eq!(d2(5).checked_div_int(2, Trunc), Some(d2(2)));
        assert_eq!(d2(5).checked_div_int(2, NearestTiesAway), Some(d2(3)));
        assert_eq!(d2(5).checked_div_int(2, NearestTiesEven), Some(d2(2)));
        assert_eq!(d2(-5).checked_div_int(2, Floor), Some(d2(-3)));
        assert_eq!(d2(-5).checked_div_int(2, Trunc), Some(d2(-2)));
        assert_eq!(d2(-5).checked_div_int(2, NearestTiesAway), Some(d2(-3)));
        assert_eq!(d2(-5).checked_div_int(2, NearestTiesEven), Some(d2(-2)));
        // Negative divisor.
        assert_eq!(d2(7).checked_div_int(-2, Floor), Some(d2(-4)));
        assert_eq!(d2(7).checked_div_int(-2, Trunc), Some(d2(-3)));
        assert_eq!(d2(7).checked_div_int(-2, NearestTiesEven), Some(d2(-4)));
        assert_eq!(d2(1000).checked_div_int(3, NearestTiesEven), Some(d2(333)));
        assert_eq!(d2(2000).checked_div_int(3, NearestTiesEven), Some(d2(667)));
        for mode in MODES {
            assert_eq!(d2(1).checked_div_int(0, mode), None);
            assert_eq!(d2(0).checked_div_int(0, mode), None);
            assert_eq!(D2::MIN.checked_div_int(-1, mode), None);
            assert_eq!(D2::MIN.checked_div_int(1, mode), Some(D2::MIN));
            assert_eq!(D2::MAX.checked_div_int(-1, mode), Some(d2(i32::MIN + 1)));
            assert_eq!(D2::MAX.checked_div_int(i32::MIN, Trunc), Some(d2(0)));
        }
        assert_eq!(D2::MIN.checked_div_int(i32::MIN, Floor), Some(d2(1)));
        assert_eq!(D2::MAX.checked_div_int(i32::MIN, Floor), Some(d2(-1)));
    }

    #[test]
    fn round_to_int_table() {
        // (raw at D = 2, Floor, Trunc, TiesAway, TiesEven)
        let table = [
            (0, 0, 0, 0, 0),
            (49, 0, 0, 0, 0),
            (50, 0, 0, 1, 0),
            (51, 0, 0, 1, 1),
            (150, 1, 1, 2, 2),
            (250, 2, 2, 3, 2),
            (299, 2, 2, 3, 3),
            (-49, -1, 0, 0, 0),
            (-50, -1, 0, -1, 0),
            (-51, -1, 0, -1, -1),
            (-150, -2, -1, -2, -2),
            (-250, -3, -2, -3, -2),
            (-300, -3, -3, -3, -3),
            (i32::MAX, 21_474_836, 21_474_836, 21_474_836, 21_474_836),
            (i32::MIN, -21_474_837, -21_474_836, -21_474_836, -21_474_836),
        ];
        for (raw, floor, trunc, away, even) in table {
            assert_eq!(d2(raw).round_to_int(Floor), floor, "floor {raw}");
            assert_eq!(d2(raw).round_to_int(Trunc), trunc, "trunc {raw}");
            assert_eq!(d2(raw).round_to_int(NearestTiesAway), away, "away {raw}");
            assert_eq!(d2(raw).round_to_int(NearestTiesEven), even, "even {raw}");
        }
        // D = 0: every mode is the identity, extremes included.
        for raw in [i32::MIN, -1, 0, 1, i32::MAX] {
            assert_eq!(Dec32::<0>::from_raw(raw).round_to_int(Floor), raw);
            assert_eq!(Dec32::<0>::from_raw(raw).round_to_int(NearestTiesAway), raw);
        }
        // D = 9: only -3..=2 are reachable.
        assert_eq!(Dec32::<9>::MAX.round_to_int(Floor), 2);
        assert_eq!(Dec32::<9>::MIN.round_to_int(Floor), -3);
        assert_eq!(Dec32::<9>::MIN.round_to_int(Trunc), -2);
        assert_eq!(
            Dec32::<9>::from_raw(1_500_000_000).round_to_int(NearestTiesEven),
            2
        );
        assert_eq!(
            Dec32::<9>::from_raw(-1_500_000_000).round_to_int(NearestTiesAway),
            -2
        );
    }

    #[test]
    fn rescale_up_is_exact() {
        let x: Option<Dec32<4>> = d2(1234).checked_rescale(Floor);
        assert_eq!(x, Some(Dec32::from_raw(123_400)));
        let x: Option<Dec32<2>> = d2(-1234).checked_rescale(Trunc);
        assert_eq!(x, Some(d2(-1234)));
        // 21474.83 -> 5 digits is the last that fits; one more cent does not.
        let x: Option<Dec32<5>> = d2(2_147_483).checked_rescale(Floor);
        assert_eq!(x, Some(Dec32::from_raw(2_147_483_000)));
        let x: Option<Dec32<5>> = d2(2_147_484).checked_rescale(Floor);
        assert_eq!(x, None);
        let x: Option<Dec32<5>> = d2(-2_147_484).checked_rescale(Floor);
        assert_eq!(x, None);
        let x: Option<Dec32<9>> = Dec32::<0>::from_raw(2).checked_rescale(Floor);
        assert_eq!(x, Some(Dec32::from_raw(2_000_000_000)));
        let x: Option<Dec32<9>> = Dec32::<0>::from_raw(3).checked_rescale(Floor);
        assert_eq!(x, None);
        let x: Option<Dec32<9>> = Dec32::<0>::MIN.checked_rescale(Floor);
        assert_eq!(x, None);
    }

    #[test]
    fn rescale_down_rounds() {
        let cases = [
            (1250, Floor, 12),
            (1250, Trunc, 12),
            (1250, NearestTiesAway, 13),
            (1250, NearestTiesEven, 12),
            (1350, NearestTiesEven, 14),
            (-1250, Floor, -13),
            (-1250, Trunc, -12),
            (-1250, NearestTiesAway, -13),
            (-1250, NearestTiesEven, -12),
            (-1251, NearestTiesEven, -13),
        ];
        for (raw, mode, want) in cases {
            let got: Option<Dec32<0>> = d2(raw).checked_rescale(mode);
            assert_eq!(got, Some(Dec32::from_raw(want)), "{raw} {mode:?}");
        }
        let x: Option<Dec32<0>> = Dec32::<9>::MIN.checked_rescale(Floor);
        assert_eq!(x, Some(Dec32::from_raw(-3)));
        let x: Option<Dec32<1>> = d2(i32::MAX).checked_rescale(NearestTiesAway);
        assert_eq!(x, Some(Dec32::from_raw(214_748_365)));
    }

    #[test]
    fn to_fx_known_values() {
        let one: Fx32<24> = D2::ONE.saturating_to_fx(NearestTiesEven);
        assert_eq!(one.raw(), 1 << 24);
        let quarter: Fx32<24> = d2(25).saturating_to_fx(Floor);
        assert_eq!(quarter.raw(), 1 << 22);
        let minus_half: Fx32<16> = d2(-50).saturating_to_fx(Trunc);
        assert_eq!(minus_half.raw(), -(1 << 15));
        // 0.01 * 2^24 = 167772.16
        assert_eq!(d2(1).saturating_to_fx::<24>(Floor).raw(), 167_772);
        assert_eq!(d2(1).saturating_to_fx::<24>(NearestTiesEven).raw(), 167_772);
        assert_eq!(d2(-1).saturating_to_fx::<24>(Floor).raw(), -167_773);
        assert_eq!(d2(-1).saturating_to_fx::<24>(Trunc).raw(), -167_772);
        // 0.1 * 2^8 = 25.6
        assert_eq!(
            Dec32::<1>::from_raw(1).saturating_to_fx::<8>(Floor).raw(),
            25
        );
        assert_eq!(
            Dec32::<1>::from_raw(1)
                .saturating_to_fx::<8>(NearestTiesAway)
                .raw(),
            26
        );
        // 0.5 at F = 0 is a tie.
        assert_eq!(
            Dec32::<1>::from_raw(5)
                .saturating_to_fx::<0>(NearestTiesEven)
                .raw(),
            0
        );
        assert_eq!(
            Dec32::<1>::from_raw(5)
                .saturating_to_fx::<0>(NearestTiesAway)
                .raw(),
            1
        );
        assert_eq!(
            Dec32::<1>::from_raw(15)
                .saturating_to_fx::<0>(NearestTiesEven)
                .raw(),
            2
        );
        assert_eq!(
            Dec32::<1>::from_raw(-5)
                .saturating_to_fx::<0>(NearestTiesAway)
                .raw(),
            -1
        );
    }

    #[test]
    fn to_fx_saturates() {
        // Q8.24 holds [-128, 128).
        assert_eq!(
            d2(12_799).saturating_to_fx::<24>(Floor).raw(),
            2_147_315_875
        );
        assert_eq!(d2(12_800).saturating_to_fx::<24>(Floor), Fx32::MAX);
        assert_eq!(d2(-12_800).saturating_to_fx::<24>(Floor), Fx32::MIN);
        assert_eq!(d2(-12_801).saturating_to_fx::<24>(Floor), Fx32::MIN);
        assert_eq!(D2::MAX.saturating_to_fx::<24>(NearestTiesEven), Fx32::MAX);
        assert_eq!(D2::MIN.saturating_to_fx::<24>(NearestTiesEven), Fx32::MIN);
        assert_eq!(Dec32::<0>::MAX.saturating_to_fx::<30>(Trunc), Fx32::MAX);
        assert_eq!(Dec32::<0>::MIN.saturating_to_fx::<30>(Trunc), Fx32::MIN);
        // F = 0, D = 0 never saturates.
        assert_eq!(Dec32::<0>::MAX.saturating_to_fx::<0>(Floor), Fx32::MAX);
        assert_eq!(Dec32::<0>::MIN.saturating_to_fx::<0>(Floor), Fx32::MIN);
    }

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    /// The two modes added after the first four, on every rounding path.
    #[test]
    fn ceil_and_ties_up() {
        // 0.05 / 2 = 0.025 and its opposite: ties.
        assert_eq!(d2(5).checked_div_int(2, Ceil), Some(d2(3)));
        assert_eq!(d2(5).checked_div_int(2, NearestTiesUp), Some(d2(3)));
        assert_eq!(d2(-5).checked_div_int(2, Ceil), Some(d2(-2)));
        assert_eq!(d2(-5).checked_div_int(2, NearestTiesUp), Some(d2(-2)));
        assert_eq!(d2(-7).checked_div_int(-2, NearestTiesUp), Some(d2(4)));
        assert_eq!(d2(7).checked_div_int(-2, NearestTiesUp), Some(d2(-3)));
        assert_eq!(d2(7).checked_div_int(-2, Ceil), Some(d2(-3)));
        // (raw at D = 2, Ceil, TiesUp)
        for (raw, ceil, up) in [
            (0, 0, 0),
            (1, 1, 0),
            (50, 1, 1),
            (250, 3, 3),
            (300, 3, 3),
            (-1, 0, 0),
            (-50, 0, 0),
            (-51, 0, -1),
            (-99, 0, -1),
            (-150, -1, -1),
            (-250, -2, -2),
            (i32::MAX, 21_474_837, 21_474_836),
            (i32::MIN, -21_474_836, -21_474_836),
        ] {
            assert_eq!(d2(raw).round_to_int(Ceil), ceil, "ceil {raw}");
            assert_eq!(d2(raw).round_to_int(NearestTiesUp), up, "up {raw}");
        }
        for (raw, mode, want) in [
            (1250, Ceil, 13),
            (1250, NearestTiesUp, 13),
            (1201, Ceil, 13),
            (-1250, Ceil, -12),
            (-1250, NearestTiesUp, -12),
            (-1251, NearestTiesUp, -13),
        ] {
            let got: Option<Dec32<0>> = d2(raw).checked_rescale(mode);
            assert_eq!(got, Some(Dec32::from_raw(want)), "{raw} {mode:?}");
        }
        // 0.01 * 2^24 = 167772.16
        assert_eq!(d2(1).saturating_to_fx::<24>(Ceil).raw(), 167_773);
        assert_eq!(d2(1).saturating_to_fx::<24>(NearestTiesUp).raw(), 167_772);
        assert_eq!(d2(-1).saturating_to_fx::<24>(Ceil).raw(), -167_772);
        // Halves at F = 0.
        let tenth = |raw: i32, mode| Dec32::<1>::from_raw(raw).saturating_to_fx::<0>(mode).raw();
        assert_eq!(tenth(5, NearestTiesUp), 1);
        assert_eq!(tenth(-5, NearestTiesUp), 0);
        assert_eq!(tenth(-15, NearestTiesUp), -1);
        assert_eq!(tenth(-15, NearestTiesAway), -2);
        assert_eq!(tenth(-15, Ceil), -1);
        assert_eq!(tenth(15, Ceil), 2);
    }

    #[test]
    fn checked_to_fx_range() {
        // Q8.24 holds [-128, 128).
        assert_eq!(
            d2(12_799).checked_to_fx::<24>(Floor),
            Some(Fx32::from_raw(2_147_315_875))
        );
        assert_eq!(d2(-12_800).checked_to_fx::<24>(Floor), Some(Fx32::MIN));
        for mode in MODES {
            assert_eq!(d2(12_800).checked_to_fx::<24>(mode), None);
            assert_eq!(d2(-12_801).checked_to_fx::<24>(mode), None);
            assert_eq!(D2::MAX.checked_to_fx::<24>(mode), None);
            assert_eq!(D2::MIN.checked_to_fx::<24>(mode), None);
            assert_eq!(D2::ONE.checked_to_fx::<24>(mode), Some(Fx32::ONE));
            assert_eq!(Dec32::<0>::MAX.checked_to_fx::<0>(mode), Some(Fx32::MAX));
            assert_eq!(Dec32::<0>::MIN.checked_to_fx::<0>(mode), Some(Fx32::MIN));
            // Three digits into Q22.10: one unit is 1.024 lsb.
            assert_eq!(
                Dec32::<3>::from_raw(2_097_152_000).checked_to_fx::<10>(mode),
                None
            );
            assert_eq!(
                Dec32::<3>::from_raw(-2_097_152_000).checked_to_fx::<10>(mode),
                Some(Fx32::MIN)
            );
            assert_eq!(
                Dec32::<3>::from_raw(-2_097_152_001).checked_to_fx::<10>(mode),
                None
            );
        }
        // 2097151999 * 1.024 = 2147483646.976
        let top = Dec32::<3>::from_raw(2_097_151_999);
        assert_eq!(
            top.checked_to_fx::<10>(Floor),
            Some(Fx32::from_raw(i32::MAX - 1))
        );
        assert_eq!(top.checked_to_fx::<10>(Ceil), Some(Fx32::MAX));
        assert_eq!(top.checked_to_fx::<10>(NearestTiesEven), Some(Fx32::MAX));
    }

    #[test]
    fn mul_rounds_once_in_each_mode() {
        // 0.25 * 0.50 = 0.125 and 0.75 * 0.50 = 0.375: ties at two digits.
        let mul = |a: i32, b: i32, mode| d2(a).checked_mul(d2(b), mode).map(Dec32::raw);
        let cases = [
            (Floor, 12, -13, 37),
            (Ceil, 13, -12, 38),
            (Trunc, 12, -12, 37),
            (NearestTiesAway, 13, -13, 38),
            (NearestTiesEven, 12, -12, 38),
            (NearestTiesUp, 13, -12, 38),
        ];
        for (mode, pos, neg, odd) in cases {
            assert_eq!(mul(25, 50, mode), Some(pos), "{mode:?}");
            assert_eq!(mul(-25, 50, mode), Some(neg), "{mode:?}");
            assert_eq!(mul(25, -50, mode), Some(neg), "{mode:?}");
            assert_eq!(mul(75, 50, mode), Some(odd), "{mode:?}");
            // An exact product ignores the mode; one is the neutral element.
            assert_eq!(mul(1999, 300, mode), Some(5997));
            assert_eq!(D2::MAX.checked_mul(D2::ONE, mode), Some(D2::MAX));
            assert_eq!(D2::MIN.checked_mul(D2::ONE, mode), Some(D2::MIN));
            assert_eq!(mul(1999, 0, mode), Some(0));
            // The same value as the product into a named format.
            assert_eq!(
                d2(1999).checked_mul(d2(17), mode),
                d2(1999).checked_mul_to::<2, 2>(d2(17), mode)
            );
        }
        // No intermediate rounding at another scale: 19.99 * 0.17 = 3.3983.
        assert_eq!(mul(1999, 17, NearestTiesEven), Some(340));
        assert_eq!(mul(1999, 17, Floor), Some(339));
    }

    #[test]
    fn mul_range() {
        for mode in MODES {
            // 2^30 * 2.00 is one step above MAX; its opposite is MIN.
            let (big, two) = (d2(1 << 30), d2(200));
            assert_eq!(big.checked_mul(two, mode), None);
            assert_eq!(big.saturating_mul(two, mode), D2::MAX);
            assert_eq!(d2(-(1 << 30)).checked_mul(two, mode), Some(D2::MIN));
            assert_eq!(d2(-(1 << 30)).saturating_mul(two, mode), D2::MIN);
            assert_eq!(D2::MIN.checked_mul(d2(-100), mode), None);
            assert_eq!(D2::MIN.saturating_mul(d2(-100), mode), D2::MAX);
            assert_eq!(D2::MAX.saturating_mul(D2::MIN, mode), D2::MIN);
            assert_eq!(D2::MIN.saturating_mul(D2::MIN, mode), D2::MAX);
            // In range, the clamped form is the checked one.
            assert_eq!(
                Some(d2(25).saturating_mul(d2(-50), mode)),
                d2(25).checked_mul(d2(-50), mode)
            );
        }
        // MAX * 1.01 is beyond the range.
        assert_eq!(D2::MAX.checked_mul(d2(101), Floor), None);
        // 8589934.59 * 2.50 is MAX plus half a step: the mode decides
        // whether the product fits.
        let (a, b) = (d2(858_993_459), d2(250));
        for mode in [Floor, Trunc] {
            assert_eq!(a.checked_mul(b, mode), Some(D2::MAX));
        }
        for mode in [Ceil, NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(a.checked_mul(b, mode), None);
            assert_eq!(a.saturating_mul(b, mode), D2::MAX);
        }
    }

    #[test]
    fn mul_to_rounds_once() {
        // 19.99 * 0.175 = 3.49825
        let (price, rate) = (d2(1999), Dec32::<3>::from_raw(175));
        let two =
            |mode| -> Option<i32> { price.checked_mul_to::<3, 2>(rate, mode).map(Dec32::raw) };
        assert_eq!(two(Floor), Some(349));
        assert_eq!(two(Trunc), Some(349));
        assert_eq!(two(Ceil), Some(350));
        assert_eq!(two(NearestTiesAway), Some(350));
        assert_eq!(two(NearestTiesEven), Some(350));
        assert_eq!(two(NearestTiesUp), Some(350));
        let zero =
            |mode| -> Option<i32> { price.checked_mul_to::<3, 0>(rate, mode).map(Dec32::raw) };
        assert_eq!(zero(Floor), Some(3));
        assert_eq!(zero(Ceil), Some(4));
        assert_eq!(zero(NearestTiesEven), Some(3));
        for mode in MODES {
            // Exactly D + D2 digits, and more: exact, the mode is unused.
            assert_eq!(
                price.checked_mul_to::<3, 5>(rate, mode),
                Some(Dec32::from_raw(349_825))
            );
            assert_eq!(
                price.checked_mul_to::<3, 6>(rate, mode),
                Some(Dec32::from_raw(3_498_250))
            );
            assert_eq!(price.checked_mul_to::<3, 9>(rate, mode), None); // 3 498 250 000
            assert_eq!(
                D2::ONE.checked_mul_to::<2, 2>(d2(-1234), mode),
                Some(d2(-1234))
            );
            assert_eq!(
                D2::ZERO.checked_mul_to::<2, 2>(D2::MIN, mode),
                Some(D2::ZERO)
            );
        }
        // 0.05 * 0.5 = 0.025: a tie at two digits. Columns as MODES.
        let half = Dec32::<1>::from_raw(5);
        for (raw, want) in [(5, [2, 3, 2, 3, 2, 3]), (-5, [-3, -2, -2, -3, -2, -2])] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    d2(raw).checked_mul_to::<1, 2>(half, mode),
                    Some(d2(want)),
                    "{raw} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn mul_to_range() {
        for mode in MODES {
            assert_eq!(D2::MAX.checked_mul_to::<2, 2>(D2::ONE, mode), Some(D2::MAX));
            assert_eq!(D2::MIN.checked_mul_to::<2, 2>(D2::ONE, mode), Some(D2::MIN));
            assert_eq!(D2::MAX.checked_mul_to::<2, 2>(d2(101), mode), None);
            assert_eq!(D2::MIN.checked_mul_to::<2, 2>(d2(-100), mode), None);
            assert_eq!(D2::MIN.checked_mul_to::<2, 2>(D2::MIN, mode), None);
            // Integers into nine digits: only -2..=2 fit.
            let int = |a: i32, b: i32| {
                Dec32::<0>::from_raw(a).checked_mul_to::<0, 9>(Dec32::from_raw(b), mode)
            };
            assert_eq!(int(2, 1), Some(Dec32::from_raw(2_000_000_000)));
            assert_eq!(int(-2, 1), Some(Dec32::from_raw(-2_000_000_000)));
            assert_eq!(int(3, 1), None);
            assert_eq!(int(-1, 3), None);
            assert_eq!(int(i32::MIN, i32::MIN), None);
            assert_eq!(int(i32::MIN, i32::MAX), None);
            assert_eq!(int(65_536, 65_536), None);
            // 1.2 * 1.5 = 1.8 fits nine digits; 1.5 * 1.5 = 2.25 does not.
            let nine = |a: i32, b: i32| {
                Dec32::<9>::from_raw(a).checked_mul_to::<9, 9>(Dec32::from_raw(b), mode)
            };
            assert_eq!(
                nine(1_200_000_000, 1_500_000_000),
                Some(Dec32::from_raw(1_800_000_000))
            );
            assert_eq!(nine(1_500_000_000, 1_500_000_000), None);
            assert_eq!(nine(i32::MIN, i32::MIN), None);
        }
        // The largest product: 2.147483648^2 = 4.61168601842738790...
        let sq = |mode| Dec32::<9>::MIN.checked_mul_to::<9, 0>(Dec32::MIN, mode);
        assert_eq!(sq(Floor), Some(Dec32::from_raw(4)));
        assert_eq!(sq(Ceil), Some(Dec32::from_raw(5)));
        assert_eq!(sq(NearestTiesEven), Some(Dec32::from_raw(5)));
    }

    #[test]
    fn div_to_rounds_once() {
        // 123.4 / 8.75 = 14.102857...
        let (distance, fuel) = (Dec32::<1>::from_raw(1234), d2(875));
        let three =
            |mode| -> Option<i32> { distance.checked_div_to::<2, 3>(fuel, mode).map(Dec32::raw) };
        assert_eq!(three(Floor), Some(14_102));
        assert_eq!(three(Trunc), Some(14_102));
        assert_eq!(three(Ceil), Some(14_103));
        assert_eq!(three(NearestTiesAway), Some(14_103));
        assert_eq!(three(NearestTiesEven), Some(14_103));
        assert_eq!(three(NearestTiesUp), Some(14_103));
        // Integers into two digits: eighths are ties. Columns as MODES.
        for (a, b, want) in [
            (1, 8, [12, 13, 12, 13, 12, 13]),
            (-1, 8, [-13, -12, -12, -13, -12, -12]),
            (1, -8, [-13, -12, -12, -13, -12, -12]),
            (-1, -8, [12, 13, 12, 13, 12, 13]),
            (3, 8, [37, 38, 37, 38, 38, 38]),
            (-3, 8, [-38, -37, -37, -38, -38, -37]),
            (1, 3, [33, 34, 33, 33, 33, 33]),
            (-2, 3, [-67, -66, -66, -67, -67, -67]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let q: Option<D2> =
                    Dec32::<0>::from_raw(a).checked_div_to(Dec32::<0>::from_raw(b), mode);
                assert_eq!(q, Some(d2(want)), "{a} / {b} {mode:?}");
            }
        }
        // The divisor scaled up: nine digits by integers into integers.
        // 1.5 / 1 is a tie; -2.147483648 / -2147483648 is 10^-9.
        let nine = |a: i32, b: i32, mode| -> Option<i32> {
            Dec32::<9>::from_raw(a)
                .checked_div_to::<0, 0>(Dec32::from_raw(b), mode)
                .map(Dec32::raw)
        };
        for (mode, want) in MODES.into_iter().zip([1, 2, 1, 2, 2, 2]) {
            assert_eq!(nine(1_500_000_000, 1, mode), Some(want), "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip([-2, -1, -1, -2, -2, -1]) {
            assert_eq!(nine(-1_500_000_000, 1, mode), Some(want), "{mode:?}");
            assert_eq!(nine(1_500_000_000, -1, mode), Some(want), "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip([0, 1, 0, 0, 0, 0]) {
            assert_eq!(nine(i32::MIN, i32::MIN, mode), Some(want), "{mode:?}");
        }
        for mode in MODES {
            // An exact quotient is exact in every mode.
            let q: Option<D2> =
                Dec32::<0>::from_raw(1).checked_div_to(Dec32::<0>::from_raw(4), mode);
            assert_eq!(q, Some(d2(25)));
            let q: Option<Dec32<0>> = d2(-750).checked_div_to(d2(250), mode);
            assert_eq!(q, Some(Dec32::from_raw(-3)));
            assert_eq!(
                D2::ZERO.checked_div_to::<2, 2>(D2::MIN, mode),
                Some(D2::ZERO)
            );
            // The same format in and out is checked_div.
            for (a, b) in [(100, 300), (-100, 300), (1, 100), (i32::MIN, -100), (5, 0)] {
                assert_eq!(
                    d2(a).checked_div(d2(b), mode),
                    d2(a).checked_div_to::<2, 2>(d2(b), mode),
                    "{a} / {b}"
                );
            }
        }
        assert_eq!(d2(100).checked_div(d2(300), Floor), Some(d2(33)));
        assert_eq!(d2(100).checked_div(d2(300), Ceil), Some(d2(34)));
        assert_eq!(d2(-100).checked_div(d2(300), Floor), Some(d2(-34)));
    }

    #[test]
    fn div_to_range() {
        let tiny = Dec32::<9>::from_raw(1); // 10^-9
        let int = Dec32::<0>::from_raw;
        for mode in MODES {
            // No quotient by zero, whatever the dividend.
            assert_eq!(d2(5).checked_div(D2::ZERO, mode), None);
            assert_eq!(D2::ZERO.checked_div(D2::ZERO, mode), None);
            assert_eq!(D2::MIN.checked_div_to::<9, 0>(Dec32::ZERO, mode), None);
            assert_eq!(
                Dec32::<9>::MIN.checked_div_to::<0, 0>(Dec32::ZERO, mode),
                None
            );
            // The numerator needs up to 2^31 * 10^18: None, not a wrong answer.
            assert_eq!(int(i32::MAX).checked_div_to::<9, 9>(tiny, mode), None);
            assert_eq!(int(i32::MIN).checked_div_to::<9, 9>(tiny, mode), None);
            assert_eq!(
                int(i32::MIN).checked_div_to::<9, 9>(Dec32::from_raw(-1), mode),
                None
            );
            // 9 * 10^18 is within i64 and 10 * 10^18 is not: both out of range.
            assert_eq!(int(9).checked_div_to::<9, 9>(tiny, mode), None);
            assert_eq!(int(-9).checked_div_to::<9, 9>(tiny, mode), None);
            assert_eq!(int(10).checked_div_to::<9, 9>(tiny, mode), None);
            assert_eq!(int(-10).checked_div_to::<9, 9>(tiny, mode), None);
            // 19 * 10^18 wraps to a small value: it must be refused, not used.
            assert_eq!(int(19).checked_div_to::<9, 9>(Dec32::MAX, mode), None);
            // 1 / 10^-9 = 10^9 fits integers, and 3 / 10^-9 does not.
            assert_eq!(
                int(1).checked_div_to::<9, 0>(tiny, mode),
                Some(int(1_000_000_000))
            );
            assert_eq!(
                int(2).checked_div_to::<9, 0>(tiny, mode),
                Some(int(2_000_000_000))
            );
            assert_eq!(
                int(-2).checked_div_to::<9, 0>(tiny, mode),
                Some(int(-2_000_000_000))
            );
            assert_eq!(int(3).checked_div_to::<9, 0>(tiny, mode), None);
            assert_eq!(int(-3).checked_div_to::<9, 0>(tiny, mode), None);
            // Integers into nine digits: only -2..=2 fit.
            assert_eq!(
                int(2).checked_div_to::<0, 9>(int(1), mode),
                Some(Dec32::from_raw(2_000_000_000))
            );
            assert_eq!(int(3).checked_div_to::<0, 9>(int(1), mode), None);
            assert_eq!(int(3).checked_div_to::<0, 9>(int(-1), mode), None);
            // MIN / -1 in any format.
            assert_eq!(D2::MIN.checked_div(d2(-100), mode), None);
            assert_eq!(D2::MIN.checked_div(D2::ONE, mode), Some(D2::MIN));
            assert_eq!(D2::MAX.checked_div(d2(-100), mode), Some(d2(-i32::MAX)));
            assert_eq!(D2::MIN.checked_div_to::<0, 2>(int(-1), mode), None);
        }
        // The rounding decides the range. 8589934590 / 4 = 2147483647.5, and
        // -15032385540 / 7 = -2147483648.57. Columns as MODES.
        let one = |a: i32, b: i32, mode| -> Option<i32> {
            int(a).checked_div_to::<0, 1>(int(b), mode).map(Dec32::raw)
        };
        let (max, min) = (Some(i32::MAX), Some(i32::MIN));
        for (mode, want) in MODES.into_iter().zip([max, None, max, None, None, None]) {
            assert_eq!(one(858_993_459, 4, mode), want, "{mode:?}");
        }
        for (mode, want) in MODES.into_iter().zip([None, min, min, None, None, None]) {
            assert_eq!(one(-1_503_238_554, 7, mode), want, "{mode:?}");
            assert_eq!(one(1_503_238_554, -7, mode), want, "{mode:?}");
        }
    }

    /// Values from an independent high-precision computation, one column
    /// per mode in the order of `MODES`. None of these results is within
    /// 2^-18 of a rounding boundary, except the exact ones.
    #[test]
    fn exp_known_values() {
        macro_rules! table {
            ($t:ty, $f:ident, $rows:expr) => {
                for (raw, want) in $rows {
                    for (mode, w) in MODES.into_iter().zip(want) {
                        let got = <$t>::from_raw(raw).$f(mode).map(|x| x.raw());
                        assert_eq!(got, w, "{} {} {:?}", stringify!($t::$f), raw, mode);
                    }
                }
            };
        }
        table!(
            Dec32<4>,
            checked_exp,
            [
                (
                    1,
                    [
                        Some(10_001),
                        Some(10_002),
                        Some(10_001),
                        Some(10_001),
                        Some(10_001),
                        Some(10_001)
                    ]
                ),
                (
                    -1,
                    [
                        Some(9_999),
                        Some(10_000),
                        Some(9_999),
                        Some(9_999),
                        Some(9_999),
                        Some(9_999)
                    ]
                ),
                (
                    10_000,
                    [
                        Some(27_182),
                        Some(27_183),
                        Some(27_182),
                        Some(27_183),
                        Some(27_183),
                        Some(27_183)
                    ]
                ),
                (
                    -10_000,
                    [
                        Some(3_678),
                        Some(3_679),
                        Some(3_678),
                        Some(3_679),
                        Some(3_679),
                        Some(3_679)
                    ]
                ),
                (
                    5_000,
                    [
                        Some(16_487),
                        Some(16_488),
                        Some(16_487),
                        Some(16_487),
                        Some(16_487),
                        Some(16_487)
                    ]
                ),
                (
                    100_000,
                    [
                        Some(220_264_657),
                        Some(220_264_658),
                        Some(220_264_657),
                        Some(220_264_658),
                        Some(220_264_658),
                        Some(220_264_658)
                    ]
                ),
                (
                    -100_000,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (122_776, [None, None, None, None, None, None]),
                (122_777, [None, None, None, None, None, None]),
                (
                    -99_035,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    31_416,
                    [
                        Some(231_408),
                        Some(231_409),
                        Some(231_408),
                        Some(231_409),
                        Some(231_409),
                        Some(231_409)
                    ]
                ),
            ]
        );
        table!(
            Dec32<4>,
            checked_exp2,
            [
                (
                    1,
                    [
                        Some(10_000),
                        Some(10_001),
                        Some(10_000),
                        Some(10_001),
                        Some(10_001),
                        Some(10_001)
                    ]
                ),
                (
                    -1,
                    [
                        Some(9_999),
                        Some(10_000),
                        Some(9_999),
                        Some(9_999),
                        Some(9_999),
                        Some(9_999)
                    ]
                ),
                (
                    5_000,
                    [
                        Some(14_142),
                        Some(14_143),
                        Some(14_142),
                        Some(14_142),
                        Some(14_142),
                        Some(14_142)
                    ]
                ),
                (
                    -5_000,
                    [
                        Some(7_071),
                        Some(7_072),
                        Some(7_071),
                        Some(7_071),
                        Some(7_071),
                        Some(7_071)
                    ]
                ),
                (
                    170_000,
                    [
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000)
                    ]
                ),
                (177_123, [None, None, None, None, None, None]),
                (177_124, [None, None, None, None, None, None]),
                (
                    -40_000,
                    [
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625)
                    ]
                ),
                (
                    -50_000,
                    [
                        Some(312),
                        Some(313),
                        Some(312),
                        Some(313),
                        Some(312),
                        Some(313)
                    ]
                ),
                (
                    -140_000,
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    -150_000,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    12_345,
                    [
                        Some(23_529),
                        Some(23_530),
                        Some(23_529),
                        Some(23_530),
                        Some(23_530),
                        Some(23_530)
                    ]
                ),
            ]
        );
        table!(
            Dec32<4>,
            checked_exp10,
            [
                (
                    1,
                    [
                        Some(10_002),
                        Some(10_003),
                        Some(10_002),
                        Some(10_002),
                        Some(10_002),
                        Some(10_002)
                    ]
                ),
                (
                    -1,
                    [
                        Some(9_997),
                        Some(9_998),
                        Some(9_997),
                        Some(9_998),
                        Some(9_998),
                        Some(9_998)
                    ]
                ),
                (
                    5_000,
                    [
                        Some(31_622),
                        Some(31_623),
                        Some(31_622),
                        Some(31_623),
                        Some(31_623),
                        Some(31_623)
                    ]
                ),
                (
                    -10_000,
                    [
                        Some(1_000),
                        Some(1_000),
                        Some(1_000),
                        Some(1_000),
                        Some(1_000),
                        Some(1_000)
                    ]
                ),
                (
                    -50_000,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    50_000,
                    [
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000)
                    ]
                ),
                (
                    53_318,
                    [
                        Some(2_146_841_589),
                        Some(2_146_841_590),
                        Some(2_146_841_589),
                        Some(2_146_841_589),
                        Some(2_146_841_589),
                        Some(2_146_841_589)
                    ]
                ),
                (
                    53_319,
                    [
                        Some(2_147_335_974),
                        Some(2_147_335_975),
                        Some(2_147_335_974),
                        Some(2_147_335_975),
                        Some(2_147_335_975),
                        Some(2_147_335_975)
                    ]
                ),
                (60_000, [None, None, None, None, None, None]),
                (
                    -12_345,
                    [
                        Some(582),
                        Some(583),
                        Some(582),
                        Some(583),
                        Some(583),
                        Some(583)
                    ]
                ),
            ]
        );
        table!(
            Dec32<9>,
            checked_exp,
            [
                (
                    500_000_000,
                    [
                        Some(1_648_721_270),
                        Some(1_648_721_271),
                        Some(1_648_721_270),
                        Some(1_648_721_271),
                        Some(1_648_721_271),
                        Some(1_648_721_271)
                    ]
                ),
                (
                    -1_000_000_000,
                    [
                        Some(367_879_441),
                        Some(367_879_442),
                        Some(367_879_441),
                        Some(367_879_441),
                        Some(367_879_441),
                        Some(367_879_441)
                    ]
                ),
                (
                    764_204_094,
                    [
                        Some(2_147_284_657),
                        Some(2_147_284_658),
                        Some(2_147_284_657),
                        Some(2_147_284_658),
                        Some(2_147_284_658),
                        Some(2_147_284_658)
                    ]
                ),
                (
                    764_204_095,
                    [
                        Some(2_147_284_659),
                        Some(2_147_284_660),
                        Some(2_147_284_659),
                        Some(2_147_284_660),
                        Some(2_147_284_660),
                        Some(2_147_284_660)
                    ]
                ),
                (
                    -2_147_483_648,
                    [
                        Some(116_777_642),
                        Some(116_777_643),
                        Some(116_777_642),
                        Some(116_777_642),
                        Some(116_777_642),
                        Some(116_777_642)
                    ]
                ),
                (2_147_483_647, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Dec32<0>,
            checked_exp,
            [
                (0, [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]),
                (1, [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]),
                (-1, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
                (2, [Some(7), Some(8), Some(7), Some(7), Some(7), Some(7)]),
                (
                    9,
                    [
                        Some(8_103),
                        Some(8_104),
                        Some(8_103),
                        Some(8_103),
                        Some(8_103),
                        Some(8_103)
                    ]
                ),
                (
                    10,
                    [
                        Some(22_026),
                        Some(22_027),
                        Some(22_026),
                        Some(22_026),
                        Some(22_026),
                        Some(22_026)
                    ]
                ),
                (
                    21,
                    [
                        Some(1_318_815_734),
                        Some(1_318_815_735),
                        Some(1_318_815_734),
                        Some(1_318_815_734),
                        Some(1_318_815_734),
                        Some(1_318_815_734)
                    ]
                ),
                (22, [None, None, None, None, None, None]),
                (30, [None, None, None, None, None, None]),
                (31, [None, None, None, None, None, None]),
                (-2, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
            ]
        );
        table!(
            Dec32<0>,
            checked_exp2,
            [
                (0, [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]),
                (1, [Some(2), Some(2), Some(2), Some(2), Some(2), Some(2)]),
                (-1, [Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)]),
                (2, [Some(4), Some(4), Some(4), Some(4), Some(4), Some(4)]),
                (
                    9,
                    [
                        Some(512),
                        Some(512),
                        Some(512),
                        Some(512),
                        Some(512),
                        Some(512)
                    ]
                ),
                (
                    10,
                    [
                        Some(1_024),
                        Some(1_024),
                        Some(1_024),
                        Some(1_024),
                        Some(1_024),
                        Some(1_024)
                    ]
                ),
                (
                    21,
                    [
                        Some(2_097_152),
                        Some(2_097_152),
                        Some(2_097_152),
                        Some(2_097_152),
                        Some(2_097_152),
                        Some(2_097_152)
                    ]
                ),
                (
                    22,
                    [
                        Some(4_194_304),
                        Some(4_194_304),
                        Some(4_194_304),
                        Some(4_194_304),
                        Some(4_194_304),
                        Some(4_194_304)
                    ]
                ),
                (
                    30,
                    [
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824)
                    ]
                ),
                (31, [None, None, None, None, None, None]),
                (-2, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
                (-31, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
            ]
        );
        table!(
            Dec32<0>,
            checked_exp10,
            [
                (0, [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]),
                (
                    1,
                    [Some(10), Some(10), Some(10), Some(10), Some(10), Some(10)]
                ),
                (-1, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
                (
                    2,
                    [
                        Some(100),
                        Some(100),
                        Some(100),
                        Some(100),
                        Some(100),
                        Some(100)
                    ]
                ),
                (
                    9,
                    [
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000)
                    ]
                ),
                (10, [None, None, None, None, None, None]),
                (21, [None, None, None, None, None, None]),
                (22, [None, None, None, None, None, None]),
                (30, [None, None, None, None, None, None]),
                (31, [None, None, None, None, None, None]),
                (-2, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
            ]
        );
        // e^x for x one step from zero in Dec32<9> is 10^9 ± 1 + 5e-10: the
        // true value is closer to a representable value than the error
        // bound, so a directed mode steps one value outward.
        let one = 1_000_000_000;
        table!(
            Dec32<9>,
            checked_exp,
            [
                (
                    1,
                    [
                        Some(one),
                        Some(one + 2),
                        Some(one),
                        Some(one + 1),
                        Some(one + 1),
                        Some(one + 1)
                    ]
                ),
                (
                    -1,
                    [
                        Some(one - 2),
                        Some(one),
                        Some(one - 2),
                        Some(one - 1),
                        Some(one - 1),
                        Some(one - 1)
                    ]
                ),
            ]
        );
        for mode in MODES {
            // Exact points.
            assert_eq!(Dec32::<4>::ZERO.checked_exp(mode), Some(Dec32::<4>::ONE));
            assert_eq!(Dec32::<4>::ZERO.checked_exp2(mode), Some(Dec32::<4>::ONE));
            assert_eq!(Dec32::<4>::ZERO.checked_exp10(mode), Some(Dec32::<4>::ONE));
            assert_eq!(
                Dec32::<4>::from_raw(-40_000).checked_exp2(mode),
                Some(Dec32::from_raw(625))
            );
            assert_eq!(
                Dec32::<4>::from_raw(-40_000).checked_exp10(mode),
                Some(Dec32::from_raw(1))
            );
            assert_eq!(
                Dec32::<4>::from_raw(50_000).checked_exp10(mode),
                Some(Dec32::from_raw(one))
            );
            assert_eq!(Dec32::<4>::from_raw(60_000).checked_exp10(mode), None);
            assert_eq!(Dec32::<9>::ZERO.checked_exp(mode), Some(Dec32::<9>::ONE));
            assert_eq!(
                Dec32::<0>::from_raw(30).checked_exp2(mode),
                Some(Dec32::from_raw(1 << 30))
            );
            assert_eq!(
                Dec32::<0>::from_raw(9).checked_exp10(mode),
                Some(Dec32::from_raw(one))
            );
            // Far below and far above the range.
            let zero_or_one = Some(Dec32::<4>::from_raw((mode == Ceil) as i32));
            assert_eq!(Dec32::<4>::MIN.checked_exp(mode), zero_or_one);
            assert_eq!(Dec32::<4>::MIN.checked_exp2(mode), zero_or_one);
            assert_eq!(Dec32::<4>::MIN.checked_exp10(mode), zero_or_one);
            assert_eq!(Dec32::<4>::MAX.checked_exp(mode), None);
            assert_eq!(Dec32::<4>::MAX.checked_exp2(mode), None);
            assert_eq!(Dec32::<4>::MAX.checked_exp10(mode), None);
        }
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    /// Values computed with an arbitrary-precision library (mpmath), one
    /// per mode in the order of `MODES`. None of these results is within
    /// 2^-18 of a rounding boundary.
    #[test]
    fn log_known_values() {
        macro_rules! table {
            ($t:ty, $f:ident, $rows:expr) => {
                for (raw, want) in $rows {
                    for (mode, w) in MODES.into_iter().zip(want) {
                        let got = <$t>::from_raw(raw).$f(mode).map(|x| x.raw());
                        assert_eq!(got, w, "{} {} {:?}", stringify!($t::$f), raw, mode);
                    }
                }
            };
        }
        // The edge of the range, where the modes differ: -2^31 + 0.93
        // steps in Fx32<30>, -2^31 - 0.14 in Dec32<9>.
        table!(
            Dec32<9>,
            checked_ln,
            [(
                116_777_642,
                [
                    None,
                    Some(i32::MIN),
                    Some(i32::MIN),
                    Some(i32::MIN),
                    Some(i32::MIN),
                    Some(i32::MIN)
                ]
            )]
        );
        table!(
            Dec32<4>,
            checked_ln,
            [
                (
                    1,
                    [
                        Some(-92_104),
                        Some(-92_103),
                        Some(-92_103),
                        Some(-92_103),
                        Some(-92_103),
                        Some(-92_103)
                    ]
                ),
                (
                    2,
                    [
                        Some(-85_172),
                        Some(-85_171),
                        Some(-85_171),
                        Some(-85_172),
                        Some(-85_172),
                        Some(-85_172)
                    ]
                ),
                (
                    9_999,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    10_001,
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    20_000,
                    [
                        Some(6_931),
                        Some(6_932),
                        Some(6_931),
                        Some(6_931),
                        Some(6_931),
                        Some(6_931)
                    ]
                ),
                (
                    27_183,
                    [
                        Some(10_000),
                        Some(10_001),
                        Some(10_000),
                        Some(10_000),
                        Some(10_000),
                        Some(10_000)
                    ]
                ),
                (
                    5_000,
                    [
                        Some(-6_932),
                        Some(-6_931),
                        Some(-6_931),
                        Some(-6_931),
                        Some(-6_931),
                        Some(-6_931)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(122_772),
                        Some(122_773),
                        Some(122_772),
                        Some(122_772),
                        Some(122_772),
                        Some(122_772)
                    ]
                ),
                (
                    100_000,
                    [
                        Some(23_025),
                        Some(23_026),
                        Some(23_025),
                        Some(23_026),
                        Some(23_026),
                        Some(23_026)
                    ]
                ),
            ]
        );
        table!(
            Dec32<4>,
            checked_log2,
            [
                (
                    1,
                    [
                        Some(-132_878),
                        Some(-132_877),
                        Some(-132_877),
                        Some(-132_877),
                        Some(-132_877),
                        Some(-132_877)
                    ]
                ),
                (
                    3,
                    [
                        Some(-117_028),
                        Some(-117_027),
                        Some(-117_027),
                        Some(-117_027),
                        Some(-117_027),
                        Some(-117_027)
                    ]
                ),
                (
                    9_999,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    10_001,
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    30_000,
                    [
                        Some(15_849),
                        Some(15_850),
                        Some(15_849),
                        Some(15_850),
                        Some(15_850),
                        Some(15_850)
                    ]
                ),
                (
                    100_000,
                    [
                        Some(33_219),
                        Some(33_220),
                        Some(33_219),
                        Some(33_219),
                        Some(33_219),
                        Some(33_219)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(177_122),
                        Some(177_123),
                        Some(177_122),
                        Some(177_123),
                        Some(177_123),
                        Some(177_123)
                    ]
                ),
                (
                    7,
                    [
                        Some(-104_804),
                        Some(-104_803),
                        Some(-104_803),
                        Some(-104_804),
                        Some(-104_804),
                        Some(-104_804)
                    ]
                ),
            ]
        );
        table!(
            Dec32<4>,
            checked_log10,
            [
                (
                    2,
                    [
                        Some(-36_990),
                        Some(-36_989),
                        Some(-36_989),
                        Some(-36_990),
                        Some(-36_990),
                        Some(-36_990)
                    ]
                ),
                (
                    3,
                    [
                        Some(-35_229),
                        Some(-35_228),
                        Some(-35_228),
                        Some(-35_229),
                        Some(-35_229),
                        Some(-35_229)
                    ]
                ),
                (
                    9_999,
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    10_001,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    20_000,
                    [
                        Some(3_010),
                        Some(3_011),
                        Some(3_010),
                        Some(3_010),
                        Some(3_010),
                        Some(3_010)
                    ]
                ),
                (
                    5_000,
                    [
                        Some(-3_011),
                        Some(-3_010),
                        Some(-3_010),
                        Some(-3_010),
                        Some(-3_010),
                        Some(-3_010)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(53_319),
                        Some(53_320),
                        Some(53_319),
                        Some(53_319),
                        Some(53_319),
                        Some(53_319)
                    ]
                ),
            ]
        );
        table!(
            Dec32<9>,
            checked_ln,
            [
                (1, [None, None, None, None, None, None]),
                (
                    2_147_483_647,
                    [
                        Some(764_296_759),
                        Some(764_296_760),
                        Some(764_296_759),
                        Some(764_296_760),
                        Some(764_296_760),
                        Some(764_296_760)
                    ]
                ),
                (
                    500_000_000,
                    [
                        Some(-693_147_181),
                        Some(-693_147_180),
                        Some(-693_147_180),
                        Some(-693_147_181),
                        Some(-693_147_181),
                        Some(-693_147_181)
                    ]
                ),
                (
                    367_879_441,
                    [
                        Some(-1_000_000_001),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000)
                    ]
                ),
                (3, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Dec32<9>,
            checked_log2,
            [
                (
                    999_999_999,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    1_000_000_001,
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    2_147_483_647,
                    [
                        Some(1_102_647_145),
                        Some(1_102_647_146),
                        Some(1_102_647_145),
                        Some(1_102_647_145),
                        Some(1_102_647_145),
                        Some(1_102_647_145)
                    ]
                ),
                (
                    707_106_781,
                    [
                        Some(-500_000_001),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000)
                    ]
                ),
                (3, [None, None, None, None, None, None]),
                (
                    1_414_213_562,
                    [
                        Some(499_999_999),
                        Some(500_000_000),
                        Some(499_999_999),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000)
                    ]
                ),
            ]
        );
        table!(
            Dec32<9>,
            checked_log10,
            [
                (
                    999_999_999,
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    1_000_000_001,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    2_147_483_647,
                    [
                        Some(331_929_865),
                        Some(331_929_866),
                        Some(331_929_865),
                        Some(331_929_865),
                        Some(331_929_865),
                        Some(331_929_865)
                    ]
                ),
                (2, [None, None, None, None, None, None]),
                (
                    316_227_766,
                    [
                        Some(-500_000_001),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000),
                        Some(-500_000_000)
                    ]
                ),
                (7, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Dec32<0>,
            checked_ln,
            [
                (2, [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]),
                (3, [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]),
                (7, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
                (8, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
                (20, [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]),
                (21, [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]),
                (
                    2_147_483_647,
                    [Some(21), Some(22), Some(21), Some(21), Some(21), Some(21)]
                ),
            ]
        );
        table!(
            Dec32<0>,
            checked_log2,
            [
                (3, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
                (5, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
                (
                    1_000,
                    [Some(9), Some(10), Some(9), Some(10), Some(10), Some(10)]
                ),
            ]
        );
        table!(
            Dec32<0>,
            checked_log10,
            [
                (2, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
                (3, [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]),
                (4, [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]),
                (31, [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]),
                (32, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
                (99, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
                (101, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
                (
                    2_147_483_647,
                    [Some(9), Some(10), Some(9), Some(9), Some(9), Some(9)]
                ),
            ]
        );
        table!(
            Dec32<2>,
            checked_ln,
            [
                (
                    1,
                    [
                        Some(-461),
                        Some(-460),
                        Some(-460),
                        Some(-461),
                        Some(-461),
                        Some(-461)
                    ]
                ),
                (
                    50,
                    [
                        Some(-70),
                        Some(-69),
                        Some(-69),
                        Some(-69),
                        Some(-69),
                        Some(-69)
                    ]
                ),
                (
                    99,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (101, [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]),
                (
                    272,
                    [
                        Some(100),
                        Some(101),
                        Some(100),
                        Some(100),
                        Some(100),
                        Some(100)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(1_688),
                        Some(1_689),
                        Some(1_688),
                        Some(1_688),
                        Some(1_688),
                        Some(1_688)
                    ]
                ),
            ]
        );
    }
}

#[cfg(test)]
mod powi_tests {
    use super::*;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    /// Values from an independent computation with 600 bits, one per mode
    /// in the order of `MODES`: no result here is within 10^-6 of a value
    /// of the format or of a tie, zero excepted, so each is the correctly
    /// rounded one. The rows are `(raw, raw exponent)`. (Exact results are
    /// in `src/pow.rs`.)
    #[test]
    fn pow_known_values() {
        macro_rules! table {
            ($t:ty, $rows:expr) => {
                for ((raw, exp), want) in $rows {
                    for (mode, w) in MODES.into_iter().zip(want) {
                        let got = <$t>::from_raw(raw)
                            .checked_pow(<$t>::from_raw(exp), mode)
                            .map(|x| x.raw());
                        assert_eq!(got, w, "{} {}^{} {:?}", stringify!($t), raw, exp, mode);
                    }
                }
            };
        }
        table!(
            Dec32<4>,
            [
                (
                    (20000, 5000),
                    [
                        Some(14142),
                        Some(14143),
                        Some(14142),
                        Some(14142),
                        Some(14142),
                        Some(14142)
                    ]
                ),
                (
                    (100000, 5000),
                    [
                        Some(31622),
                        Some(31623),
                        Some(31622),
                        Some(31623),
                        Some(31623),
                        Some(31623)
                    ]
                ),
                (
                    (20000, 3333),
                    [
                        Some(12598),
                        Some(12599),
                        Some(12598),
                        Some(12599),
                        Some(12599),
                        Some(12599)
                    ]
                ),
                (
                    (10500, 105000),
                    [
                        Some(16691),
                        Some(16692),
                        Some(16691),
                        Some(16691),
                        Some(16691),
                        Some(16691)
                    ]
                ),
                (
                    (5000, 5000),
                    [
                        Some(7071),
                        Some(7072),
                        Some(7071),
                        Some(7071),
                        Some(7071),
                        Some(7071)
                    ]
                ),
                (
                    (30000, -5000),
                    [
                        Some(5773),
                        Some(5774),
                        Some(5773),
                        Some(5774),
                        Some(5774),
                        Some(5774)
                    ]
                ),
                (
                    (2000000000, 5000),
                    [
                        Some(4472135),
                        Some(4472136),
                        Some(4472135),
                        Some(4472136),
                        Some(4472136),
                        Some(4472136)
                    ]
                ),
                ((10001, 2147483647), [None, None, None, None, None, None]),
                ((9999, -2147483648), [None, None, None, None, None, None]),
                (
                    (9999, 2147483647),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (20000, 105000),
                    [
                        Some(14481546),
                        Some(14481547),
                        Some(14481546),
                        Some(14481547),
                        Some(14481547),
                        Some(14481547)
                    ]
                ),
                ((2147483647, 10001), [None, None, None, None, None, None]),
                (
                    (2140000000, 10001),
                    [
                        Some(2142628191),
                        Some(2142628192),
                        Some(2142628191),
                        Some(2142628191),
                        Some(2142628191),
                        Some(2142628191)
                    ]
                ),
                (
                    (2147483647, 9999),
                    [
                        Some(2144848751),
                        Some(2144848752),
                        Some(2144848751),
                        Some(2144848751),
                        Some(2144848751),
                        Some(2144848751)
                    ]
                ),
                (
                    (1, 1),
                    [
                        Some(9990),
                        Some(9991),
                        Some(9990),
                        Some(9991),
                        Some(9991),
                        Some(9991)
                    ]
                ),
                (
                    (2147483647, 1),
                    [
                        Some(10012),
                        Some(10013),
                        Some(10012),
                        Some(10012),
                        Some(10012),
                        Some(10012)
                    ]
                ),
                (
                    (2147483647, -1),
                    [
                        Some(9987),
                        Some(9988),
                        Some(9987),
                        Some(9988),
                        Some(9988),
                        Some(9988)
                    ]
                ),
                (
                    (3, -1),
                    [
                        Some(10008),
                        Some(10009),
                        Some(10008),
                        Some(10008),
                        Some(10008),
                        Some(10008)
                    ]
                ),
                (
                    (20000, 175000),
                    [
                        Some(1853638000),
                        Some(1853638001),
                        Some(1853638000),
                        Some(1853638000),
                        Some(1853638000),
                        Some(1853638000)
                    ]
                ),
                (
                    (20000, 176000),
                    [
                        Some(1986680018),
                        Some(1986680019),
                        Some(1986680018),
                        Some(1986680018),
                        Some(1986680018),
                        Some(1986680018)
                    ]
                ),
            ]
        );
        table!(
            Dec32<9>,
            [
                (
                    (2000000000, 500000000),
                    [
                        Some(1414213562),
                        Some(1414213563),
                        Some(1414213562),
                        Some(1414213562),
                        Some(1414213562),
                        Some(1414213562)
                    ]
                ),
                (
                    (1500000000, 1500000000),
                    [
                        Some(1837117307),
                        Some(1837117308),
                        Some(1837117307),
                        Some(1837117307),
                        Some(1837117307),
                        Some(1837117307)
                    ]
                ),
                (
                    (1, 500000000),
                    [
                        Some(31622),
                        Some(31623),
                        Some(31622),
                        Some(31623),
                        Some(31623),
                        Some(31623)
                    ]
                ),
                (
                    (2000000000, 1100000000),
                    [
                        Some(2143546925),
                        Some(2143546926),
                        Some(2143546925),
                        Some(2143546925),
                        Some(2143546925),
                        Some(2143546925)
                    ]
                ),
                (
                    (2000000000, 1110000000),
                    [None, None, None, None, None, None]
                ),
                (
                    (2147483647, 1),
                    [
                        Some(1000000000),
                        Some(1000000001),
                        Some(1000000000),
                        Some(1000000001),
                        Some(1000000001),
                        Some(1000000001)
                    ]
                ),
                (
                    (1, 1),
                    [
                        Some(999999979),
                        Some(999999980),
                        Some(999999979),
                        Some(999999979),
                        Some(999999979),
                        Some(999999979)
                    ]
                ),
                (
                    (500000000, 2147483647),
                    [
                        Some(225705949),
                        Some(225705950),
                        Some(225705949),
                        Some(225705950),
                        Some(225705950),
                        Some(225705950)
                    ]
                ),
                (
                    (500000000, -2147483647),
                    [None, None, None, None, None, None]
                ),
                (
                    (1000012345, 2147483647),
                    [
                        Some(1000026510),
                        Some(1000026511),
                        Some(1000026510),
                        Some(1000026511),
                        Some(1000026511),
                        Some(1000026511)
                    ]
                ),
                (
                    (999999000, -2147483648),
                    [
                        Some(1000002147),
                        Some(1000002148),
                        Some(1000002147),
                        Some(1000002147),
                        Some(1000002147),
                        Some(1000002147)
                    ]
                ),
                (
                    (1500000000, -1000000001),
                    [
                        Some(666666666),
                        Some(666666667),
                        Some(666666666),
                        Some(666666666),
                        Some(666666666),
                        Some(666666666)
                    ]
                ),
            ]
        );
        table!(
            Dec32<1>,
            [
                (
                    (20, 5),
                    [Some(14), Some(15), Some(14), Some(14), Some(14), Some(14)]
                ),
                (
                    (20, -5),
                    [Some(7), Some(8), Some(7), Some(7), Some(7), Some(7)]
                ),
                (
                    (25, 15),
                    [Some(39), Some(40), Some(39), Some(40), Some(40), Some(40)]
                ),
                (
                    (2147483647, 5),
                    [
                        Some(146542),
                        Some(146543),
                        Some(146542),
                        Some(146543),
                        Some(146543),
                        Some(146543)
                    ]
                ),
                (
                    (15, 25),
                    [Some(27), Some(28), Some(27), Some(28), Some(28), Some(28)]
                ),
                (
                    (1, 5),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (1, -5),
                    [Some(31), Some(32), Some(31), Some(32), Some(32), Some(32)]
                ),
                (
                    (1, 1),
                    [Some(7), Some(8), Some(7), Some(8), Some(8), Some(8)]
                ),
                (
                    (1, 3),
                    [Some(5), Some(6), Some(5), Some(5), Some(5), Some(5)]
                ),
                ((2147483647, 15), [None, None, None, None, None, None]),
                (
                    (1001, 25),
                    [
                        Some(1002501),
                        Some(1002502),
                        Some(1002501),
                        Some(1002502),
                        Some(1002502),
                        Some(1002502)
                    ]
                ),
                (
                    (3, 87),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3, 89),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                ((3, -177), [None, None, None, None, None, None]),
                ((3, -179), [None, None, None, None, None, None]),
            ]
        );
    }

    /// `checked_atan2(y, x)` for the rows `(y, x)`, one result per mode in
    /// the order of `MODES`, from an independent computation with 700
    /// bits. None of these results is within 2^-20 of a rounding boundary.
    #[test]
    fn atan2_known_values() {
        macro_rules! table {
            ($t:ty, $rows:expr) => {
                for ((y, x), want) in $rows {
                    for (mode, w) in MODES.into_iter().zip(want) {
                        let got = <$t>::from_raw(y)
                            .checked_atan2(<$t>::from_raw(x), mode)
                            .map(|v| v.raw());
                        assert_eq!(got, w, "{} {} {} {:?}", stringify!($t), y, x, mode);
                    }
                }
            };
        }
        table!(
            Dec32<0>,
            [
                (
                    (1, 1),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-1, 1),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (1, -1),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (-1, -1),
                    [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (1, 0),
                    [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]
                ),
                (
                    (-1, 0),
                    [Some(-2), Some(-1), Some(-1), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (0, -1),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (3, 4),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-4, 3),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (1, 1),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (1, 1),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-1, 1),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (1, i32::MIN),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (-1, i32::MIN),
                    [Some(-4), Some(-3), Some(-3), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (i32::MAX, 1),
                    [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]
                ),
                (
                    (3001, 128000),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-3000, 128001),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (63001, 128000),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-63000, 128001),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (127001, 128000),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-127000, 128001),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (-138573537, -1743217932),
                    [Some(-4), Some(-3), Some(-3), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (62196, -365764),
                    [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]
                ),
                (
                    (1427838997, 67023227),
                    [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]
                ),
                (
                    (23361, 718385),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-1306766698, -779426734),
                    [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (30396, -966859),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (-177507703, 872528517),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (35217, 341826),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1979012333, 1616592403),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-43500, 65281),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (-979594148, -1367726359),
                    [Some(-3), Some(-2), Some(-2), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (-31574, 722486),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1915562114, -403950998),
                    [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]
                ),
                (
                    (64123, 323164),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-1763246397, 808336781),
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (45958, -744850),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (-1028421803, -1192248597),
                    [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (3788, -538224),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (-198541213, 227908657),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (4681, -506568),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
            ]
        );
        table!(
            Dec32<2>,
            [
                (
                    (1, 1),
                    [Some(78), Some(79), Some(78), Some(79), Some(79), Some(79)]
                ),
                (
                    (-1, 1),
                    [
                        Some(-79),
                        Some(-78),
                        Some(-78),
                        Some(-79),
                        Some(-79),
                        Some(-79)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(235),
                        Some(236),
                        Some(235),
                        Some(236),
                        Some(236),
                        Some(236)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-236),
                        Some(-235),
                        Some(-235),
                        Some(-236),
                        Some(-236),
                        Some(-236)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(157),
                        Some(158),
                        Some(157),
                        Some(157),
                        Some(157),
                        Some(157)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-158),
                        Some(-157),
                        Some(-157),
                        Some(-157),
                        Some(-157),
                        Some(-157)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(314),
                        Some(315),
                        Some(314),
                        Some(314),
                        Some(314),
                        Some(314)
                    ]
                ),
                (
                    (3, 4),
                    [Some(64), Some(65), Some(64), Some(64), Some(64), Some(64)]
                ),
                (
                    (-4, 3),
                    [
                        Some(-93),
                        Some(-92),
                        Some(-92),
                        Some(-93),
                        Some(-93),
                        Some(-93)
                    ]
                ),
                (
                    (100, 1),
                    [
                        Some(156),
                        Some(157),
                        Some(156),
                        Some(156),
                        Some(156),
                        Some(156)
                    ]
                ),
                (
                    (1, 100),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-100, 34),
                    [
                        Some(-125),
                        Some(-124),
                        Some(-124),
                        Some(-124),
                        Some(-124),
                        Some(-124)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(235),
                        Some(236),
                        Some(235),
                        Some(236),
                        Some(236),
                        Some(236)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-236),
                        Some(-235),
                        Some(-235),
                        Some(-236),
                        Some(-236),
                        Some(-236)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-79),
                        Some(-78),
                        Some(-78),
                        Some(-79),
                        Some(-79),
                        Some(-79)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(314),
                        Some(315),
                        Some(314),
                        Some(314),
                        Some(314),
                        Some(314)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-315),
                        Some(-314),
                        Some(-314),
                        Some(-314),
                        Some(-314),
                        Some(-314)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(157),
                        Some(158),
                        Some(157),
                        Some(157),
                        Some(157),
                        Some(157)
                    ]
                ),
                (
                    (3001, 128000),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (-3000, 128001),
                    [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (63001, 128000),
                    [Some(45), Some(46), Some(45), Some(46), Some(46), Some(46)]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-46),
                        Some(-45),
                        Some(-45),
                        Some(-46),
                        Some(-46),
                        Some(-46)
                    ]
                ),
                (
                    (127001, 128000),
                    [Some(78), Some(79), Some(78), Some(78), Some(78), Some(78)]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-79),
                        Some(-78),
                        Some(-78),
                        Some(-78),
                        Some(-78),
                        Some(-78)
                    ]
                ),
                (
                    (899953359, 1881736497),
                    [Some(44), Some(45), Some(44), Some(45), Some(45), Some(45)]
                ),
                (
                    (-23214, 49892),
                    [
                        Some(-44),
                        Some(-43),
                        Some(-43),
                        Some(-44),
                        Some(-44),
                        Some(-44)
                    ]
                ),
                (
                    (-1931104407, 1114536514),
                    [
                        Some(-105),
                        Some(-104),
                        Some(-104),
                        Some(-105),
                        Some(-105),
                        Some(-105)
                    ]
                ),
                (
                    (10475, 820770),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (-1383409472, -1071814405),
                    [
                        Some(-223),
                        Some(-222),
                        Some(-222),
                        Some(-223),
                        Some(-223),
                        Some(-223)
                    ]
                ),
                (
                    (-61514, -971259),
                    [
                        Some(-308),
                        Some(-307),
                        Some(-307),
                        Some(-308),
                        Some(-308),
                        Some(-308)
                    ]
                ),
                (
                    (-108402224, 1866776789),
                    [Some(-6), Some(-5), Some(-5), Some(-6), Some(-6), Some(-6)]
                ),
                (
                    (-37675, 764108),
                    [Some(-5), Some(-4), Some(-4), Some(-5), Some(-5), Some(-5)]
                ),
                (
                    (672202913, 1669565342),
                    [Some(38), Some(39), Some(38), Some(38), Some(38), Some(38)]
                ),
                (
                    (15147, -146041),
                    [
                        Some(303),
                        Some(304),
                        Some(303),
                        Some(304),
                        Some(304),
                        Some(304)
                    ]
                ),
                (
                    (2072066337, -675578473),
                    [
                        Some(188),
                        Some(189),
                        Some(188),
                        Some(189),
                        Some(189),
                        Some(189)
                    ]
                ),
                (
                    (-28910, 648849),
                    [Some(-5), Some(-4), Some(-4), Some(-4), Some(-4), Some(-4)]
                ),
                (
                    (2102120496, 2069667158),
                    [Some(79), Some(80), Some(79), Some(79), Some(79), Some(79)]
                ),
                (
                    (-31505, -988786),
                    [
                        Some(-311),
                        Some(-310),
                        Some(-310),
                        Some(-311),
                        Some(-311),
                        Some(-311)
                    ]
                ),
                (
                    (-1049716304, -1446345171),
                    [
                        Some(-252),
                        Some(-251),
                        Some(-251),
                        Some(-251),
                        Some(-251),
                        Some(-251)
                    ]
                ),
                (
                    (-43389, 548957),
                    [Some(-8), Some(-7), Some(-7), Some(-8), Some(-8), Some(-8)]
                ),
                (
                    (-888806994, -174148263),
                    [
                        Some(-177),
                        Some(-176),
                        Some(-176),
                        Some(-176),
                        Some(-176),
                        Some(-176)
                    ]
                ),
                (
                    (-24240, 79845),
                    [
                        Some(-30),
                        Some(-29),
                        Some(-29),
                        Some(-29),
                        Some(-29),
                        Some(-29)
                    ]
                ),
                (
                    (-232681508, -1016863271),
                    [
                        Some(-292),
                        Some(-291),
                        Some(-291),
                        Some(-292),
                        Some(-292),
                        Some(-292)
                    ]
                ),
                (
                    (20690, 308423),
                    [Some(6), Some(7), Some(6), Some(7), Some(7), Some(7)]
                ),
            ]
        );
        table!(
            Dec32<4>,
            [
                (
                    (1, 1),
                    [
                        Some(7853),
                        Some(7854),
                        Some(7853),
                        Some(7854),
                        Some(7854),
                        Some(7854)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-7854),
                        Some(-7853),
                        Some(-7853),
                        Some(-7854),
                        Some(-7854),
                        Some(-7854)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(23561),
                        Some(23562),
                        Some(23561),
                        Some(23562),
                        Some(23562),
                        Some(23562)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-23562),
                        Some(-23561),
                        Some(-23561),
                        Some(-23562),
                        Some(-23562),
                        Some(-23562)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(15707),
                        Some(15708),
                        Some(15707),
                        Some(15708),
                        Some(15708),
                        Some(15708)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-15708),
                        Some(-15707),
                        Some(-15707),
                        Some(-15708),
                        Some(-15708),
                        Some(-15708)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(31415),
                        Some(31416),
                        Some(31415),
                        Some(31416),
                        Some(31416),
                        Some(31416)
                    ]
                ),
                (
                    (3, 4),
                    [
                        Some(6435),
                        Some(6436),
                        Some(6435),
                        Some(6435),
                        Some(6435),
                        Some(6435)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-9273),
                        Some(-9272),
                        Some(-9272),
                        Some(-9273),
                        Some(-9273),
                        Some(-9273)
                    ]
                ),
                (
                    (10000, 1),
                    [
                        Some(15706),
                        Some(15707),
                        Some(15706),
                        Some(15707),
                        Some(15707),
                        Some(15707)
                    ]
                ),
                (
                    (-10000, 3334),
                    [
                        Some(-12490),
                        Some(-12489),
                        Some(-12489),
                        Some(-12490),
                        Some(-12490),
                        Some(-12490)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(23561),
                        Some(23562),
                        Some(23561),
                        Some(23562),
                        Some(23562),
                        Some(23562)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-23562),
                        Some(-23561),
                        Some(-23561),
                        Some(-23562),
                        Some(-23562),
                        Some(-23562)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-7854),
                        Some(-7853),
                        Some(-7853),
                        Some(-7854),
                        Some(-7854),
                        Some(-7854)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(31415),
                        Some(31416),
                        Some(31415),
                        Some(31416),
                        Some(31416),
                        Some(31416)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-31416),
                        Some(-31415),
                        Some(-31415),
                        Some(-31416),
                        Some(-31416),
                        Some(-31416)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(15707),
                        Some(15708),
                        Some(15707),
                        Some(15708),
                        Some(15708),
                        Some(15708)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(234),
                        Some(235),
                        Some(234),
                        Some(234),
                        Some(234),
                        Some(234)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-235),
                        Some(-234),
                        Some(-234),
                        Some(-234),
                        Some(-234),
                        Some(-234)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(4573),
                        Some(4574),
                        Some(4573),
                        Some(4574),
                        Some(4574),
                        Some(4574)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-4574),
                        Some(-4573),
                        Some(-4573),
                        Some(-4574),
                        Some(-4574),
                        Some(-4574)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(7814),
                        Some(7815),
                        Some(7814),
                        Some(7815),
                        Some(7815),
                        Some(7815)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-7815),
                        Some(-7814),
                        Some(-7814),
                        Some(-7815),
                        Some(-7815),
                        Some(-7815)
                    ]
                ),
                (
                    (-1097593932, -817985442),
                    [
                        Some(-22113),
                        Some(-22112),
                        Some(-22112),
                        Some(-22113),
                        Some(-22113),
                        Some(-22113)
                    ]
                ),
                (
                    (27940, -281195),
                    [
                        Some(30425),
                        Some(30426),
                        Some(30425),
                        Some(30426),
                        Some(30426),
                        Some(30426)
                    ]
                ),
                (
                    (-2142892695, -508409844),
                    [
                        Some(-18038),
                        Some(-18037),
                        Some(-18037),
                        Some(-18037),
                        Some(-18037),
                        Some(-18037)
                    ]
                ),
                (
                    (58888, 121336),
                    [
                        Some(4518),
                        Some(4519),
                        Some(4518),
                        Some(4518),
                        Some(4518),
                        Some(4518)
                    ]
                ),
                (
                    (-1284280884, -2126221269),
                    [
                        Some(-25983),
                        Some(-25982),
                        Some(-25982),
                        Some(-25982),
                        Some(-25982),
                        Some(-25982)
                    ]
                ),
                (
                    (3714, -672123),
                    [
                        Some(31360),
                        Some(31361),
                        Some(31360),
                        Some(31361),
                        Some(31361),
                        Some(31361)
                    ]
                ),
                (
                    (-1529587556, 372806311),
                    [
                        Some(-13318),
                        Some(-13317),
                        Some(-13317),
                        Some(-13317),
                        Some(-13317),
                        Some(-13317)
                    ]
                ),
                (
                    (37743, -954229),
                    [
                        Some(31020),
                        Some(31021),
                        Some(31020),
                        Some(31021),
                        Some(31021),
                        Some(31021)
                    ]
                ),
                (
                    (-860513625, 556927901),
                    [
                        Some(-9964),
                        Some(-9963),
                        Some(-9963),
                        Some(-9964),
                        Some(-9964),
                        Some(-9964)
                    ]
                ),
                (
                    (-43390, -397402),
                    [
                        Some(-30329),
                        Some(-30328),
                        Some(-30328),
                        Some(-30328),
                        Some(-30328),
                        Some(-30328)
                    ]
                ),
                (
                    (2081895576, -1505544296),
                    [
                        Some(21968),
                        Some(21969),
                        Some(21968),
                        Some(21969),
                        Some(21969),
                        Some(21969)
                    ]
                ),
                (
                    (-27591, -864916),
                    [
                        Some(-31098),
                        Some(-31097),
                        Some(-31097),
                        Some(-31097),
                        Some(-31097),
                        Some(-31097)
                    ]
                ),
                (
                    (23798578, 613707029),
                    [
                        Some(387),
                        Some(388),
                        Some(387),
                        Some(388),
                        Some(388),
                        Some(388)
                    ]
                ),
                (
                    (-43230, -917880),
                    [
                        Some(-30946),
                        Some(-30945),
                        Some(-30945),
                        Some(-30945),
                        Some(-30945),
                        Some(-30945)
                    ]
                ),
                (
                    (-1967687288, 588925405),
                    [
                        Some(-12800),
                        Some(-12799),
                        Some(-12799),
                        Some(-12800),
                        Some(-12800),
                        Some(-12800)
                    ]
                ),
                (
                    (-38033, 531075),
                    [
                        Some(-715),
                        Some(-714),
                        Some(-714),
                        Some(-715),
                        Some(-715),
                        Some(-715)
                    ]
                ),
                (
                    (1442341059, 251372610),
                    [
                        Some(13982),
                        Some(13983),
                        Some(13982),
                        Some(13982),
                        Some(13982),
                        Some(13982)
                    ]
                ),
                (
                    (-60598, -22819),
                    [
                        Some(-19310),
                        Some(-19309),
                        Some(-19309),
                        Some(-19309),
                        Some(-19309),
                        Some(-19309)
                    ]
                ),
                (
                    (-45980561, -2133248716),
                    [
                        Some(-31201),
                        Some(-31200),
                        Some(-31200),
                        Some(-31200),
                        Some(-31200),
                        Some(-31200)
                    ]
                ),
                (
                    (-47157, -662944),
                    [
                        Some(-30706),
                        Some(-30705),
                        Some(-30705),
                        Some(-30706),
                        Some(-30706),
                        Some(-30706)
                    ]
                ),
            ]
        );
        table!(
            Dec32<8>,
            [
                (
                    (1, 1),
                    [
                        Some(78539816),
                        Some(78539817),
                        Some(78539816),
                        Some(78539816),
                        Some(78539816),
                        Some(78539816)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-78539817),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(235619449),
                        Some(235619450),
                        Some(235619449),
                        Some(235619449),
                        Some(235619449),
                        Some(235619449)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-235619450),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(157079632),
                        Some(157079633),
                        Some(157079632),
                        Some(157079633),
                        Some(157079633),
                        Some(157079633)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-157079633),
                        Some(-157079632),
                        Some(-157079632),
                        Some(-157079633),
                        Some(-157079633),
                        Some(-157079633)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(314159265),
                        Some(314159266),
                        Some(314159265),
                        Some(314159265),
                        Some(314159265),
                        Some(314159265)
                    ]
                ),
                (
                    (3, 4),
                    [
                        Some(64350110),
                        Some(64350111),
                        Some(64350110),
                        Some(64350111),
                        Some(64350111),
                        Some(64350111)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-92729522),
                        Some(-92729521),
                        Some(-92729521),
                        Some(-92729522),
                        Some(-92729522),
                        Some(-92729522)
                    ]
                ),
                (
                    (100000000, 1),
                    [
                        Some(157079631),
                        Some(157079632),
                        Some(157079631),
                        Some(157079632),
                        Some(157079632),
                        Some(157079632)
                    ]
                ),
                (
                    (-100000000, 33333334),
                    [
                        Some(-124904577),
                        Some(-124904576),
                        Some(-124904576),
                        Some(-124904577),
                        Some(-124904577),
                        Some(-124904577)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(235619449),
                        Some(235619450),
                        Some(235619449),
                        Some(235619449),
                        Some(235619449),
                        Some(235619449)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-235619450),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449),
                        Some(-235619449)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-78539817),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816),
                        Some(-78539816)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(314159265),
                        Some(314159266),
                        Some(314159265),
                        Some(314159265),
                        Some(314159265),
                        Some(314159265)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-314159266),
                        Some(-314159265),
                        Some(-314159265),
                        Some(-314159265),
                        Some(-314159265),
                        Some(-314159265)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(157079632),
                        Some(157079633),
                        Some(157079632),
                        Some(157079633),
                        Some(157079633),
                        Some(157079633)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(2344101),
                        Some(2344102),
                        Some(2344101),
                        Some(2344102),
                        Some(2344102),
                        Some(2344102)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-2343303),
                        Some(-2343302),
                        Some(-2343302),
                        Some(-2343303),
                        Some(-2343303),
                        Some(-2343303)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(45738438),
                        Some(45738439),
                        Some(45738438),
                        Some(45738439),
                        Some(45738439),
                        Some(45738439)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-45737501),
                        Some(-45737500),
                        Some(-45737500),
                        Some(-45737500),
                        Some(-45737500),
                        Some(-45737500)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(78148055),
                        Some(78148056),
                        Some(78148055),
                        Some(78148055),
                        Some(78148055),
                        Some(78148055)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-78147271),
                        Some(-78147270),
                        Some(-78147270),
                        Some(-78147271),
                        Some(-78147271),
                        Some(-78147271)
                    ]
                ),
                (
                    (1016998122, -1006919748),
                    [
                        Some(235121489),
                        Some(235121490),
                        Some(235121489),
                        Some(235121490),
                        Some(235121490),
                        Some(235121490)
                    ]
                ),
                (
                    (-11740, -80799),
                    [
                        Some(-299730357),
                        Some(-299730356),
                        Some(-299730356),
                        Some(-299730357),
                        Some(-299730357),
                        Some(-299730357)
                    ]
                ),
                (
                    (2043266681, -504398895),
                    [
                        Some(181281663),
                        Some(181281664),
                        Some(181281663),
                        Some(181281663),
                        Some(181281663),
                        Some(181281663)
                    ]
                ),
                (
                    (60033, 156527),
                    [
                        Some(36622908),
                        Some(36622909),
                        Some(36622908),
                        Some(36622909),
                        Some(36622909),
                        Some(36622909)
                    ]
                ),
                (
                    (1146627887, 613162332),
                    [
                        Some(107973462),
                        Some(107973463),
                        Some(107973462),
                        Some(107973463),
                        Some(107973463),
                        Some(107973463)
                    ]
                ),
                (
                    (-45228, -430231),
                    [
                        Some(-303685244),
                        Some(-303685243),
                        Some(-303685243),
                        Some(-303685244),
                        Some(-303685244),
                        Some(-303685244)
                    ]
                ),
                (
                    (-722529702, 828442609),
                    [
                        Some(-71721595),
                        Some(-71721594),
                        Some(-71721594),
                        Some(-71721594),
                        Some(-71721594),
                        Some(-71721594)
                    ]
                ),
                (
                    (-30556, -996277),
                    [
                        Some(-311093208),
                        Some(-311093207),
                        Some(-311093207),
                        Some(-311093208),
                        Some(-311093208),
                        Some(-311093208)
                    ]
                ),
                (
                    (-75502517, -60996900),
                    [
                        Some(-225032313),
                        Some(-225032312),
                        Some(-225032312),
                        Some(-225032312),
                        Some(-225032312),
                        Some(-225032312)
                    ]
                ),
                (
                    (-39448, -135504),
                    [
                        Some(-285830192),
                        Some(-285830191),
                        Some(-285830191),
                        Some(-285830191),
                        Some(-285830191),
                        Some(-285830191)
                    ]
                ),
                (
                    (754658654, 71020265),
                    [
                        Some(147696356),
                        Some(147696357),
                        Some(147696356),
                        Some(147696356),
                        Some(147696356),
                        Some(147696356)
                    ]
                ),
                (
                    (56272, 905540),
                    [
                        Some(6206212),
                        Some(6206213),
                        Some(6206212),
                        Some(6206212),
                        Some(6206212),
                        Some(6206212)
                    ]
                ),
                (
                    (-1291711283, 2053534413),
                    [
                        Some(-56148386),
                        Some(-56148385),
                        Some(-56148385),
                        Some(-56148386),
                        Some(-56148386),
                        Some(-56148386)
                    ]
                ),
                (
                    (58443, -975157),
                    [
                        Some(308173236),
                        Some(308173237),
                        Some(308173236),
                        Some(308173237),
                        Some(308173237),
                        Some(308173237)
                    ]
                ),
                (
                    (-903708871, 2124330157),
                    [
                        Some(-40221691),
                        Some(-40221690),
                        Some(-40221690),
                        Some(-40221690),
                        Some(-40221690),
                        Some(-40221690)
                    ]
                ),
                (
                    (4890, 573983),
                    [
                        Some(851920),
                        Some(851921),
                        Some(851920),
                        Some(851921),
                        Some(851921),
                        Some(851921)
                    ]
                ),
                (
                    (-1242496256, 349921167),
                    [
                        Some(-129627905),
                        Some(-129627904),
                        Some(-129627904),
                        Some(-129627904),
                        Some(-129627904),
                        Some(-129627904)
                    ]
                ),
                (
                    (-28380, 49530),
                    [
                        Some(-52031945),
                        Some(-52031944),
                        Some(-52031944),
                        Some(-52031944),
                        Some(-52031944),
                        Some(-52031944)
                    ]
                ),
                (
                    (1944504947, 37556717),
                    [
                        Some(155148444),
                        Some(155148445),
                        Some(155148444),
                        Some(155148445),
                        Some(155148445),
                        Some(155148445)
                    ]
                ),
                (
                    (-35999, 483135),
                    [
                        Some(-7437383),
                        Some(-7437382),
                        Some(-7437382),
                        Some(-7437383),
                        Some(-7437383),
                        Some(-7437383)
                    ]
                ),
            ]
        );
        table!(
            Dec32<9>,
            [
                (
                    (1, 1),
                    [
                        Some(785398163),
                        Some(785398164),
                        Some(785398163),
                        Some(785398163),
                        Some(785398163),
                        Some(785398163)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-785398164),
                        Some(-785398163),
                        Some(-785398163),
                        Some(-785398163),
                        Some(-785398163),
                        Some(-785398163)
                    ]
                ),
                ((1, -1), [None, None, None, None, None, None]),
                ((-1, -1), [None, None, None, None, None, None]),
                (
                    (1, 0),
                    [
                        Some(1570796326),
                        Some(1570796327),
                        Some(1570796326),
                        Some(1570796327),
                        Some(1570796327),
                        Some(1570796327)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-1570796327),
                        Some(-1570796326),
                        Some(-1570796326),
                        Some(-1570796327),
                        Some(-1570796327),
                        Some(-1570796327)
                    ]
                ),
                ((0, -1), [None, None, None, None, None, None]),
                (
                    (3, 4),
                    [
                        Some(643501108),
                        Some(643501109),
                        Some(643501108),
                        Some(643501109),
                        Some(643501109),
                        Some(643501109)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-927295219),
                        Some(-927295218),
                        Some(-927295218),
                        Some(-927295218),
                        Some(-927295218),
                        Some(-927295218)
                    ]
                ),
                (
                    (1000000000, 1),
                    [
                        Some(1570796325),
                        Some(1570796326),
                        Some(1570796325),
                        Some(1570796326),
                        Some(1570796326),
                        Some(1570796326)
                    ]
                ),
                (
                    (-1000000000, 333333334),
                    [
                        Some(-1249045772),
                        Some(-1249045771),
                        Some(-1249045771),
                        Some(-1249045772),
                        Some(-1249045772),
                        Some(-1249045772)
                    ]
                ),
                ((i32::MAX, i32::MIN), [None, None, None, None, None, None]),
                ((i32::MIN, i32::MIN), [None, None, None, None, None, None]),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-785398164),
                        Some(-785398163),
                        Some(-785398163),
                        Some(-785398164),
                        Some(-785398164),
                        Some(-785398164)
                    ]
                ),
                ((1, i32::MIN), [None, None, None, None, None, None]),
                ((-1, i32::MIN), [None, None, None, None, None, None]),
                (
                    (i32::MAX, 1),
                    [
                        Some(1570796326),
                        Some(1570796327),
                        Some(1570796326),
                        Some(1570796326),
                        Some(1570796326),
                        Some(1570796326)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(23441018),
                        Some(23441019),
                        Some(23441018),
                        Some(23441018),
                        Some(23441018),
                        Some(23441018)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-23433027),
                        Some(-23433026),
                        Some(-23433026),
                        Some(-23433027),
                        Some(-23433027),
                        Some(-23433027)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(457384387),
                        Some(457384388),
                        Some(457384387),
                        Some(457384388),
                        Some(457384388),
                        Some(457384388)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-457375004),
                        Some(-457375003),
                        Some(-457375003),
                        Some(-457375003),
                        Some(-457375003),
                        Some(-457375003)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(781480551),
                        Some(781480552),
                        Some(781480551),
                        Some(781480552),
                        Some(781480552),
                        Some(781480552)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-781472709),
                        Some(-781472708),
                        Some(-781472708),
                        Some(-781472709),
                        Some(-781472709),
                        Some(-781472709)
                    ]
                ),
                (
                    (-1153698625, -59525431),
                    [
                        Some(-1622345921),
                        Some(-1622345920),
                        Some(-1622345920),
                        Some(-1622345920),
                        Some(-1622345920),
                        Some(-1622345920)
                    ]
                ),
                ((-59026, -381408), [None, None, None, None, None, None]),
                (
                    (-211482900, -1543150752),
                    [None, None, None, None, None, None]
                ),
                (
                    (24631, 528927),
                    [
                        Some(46534244),
                        Some(46534245),
                        Some(46534244),
                        Some(46534245),
                        Some(46534245),
                        Some(46534245)
                    ]
                ),
                (
                    (-789938777, 1461281161),
                    [
                        Some(-495581896),
                        Some(-495581895),
                        Some(-495581895),
                        Some(-495581896),
                        Some(-495581896),
                        Some(-495581896)
                    ]
                ),
                (
                    (-65080, 312675),
                    [
                        Some(-205209556),
                        Some(-205209555),
                        Some(-205209555),
                        Some(-205209556),
                        Some(-205209556),
                        Some(-205209556)
                    ]
                ),
                (
                    (1076894497, 1456469784),
                    [
                        Some(636673970),
                        Some(636673971),
                        Some(636673970),
                        Some(636673971),
                        Some(636673971),
                        Some(636673971)
                    ]
                ),
                ((-34068, -227579), [None, None, None, None, None, None]),
                (
                    (914929249, -902660563),
                    [None, None, None, None, None, None]
                ),
                ((32039, -776042), [None, None, None, None, None, None]),
                (
                    (-459993662, 383010831),
                    [
                        Some(-876465178),
                        Some(-876465177),
                        Some(-876465177),
                        Some(-876465177),
                        Some(-876465177),
                        Some(-876465177)
                    ]
                ),
                (
                    (29021, 746807),
                    [
                        Some(38840563),
                        Some(38840564),
                        Some(38840563),
                        Some(38840564),
                        Some(38840564),
                        Some(38840564)
                    ]
                ),
                (
                    (1098035864, 1521514793),
                    [
                        Some(625123875),
                        Some(625123876),
                        Some(625123875),
                        Some(625123875),
                        Some(625123875),
                        Some(625123875)
                    ]
                ),
                ((8031, -621974), [None, None, None, None, None, None]),
                (
                    (695691003, -1507901217),
                    [None, None, None, None, None, None]
                ),
                (
                    (4123, 781150),
                    [
                        Some(5278066),
                        Some(5278067),
                        Some(5278066),
                        Some(5278067),
                        Some(5278067),
                        Some(5278067)
                    ]
                ),
                (
                    (47085679, 1959214891),
                    [
                        Some(24028306),
                        Some(24028307),
                        Some(24028306),
                        Some(24028307),
                        Some(24028307),
                        Some(24028307)
                    ]
                ),
                (
                    (-57931, 629320),
                    [
                        Some(-91794628),
                        Some(-91794627),
                        Some(-91794627),
                        Some(-91794627),
                        Some(-91794627),
                        Some(-91794627)
                    ]
                ),
                (
                    (211433297, 943057061),
                    [
                        Some(220552763),
                        Some(220552764),
                        Some(220552763),
                        Some(220552763),
                        Some(220552763),
                        Some(220552763)
                    ]
                ),
                (
                    (-52567, 674804),
                    [
                        Some(-77742654),
                        Some(-77742653),
                        Some(-77742653),
                        Some(-77742654),
                        Some(-77742654),
                        Some(-77742654)
                    ]
                ),
            ]
        );
    }

    /// The sine and the cosine, each in the six modes, from an independent
    /// computation with 700 bits.
    #[test]
    fn trig_known_values() {
        macro_rules! table {
            ($t:ty, $rows:expr) => {
                for (raw, sin, cos) in $rows {
                    let x = <$t>::from_raw(raw);
                    for ((mode, s), c) in MODES.into_iter().zip(sin).zip(cos) {
                        assert_eq!(
                            x.sin(mode).raw(),
                            s,
                            "{} sin {} {:?}",
                            stringify!($t),
                            raw,
                            mode
                        );
                        assert_eq!(
                            x.cos(mode).raw(),
                            c,
                            "{} cos {} {:?}",
                            stringify!($t),
                            raw,
                            mode
                        );
                    }
                }
            };
        }
        table!(
            Dec32<4>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [9999, 10000, 9999, 10000, 10000, 10000]
                ),
                (
                    2,
                    [1, 2, 1, 2, 2, 2],
                    [9999, 10000, 9999, 10000, 10000, 10000]
                ),
                (
                    100,
                    [99, 100, 99, 100, 100, 100],
                    [9999, 10000, 9999, 10000, 10000, 10000]
                ),
                (
                    5000,
                    [4794, 4795, 4794, 4794, 4794, 4794],
                    [8775, 8776, 8775, 8776, 8776, 8776]
                ),
                (
                    10000,
                    [8414, 8415, 8414, 8415, 8415, 8415],
                    [5403, 5404, 5403, 5403, 5403, 5403]
                ),
                (
                    15707,
                    [9999, 10000, 9999, 10000, 10000, 10000],
                    [0, 1, 0, 1, 1, 1]
                ),
                (
                    15708,
                    [9999, 10000, 9999, 10000, 10000, 10000],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    31415,
                    [0, 1, 0, 1, 1, 1],
                    [-10000, -9999, -9999, -10000, -10000, -10000]
                ),
                (
                    31416,
                    [-1, 0, 0, 0, 0, 0],
                    [-10000, -9999, -9999, -10000, -10000, -10000]
                ),
                (
                    62831,
                    [-1, 0, 0, -1, -1, -1],
                    [9999, 10000, 9999, 10000, 10000, 10000]
                ),
                (
                    62832,
                    [0, 1, 0, 0, 0, 0],
                    [9999, 10000, 9999, 10000, 10000, 10000]
                ),
                (
                    -31416,
                    [0, 1, 0, 0, 0, 0],
                    [-10000, -9999, -9999, -10000, -10000, -10000]
                ),
                (
                    1000000,
                    [-5064, -5063, -5063, -5064, -5064, -5064],
                    [8623, 8624, 8623, 8623, 8623, 8623]
                ),
                (
                    2062062878,
                    [-10000, -9999, -9999, -10000, -10000, -10000],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    2147483647,
                    [9962, 9963, 9962, 9963, 9963, 9963],
                    [-864, -863, -863, -864, -864, -864]
                ),
                (
                    -2147483648,
                    [-9963, -9962, -9962, -9963, -9963, -9963],
                    [-865, -864, -864, -865, -865, -865]
                ),
                (
                    123456789,
                    [-7035, -7034, -7034, -7034, -7034, -7034],
                    [7107, 7108, 7107, 7108, 7108, 7108]
                ),
            ]
        );
        table!(
            Dec32<9>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ]
                ),
                (
                    2,
                    [1, 2, 1, 2, 2, 2],
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ]
                ),
                (
                    1000,
                    [999, 1000, 999, 1000, 1000, 1000],
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ]
                ),
                (
                    500000000,
                    [
                        479425538, 479425539, 479425538, 479425539, 479425539, 479425539
                    ],
                    [
                        877582561, 877582562, 877582561, 877582562, 877582562, 877582562
                    ]
                ),
                (
                    1000000000,
                    [
                        841470984, 841470985, 841470984, 841470985, 841470985, 841470985
                    ],
                    [
                        540302305, 540302306, 540302305, 540302306, 540302306, 540302306
                    ]
                ),
                (
                    1570796326,
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ],
                    [0, 1, 0, 1, 1, 1]
                ),
                (
                    1570796327,
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    1570796328,
                    [
                        999999999, 1000000000, 999999999, 1000000000, 1000000000, 1000000000
                    ],
                    [-2, -1, -1, -1, -1, -1]
                ),
                (
                    -1570796327,
                    [
                        -1000000000,
                        -999999999,
                        -999999999,
                        -1000000000,
                        -1000000000,
                        -1000000000
                    ],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    785398163,
                    [
                        707106780, 707106781, 707106780, 707106781, 707106781, 707106781
                    ],
                    [
                        707106781, 707106782, 707106781, 707106781, 707106781, 707106781
                    ]
                ),
                (
                    785398164,
                    [
                        707106781, 707106782, 707106781, 707106782, 707106782, 707106782
                    ],
                    [
                        707106780, 707106781, 707106780, 707106781, 707106781, 707106781
                    ]
                ),
                (
                    2147483647,
                    [
                        838273484, 838273485, 838273484, 838273485, 838273485, 838273485
                    ],
                    [
                        -545250002, -545250001, -545250001, -545250002, -545250002, -545250002
                    ]
                ),
                (
                    -2147483648,
                    [
                        -838273485, -838273484, -838273484, -838273484, -838273484, -838273484
                    ],
                    [
                        -545250003, -545250002, -545250002, -545250003, -545250003, -545250003
                    ]
                ),
            ]
        );
        table!(
            Dec32<0>,
            [
                (1, [0, 1, 0, 1, 1, 1], [0, 1, 0, 1, 1, 1]),
                (2, [0, 1, 0, 1, 1, 1], [-1, 0, 0, 0, 0, 0]),
                (3, [0, 1, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
                (4, [-1, 0, 0, -1, -1, -1], [-1, 0, 0, -1, -1, -1]),
                (5, [-1, 0, 0, -1, -1, -1], [0, 1, 0, 0, 0, 0]),
                (6, [-1, 0, 0, 0, 0, 0], [0, 1, 0, 1, 1, 1]),
                (7, [0, 1, 0, 1, 1, 1], [0, 1, 0, 1, 1, 1]),
                (11, [-1, 0, 0, -1, -1, -1], [0, 1, 0, 0, 0, 0]),
                (22, [-1, 0, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
                (44, [0, 1, 0, 0, 0, 0], [0, 1, 0, 1, 1, 1]),
                (355, [-1, 0, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
                (-355, [0, 1, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
                (104348, [-1, 0, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
                (1000000, [-1, 0, 0, 0, 0, 0], [0, 1, 0, 1, 1, 1]),
                (534483448, [-1, 0, 0, -1, -1, -1], [-1, 0, 0, 0, 0, 0]),
                (2147483647, [-1, 0, 0, -1, -1, -1], [-1, 0, 0, -1, -1, -1]),
                (-2147483648, [0, 1, 0, 1, 1, 1], [0, 1, 0, 0, 0, 0]),
            ]
        );
        table!(
            Dec32<6>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [999999, 1000000, 999999, 1000000, 1000000, 1000000]
                ),
                (
                    1000,
                    [999, 1000, 999, 1000, 1000, 1000],
                    [999999, 1000000, 999999, 1000000, 1000000, 1000000]
                ),
                (
                    1000000,
                    [841470, 841471, 841470, 841471, 841471, 841471],
                    [540302, 540303, 540302, 540302, 540302, 540302]
                ),
                (
                    1570796,
                    [999999, 1000000, 999999, 1000000, 1000000, 1000000],
                    [0, 1, 0, 0, 0, 0]
                ),
                (
                    1570797,
                    [999999, 1000000, 999999, 1000000, 1000000, 1000000],
                    [-1, 0, 0, -1, -1, -1]
                ),
                (
                    3141592,
                    [0, 1, 0, 1, 1, 1],
                    [-1000000, -999999, -999999, -1000000, -1000000, -1000000]
                ),
                (
                    3141593,
                    [-1, 0, 0, 0, 0, 0],
                    [-1000000, -999999, -999999, -1000000, -1000000, -1000000]
                ),
                (
                    240331838,
                    [999999, 1000000, 999999, 1000000, 1000000, 1000000],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    2147483647,
                    [-979048, -979047, -979047, -979047, -979047, -979047],
                    [203634, 203635, 203634, 203634, 203634, 203634]
                ),
                (
                    -2147483648,
                    [979046, 979047, 979046, 979047, 979047, 979047],
                    [203634, 203635, 203634, 203635, 203635, 203635]
                ),
                (
                    -999999999,
                    [-826879, -826878, -826878, -826879, -826879, -826879],
                    [562379, 562380, 562379, 562380, 562380, 562380]
                ),
            ]
        );
    }

    /// Values computed with exact rational arithmetic, or with an
    /// arbitrary-precision library (mpmath) for the exponents above 3000,
    /// one per mode in the order of `MODES`. The rows are `(raw, n)`.
    #[test]
    fn powi_known_values() {
        macro_rules! table {
            ($t:ty, $rows:expr) => {
                for ((raw, n), want) in $rows {
                    for (mode, w) in MODES.into_iter().zip(want) {
                        let got = <$t>::from_raw(raw).checked_powi(n, mode).map(|x| x.raw());
                        assert_eq!(got, w, "{} {}^{} {:?}", stringify!($t), raw, n, mode);
                    }
                }
            };
        }
        // A negative result at the lower end of the range, on the
        // approximate path.
        table!(
            Dec32<9>,
            [(
                (-1290159155, 3),
                [
                    Some(-2147483648),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483648),
                    Some(-2147483648),
                    Some(-2147483648)
                ]
            ),]
        );
        table!(
            Dec32<7>,
            [(
                (-7538186, -19),
                [
                    Some(-2147483648),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647)
                ]
            ),]
        );
        table!(
            Dec32<9>,
            [(
                (-1000000052, 14698015),
                [
                    Some(-2147483648),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647),
                    Some(-2147483647)
                ]
            ),]
        );
        table!(
            Dec32<4>,
            [
                (
                    (11_000, 2),
                    [
                        Some(12_100),
                        Some(12_100),
                        Some(12_100),
                        Some(12_100),
                        Some(12_100),
                        Some(12_100)
                    ]
                ),
                (
                    (11_000, 3),
                    [
                        Some(13_310),
                        Some(13_310),
                        Some(13_310),
                        Some(13_310),
                        Some(13_310),
                        Some(13_310)
                    ]
                ),
                (
                    (-11_000, 3),
                    [
                        Some(-13_310),
                        Some(-13_310),
                        Some(-13_310),
                        Some(-13_310),
                        Some(-13_310),
                        Some(-13_310)
                    ]
                ),
                (
                    (10_500, 100),
                    [
                        Some(1_315_012),
                        Some(1_315_013),
                        Some(1_315_012),
                        Some(1_315_013),
                        Some(1_315_013),
                        Some(1_315_013)
                    ]
                ),
                (
                    (10_500, -100),
                    [Some(76), Some(77), Some(76), Some(76), Some(76), Some(76)]
                ),
                (
                    (-10_500, 101),
                    [
                        Some(-1_380_764),
                        Some(-1_380_763),
                        Some(-1_380_763),
                        Some(-1_380_763),
                        Some(-1_380_763),
                        Some(-1_380_763)
                    ]
                ),
                (
                    (15_000, 2),
                    [
                        Some(22_500),
                        Some(22_500),
                        Some(22_500),
                        Some(22_500),
                        Some(22_500),
                        Some(22_500)
                    ]
                ),
                (
                    (15_000, -1),
                    [
                        Some(6_666),
                        Some(6_667),
                        Some(6_666),
                        Some(6_667),
                        Some(6_667),
                        Some(6_667)
                    ]
                ),
                (
                    (15_000, -2),
                    [
                        Some(4_444),
                        Some(4_445),
                        Some(4_444),
                        Some(4_444),
                        Some(4_444),
                        Some(4_444)
                    ]
                ),
                (
                    (-15_000, -3),
                    [
                        Some(-2_963),
                        Some(-2_962),
                        Some(-2_962),
                        Some(-2_963),
                        Some(-2_963),
                        Some(-2_963)
                    ]
                ),
                (
                    (30_000, -1),
                    [
                        Some(3_333),
                        Some(3_334),
                        Some(3_333),
                        Some(3_333),
                        Some(3_333),
                        Some(3_333)
                    ]
                ),
                (
                    (-30_000, -1),
                    [
                        Some(-3_334),
                        Some(-3_333),
                        Some(-3_333),
                        Some(-3_333),
                        Some(-3_333),
                        Some(-3_333)
                    ]
                ),
                (
                    (1, 2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1, -1),
                    [
                        Some(100_000_000),
                        Some(100_000_000),
                        Some(100_000_000),
                        Some(100_000_000),
                        Some(100_000_000),
                        Some(100_000_000)
                    ]
                ),
                ((1, -2), [None, None, None, None, None, None]),
                (
                    (5, -1),
                    [
                        Some(20_000_000),
                        Some(20_000_000),
                        Some(20_000_000),
                        Some(20_000_000),
                        Some(20_000_000),
                        Some(20_000_000)
                    ]
                ),
                (
                    (2_147_483_647, 1),
                    [
                        Some(2_147_483_647),
                        Some(2_147_483_647),
                        Some(2_147_483_647),
                        Some(2_147_483_647),
                        Some(2_147_483_647),
                        Some(2_147_483_647)
                    ]
                ),
                (
                    (2_147_483_647, -1),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-2_147_483_648, -1),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (20_000, 17),
                    [
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000)
                    ]
                ),
                ((20_000, 18), [None, None, None, None, None, None]),
                (
                    (-20_000, 17),
                    [
                        Some(-1_310_720_000),
                        Some(-1_310_720_000),
                        Some(-1_310_720_000),
                        Some(-1_310_720_000),
                        Some(-1_310_720_000),
                        Some(-1_310_720_000)
                    ]
                ),
                (
                    (5_000, 13),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (5_000, 14),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (5_000, -17),
                    [
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000),
                        Some(1_310_720_000)
                    ]
                ),
                ((5_000, -18), [None, None, None, None, None, None]),
                (
                    (10_001, 10_000),
                    [
                        Some(27_181),
                        Some(27_182),
                        Some(27_181),
                        Some(27_181),
                        Some(27_181),
                        Some(27_181)
                    ]
                ),
                (
                    (9_999, 10_000),
                    [
                        Some(3_678),
                        Some(3_679),
                        Some(3_678),
                        Some(3_679),
                        Some(3_679),
                        Some(3_679)
                    ]
                ),
                (
                    (10_001, -10_000),
                    [
                        Some(3_678),
                        Some(3_679),
                        Some(3_678),
                        Some(3_679),
                        Some(3_679),
                        Some(3_679)
                    ]
                ),
                ((10_001, 123_034), [None, None, None, None, None, None]),
                ((10_001, 123_035), [None, None, None, None, None, None]),
                ((10_007, 100_000), [None, None, None, None, None, None]),
                (
                    (250, 2),
                    [Some(6), Some(7), Some(6), Some(6), Some(6), Some(6)]
                ),
                (
                    (125, 3),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (40_000, -2),
                    [
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625)
                    ]
                ),
                (
                    (80_000, -3),
                    [Some(19), Some(20), Some(19), Some(20), Some(20), Some(20)]
                ),
            ]
        );
        table!(
            Dec32<9>,
            [
                (
                    (1_500_000_000, 1),
                    [
                        Some(1_500_000_000),
                        Some(1_500_000_000),
                        Some(1_500_000_000),
                        Some(1_500_000_000),
                        Some(1_500_000_000),
                        Some(1_500_000_000)
                    ]
                ),
                ((1_500_000_000, 2), [None, None, None, None, None, None]),
                ((-1_500_000_000, 2), [None, None, None, None, None, None]),
                (
                    (1_000_000_001, 1_000_000_000),
                    [None, None, None, None, None, None]
                ),
                (
                    (999_999_999, 1_000_000_000),
                    [
                        Some(367_879_440),
                        Some(367_879_441),
                        Some(367_879_440),
                        Some(367_879_441),
                        Some(367_879_441),
                        Some(367_879_441)
                    ]
                ),
                (
                    (1_000_000_001, -1_000_000_000),
                    [
                        Some(367_879_441),
                        Some(367_879_442),
                        Some(367_879_441),
                        Some(367_879_441),
                        Some(367_879_441),
                        Some(367_879_441)
                    ]
                ),
                (
                    (1_000_000_001, 2_147_483_647),
                    [None, None, None, None, None, None]
                ),
                (
                    (999_999_999, -2_147_483_648),
                    [None, None, None, None, None, None]
                ),
                (
                    (1_000_000_007, 123_456_789),
                    [None, None, None, None, None, None]
                ),
                (
                    (-1_000_000_007, 123_456_789),
                    [None, None, None, None, None, None]
                ),
                (
                    (500_000_000, 1),
                    [
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000)
                    ]
                ),
                (
                    (500_000_000, 2),
                    [
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000)
                    ]
                ),
                (
                    (500_000_000, 9),
                    [
                        Some(1_953_125),
                        Some(1_953_125),
                        Some(1_953_125),
                        Some(1_953_125),
                        Some(1_953_125),
                        Some(1_953_125)
                    ]
                ),
                (
                    (500_000_000, 30),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (500_000_000, -1),
                    [
                        Some(2_000_000_000),
                        Some(2_000_000_000),
                        Some(2_000_000_000),
                        Some(2_000_000_000),
                        Some(2_000_000_000),
                        Some(2_000_000_000)
                    ]
                ),
                (
                    (2_000_000_000, -1),
                    [
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000),
                        Some(500_000_000)
                    ]
                ),
                (
                    (2_000_000_000, -2),
                    [
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000),
                        Some(250_000_000)
                    ]
                ),
                (
                    (1_414_213_562, 2),
                    [
                        Some(1_999_999_998),
                        Some(1_999_999_999),
                        Some(1_999_999_998),
                        Some(1_999_999_999),
                        Some(1_999_999_999),
                        Some(1_999_999_999)
                    ]
                ),
                (
                    (1_414_213_563, 2),
                    [
                        Some(2_000_000_001),
                        Some(2_000_000_002),
                        Some(2_000_000_001),
                        Some(2_000_000_002),
                        Some(2_000_000_002),
                        Some(2_000_000_002)
                    ]
                ),
                (
                    (1, 1),
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (1, 2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (31_623, 2),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (31_622, 2),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
            ]
        );
        table!(
            Dec32<0>,
            [
                (
                    (2, 30),
                    [
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824)
                    ]
                ),
                ((2, 31), [None, None, None, None, None, None]),
                (
                    (-2, 31),
                    [
                        Some(i32::MIN),
                        Some(i32::MIN),
                        Some(i32::MIN),
                        Some(i32::MIN),
                        Some(i32::MIN),
                        Some(i32::MIN)
                    ]
                ),
                (
                    (3, 19),
                    [
                        Some(1_162_261_467),
                        Some(1_162_261_467),
                        Some(1_162_261_467),
                        Some(1_162_261_467),
                        Some(1_162_261_467),
                        Some(1_162_261_467)
                    ]
                ),
                ((3, 20), [None, None, None, None, None, None]),
                (
                    (-3, 19),
                    [
                        Some(-1_162_261_467),
                        Some(-1_162_261_467),
                        Some(-1_162_261_467),
                        Some(-1_162_261_467),
                        Some(-1_162_261_467),
                        Some(-1_162_261_467)
                    ]
                ),
                (
                    (46_340, 2),
                    [
                        Some(2_147_395_600),
                        Some(2_147_395_600),
                        Some(2_147_395_600),
                        Some(2_147_395_600),
                        Some(2_147_395_600),
                        Some(2_147_395_600)
                    ]
                ),
                ((46_341, 2), [None, None, None, None, None, None]),
                (
                    (2, -1),
                    [Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)]
                ),
                (
                    (-2, -1),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(0), Some(0)]
                ),
                (
                    (3, -1),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-3, -1),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (2, -2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3, -2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1, -5),
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (-1, -5),
                    [Some(-1), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (10, 9),
                    [
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000),
                        Some(1_000_000_000)
                    ]
                ),
                ((10, 10), [None, None, None, None, None, None]),
                (
                    (-10, 9),
                    [
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000),
                        Some(-1_000_000_000)
                    ]
                ),
            ]
        );
        table!(
            Dec32<2>,
            [
                (
                    (105, 2),
                    [
                        Some(110),
                        Some(111),
                        Some(110),
                        Some(110),
                        Some(110),
                        Some(110)
                    ]
                ),
                (
                    (105, 3),
                    [
                        Some(115),
                        Some(116),
                        Some(115),
                        Some(116),
                        Some(116),
                        Some(116)
                    ]
                ),
                (
                    (-105, 3),
                    [
                        Some(-116),
                        Some(-115),
                        Some(-115),
                        Some(-116),
                        Some(-116),
                        Some(-116)
                    ]
                ),
                (
                    (110, 50),
                    [
                        Some(11_739),
                        Some(11_740),
                        Some(11_739),
                        Some(11_739),
                        Some(11_739),
                        Some(11_739)
                    ]
                ),
                (
                    (110, -50),
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    (-110, 51),
                    [
                        Some(-12_913),
                        Some(-12_912),
                        Some(-12_912),
                        Some(-12_913),
                        Some(-12_913),
                        Some(-12_913)
                    ]
                ),
                (
                    (150, -1),
                    [Some(66), Some(67), Some(66), Some(67), Some(67), Some(67)]
                ),
                (
                    (250, 2),
                    [
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625),
                        Some(625)
                    ]
                ),
                (
                    (25, 2),
                    [Some(6), Some(7), Some(6), Some(6), Some(6), Some(6)]
                ),
                (
                    (5, 2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (15, 2),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (-15, 3),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (101, 1_000),
                    [
                        Some(2_095_915),
                        Some(2_095_916),
                        Some(2_095_915),
                        Some(2_095_916),
                        Some(2_095_916),
                        Some(2_095_916)
                    ]
                ),
                (
                    (99, 1_000),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (101, -1_000),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (300, -1),
                    [Some(33), Some(34), Some(33), Some(33), Some(33), Some(33)]
                ),
                (
                    (300, -2),
                    [Some(11), Some(12), Some(11), Some(11), Some(11), Some(11)]
                ),
                (
                    (700, -1),
                    [Some(14), Some(15), Some(14), Some(14), Some(14), Some(14)]
                ),
                (
                    (-700, -1),
                    [
                        Some(-15),
                        Some(-14),
                        Some(-14),
                        Some(-14),
                        Some(-14),
                        Some(-14)
                    ]
                ),
            ]
        );
    }

    #[test]
    fn saturating_forms_clamp_on_the_side_of_the_true_result() {
        type X = Dec32<4>;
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
        assert_eq!(
            X::ONE.saturating_rescale::<6>(Rounding::Floor),
            Dec32::<6>::ONE
        );
        // Out of range, the bound has the sign of the true result.
        assert_eq!(X::saturating_from_int(i32::MAX), X::MAX);
        assert_eq!(X::saturating_from_int(i32::MIN), X::MIN);
        assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
        assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MAX, X::ONE]), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MIN, X::from_raw(-1)]), X::MIN);
        assert_eq!(
            X::MAX.saturating_rescale::<6>(Rounding::Floor),
            Dec32::<6>::MAX
        );
        assert_eq!(
            X::MIN.saturating_rescale::<6>(Rounding::Floor),
            Dec32::<6>::MIN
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
        type X = Dec32<4>;
        type Y = Dec32<9>;
        let m = Rounding::Floor;
        let q = |i: i32| X::from_raw(i * X::ONE.raw());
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
            Some(i32::MAX)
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
        // An angle is clamped only where the range ends below pi.
        assert_eq!(Y::ZERO.saturating_atan2(Y::from_raw(-1), m), Some(Y::MAX));
        assert_eq!(Y::from_raw(1).saturating_atan2(Y::MIN, m), Some(Y::MAX));
        assert_eq!(Y::from_raw(-1).saturating_atan2(Y::MIN, m), Some(Y::MIN));
        assert_eq!(
            Y::ONE.saturating_atan2(Y::ONE, m),
            Y::ONE.checked_atan2(Y::ONE, m)
        );
        assert_eq!(Y::ZERO.saturating_atan2(Y::ZERO, m), None);
    }

    #[test]
    fn saturating_interp_holds_the_table_at_its_ends() {
        type X = Dec32<3>;
        type Y = Dec32<5>;
        let m = Rounding::Floor;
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

    #[test]
    fn saturating_product_and_quotient_into_a_format() {
        let m = Rounding::Floor;
        let (a, b) = (Dec32::<2>::from_raw(1999), Dec32::<3>::from_raw(175));
        // In range: the checked result.
        assert_eq!(
            Some(a.saturating_mul_to::<3, 2>(b, m)),
            a.checked_mul_to::<3, 2>(b, m)
        );
        assert_eq!(
            a.saturating_div_to::<3, 2>(b, m),
            a.checked_div_to::<3, 2>(b, m)
        );
        assert_eq!(a.saturating_div(a, m), Some(Dec32::ONE));
        // A product out of range, to fewer digits and to more.
        assert_eq!(
            Dec32::<2>::MAX.saturating_mul_to::<3, 2>(Dec32::MAX, m),
            Dec32::MAX
        );
        assert_eq!(
            Dec32::<2>::MAX.saturating_mul_to::<3, 2>(Dec32::MIN, m),
            Dec32::MIN
        );
        assert_eq!(
            Dec32::<0>::MAX.saturating_mul_to::<0, 9>(Dec32::MAX, m),
            Dec32::MAX
        );
        assert_eq!(
            Dec32::<0>::MAX.saturating_mul_to::<0, 9>(Dec32::MIN, m),
            Dec32::MIN
        );
        assert_eq!(
            Dec32::<0>::MIN.saturating_mul_to::<0, 9>(Dec32::MIN, m),
            Dec32::MAX
        );
        // A quotient out of range: the numerator inside 64 bits, and outside.
        let cent = Dec32::<2>::from_raw(1);
        assert_eq!(a.saturating_div_to::<2, 9>(cent, m), Some(Dec32::MAX));
        assert_eq!(
            a.saturating_div_to::<2, 9>(Dec32::from_raw(-1), m),
            Some(Dec32::MIN)
        );
        let (top, one) = (Dec32::<0>::MAX, Dec32::<9>::from_raw(1));
        assert_eq!(top.saturating_div_to::<9, 9>(one, m), Some(Dec32::MAX));
        assert_eq!(
            top.saturating_div_to::<9, 9>(Dec32::from_raw(-1), m),
            Some(Dec32::MIN)
        );
        assert_eq!(
            Dec32::<0>::MIN.saturating_div_to::<9, 9>(one, m),
            Some(Dec32::MIN)
        );
        assert_eq!(
            Dec32::<0>::MIN.saturating_div_to::<9, 9>(Dec32::from_raw(-1), m),
            Some(Dec32::MAX)
        );
        assert_eq!(Dec32::<2>::MAX.saturating_div(cent, m), Some(Dec32::MAX));
        assert_eq!(Dec32::<2>::MIN.saturating_div(cent, m), Some(Dec32::MIN));
        // A zero divisor has no value, whatever the dividend.
        assert_eq!(a.saturating_div_to::<3, 2>(Dec32::ZERO, m), None);
        assert_eq!(top.saturating_div_to::<9, 9>(Dec32::ZERO, m), None);
        assert_eq!(a.saturating_div(Dec32::ZERO, m), None);
    }
}
