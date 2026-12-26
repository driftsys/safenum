use crate::int128::{fit_i64, shr_round_wide};
use crate::{
    Dec32, Rounding,
    angle::{degrees, radians},
    atan::{fx_atan2, fx_atan2_turns},
    convert::{
        at, clamp_i32, div_round, fits_i32, interp_round, midpoint_i32, sat_i32, shr_round,
        sqrt_round, to_i32,
    },
    exp::{fx_exp, fx_exp2, fx_exp10},
    log::{fx_ln, fx_log2, fx_log10},
    pow::{fx_pow, fx_powi},
    trig::{fx_sin_cos, fx_sin_cos_pair, fx_sin_cos_turns, fx_sin_cos_turns_pair},
};

/// Binary fixed point on 32 bits: `value = raw * 2^-F`, stored in an `i32`.
///
/// `F` is the number of fractional bits and must be at most 30; a larger
/// `F` is a build error as soon as a value is constructed. The sign bit
/// counts in the integer part, as in the `fixed` crate: `Fx32<24>` is Q8.24
/// (range `[-128, 128)`), `Fx32<16>` is Q16.16. In ARM `Qm.n` notation the
/// sign bit is extra, so ARM Q15.16 is `Fx32<16>` and ARM Q7.24 is
/// `Fx32<24>`.
///
/// The range check on `F` is evaluated when the code is generated: `cargo
/// build` and `cargo test` report it, `cargo check` alone does not.
///
/// ```compile_fail
/// // F = 31 is out of range.
/// let _ = safenum::Fx32::<31>::from_raw(1);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fx32<const F: u32>(pub(crate) i32);

impl<const F: u32> Fx32<F> {
    pub(crate) const SCALE_OK: () = assert!(F <= 30, "Fx32<F>: F must be at most 30");
    /// `2^F`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        1i64 << F
    };
    /// The value 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// The value 1 (`2^F` always fits in an `i32` for `F <= 30`).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "SCALE is 2^F <= 2^30, for F <= 30"
    )]
    pub const ONE: Self = Self::from_raw(Self::SCALE as i32);

    /// The value of raw integer `wide`, or `None` if it does not fit 32 bits.
    #[inline]
    pub(crate) const fn from_wide(wide: i64) -> Option<Self> {
        let () = Self::SCALE_OK;
        match to_i32(wide) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }
    /// The smallest value, `-2^(31-F)`.
    pub const MIN: Self = Self::from_raw(i32::MIN);
    /// The largest value, `2^(31-F) - 2^-F`.
    pub const MAX: Self = Self::from_raw(i32::MAX);

    /// Build from the raw scaled integer: `from_raw(1 << 23)` is 0.5 for
    /// `F = 24`.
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

    /// The fixed-point value equal to the integer `int`, or `None` if
    /// `int * 2^F` does not fit.
    ///
    /// ```compile_fail
    /// let _ = safenum::Fx32::<31>::checked_from_int(0);
    /// ```
    pub const fn checked_from_int(int: i32) -> Option<Self> {
        let () = Self::SCALE_OK;
        // |int| <= 2^31 and F <= 30: the shift stays within 2^61.
        let wide = (int as i64) << F;
        Self::from_wide(wide)
    }

    /// [`checked_from_int`](Self::checked_from_int), clamped to `MIN` or
    /// `MAX` when the integer does not fit.
    ///
    /// ```
    /// use safenum::Fx32;
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::Fx32;
    ///
    /// let xs = [Fx32::<8>::MAX, Fx32::<8>::ONE, Fx32::<8>::MIN];
    /// // MAX + 1 does not fit, the three together do.
    /// assert_eq!(Fx32::<8>::checked_sum(&xs), Some(Fx32::<8>::from_raw(Fx32::<8>::ONE.raw() - 1)));
    /// assert_eq!(Fx32::<8>::checked_sum(&[Fx32::<8>::MAX, Fx32::<8>::ONE]), None);
    /// assert_eq!(Fx32::<8>::checked_sum(&[]), Some(Fx32::<8>::ZERO));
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
    /// use safenum::Fx32;
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// // Three terms of 0.004 each: 0.012, where three rounded products give 0.
    /// let x = Fx32::<8>::from_raw(16);
    /// let y = Fx32::<8>::from_raw(6);
    /// let dot = Fx32::<8>::checked_dot(&[x, x, x], &[y, y, y], Rounding::Floor);
    /// assert_eq!(dot, Some(Fx32::<8>::from_raw(1)));
    /// assert_eq!(Fx32::<8>::checked_dot(&[x], &[y, y], Rounding::Floor), None);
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
        Some(shr_round_wide(sum, F, mode))
    }

    /// [`checked_dot`](Self::checked_dot), clamped to `MIN` or `MAX` when
    /// the rounded total does not fit. `None` only if the lengths differ: a
    /// product of two slices of different lengths has no value to clamp.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::Fx32;
    /// let x = Fx32::<16>::from_raw(-250);
    /// assert_eq!(x.signum(), -1);
    /// assert_eq!(Fx32::<16>::ZERO.signum(), 0);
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
    /// use safenum::Fx32;
    /// let (a, b) = (Fx32::<16>::from_raw(-300), Fx32::<16>::from_raw(200));
    /// assert_eq!(a.checked_abs_diff(b), Some(Fx32::from_raw(500)));
    /// assert_eq!(b.checked_abs_diff(a), a.checked_abs_diff(b));
    /// assert_eq!(Fx32::<16>::MIN.checked_abs_diff(Fx32::MAX), None);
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
    /// use safenum::{Fx32, Rounding};
    /// let (a, b) = (Fx32::<16>::from_raw(10), Fx32::<16>::from_raw(13));
    /// assert_eq!(a.midpoint(b, Rounding::Floor).raw(), 11);
    /// assert_eq!(a.midpoint(b, Rounding::NearestTiesEven).raw(), 12);
    /// let (lo, hi) = (Fx32::<16>::MIN, Fx32::<16>::MAX);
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

    /// The exact product, rounded back to `F` fractional bits per `mode`,
    /// as a wide integer.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a|, |b| <= 2^31: the product is within 2^62"
    )]
    const fn mul_wide(self, rhs: Self, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^62: fits in i64. The exact product has 2F bits.
        shr_round((self.0 as i64) * (rhs.0 as i64), F, mode)
    }

    /// Product rounded per `mode` and clamped to `[MIN, MAX]`.
    #[inline]
    pub const fn saturating_mul(self, rhs: Self, mode: Rounding) -> Self {
        Self(sat_i32(self.mul_wide(rhs, mode)))
    }

    /// `self * rhs + addend` rounded per `mode`, before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a * b| <= 2^62 and |c| * 2^F <= 2^61: the sum is within i64"
    )]
    const fn mul_add_wide(self, rhs: Self, addend: Self, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^62 and |c| * 2^F <= 2^61: the sum, exact with 2F
        // bits, stays within i64.
        let sum = (self.0 as i64) * (rhs.0 as i64) + (addend.0 as i64) * Self::SCALE;
        shr_round(sum, F, mode)
    }

    /// `self * rhs + addend`, rounded once per `mode`: the product is formed
    /// exactly, the addend is added exactly, and only the sum is rounded.
    /// The mode applies to the sum, which matters for `Trunc` and for the
    /// ties of the nearest modes, and a product that is out of range alone
    /// is not refused when the sum fits. `None` if the rounded sum does not
    /// fit.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let (a, b, c) = (Fx32::<8>::from_raw(321), Fx32::<8>::from_raw(897), Fx32::<8>::from_raw(3));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Floor), Some(Fx32::<8>::from_raw(1127)));
    /// // The product alone is out of range, the sum is not.
    /// let max = Fx32::<8>::MAX;
    /// let two = Fx32::<8>::from_raw(2 * Fx32::<8>::ONE.raw());
    /// assert_eq!(max.checked_mul(two, Rounding::Floor), None);
    /// assert_eq!(max.checked_mul_add(two, Fx32::<8>::MIN, Rounding::Floor), Some(Fx32::<8>::from_raw(max.raw() - 1)));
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

    /// Product rounded per `mode`, or `None` if it does not fit.
    #[inline]
    pub const fn checked_mul(self, rhs: Self, mode: Rounding) -> Option<Self> {
        let wide = self.mul_wide(rhs, mode);
        Self::from_wide(wide)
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
    /// use safenum::Fx32;
    ///
    /// type X = Fx32<16>;
    /// assert_eq!(Some(X::ONE.saturating_mul_int(3)), X::checked_from_int(3));
    /// assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
    /// assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
    /// assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
    /// ```
    #[inline]
    pub const fn saturating_mul_int(self, k: i32) -> Self {
        Self(self.0.saturating_mul(k))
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::Fx32;
    ///
    /// let (a, b) = (Fx32::<8>::from_raw(-700), Fx32::<8>::from_raw(300));
    /// // -7 = -3 * 3 + 2: the remainder is never negative.
    /// assert_eq!(a.checked_div_euclid(b), Some(-3));
    /// assert_eq!(a.checked_rem_euclid(b), Some(Fx32::<8>::from_raw(200)));
    /// assert_eq!(a.checked_div_euclid(Fx32::<8>::ZERO), None);
    /// // The one quotient that does not fit.
    /// assert_eq!(Fx32::<8>::MIN.checked_div_euclid(Fx32::<8>::from_raw(-1)), None);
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
    /// use safenum::Fx32;
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::Fx32;
    ///
    /// let turn = Fx32::<8>::from_raw(360_00);
    /// assert_eq!(Fx32::<8>::from_raw(-90_00).checked_rem_euclid(turn), Some(Fx32::<8>::from_raw(270_00)));
    /// assert_eq!(Fx32::<8>::from_raw(450_00).checked_rem_euclid(turn), Some(Fx32::<8>::from_raw(90_00)));
    /// assert_eq!(Fx32::<8>::MIN.checked_rem_euclid(Fx32::<8>::from_raw(-1)), Some(Fx32::<8>::ZERO));
    /// // By zero there is no remainder.
    /// assert_eq!(turn.checked_rem_euclid(Fx32::<8>::ZERO), None);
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

    /// The product `self * rhs` with `OUT` fractional bits, rounded per
    /// `mode`, before the range check. A result outside the `i32` range has
    /// the right sign but not necessarily the right magnitude.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|a|, |b| <= 2^31: the product is within 2^62; F and G are at most 30; each difference is taken in the branch where it is not negative"
    )]
    const fn mul_to_wide<const G: u32, const OUT: u32>(self, rhs: Fx32<G>, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        let () = Fx32::<G>::SCALE_OK;
        let () = Fx32::<OUT>::SCALE_OK;
        // |a * b| <= 2^62, with F + G <= 60 fractional bits.
        let prod = (self.0 as i64) * (rhs.0 as i64);
        let bits = F + G;
        if OUT <= bits {
            shr_round(prod, bits - OUT, mode)
        } else if fits_i32(prod) {
            // |prod| <= 2^31 and the shift is at most 30: within 2^61.
            prod << (OUT - bits)
        } else {
            // Shifting left by at least one bit only moves further out.
            prod
        }
    }

    /// Product of two formats into a third: `Fx32<F> * Fx32<G> -> Fx32<OUT>`,
    /// rounded per `mode` and clamped to the range of the result.
    ///
    /// The result format is explicit, usually through the binding:
    /// `let c: Fx32<24> = a.saturating_mul_to(b, mode);`. When `OUT` has at
    /// least `F + G` fractional bits the product is exact and `mode` is
    /// unused.
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 31 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let a = Fx32::<16>::ONE;
    /// let _: Fx32<31> = a.saturating_mul_to(Fx32::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn saturating_mul_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx32<G>,
        mode: Rounding,
    ) -> Fx32<OUT> {
        Fx32(sat_i32(self.mul_to_wide::<G, OUT>(rhs, mode)))
    }

    /// Product of two formats into a third, or `None` if the rounded
    /// product does not fit. See [`Self::saturating_mul_to`].
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 31 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let a = Fx32::<16>::ONE;
    /// let _: Option<Fx32<31>> = a.checked_mul_to(Fx32::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_mul_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx32<G>,
        mode: Rounding,
    ) -> Option<Fx32<OUT>> {
        let wide = self.mul_to_wide::<G, OUT>(rhs, mode);
        Fx32::<OUT>::from_wide(wide)
    }

    /// The quotient `Fx32<F> / Fx32<G>` rounded per `mode` to `OUT`
    /// fractional bits, before the range check. `None` on a zero divisor
    /// only. A quotient too large for the 64-bit working is returned as
    /// `i64::MAX` or `i64::MIN`, by its sign: it is far outside `i32`
    /// either way. Such a value is a marker to range-check or clamp, not a
    /// number to compute with.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "OUT, G and F are at most 30; each difference is taken in the branch where it is not negative"
    )]
    const fn div_to_wide<const G: u32, const OUT: u32>(
        self,
        rhs: Fx32<G>,
        mode: Rounding,
    ) -> Option<i64> {
        let () = Self::SCALE_OK;
        let () = Fx32::<G>::SCALE_OK;
        let () = Fx32::<OUT>::SCALE_OK;
        if rhs.0 == 0 {
            return None;
        }
        // raw_out = a * 2^(OUT + G - F) / b, with the exponent in -30..=60.
        let up = OUT + G;
        let quotient = if up >= F {
            // If a * 2^e leaves i64 its magnitude is at least 2^63, and
            // dividing by |b| <= 2^31 leaves at least 2^32: out of range.
            // (No exact quotient lies strictly between i32::MAX and
            // i32::MAX + 1, nor just below i32::MIN, so here rounding never
            // decides the range check.)
            match (self.0 as i64).checked_mul(1i64 << (up - F)) {
                Some(num) => div_round(num, rhs.0 as i64, mode),
                None => None,
            }
        } else {
            // |b| <= 2^31 and the shift is at most 30: within 2^61.
            div_round(self.0 as i64, (rhs.0 as i64) << (F - up), mode)
        };
        match quotient {
            Some(v) => Some(v),
            // The divisor is not zero, so the quotient left i64 (the product
            // above, or -2^63 / -1), which only the scaled numerator can do:
            // a is not zero either. Its sign is that of a * b.
            None if (self.0 ^ rhs.0) >= 0 => Some(i64::MAX),
            None => Some(i64::MIN),
        }
    }

    /// Quotient of two formats into a third: `Fx32<F> / Fx32<G> -> Fx32<OUT>`,
    /// rounded per `mode`. `None` on a zero divisor or when the rounded
    /// quotient does not fit.
    ///
    /// The exact quotient is rounded once; there is no intermediate
    /// rounding whatever the three formats are.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let distance = Fx32::<8>::from_raw(300 << 8); // 300
    /// let time = Fx32::<16>::from_raw(8 << 16); // 8
    /// let speed: Option<Fx32<12>> = distance.checked_div_to(time, Rounding::Floor);
    /// assert_eq!(speed, Some(Fx32::from_raw(37 << 12 | 1 << 11))); // 37.5
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 31 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let a = Fx32::<16>::ONE;
    /// let _: Option<Fx32<31>> = a.checked_div_to(Fx32::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_div_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx32<G>,
        mode: Rounding,
    ) -> Option<Fx32<OUT>> {
        match self.div_to_wide::<G, OUT>(rhs, mode) {
            Some(v) => Fx32::<OUT>::from_wide(v),
            _ => None,
        }
    }

    /// Quotient of two formats into a third, rounded per `mode` and clamped
    /// to the range of the result. `None` on a zero divisor only: a
    /// quotient by zero has no value to clamp to.
    ///
    /// The exact quotient is rounded once, then clamped; a result equal to
    /// `MIN` or `MAX` may stand for any quotient beyond it. See
    /// [`Self::checked_div_to`] to be told instead.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let torque = Fx32::<8>::from_raw(300 << 8); // 300
    /// let tiny = Fx32::<16>::from_raw(1); // 2^-16
    /// let q: Option<Fx32<12>> = torque.saturating_div_to(tiny, Rounding::Floor);
    /// assert_eq!(q, Some(Fx32::MAX)); // 300 * 2^16 does not fit Q20.12
    /// let q: Option<Fx32<12>> = torque.saturating_div_to(Fx32::<16>::ZERO, Rounding::Floor);
    /// assert_eq!(q, None);
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 31 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let a = Fx32::<16>::ONE;
    /// let _: Option<Fx32<31>> = a.saturating_div_to(Fx32::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn saturating_div_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx32<G>,
        mode: Rounding,
    ) -> Option<Fx32<OUT>> {
        match self.div_to_wide::<G, OUT>(rhs, mode) {
            Some(v) => Some(Fx32(sat_i32(v))),
            None => None,
        }
    }

    /// Quotient rounded per `mode`. `None` on a zero divisor or when the
    /// rounded quotient does not fit.
    pub const fn checked_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        self.checked_div_to::<F, F>(rhs, mode)
    }

    /// Quotient rounded per `mode` and clamped to `[MIN, MAX]`. `None` on a
    /// zero divisor only.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// type Q16 = Fx32<16>;
    /// let half = Q16::from_raw(1 << 15);
    /// assert_eq!(Q16::ONE.saturating_div(half, Rounding::Floor), Some(Q16::from_raw(2 << 16)));
    /// assert_eq!(Q16::MAX.saturating_div(half, Rounding::Floor), Some(Q16::MAX));
    /// assert_eq!(Q16::MAX.saturating_div(half.checked_neg().unwrap(), Rounding::Floor), Some(Q16::MIN));
    /// assert_eq!(Q16::ONE.saturating_div(Q16::ZERO, Rounding::Floor), None);
    /// ```
    pub const fn saturating_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        self.saturating_div_to::<F, F>(rhs, mode)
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
    /// use safenum::{Fx32, Rounding};
    /// let two = Fx32::<16>::checked_from_int(2).unwrap();
    /// // sqrt(2) = 1.41421356... = 92681.9 / 2^16
    /// assert_eq!(two.checked_sqrt(Rounding::Floor).unwrap().raw(), 92_681);
    /// assert_eq!(two.checked_sqrt(Rounding::NearestTiesEven).unwrap().raw(), 92_682);
    /// assert_eq!(Fx32::<16>::from_raw(-1).checked_sqrt(Rounding::Floor), None);
    /// ```
    pub const fn checked_sqrt(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 < 0 {
            return None;
        }
        // raw < 2^31 and F <= 30: the radicand is below 2^61, its root below
        // 2^31 even when rounded up, so the result always fits.
        let radicand = (self.0.unsigned_abs() as u64) << F;
        Self::from_wide(sqrt_round(radicand, mode).cast_signed())
    }

    /// The reciprocal `1 / self`, correctly rounded per `mode`. `None` for
    /// zero, or when the rounded result does not fit.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let four = Fx32::<16>::checked_from_int(4).unwrap();
    /// assert_eq!(four.checked_recip(Rounding::Floor).unwrap().raw(), 1 << 14); // 0.25
    /// let three = Fx32::<16>::checked_from_int(3).unwrap();
    /// // 1/3 = 21845.33 / 2^16
    /// assert_eq!(three.checked_recip(Rounding::Ceil).unwrap().raw(), 21_846);
    /// assert_eq!(Fx32::<16>::ZERO.checked_recip(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "SCALE <= 2^30, a constant: its square is at most 2^60"
    )]
    pub const fn checked_recip(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        // The raw result is 2^(2F) / raw, and 2^(2F) <= 2^60.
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(3).checked_hypot(q(-4), Rounding::Floor), Some(q(5)));
    /// // sqrt(2) = 92681.9 / 2^16
    /// assert_eq!(q(1).checked_hypot(q(1), Rounding::Floor).unwrap().raw(), 92_681);
    /// assert_eq!(Fx32::<16>::MAX.checked_hypot(Fx32::MAX, Rounding::Floor), None);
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::{Fx32, Rounding};
    /// let one = Fx32::<16>::ONE;
    /// // e = 2.718281828... = 178145.3 / 2^16
    /// assert_eq!(one.checked_exp(Rounding::Floor).unwrap().raw(), 178_145);
    /// assert_eq!(one.checked_exp(Rounding::Ceil).unwrap().raw(), 178_146);
    /// assert_eq!(Fx32::<16>::ZERO.checked_exp(Rounding::Ceil), Some(one));
    /// assert_eq!(Fx32::<16>::MAX.checked_exp(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_exp(self.0, F, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp`](Self::checked_exp), clamped to `MAX` when the
    /// result does not fit: an exponential is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(3).checked_exp2(Rounding::Floor), Some(q(8)));
    /// assert_eq!(q(-2).checked_exp2(Rounding::Ceil).unwrap().raw(), 1 << 14); // 0.25
    /// // 2^0.5 = 1.41421356... = 92681.9 / 2^16
    /// let half = Fx32::<16>::from_raw(1 << 15);
    /// assert_eq!(half.checked_exp2(Rounding::NearestTiesEven).unwrap().raw(), 92_682);
    /// assert_eq!(q(15).checked_exp2(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp2(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_exp2(self.0, F, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp2`](Self::checked_exp2), clamped to `MAX` when the
    /// result does not fit: a power of two is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// fit. For a non-negative integer argument the result is exact.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(2).checked_exp10(Rounding::Floor), Some(q(100)));
    /// // 10^-1 = 6553.6 / 2^16
    /// assert_eq!(q(-1).checked_exp10(Rounding::Floor).unwrap().raw(), 6_553);
    /// assert_eq!(q(5).checked_exp10(Rounding::Floor), None);
    /// ```
    pub const fn checked_exp10(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_exp10(self.0, F, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_exp10`](Self::checked_exp10), clamped to `MAX` when the
    /// result does not fit: a power of ten is positive, so it leaves the range
    /// upwards only.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// magnitude. For `F <= 16`, where a shorter computation is enough, the
    /// two bounds are `(1/2 + 2^-19)` and `(1 + 2^-18)`. `ln 1` is exactly
    /// zero.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let two = Fx32::<16>::checked_from_int(2).unwrap();
    /// // ln 2 = 0.693147... = 45426.09 / 2^16
    /// assert_eq!(two.checked_ln(Rounding::Floor).unwrap().raw(), 45_426);
    /// assert_eq!(two.checked_ln(Rounding::Ceil).unwrap().raw(), 45_427);
    /// assert_eq!(Fx32::<16>::ONE.checked_ln(Rounding::Ceil), Some(Fx32::ZERO));
    /// assert_eq!(Fx32::<16>::ZERO.checked_ln(Rounding::Floor), None);
    /// ```
    pub const fn checked_ln(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_ln(self.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<30>;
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(8).checked_log2(Rounding::Floor), Some(q(3)));
    /// // 0.25 = 2^-2
    /// assert_eq!(Fx32::<16>::from_raw(1 << 14).checked_log2(Rounding::Ceil), Some(q(-2)));
    /// // log2(3) = 1.584962... = 103872.1 / 2^16
    /// assert_eq!(q(3).checked_log2(Rounding::NearestTiesEven).unwrap().raw(), 103_872);
    /// ```
    pub const fn checked_log2(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_log2(self.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<30>;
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
    /// ten (from one up) is exact.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(1000).checked_log10(Rounding::Floor), Some(q(3)));
    /// // log10(2) = 0.30103... = 19728.3 / 2^16
    /// assert_eq!(q(2).checked_log10(Rounding::Floor).unwrap().raw(), 19_728);
    /// assert_eq!(q(-1).checked_log10(Rounding::Floor), None);
    /// ```
    pub const fn checked_log10(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_log10(self.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<30>;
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// assert_eq!(q(-3).checked_powi(3, Rounding::Floor), Some(q(-27)));
    /// // 2^-2 = 0.25
    /// assert_eq!(q(2).checked_powi(-2, Rounding::Floor).unwrap().raw(), 1 << 14);
    /// // 1.5^20 = 3325.2567...
    /// let x = Fx32::<16>::from_raw(3 << 15);
    /// assert_eq!(x.checked_powi(20, Rounding::Floor).unwrap().raw(), 217_924_025);
    /// assert_eq!(q(200).checked_powi(3, Rounding::Floor), None);
    /// assert_eq!(Fx32::<16>::ZERO.checked_powi(-1, Rounding::Floor), None);
    /// ```
    pub const fn checked_powi(self, n: i32, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_powi(self.0, n, F, mode) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_powi`](Self::checked_powi), clamped to `MIN` or `MAX` when
    /// the result does not fit: `MIN` for an odd power of a negative value,
    /// `MAX` otherwise. `None` for zero to a negative power only.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
    /// let half = Fx32::<16>::from_raw(1 << 15);
    /// // 4^0.5 = 2 and 4^-0.5 = 0.5, exactly.
    /// assert_eq!(q(4).checked_pow(half, Rounding::Floor), Some(q(2)));
    /// assert_eq!(q(4).checked_pow(half.checked_neg().unwrap(), Rounding::Ceil), Some(half));
    /// // 2^0.5 = 1.41421356..., that is 92681.9 steps.
    /// assert_eq!(q(2).checked_pow(half, Rounding::Floor).unwrap().raw(), 92_681);
    /// assert_eq!(q(2).checked_pow(half, Rounding::Ceil).unwrap().raw(), 92_682);
    /// // An integer exponent is `checked_powi`.
    /// assert_eq!(q(-3).checked_pow(q(3), Rounding::Floor), Some(q(-27)));
    /// assert_eq!(q(-3).checked_pow(half, Rounding::Floor), None);
    /// ```
    pub const fn checked_pow(self, exp: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_pow(self.0, exp.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<16>;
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
    /// `F <= 16`, where a shorter computation is enough, the two bounds are
    /// `(1/2 + 2^-19)` and `(1 + 2^-18)`. `sin(0)` is zero, and the
    /// magnitude never exceeds one nor that of `self`.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let x = Fx32::<16>::checked_from_int(1).unwrap();
    /// // sin(1) = 0.84147098..., that is 55146.6 steps.
    /// assert_eq!(x.sin(Rounding::Floor).raw(), 55_146);
    /// assert_eq!(x.sin(Rounding::Ceil).raw(), 55_147);
    /// assert_eq!(Fx32::<16>::ZERO.sin(Rounding::Floor), Fx32::ZERO);
    /// ```
    pub const fn sin(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(fx_sin_cos(self.0, F, false, mode))
    }

    /// The cosine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful, with the bound of [`sin`](Self::sin).
    /// `cos(0)` is one, and the result never exceeds one, in any mode.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let x = Fx32::<16>::checked_from_int(1).unwrap();
    /// // cos(1) = 0.54030230..., that is 35409.2 steps.
    /// assert_eq!(x.cos(Rounding::Floor).raw(), 35_409);
    /// assert_eq!(x.cos(Rounding::Ceil).raw(), 35_410);
    /// assert_eq!(Fx32::<16>::ZERO.cos(Rounding::Floor), x);
    /// // Never above one: the cosine of one raw step.
    /// assert_eq!(Fx32::<16>::from_raw(1).cos(Rounding::Ceil), x);
    /// ```
    pub const fn cos(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(fx_sin_cos(self.0, F, true, mode))
    }

    /// The sine and the cosine of `self`, an angle in radians, from one
    /// reduction of the argument: the values of [`sin`](Self::sin) and
    /// [`cos`](Self::cos), in that order, for less than the cost of the
    /// two calls.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let x = Fx32::<16>::ONE;
    /// let (sin, cos) = x.sin_cos(Rounding::Floor);
    /// assert_eq!((sin, cos), (x.sin(Rounding::Floor), x.cos(Rounding::Floor)));
    /// ```
    pub const fn sin_cos(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = fx_sin_cos_pair(self.0, F, mode);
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
    /// use safenum::{Fx32, Rounding};
    /// let one = Fx32::<16>::ONE;
    /// // An eighth of a turn: sin(pi / 4) = 0.70710678..., that is 46340.9 steps.
    /// let eighth = Fx32::<16>::from_raw(one.raw() / 8);
    /// assert_eq!(eighth.sin_turns(Rounding::Floor).raw(), 46_340);
    /// assert_eq!(eighth.sin_turns(Rounding::Ceil).raw(), 46_341);
    /// // The quarter turns are exact, in every mode.
    /// let quarter = Fx32::<16>::from_raw(one.raw() / 4);
    /// assert_eq!(quarter.sin_turns(Rounding::Floor), one);
    /// assert_eq!(one.sin_turns(Rounding::Ceil), Fx32::ZERO);
    /// // A whole turn changes nothing.
    /// let further = Fx32::<16>::from_raw(5 * one.raw() + one.raw() / 8);
    /// assert_eq!(further.sin_turns(Rounding::Floor), eighth.sin_turns(Rounding::Floor));
    /// ```
    pub const fn sin_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(fx_sin_cos_turns(self.0, F, false, mode))
    }

    /// The cosine of `self`, an angle in turns: `cos(2 pi self)`. Never
    /// `None`: the result is within one in magnitude.
    ///
    /// Exact where [`sin_turns`](Self::sin_turns) is, and faithful
    /// elsewhere, with the same bound.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let one = Fx32::<16>::ONE;
    /// let eighth = Fx32::<16>::from_raw(one.raw() / 8);
    /// assert_eq!(eighth.cos_turns(Rounding::Floor).raw(), 46_340);
    /// // The quarter turns are exact, in every mode.
    /// let quarter = Fx32::<16>::from_raw(one.raw() / 4);
    /// assert_eq!(Fx32::<16>::ZERO.cos_turns(Rounding::Floor), one);
    /// assert_eq!(quarter.cos_turns(Rounding::Ceil), Fx32::ZERO);
    /// assert_eq!(Fx32::<16>::from_raw(one.raw() / 2).cos_turns(Rounding::Floor).raw(), -one.raw());
    /// ```
    pub const fn cos_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(fx_sin_cos_turns(self.0, F, true, mode))
    }

    /// The sine and the cosine of `self`, an angle in turns, from one
    /// reduction: the values of [`sin_turns`](Self::sin_turns) and
    /// [`cos_turns`](Self::cos_turns), in that order.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let eighth = Fx32::<16>::from_raw(Fx32::<16>::ONE.raw() / 8);
    /// let (sin, cos) = eighth.sin_cos_turns(Rounding::Ceil);
    /// assert_eq!((sin, cos), (eighth.sin_turns(Rounding::Ceil), eighth.cos_turns(Rounding::Ceil)));
    /// assert_eq!(sin.raw(), 46_341);
    /// ```
    pub const fn sin_cos_turns(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = fx_sin_cos_turns_pair(self.0, F, mode);
        (Self(sin), Self(cos))
    }

    /// The angle of the point `(x, self)`, in radians: `atan2(self, x)`, in
    /// `(-pi, pi]`, with `self` the ordinate. `None` when both are zero,
    /// and when the angle does not fit (only in `Fx32<30>`, beyond 2
    /// radians).
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-25)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-24)` of a step. The angle of
    /// a point of the positive `x` axis is zero, exactly.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    /// let q = |n| Fx32::<16>::checked_from_int(n).unwrap();
    /// // pi / 4 = 0.78539816..., that is 51471.85 steps.
    /// assert_eq!(q(1).checked_atan2(q(1), Rounding::Floor).unwrap().raw(), 51_471);
    /// assert_eq!(q(1).checked_atan2(q(1), Rounding::Ceil).unwrap().raw(), 51_472);
    /// // -pi / 2 = -1.57079632..., that is -102943.71 steps.
    /// assert_eq!(q(-3).checked_atan2(q(0), Rounding::Floor).unwrap().raw(), -102_944);
    /// assert_eq!(q(0).checked_atan2(q(5), Rounding::Ceil), Some(q(0)));
    /// assert_eq!(q(0).checked_atan2(q(0), Rounding::Floor), None);
    /// // pi is not a value of Fx32<30>.
    /// let one = Fx32::<30>::ONE;
    /// assert_eq!(Fx32::<30>::ZERO.checked_atan2(one.checked_neg().unwrap(), Rounding::Floor), None);
    /// ```
    pub const fn checked_atan2(self, x: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_atan2(self.0, x.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    ///
    /// type X = Fx32<30>;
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
    /// use safenum::{Fx32, Rounding};
    /// let x = Fx32::<16>::checked_from_int(1).unwrap();
    /// assert_eq!(x.atan(Rounding::Floor).raw(), 51_471);
    /// assert_eq!(x.atan(Rounding::Ceil).raw(), 51_472);
    /// assert_eq!(Fx32::<16>::ZERO.atan(Rounding::Ceil), Fx32::ZERO);
    /// ```
    pub const fn atan(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match fx_atan2(self.0, 1 << F, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |n: i32| Fx32::<16>::checked_from_int(n).unwrap();
    /// let one = Fx32::<16>::ONE.raw();
    /// // The eight directions are exact: (1, 1) is an eighth of a turn.
    /// assert_eq!(q(1).checked_atan2_turns(q(1), Rounding::Floor).unwrap().raw(), one / 8);
    /// assert_eq!(q(2).checked_atan2_turns(q(0), Rounding::Ceil).unwrap().raw(), one / 4);
    /// assert_eq!(q(0).checked_atan2_turns(q(-5), Rounding::Floor).unwrap().raw(), one / 2);
    /// assert_eq!(q(-1).checked_atan2_turns(q(-1), Rounding::Floor).unwrap().raw(), -3 * (one / 8));
    /// // Elsewhere the directed modes are one step apart.
    /// let floor = q(3).checked_atan2_turns(q(4), Rounding::Floor).unwrap();
    /// let ceil = q(3).checked_atan2_turns(q(4), Rounding::Ceil).unwrap();
    /// assert_eq!(ceil.raw() - floor.raw(), 1);
    /// assert_eq!(q(0).checked_atan2_turns(q(0), Rounding::Floor), None);
    /// ```
    pub const fn checked_atan2_turns(self, x: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        match fx_atan2_turns(self.0, x.0, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    /// let q = |n: i32| Fx32::<16>::checked_from_int(n).unwrap();
    /// assert_eq!(q(1).atan_turns(Rounding::Floor).raw(), Fx32::<16>::ONE.raw() / 8);
    /// // atan(2) is 0.17620819... turn, that is 11547.98 steps.
    /// assert_eq!(q(2).atan_turns(Rounding::Floor).raw(), 11_547);
    /// assert_eq!(q(-2).atan_turns(Rounding::Floor).raw(), -11_548);
    /// assert_eq!(Fx32::<16>::ZERO.atan_turns(Rounding::Ceil), Fx32::ZERO);
    /// ```
    pub const fn atan_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match fx_atan2_turns(self.0, 1 << F, F, mode) {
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
    /// use safenum::{Fx32, Rounding};
    /// let one = Fx32::<16>::ONE;
    /// // 180 / pi, that is 3754936.21 steps.
    /// assert_eq!(one.checked_to_degrees(Rounding::Floor).unwrap().raw(), 3_754_936);
    /// assert_eq!(one.checked_to_degrees(Rounding::Ceil).unwrap().raw(), 3_754_937);
    /// assert_eq!(one.checked_neg().unwrap().checked_to_degrees(Rounding::Floor).unwrap().raw(), -3_754_937);
    /// assert_eq!(Fx32::<16>::MAX.checked_to_degrees(Rounding::Floor), None);
    /// assert_eq!(Fx32::<16>::MAX.saturating_to_degrees(Rounding::Floor), Fx32::MAX);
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
    /// use safenum::{Fx32, Rounding};
    /// let half_turn = Fx32::<16>::checked_from_int(180).unwrap();
    /// // pi, that is 205887.42 steps.
    /// assert_eq!(half_turn.to_radians(Rounding::Floor).raw(), 205_887);
    /// assert_eq!(half_turn.to_radians(Rounding::Ceil).raw(), 205_888);
    /// assert_eq!(half_turn.checked_neg().unwrap().to_radians(Rounding::Trunc).raw(), -205_887);
    /// assert_eq!(Fx32::<16>::ZERO.to_radians(Rounding::Ceil), Fx32::ZERO);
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
    /// use safenum::{Fx32, Rounding};
    /// let a = Fx32::<16>::checked_from_int(10).unwrap();
    /// let b = Fx32::<16>::checked_from_int(20).unwrap();
    /// let quarter = Fx32::<8>::from_raw(64); // 0.25
    /// let x = a.checked_lerp(b, quarter, Rounding::NearestTiesEven).unwrap();
    /// assert_eq!(x.raw(), 12 << 16 | 1 << 15); // 12.5
    /// let two = Fx32::<8>::checked_from_int(2).unwrap();
    /// assert_eq!(a.checked_lerp(b, two, Rounding::Floor), None);
    /// ```
    pub const fn checked_lerp<const T: u32>(
        self,
        to: Self,
        t: Fx32<T>,
        mode: Rounding,
    ) -> Option<Self> {
        let () = Self::SCALE_OK;
        let () = Fx32::<T>::SCALE_OK;
        if t.0 < 0 || t.0 as i64 > Fx32::<T>::SCALE {
            return None;
        }
        // 0 <= t <= 1: both are their own magnitude.
        let den = Fx32::<T>::ONE.0.unsigned_abs();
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
    /// use safenum::{Fx32, Rounding};
    /// type X = Fx32<8>;
    /// type Y = Fx32<16>;
    /// let xs = [X::from_raw(0), X::from_raw(256), X::from_raw(1024)]; // 0, 1, 4
    /// let ys = [Y::from_raw(0), Y::from_raw(1 << 16), Y::from_raw(2 << 16)]; // 0, 1, 2
    /// let y = X::from_raw(640).checked_interp(&xs, &ys, Rounding::Floor).unwrap(); // x = 2.5
    /// assert_eq!(y.raw(), 3 << 15); // 1.5
    /// assert_eq!(X::from_raw(1025).checked_interp(&xs, &ys, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n >= 1 after the test above; lo + bit < 2^(k + 1) with 2^k <= n, a slice length, below half the range of usize; lo is an index below n"
    )]
    pub const fn checked_interp<const G: u32>(
        self,
        xs: &[Self],
        ys: &[Fx32<G>],
        mode: Rounding,
    ) -> Option<Fx32<G>> {
        let () = Self::SCALE_OK;
        let () = Fx32::<G>::SCALE_OK;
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
        Some(Fx32(interp_round(y0.0, y1.0, num, den, mode)))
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
    /// use safenum::{Fx32, Rounding};
    /// type X = Fx32<8>;
    /// type Y = Fx32<16>;
    /// let m = Rounding::Floor;
    /// let xs = [X::from_raw(0), X::from_raw(40)];
    /// let ys = [Y::from_raw(1 << 16), Y::from_raw(3 * (1 << 16))]; // 1, 3
    /// assert_eq!(X::from_raw(20).saturating_interp(&xs, &ys, m), Some(Y::from_raw(2 * (1 << 16))));
    /// assert_eq!(X::from_raw(-5).saturating_interp(&xs, &ys, m), Some(ys[0]));
    /// assert_eq!(X::MAX.saturating_interp(&xs, &ys, m), Some(ys[1]));
    /// assert_eq!(X::from_raw(20).saturating_interp(&xs, &ys[..1], m), None);
    /// ```
    pub const fn saturating_interp<const G: u32>(
        self,
        xs: &[Self],
        ys: &[Fx32<G>],
        mode: Rounding,
    ) -> Option<Fx32<G>> {
        let held = match (xs.first(), xs.last()) {
            (Some(first), Some(last)) => Self(clamp_i32(self.0, first.0, last.0)),
            _ => self,
        };
        held.checked_interp(xs, ys, mode)
    }

    /// Round to an integer per `mode`. Never fails: the magnitude of the
    /// result cannot exceed that of `raw`.
    #[inline]
    pub const fn round_to_int(self, mode: Rounding) -> i32 {
        let () = Self::SCALE_OK;
        sat_i32(shr_round(self.0 as i64, F, mode))
    }

    /// The fractional part, exact: what is left of the value once its
    /// integer part, rounded towards zero, is taken away. It has the sign of
    /// the value (or is zero), its magnitude is below 1, and
    /// `round_to_int(Trunc) + fract()` is the value. This is the convention
    /// of `f64::fract`.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let x = Fx32::<8>::from_raw(0x0c80);
    /// assert_eq!(x.fract(), Fx32::<8>::from_raw(0x80));
    /// assert_eq!(Fx32::<8>::ONE.fract(), Fx32::<8>::ZERO);
    /// // A negative value has a negative fractional part.
    /// let y = Fx32::<8>::from_raw(-0x0c80);
    /// assert_eq!(y.round_to_int(Rounding::Trunc), -12);
    /// assert_eq!(y.fract(), Fx32::<8>::from_raw(-0x80));
    /// ```
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the divisor is ONE = 2^F >= 1: never zero, never -1"
    )]
    pub const fn fract(self) -> Self {
        Self(self.0 % Self::ONE.0)
    }

    /// Change the number of fractional bits.
    ///
    /// To more bits (`F2 >= F`) the result is exact and `mode` is unused;
    /// `None` if it does not fit. To fewer bits the value is rounded per
    /// `mode` and always fits.
    ///
    /// ```compile_fail
    /// // The target is checked too: F2 = 31 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let _ = Fx32::<16>::ONE.checked_rescale::<31>(Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "each difference is taken in the branch where it is not negative"
    )]
    pub const fn checked_rescale<const F2: u32>(self, mode: Rounding) -> Option<Fx32<F2>> {
        let () = Self::SCALE_OK;
        let () = Fx32::<F2>::SCALE_OK;
        let wide = if F2 >= F {
            // |raw| <= 2^31 and the shift is at most 30: within 2^61.
            (self.0 as i64) << (F2 - F)
        } else {
            shr_round(self.0 as i64, F - F2, mode)
        };
        Fx32::<F2>::from_wide(wide)
    }

    /// [`checked_rescale`](Self::checked_rescale), clamped to the `MIN` or
    /// `MAX` of the new format when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Fx32, Rounding};
    ///
    /// let m = Rounding::Floor;
    /// assert_eq!(Fx32::<16>::ONE.saturating_rescale::<24>(m), Fx32::<24>::ONE);
    /// assert_eq!(Fx32::<16>::MAX.saturating_rescale::<24>(m), Fx32::<24>::MAX);
    /// assert_eq!(Fx32::<16>::MIN.saturating_rescale::<24>(m), Fx32::<24>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_rescale<const F2: u32>(self, mode: Rounding) -> Fx32<F2> {
        match self.checked_rescale::<F2>(mode) {
            Some(v) => v,
            None if self.0.is_negative() => Fx32::<F2>::MIN,
            None => Fx32::<F2>::MAX,
        }
    }

    /// The value as a `D`-digit decimal, before the range check:
    /// `round(raw * 10^D / 2^F)`.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|raw| <= 2^31 and the scale 10^D is at most 10^9: the product is below 2^61"
    )]
    const fn to_dec_wide<const D: u32>(self, mode: Rounding) -> i64 {
        let () = Self::SCALE_OK;
        // |raw| * 10^D <= 2^31 * 10^9 < 2^61.
        let num = (self.0 as i64) * Dec32::<D>::SCALE;
        shr_round(num, F, mode)
    }

    /// Convert to decimal with `D` digits, clamping to the range of the
    /// result.
    ///
    /// `D` must be at most 9 (compile-time check). The result is the value
    /// rounded to a multiple of `10^-D` per `mode`, saturating at the `i32`
    /// range. When not saturated, the directed modes (`Floor`, `Ceil`,
    /// `Trunc`) err by less than `10^-D` and the nearest modes by at most
    /// `0.5 * 10^-D`.
    ///
    /// ```compile_fail
    /// // D = 10 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let _ = Fx32::<16>::ONE.saturating_to_dec::<10>(Rounding::Floor);
    /// ```
    pub const fn saturating_to_dec<const D: u32>(self, mode: Rounding) -> Dec32<D> {
        Dec32(sat_i32(self.to_dec_wide::<D>(mode)))
    }

    /// Convert to decimal with `D` digits, or `None` if the rounded value
    /// does not fit.
    ///
    /// Same rounding and error bounds as [`Self::saturating_to_dec`].
    ///
    /// ```compile_fail
    /// // D = 10 is out of range.
    /// use safenum::{Fx32, Rounding};
    /// let _ = Fx32::<16>::ONE.checked_to_dec::<10>(Rounding::Floor);
    /// ```
    pub const fn checked_to_dec<const D: u32>(self, mode: Rounding) -> Option<Dec32<D>> {
        let wide = self.to_dec_wide::<D>(mode);
        Dec32::<D>::from_wide(wide)
    }
}

impl<const F: u32> Default for Fx32<F> {
    fn default() -> Self {
        Self::ZERO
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

    type Q24 = Fx32<24>;
    type Q16 = Fx32<16>;
    const fn q24(raw: i32) -> Q24 {
        Q24::from_raw(raw)
    }
    const fn q16(raw: i32) -> Q16 {
        Q16::from_raw(raw)
    }
    const ONE: i32 = 1 << 24;
    const HALF: i32 = 1 << 23;

    #[test]
    fn recip_known_values() {
        // Columns follow MODES. Q16.16: 1/3 = 21845.33 steps.
        for (raw, want) in [
            (1 << 16, [1 << 16; 6]),
            (2 << 16, [1 << 15; 6]),
            (1 << 15, [2 << 16; 6]),
            (-(1 << 16), [-(1 << 16); 6]),
            (3 << 16, [21_845, 21_846, 21_845, 21_845, 21_845, 21_845]),
            (
                -(3 << 16),
                [-21_846, -21_845, -21_845, -21_845, -21_845, -21_845],
            ),
            // 2^32 / 3 = 1431655765.33: the largest result of a positive raw.
            (
                3,
                [
                    1_431_655_765,
                    1_431_655_766,
                    1_431_655_765,
                    1_431_655_765,
                    1_431_655_765,
                    1_431_655_765,
                ],
            ),
            // 2^32 / MAX = 2.0000000009.
            (i32::MAX, [2, 3, 2, 2, 2, 2]),
            // 2^32 / MIN = -2 exactly.
            (i32::MIN, [-2; 6]),
            // 2^32 / -2 = -2^31: the smallest value, exactly.
            (-2, [i32::MIN; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    q16(raw).checked_recip(mode),
                    Some(q16(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for mode in MODES {
            assert_eq!(q16(0).checked_recip(mode), None);
            // 2^32 and 2^31 are out of range; so is -2^32.
            assert_eq!(q16(1).checked_recip(mode), None);
            assert_eq!(q16(2).checked_recip(mode), None);
            assert_eq!(q16(-1).checked_recip(mode), None);
        }
        // Ties, in a format with one fractional bit: 4 / 8 = 0.5 of a step.
        let q1 = Fx32::<1>::from_raw;
        for (raw, want) in [(8, [0, 1, 0, 1, 0, 1]), (-8, [-1, 0, 0, -1, 0, 0])] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    q1(raw).checked_recip(mode),
                    Some(q1(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        // Fx32<0>: 1 / n is -1, 0 or 1 by rounding; Fx32<30>: 1 / 1 = 1.
        assert_eq!(
            Fx32::<0>::from_raw(1).checked_recip(Floor).map(Fx32::raw),
            Some(1)
        );
        assert_eq!(
            Fx32::<0>::from_raw(3).checked_recip(Floor).map(Fx32::raw),
            Some(0)
        );
        assert_eq!(
            Fx32::<0>::from_raw(3).checked_recip(Ceil).map(Fx32::raw),
            Some(1)
        );
        assert_eq!(Fx32::<30>::ONE.checked_recip(Floor), Some(Fx32::<30>::ONE));
        // In Q2.30, 1 / 0.5 = 2 is out of range and 1 / -0.5 = -2 is MIN.
        assert_eq!(Fx32::<30>::from_raw(1 << 29).checked_recip(Floor), None);
        assert_eq!(
            Fx32::<30>::from_raw(-(1 << 29)).checked_recip(Floor),
            Some(Fx32::MIN)
        );
    }

    #[test]
    fn hypot_known_values() {
        for mode in MODES {
            // 3-4-5 with every combination of signs, and the degenerate cases.
            for (a, b) in [(3, 4), (-3, 4), (3, -4), (-3, -4), (4, 3)] {
                assert_eq!(
                    q16(a << 16).checked_hypot(q16(b << 16), mode),
                    Some(q16(5 << 16))
                );
            }
            assert_eq!(q16(0).checked_hypot(q16(0), mode), Some(q16(0)));
            assert_eq!(q16(-7).checked_hypot(q16(0), mode), Some(q16(7)));
            assert_eq!(
                q16(0).checked_hypot(q16(i32::MAX), mode),
                Some(q16(i32::MAX))
            );
            // |MIN| = 2^31 does not fit, alone or with anything.
            assert_eq!(q16(i32::MIN).checked_hypot(q16(0), mode), None);
            assert_eq!(q16(i32::MIN).checked_hypot(q16(i32::MIN), mode), None);
            assert_eq!(q16(i32::MAX).checked_hypot(q16(i32::MAX), mode), None);
            // sqrt(MAX^2 + 65536^2) = 2^31 + 2e-10: just out, in every mode.
            assert_eq!(q16(i32::MAX).checked_hypot(q16(65_536), mode), None);
        }
        // Columns follow MODES.
        for (a, b, want) in [
            // sqrt(2) = 92681.90 steps; sqrt(5) raw = 2.236.
            (
                1 << 16,
                1 << 16,
                [
                    Some(92_681),
                    Some(92_682),
                    Some(92_681),
                    Some(92_682),
                    Some(92_682),
                    Some(92_682),
                ],
            ),
            (1, 2, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
            (
                -1,
                -1,
                [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)],
            ),
            // 2147483646.60 and 2147483647.31: the top of the range.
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
            // MAX + 2e-10: only rounding up leaves the range.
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
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    q16(a).checked_hypot(q16(b), mode),
                    want.map(q16),
                    "{a} {b} {mode:?}"
                );
            }
        }
        // The format does not enter: same raw result with 0 and 30 bits.
        assert_eq!(
            Fx32::<0>::from_raw(3)
                .checked_hypot(Fx32::from_raw(4), Floor)
                .map(Fx32::raw),
            Some(5)
        );
        assert_eq!(
            Fx32::<30>::from_raw(3)
                .checked_hypot(Fx32::from_raw(4), Floor)
                .map(Fx32::raw),
            Some(5)
        );
    }

    #[test]
    fn lerp_known_values() {
        // Q16.16 ends 10 and 20; weight in Q.8.
        let (a, b) = (q16(10 << 16), q16(20 << 16));
        let w = |raw| Fx32::<8>::from_raw(raw);
        for mode in MODES {
            assert_eq!(a.checked_lerp(b, w(0), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(256), mode), Some(b));
            assert_eq!(a.checked_lerp(b, w(128), mode), Some(q16(15 << 16)));
            assert_eq!(b.checked_lerp(a, w(64), mode), Some(q16(35 << 15)));
            assert_eq!(a.checked_lerp(a, w(77), mode), Some(a));
            // The weight must be in [0, 1].
            assert_eq!(a.checked_lerp(b, w(-1), mode), None);
            assert_eq!(a.checked_lerp(b, w(257), mode), None);
            assert_eq!(a.checked_lerp(b, w(i32::MIN), mode), None);
            assert_eq!(a.checked_lerp(b, w(i32::MAX), mode), None);
            // The widest pair of ends never overflows.
            let (lo, hi) = (q16(i32::MIN), q16(i32::MAX));
            assert_eq!(lo.checked_lerp(hi, w(256), mode), Some(hi));
            assert_eq!(hi.checked_lerp(lo, w(256), mode), Some(lo));
        }
        // Raw ends 0 and 1, weight 1/4, 1/2, 3/4: 0.25, 0.5, 0.75 of a step.
        // Columns follow MODES.
        let (z, one) = (q16(0), q16(1));
        for (t, want) in [
            (64, [0, 1, 0, 0, 0, 0]),
            (128, [0, 1, 0, 1, 0, 1]),
            (192, [0, 1, 0, 1, 1, 1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    z.checked_lerp(one, w(t), mode),
                    Some(q16(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // Raw ends 0 and -1: -0.25, -0.5, -0.75 of a step.
        for (t, want) in [
            (64, [-1, 0, 0, 0, 0, 0]),
            (128, [-1, 0, 0, -1, 0, 0]),
            (192, [-1, 0, 0, -1, -1, -1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    z.checked_lerp(q16(-1), w(t), mode),
                    Some(q16(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // A weight format with no fractional bit only has 0 and 1.
        let w0 = |raw| Fx32::<0>::from_raw(raw);
        assert_eq!(a.checked_lerp(b, w0(0), Floor), Some(a));
        assert_eq!(a.checked_lerp(b, w0(1), Floor), Some(b));
        assert_eq!(a.checked_lerp(b, w0(2), Floor), None);
    }

    #[test]
    fn interp_known_values() {
        // x in Q.8 at 0, 1, 4; y in Q16.16 at 0, 3, -3 (raw values).
        let xs = [
            Fx32::<8>::from_raw(0),
            Fx32::from_raw(256),
            Fx32::from_raw(1024),
        ];
        let ys = [q16(0), q16(3), q16(-3)];
        let at = |x: i32, mode| Fx32::<8>::from_raw(x).checked_interp(&xs, &ys, mode);
        for mode in MODES {
            // The points of the table.
            assert_eq!(at(0, mode), Some(q16(0)));
            assert_eq!(at(256, mode), Some(q16(3)));
            assert_eq!(at(1024, mode), Some(q16(-3)));
            // An exact interior point: the middle of the second segment.
            assert_eq!(at(640, mode), Some(q16(0)));
            // Outside: no extrapolation.
            assert_eq!(at(-1, mode), None);
            assert_eq!(at(1025, mode), None);
            assert_eq!(at(i32::MIN, mode), None);
            assert_eq!(at(i32::MAX, mode), None);
            // Malformed tables.
            assert_eq!(
                Fx32::<8>::from_raw(0).checked_interp(&xs[..0], &ys[..0], mode),
                None
            );
            assert_eq!(
                Fx32::<8>::from_raw(0).checked_interp(&xs, &ys[..2], mode),
                None
            );
            assert_eq!(
                Fx32::<8>::from_raw(0).checked_interp(&xs[..2], &ys, mode),
                None
            );
            // One point: only that point is inside.
            assert_eq!(
                Fx32::<8>::from_raw(0).checked_interp(&xs[..1], &ys[..1], mode),
                Some(q16(0))
            );
            assert_eq!(
                Fx32::<8>::from_raw(1).checked_interp(&xs[..1], &ys[..1], mode),
                None
            );
        }
        // First segment at x = 0.5: 1.5 steps. Second at x = 1 + 1/256:
        // 3 - 6/768 steps = 2.992, and at x = 4 - 1/256: -2.992. Columns
        // follow MODES.
        for (x, want) in [
            (128, [1, 2, 1, 2, 2, 2]),
            (257, [2, 3, 2, 3, 3, 3]),
            (1023, [-3, -2, -2, -3, -3, -3]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(at(x, mode), Some(q16(want)), "{x} {mode:?}");
            }
        }
        // The last segment is used for its right end, and the first for its
        // left end, with full-range points.
        let xs = [Fx32::<8>::from_raw(i32::MIN), Fx32::from_raw(i32::MAX)];
        let ys = [q16(i32::MAX), q16(i32::MIN)];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(ys[0]));
        assert_eq!(xs[1].checked_interp(&xs, &ys, Floor), Some(ys[1]));
        assert_eq!(
            Fx32::<8>::from_raw(i32::MAX - 1).checked_interp(&xs, &ys, Floor),
            Some(q16(i32::MIN + 1))
        );
        // Repeated points: no panic, and a table value comes back.
        let xs = [Fx32::<8>::from_raw(5), Fx32::from_raw(5)];
        let ys = [q16(1), q16(9)];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(q16(9)));
        // Points out of order: two adjacent entries that bracket the abscissa.
        let xs = [
            Fx32::<8>::from_raw(0),
            Fx32::from_raw(9),
            Fx32::from_raw(4),
            Fx32::from_raw(10),
        ];
        let ys = [q16(0), q16(90), q16(40), q16(100)];
        assert_eq!(
            Fx32::<8>::from_raw(6).checked_interp(&xs, &ys, Floor),
            Some(q16(60))
        );
        assert_eq!(
            Fx32::<8>::from_raw(2).checked_interp(&xs, &ys, Floor),
            Some(q16(20))
        );
    }

    #[test]
    fn sqrt_known_values() {
        // Columns follow MODES: Floor, Ceil, Trunc, then the nearest modes.
        // Q16.16: sqrt(2) = 92681.90, sqrt(3) = 113511.68, sqrt(0.25) = 0.5.
        for (raw, want) in [
            (0, [0; 6]),
            (1 << 16, [1 << 16; 6]),
            (4 << 16, [2 << 16; 6]),
            (1 << 14, [1 << 15; 6]),
            (2 << 16, [92_681, 92_682, 92_681, 92_682, 92_682, 92_682]),
            (
                3 << 16,
                [113_511, 113_512, 113_511, 113_512, 113_512, 113_512],
            ),
            // One raw step: sqrt(2^-16) = 2^-8 exactly.
            (1, [256; 6]),
            // sqrt(32767.99998) = 181.0193358: 11863283.19 raw steps.
            (
                i32::MAX,
                [
                    11_863_283, 11_863_284, 11_863_283, 11_863_283, 11_863_283, 11_863_283,
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    q16(raw).checked_sqrt(mode),
                    Some(q16(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for mode in MODES {
            assert_eq!(q16(-1).checked_sqrt(mode), None);
            assert_eq!(q16(i32::MIN).checked_sqrt(mode), None);
            // Fx32<0> is the integer square root; Fx32<30> the widest radicand.
            assert_eq!(
                Fx32::<0>::from_raw(144).checked_sqrt(mode).map(Fx32::raw),
                Some(12)
            );
            assert_eq!(Fx32::<30>::ONE.checked_sqrt(mode), Some(Fx32::<30>::ONE));
        }
        // sqrt(2^31 - 1) = 46340.95.
        assert_eq!(
            Fx32::<0>::from_raw(i32::MAX)
                .checked_sqrt(Floor)
                .map(Fx32::raw),
            Some(46_340)
        );
        assert_eq!(
            Fx32::<0>::from_raw(i32::MAX)
                .checked_sqrt(Ceil)
                .map(Fx32::raw),
            Some(46_341)
        );
        // The largest result: sqrt(2 - 2^-30) in Q2.30 = 1518500249.6 steps.
        let top = Fx32::<30>::from_raw(i32::MAX);
        assert_eq!(top.checked_sqrt(Floor).map(Fx32::raw), Some(1_518_500_249));
        assert_eq!(top.checked_sqrt(Ceil).map(Fx32::raw), Some(1_518_500_250));
        assert_eq!(
            top.checked_sqrt(NearestTiesEven).map(Fx32::raw),
            Some(1_518_500_250)
        );
    }

    #[test]
    fn constants() {
        assert_eq!(Fx32::<0>::SCALE, 1);
        assert_eq!(Q24::SCALE, 1 << 24);
        assert_eq!(Fx32::<30>::SCALE, 1 << 30);
        assert_eq!(Q24::ZERO.raw(), 0);
        assert_eq!(Q24::ONE.raw(), ONE);
        assert_eq!(Fx32::<0>::ONE.raw(), 1);
        assert_eq!(Fx32::<30>::ONE.raw(), 1 << 30);
        assert_eq!(Q24::MIN.raw(), i32::MIN);
        assert_eq!(Q24::MAX.raw(), i32::MAX);
        assert_eq!(Q24::default(), Q24::ZERO);
        for raw in [i32::MIN, -1, 0, 1, i32::MAX] {
            assert_eq!(q24(raw).raw(), raw);
        }
    }

    #[test]
    fn from_int() {
        assert_eq!(Q24::checked_from_int(0), Some(Q24::ZERO));
        assert_eq!(Q24::checked_from_int(1), Some(Q24::ONE));
        assert_eq!(Q24::checked_from_int(-3), Some(q24(-3 * ONE)));
        // Q8.24 holds the integers -128..=127.
        assert_eq!(Q24::checked_from_int(127), Some(q24(127 * ONE)));
        assert_eq!(Q24::checked_from_int(128), None);
        assert_eq!(Q24::checked_from_int(-128), Some(Q24::MIN));
        assert_eq!(Q24::checked_from_int(-129), None);
        assert_eq!(Q24::checked_from_int(i32::MAX), None);
        assert_eq!(Q24::checked_from_int(i32::MIN), None);
        assert_eq!(Fx32::<0>::checked_from_int(i32::MIN), Some(Fx32::MIN));
        assert_eq!(Fx32::<0>::checked_from_int(i32::MAX), Some(Fx32::MAX));
        // Q2.30 holds -2..=1.
        assert_eq!(Fx32::<30>::checked_from_int(1), Some(Fx32::ONE));
        assert_eq!(Fx32::<30>::checked_from_int(2), None);
        assert_eq!(Fx32::<30>::checked_from_int(-2), Some(Fx32::MIN));
        assert_eq!(Fx32::<30>::checked_from_int(-3), None);
    }

    #[test]
    fn add_sub_neg_abs() {
        assert_eq!(q24(HALF).checked_add(q24(HALF)), Some(Q24::ONE));
        assert_eq!(q24(HALF).checked_sub(q24(ONE)), Some(q24(-HALF)));
        assert_eq!(Q24::MAX.checked_add(q24(1)), None);
        assert_eq!(Q24::MIN.checked_sub(q24(1)), None);
        assert_eq!(Q24::MIN.checked_add(Q24::MAX), Some(q24(-1)));
        assert_eq!(q24(0).checked_sub(Q24::MIN), None);
        assert_eq!(Q24::MAX.saturating_add(q24(1)), Q24::MAX);
        assert_eq!(Q24::MIN.saturating_sub(q24(1)), Q24::MIN);
        assert_eq!(Q24::MIN.saturating_add(q24(-1)), Q24::MIN);
        assert_eq!(Q24::MAX.saturating_sub(q24(-1)), Q24::MAX);
        assert_eq!(q24(5).saturating_sub(q24(7)), q24(-2));
        assert_eq!(q24(5).checked_neg(), Some(q24(-5)));
        assert_eq!(Q24::MAX.checked_neg(), Some(q24(i32::MIN + 1)));
        assert_eq!(Q24::MIN.checked_neg(), None);
        assert_eq!(q24(-5).checked_abs(), Some(q24(5)));
        assert_eq!(Q24::MIN.checked_abs(), None);
        assert!(q24(-1) < q24(0));
        assert!(Q24::MIN < Q24::MAX);
    }

    #[test]
    fn mul_known_values() {
        for mode in MODES {
            // Exact products are the same in every mode.
            assert_eq!(q24(HALF).saturating_mul(q24(HALF), mode), q24(1 << 22));
            assert_eq!(
                q24(3 * ONE).saturating_mul(q24(-2 * ONE), mode),
                q24(-6 * ONE)
            );
            assert_eq!(Q24::ONE.saturating_mul(q24(12_345), mode), q24(12_345));
            assert_eq!(q24(-ONE).saturating_mul(q24(12_345), mode), q24(-12_345));
            assert_eq!(Q24::ZERO.saturating_mul(Q24::MIN, mode), Q24::ZERO);
            assert_eq!(Q24::MAX.saturating_mul(Q24::ONE, mode), Q24::MAX);
            assert_eq!(Q24::MIN.saturating_mul(Q24::ONE, mode), Q24::MIN);
        }
        // 1 lsb * 0.5 = half an lsb: a tie.
        assert_eq!(q24(1).saturating_mul(q24(HALF), Floor), q24(0));
        assert_eq!(q24(1).saturating_mul(q24(HALF), Trunc), q24(0));
        assert_eq!(q24(1).saturating_mul(q24(HALF), NearestTiesAway), q24(1));
        assert_eq!(q24(1).saturating_mul(q24(HALF), NearestTiesEven), q24(0));
        assert_eq!(q24(3).saturating_mul(q24(HALF), NearestTiesEven), q24(2));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), Floor), q24(-1));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), Trunc), q24(0));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), NearestTiesAway), q24(-1));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), NearestTiesEven), q24(0));
        assert_eq!(q24(-3).saturating_mul(q24(HALF), NearestTiesEven), q24(-2));
    }

    #[test]
    fn mul_saturates_and_checks() {
        let sixteen = q24(16 * ONE);
        for mode in MODES {
            // 16 * 8 = 128 is one lsb past MAX; 16 * -8 = -128 is exactly MIN.
            assert_eq!(sixteen.saturating_mul(q24(8 * ONE), mode), Q24::MAX);
            assert_eq!(sixteen.checked_mul(q24(8 * ONE), mode), None);
            assert_eq!(sixteen.saturating_mul(q24(-8 * ONE), mode), Q24::MIN);
            assert_eq!(sixteen.checked_mul(q24(-8 * ONE), mode), Some(Q24::MIN));
            assert_eq!(Q24::MIN.saturating_mul(Q24::MIN, mode), Q24::MAX);
            assert_eq!(Q24::MIN.checked_mul(Q24::MIN, mode), None);
            assert_eq!(Q24::MIN.saturating_mul(Q24::MAX, mode), Q24::MIN);
            assert_eq!(Q24::MAX.checked_mul(Q24::MAX, mode), None);
            assert_eq!(q24(HALF).checked_mul(q24(HALF), mode), Some(q24(1 << 22)));
            // F = 0 is plain integer multiplication.
            assert_eq!(
                Fx32::<0>::from_raw(46_341).checked_mul(Fx32::from_raw(46_341), mode),
                None
            );
            assert_eq!(
                Fx32::<0>::from_raw(46_340).checked_mul(Fx32::from_raw(46_340), mode),
                Some(Fx32::from_raw(2_147_395_600))
            );
        }
        // MAX * MAX in Q2.30 is just under 4: clamps.
        assert_eq!(Fx32::<30>::MAX.saturating_mul(Fx32::MAX, Floor), Fx32::MAX);
        // Rounding up across the top of the range is caught. At F = 1,
        // 65535 * 65537 = 2^32 - 1 raw, that is i32::MAX + 0.5 lsb.
        let (a, b) = (Fx32::<1>::from_raw(65_535), Fx32::<1>::from_raw(65_537));
        assert_eq!(a.checked_mul(b, Floor), Some(Fx32::MAX));
        assert_eq!(a.checked_mul(b, Trunc), Some(Fx32::MAX));
        assert_eq!(a.checked_mul(b, NearestTiesAway), None);
        assert_eq!(a.checked_mul(b, NearestTiesEven), None);
        assert_eq!(a.saturating_mul(b, NearestTiesAway), Fx32::MAX);
    }

    #[test]
    fn mul_to_formats() {
        // Q16.16 * Q8.24 -> Q16.16: 3.0 * 0.5 = 1.5.
        let c: Q16 = q16(3 << 16).saturating_mul_to(q24(HALF), Floor);
        assert_eq!(c, q16(3 << 15));
        // Same operands into Q8.24.
        let c: Q24 = q16(3 << 16).saturating_mul_to(q24(HALF), Floor);
        assert_eq!(c, q24(3 * HALF));
        // Same format in and out is saturating_mul.
        for (a, b) in [
            (1, HALF),
            (-3, HALF),
            (ONE, ONE),
            (i32::MIN, i32::MAX),
            (12_345, -6_789),
        ] {
            for mode in MODES {
                let c: Q24 = q24(a).saturating_mul_to(q24(b), mode);
                assert_eq!(c, q24(a).saturating_mul(q24(b), mode));
            }
        }
        // Rounding when bits are dropped: Q0 * Q1 -> Q0, 3 * 0.5 = 1.5.
        let three = Fx32::<0>::from_raw(3);
        let half = Fx32::<1>::from_raw(1);
        let r = |mode| -> i32 { three.saturating_mul_to::<1, 0>(half, mode).raw() };
        assert_eq!(r(Floor), 1);
        assert_eq!(r(Trunc), 1);
        assert_eq!(r(NearestTiesAway), 2);
        assert_eq!(r(NearestTiesEven), 2);
        let minus = Fx32::<0>::from_raw(-3);
        let r = |mode| -> i32 { minus.saturating_mul_to::<1, 0>(half, mode).raw() };
        assert_eq!(r(Floor), -2);
        assert_eq!(r(Trunc), -1);
        assert_eq!(r(NearestTiesAway), -2);
        assert_eq!(r(NearestTiesEven), -2);
        // Widening the fraction is exact: Q0 * Q0 -> Q8.24.
        let c: Q24 = Fx32::<0>::from_raw(5).saturating_mul_to(Fx32::<0>::from_raw(-7), Floor);
        assert_eq!(c, q24(-35 * ONE));
        // ... and saturates on both sides, including products beyond i32.
        let c: Q24 = Fx32::<0>::from_raw(16).saturating_mul_to(Fx32::<0>::from_raw(8), Floor);
        assert_eq!(c, Q24::MAX);
        let c: Q24 = Fx32::<0>::from_raw(16).saturating_mul_to(Fx32::<0>::from_raw(-8), Floor);
        assert_eq!(c, Q24::MIN);
        let c: Q24 = Fx32::<0>::from_raw(-16).saturating_mul_to(Fx32::<0>::from_raw(-9), Floor);
        assert_eq!(c, Q24::MAX);
        let c: Q24 = Fx32::<0>::MIN.saturating_mul_to(Fx32::<0>::MIN, Floor);
        assert_eq!(c, Q24::MAX);
        let c: Q24 = Fx32::<0>::MIN.saturating_mul_to(Fx32::<0>::MAX, Floor);
        assert_eq!(c, Q24::MIN);
        let c: Fx32<1> = Fx32::<0>::MIN.saturating_mul_to(Fx32::<0>::ONE, Floor);
        assert_eq!(c, Fx32::MIN);
        // The widest drop: Q2.30 * Q2.30 -> Q32.0, 1.0 * 1.0 = 1.
        let c: Fx32<0> = Fx32::<30>::ONE.saturating_mul_to(Fx32::<30>::ONE, Floor);
        assert_eq!(c, Fx32::ONE);
        let c: Fx32<0> = Fx32::<30>::MIN.saturating_mul_to(Fx32::<30>::MIN, NearestTiesEven);
        assert_eq!(c.raw(), 4);
    }

    #[test]
    fn div_known_values() {
        for mode in MODES {
            assert_eq!(Q24::ONE.checked_div(q24(2 * ONE), mode), Some(q24(HALF)));
            assert_eq!(
                q24(-6 * ONE).checked_div(q24(3 * ONE), mode),
                Some(q24(-2 * ONE))
            );
            assert_eq!(
                q24(6 * ONE).checked_div(q24(-3 * ONE), mode),
                Some(q24(-2 * ONE))
            );
            assert_eq!(q24(12_345).checked_div(Q24::ONE, mode), Some(q24(12_345)));
            assert_eq!(Q24::ZERO.checked_div(q24(1), mode), Some(Q24::ZERO));
            assert_eq!(Q24::ONE.checked_div(Q24::ZERO, mode), None);
            assert_eq!(Q24::ZERO.checked_div(Q24::ZERO, mode), None);
            // 1 / 2^-24 = 2^24: far out of range.
            assert_eq!(Q24::ONE.checked_div(q24(1), mode), None);
            // MIN / -1 = +128: out of range. MIN / 1 is fine.
            assert_eq!(Q24::MIN.checked_div(q24(-ONE), mode), None);
            assert_eq!(Q24::MIN.checked_div(Q24::ONE, mode), Some(Q24::MIN));
            assert_eq!(
                Q24::MAX.checked_div(q24(-ONE), mode),
                Some(q24(i32::MIN + 1))
            );
            assert_eq!(Q24::MIN.checked_div(Q24::MIN, mode), Some(Q24::ONE));
        }
        // 1 / 3 = 0.333...: 2^24 / 3 = 5592405.33
        assert_eq!(
            Q24::ONE.checked_div(q24(3 * ONE), Floor),
            Some(q24(5_592_405))
        );
        assert_eq!(
            Q24::ONE.checked_div(q24(3 * ONE), NearestTiesEven),
            Some(q24(5_592_405))
        );
        assert_eq!(
            q24(2 * ONE).checked_div(q24(3 * ONE), NearestTiesEven),
            Some(q24(11_184_811))
        );
        assert_eq!(
            q24(-ONE).checked_div(q24(3 * ONE), Floor),
            Some(q24(-5_592_406))
        );
        assert_eq!(
            q24(-ONE).checked_div(q24(3 * ONE), Trunc),
            Some(q24(-5_592_405))
        );
        // A tie: (1 lsb) / 2 at F = 0.
        let one = Fx32::<0>::from_raw(1);
        let two = Fx32::<0>::from_raw(2);
        assert_eq!(one.checked_div(two, Floor), Some(Fx32::from_raw(0)));
        assert_eq!(
            one.checked_div(two, NearestTiesAway),
            Some(Fx32::from_raw(1))
        );
        assert_eq!(
            one.checked_div(two, NearestTiesEven),
            Some(Fx32::from_raw(0))
        );
        assert_eq!(
            Fx32::<0>::from_raw(-1).checked_div(two, NearestTiesAway),
            Some(Fx32::from_raw(-1))
        );
        assert_eq!(
            Fx32::<0>::from_raw(3).checked_div(two, NearestTiesEven),
            Some(Fx32::from_raw(2))
        );
    }

    #[test]
    fn round_to_int_table() {
        // (value in halves at F = 1, Floor, Trunc, TiesAway, TiesEven)
        let table = [
            (0, 0, 0, 0, 0),
            (1, 0, 0, 1, 0),
            (2, 1, 1, 1, 1),
            (3, 1, 1, 2, 2),
            (5, 2, 2, 3, 2),
            (-1, -1, 0, -1, 0),
            (-2, -1, -1, -1, -1),
            (-3, -2, -1, -2, -2),
            (-5, -3, -2, -3, -2),
            (
                i32::MAX,
                1_073_741_823,
                1_073_741_823,
                1_073_741_824,
                1_073_741_824,
            ),
            (
                i32::MIN,
                -1_073_741_824,
                -1_073_741_824,
                -1_073_741_824,
                -1_073_741_824,
            ),
        ];
        for (raw, floor, trunc, away, even) in table {
            let x = Fx32::<1>::from_raw(raw);
            assert_eq!(x.round_to_int(Floor), floor, "floor {raw}");
            assert_eq!(x.round_to_int(Trunc), trunc, "trunc {raw}");
            assert_eq!(x.round_to_int(NearestTiesAway), away, "away {raw}");
            assert_eq!(x.round_to_int(NearestTiesEven), even, "even {raw}");
        }
        assert_eq!(q24(ONE + HALF).round_to_int(NearestTiesEven), 2);
        assert_eq!(q24(ONE + HALF - 1).round_to_int(NearestTiesEven), 1);
        assert_eq!(Q24::MAX.round_to_int(Floor), 127);
        assert_eq!(Q24::MAX.round_to_int(NearestTiesEven), 128);
        assert_eq!(Q24::MIN.round_to_int(Trunc), -128);
        for raw in [i32::MIN, -1, 0, 1, i32::MAX] {
            assert_eq!(Fx32::<0>::from_raw(raw).round_to_int(NearestTiesAway), raw);
        }
        assert_eq!(Fx32::<30>::MAX.round_to_int(Floor), 1);
        assert_eq!(Fx32::<30>::MAX.round_to_int(NearestTiesEven), 2);
        assert_eq!(Fx32::<30>::MIN.round_to_int(Floor), -2);
    }

    #[test]
    fn rescale() {
        // More bits: exact or None.
        let x: Option<Q24> = q16(3 << 15).checked_rescale(Floor);
        assert_eq!(x, Some(q24(3 * HALF)));
        let x: Option<Q24> = q16(127 << 16).checked_rescale(Floor);
        assert_eq!(x, Some(q24(127 * ONE)));
        let x: Option<Q24> = q16(128 << 16).checked_rescale(Floor);
        assert_eq!(x, None);
        let x: Option<Q24> = q16(-128 << 16).checked_rescale(Floor);
        assert_eq!(x, Some(Q24::MIN));
        let x: Option<Q24> = q16((-128 << 16) - 1).checked_rescale(Floor);
        assert_eq!(x, None);
        let x: Option<Q24> = q24(-77).checked_rescale(Trunc);
        assert_eq!(x, Some(q24(-77)));
        let x: Option<Fx32<30>> = Fx32::<0>::MIN.checked_rescale(Floor);
        assert_eq!(x, None);
        // Fewer bits: rounded. 0x180 at 8 dropped bits is 1.5 lsb.
        let cases = [
            (0x180, Floor, 1),
            (0x180, Trunc, 1),
            (0x180, NearestTiesAway, 2),
            (0x180, NearestTiesEven, 2),
            (0x280, NearestTiesEven, 2),
            (0x17f, NearestTiesAway, 1),
            (-0x180, Floor, -2),
            (-0x180, Trunc, -1),
            (-0x180, NearestTiesAway, -2),
            (-0x180, NearestTiesEven, -2),
            (-0x280, NearestTiesEven, -2),
            (-0x281, NearestTiesEven, -3),
        ];
        for (raw, mode, want) in cases {
            let got: Option<Q16> = q24(raw).checked_rescale(mode);
            assert_eq!(got, Some(q16(want)), "{raw:#x} {mode:?}");
        }
        // Dropping bits always fits (the magnitude shrinks).
        for mode in MODES {
            let x: Option<Fx32<0>> = Fx32::<30>::MAX.checked_rescale(mode);
            assert!(x.is_some());
            let x: Option<Fx32<0>> = Fx32::<30>::MIN.checked_rescale(mode);
            assert_eq!(x, Some(Fx32::from_raw(-2)));
        }
    }

    #[test]
    fn to_dec_known_values() {
        for mode in MODES {
            assert_eq!(Q24::ONE.saturating_to_dec::<2>(mode).raw(), 100);
            assert_eq!(q24(HALF).saturating_to_dec::<2>(mode).raw(), 50);
            assert_eq!(q24(-(1 << 22)).saturating_to_dec::<2>(mode).raw(), -25);
            assert_eq!(Q24::ZERO.saturating_to_dec::<2>(mode).raw(), 0);
        }
        // 1/8 at two digits is 12.5: a tie.
        let eighth = q24(1 << 21);
        assert_eq!(eighth.saturating_to_dec::<2>(Floor).raw(), 12);
        assert_eq!(eighth.saturating_to_dec::<2>(Trunc).raw(), 12);
        assert_eq!(eighth.saturating_to_dec::<2>(NearestTiesAway).raw(), 13);
        assert_eq!(eighth.saturating_to_dec::<2>(NearestTiesEven).raw(), 12);
        assert_eq!(
            q24(3 << 21).saturating_to_dec::<2>(NearestTiesEven).raw(),
            38
        ); // 37.5
        let minus = q24(-(1 << 21));
        assert_eq!(minus.saturating_to_dec::<2>(Floor).raw(), -13);
        assert_eq!(minus.saturating_to_dec::<2>(Trunc).raw(), -12);
        assert_eq!(minus.saturating_to_dec::<2>(NearestTiesAway).raw(), -13);
        assert_eq!(minus.saturating_to_dec::<2>(NearestTiesEven).raw(), -12);
        // The ends of Q8.24: -128.00 and 127.99999994.
        assert_eq!(Q24::MIN.saturating_to_dec::<2>(Floor).raw(), -12_800);
        assert_eq!(Q24::MAX.saturating_to_dec::<2>(Floor).raw(), 12_799);
        assert_eq!(
            Q24::MAX.saturating_to_dec::<2>(NearestTiesEven).raw(),
            12_800
        );
        // Saturation needs 10^D > 2^F: Q32.0 to nine digits.
        assert_eq!(
            Fx32::<0>::from_raw(2).saturating_to_dec::<9>(Floor).raw(),
            2_000_000_000
        );
        assert_eq!(
            Fx32::<0>::from_raw(3).saturating_to_dec::<9>(Floor),
            Dec32::MAX
        );
        assert_eq!(
            Fx32::<0>::from_raw(-3).saturating_to_dec::<9>(Floor),
            Dec32::MIN
        );
        assert_eq!(Fx32::<0>::MAX.saturating_to_dec::<9>(Trunc), Dec32::MAX);
        assert_eq!(Fx32::<0>::MIN.saturating_to_dec::<9>(Trunc), Dec32::MIN);
        assert_eq!(Fx32::<0>::MIN.saturating_to_dec::<0>(Floor), Dec32::MIN);
    }

    #[test]
    fn mul_div_int() {
        assert_eq!(q24(HALF).checked_mul_int(3), Some(q24(3 * HALF)));
        assert_eq!(q24(HALF).checked_mul_int(-1), Some(q24(-HALF)));
        assert_eq!(q24(HALF).checked_mul_int(0), Some(Q24::ZERO));
        assert_eq!(Q24::MAX.checked_mul_int(2), None);
        assert_eq!(Q24::MIN.checked_mul_int(-1), None);
        assert_eq!(Q24::MIN.checked_mul_int(1), Some(Q24::MIN));
        assert_eq!(q24(1 << 30).checked_mul_int(2), None);
        assert_eq!(q24(-(1 << 30)).checked_mul_int(2), Some(Q24::MIN));
        // 5 lsb / 2 and its opposite: ties. Columns as MODES.
        for (raw, k, want) in [
            (5, 2, [2, 3, 2, 3, 2, 3]),
            (-5, 2, [-3, -2, -2, -3, -2, -2]),
            (5, -2, [-3, -2, -2, -3, -2, -2]),
            (-5, -2, [2, 3, 2, 3, 2, 3]),
            (7, 3, [2, 3, 2, 2, 2, 2]),
            (3 * ONE, 3, [ONE; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    q24(raw).checked_div_int(k, mode),
                    Some(q24(want)),
                    "{raw} / {k} {mode:?}"
                );
            }
        }
        for mode in MODES {
            assert_eq!(q24(1).checked_div_int(0, mode), None);
            assert_eq!(Q24::ZERO.checked_div_int(0, mode), None);
            assert_eq!(Q24::MIN.checked_div_int(-1, mode), None);
            assert_eq!(Q24::MIN.checked_div_int(1, mode), Some(Q24::MIN));
            assert_eq!(Q24::MAX.checked_div_int(-1, mode), Some(q24(i32::MIN + 1)));
            assert_eq!(Q24::MIN.checked_div_int(i32::MIN, mode), Some(q24(1)));
        }
    }

    /// The two modes added after the first four, on every rounding path.
    #[test]
    fn ceil_and_ties_up() {
        // Half an lsb, positive and negative.
        assert_eq!(q24(1).saturating_mul(q24(HALF), Ceil), q24(1));
        assert_eq!(q24(1).saturating_mul(q24(HALF), NearestTiesUp), q24(1));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), Ceil), q24(0));
        assert_eq!(q24(-1).saturating_mul(q24(HALF), NearestTiesUp), q24(0));
        assert_eq!(q24(-3).saturating_mul(q24(HALF), Ceil), q24(-1));
        assert_eq!(q24(-3).saturating_mul(q24(HALF), NearestTiesUp), q24(-1));
        assert_eq!(
            q24(-3).checked_mul(q24(HALF), NearestTiesAway),
            Some(q24(-2))
        );
        // (value in halves at F = 1, Ceil, TiesUp)
        for (raw, ceil, up) in [
            (0, 0, 0),
            (1, 1, 1),
            (2, 1, 1),
            (3, 2, 2),
            (-1, 0, 0),
            (-2, -1, -1),
            (-3, -1, -1),
            (-5, -2, -2),
            (i32::MAX, 1_073_741_824, 1_073_741_824),
            (i32::MIN, -1_073_741_824, -1_073_741_824),
        ] {
            let x = Fx32::<1>::from_raw(raw);
            assert_eq!(x.round_to_int(Ceil), ceil, "ceil {raw}");
            assert_eq!(x.round_to_int(NearestTiesUp), up, "up {raw}");
        }
        assert_eq!(q24(1).round_to_int(Ceil), 1);
        assert_eq!(q24(-1).round_to_int(Ceil), 0);
        assert_eq!(q24(HALF - 1).round_to_int(NearestTiesUp), 0);
        // 1/8 at two digits is 12.5.
        assert_eq!(q24(1 << 21).saturating_to_dec::<2>(Ceil).raw(), 13);
        assert_eq!(q24(1 << 21).saturating_to_dec::<2>(NearestTiesUp).raw(), 13);
        assert_eq!(q24(-(1 << 21)).saturating_to_dec::<2>(Ceil).raw(), -12);
        assert_eq!(
            q24(-(1 << 21)).saturating_to_dec::<2>(NearestTiesUp).raw(),
            -12
        );
        // 1.5 lsb when eight bits are dropped.
        for (raw, mode, want) in [
            (0x180, Ceil, 2),
            (0x180, NearestTiesUp, 2),
            (0x101, Ceil, 2),
            (-0x180, Ceil, -1),
            (-0x180, NearestTiesUp, -1),
            (-0x181, NearestTiesUp, -2),
        ] {
            let got: Option<Q16> = q24(raw).checked_rescale(mode);
            assert_eq!(got, Some(q16(want)), "{raw:#x} {mode:?}");
        }
        // 1 / 3 = 0.333...: 2^24 / 3 = 5592405.33
        assert_eq!(
            Q24::ONE.checked_div(q24(3 * ONE), Ceil),
            Some(q24(5_592_406))
        );
        assert_eq!(
            q24(-ONE).checked_div(q24(3 * ONE), Ceil),
            Some(q24(-5_592_405))
        );
        assert_eq!(
            Fx32::<0>::from_raw(-1).checked_div(Fx32::from_raw(2), NearestTiesUp),
            Some(Fx32::from_raw(0))
        );
        assert_eq!(
            Fx32::<0>::from_raw(1).checked_div(Fx32::from_raw(-2), NearestTiesUp),
            Some(Fx32::from_raw(0))
        );
        assert_eq!(
            Fx32::<0>::from_raw(-1).checked_div(Fx32::from_raw(-2), NearestTiesUp),
            Some(Fx32::from_raw(1))
        );
    }

    #[test]
    fn checked_mul_to_range() {
        for mode in MODES {
            // Q16.16 * Q8.24 -> Q16.16: 3.0 * 0.5 = 1.5.
            let c: Option<Q16> = q16(3 << 16).checked_mul_to(q24(HALF), mode);
            assert_eq!(c, Some(q16(3 << 15)));
            // Integers into Q8.24: 16 * 8 = 128 is out, 16 * -8 is MIN.
            let int = |a: i32, b: i32| -> Option<Q24> {
                Fx32::<0>::from_raw(a).checked_mul_to(Fx32::<0>::from_raw(b), mode)
            };
            assert_eq!(int(5, -7), Some(q24(-35 * ONE)));
            assert_eq!(int(16, 8), None);
            assert_eq!(int(16, -8), Some(Q24::MIN));
            assert_eq!(int(-16, -9), None);
            assert_eq!(int(i32::MIN, i32::MIN), None);
            assert_eq!(int(i32::MIN, i32::MAX), None);
            assert_eq!(int(65_536, 65_536), None);
            // Same format: checked_mul.
            for (a, b) in [
                (1, HALF),
                (-3, HALF),
                (ONE, ONE),
                (i32::MIN, i32::MAX),
                (16 * ONE, 8 * ONE),
            ] {
                let c: Option<Q24> = q24(a).checked_mul_to(q24(b), mode);
                assert_eq!(c, q24(a).checked_mul(q24(b), mode));
            }
        }
        // Q2.30 squared into integers: 2.0 * 2.0 = 4.
        let c: Option<Fx32<0>> = Fx32::<30>::MIN.checked_mul_to(Fx32::<30>::MIN, Floor);
        assert_eq!(c, Some(Fx32::from_raw(4)));
        // Rounding up across the top of the range, as for checked_mul.
        let (a, b) = (Fx32::<1>::from_raw(65_535), Fx32::<0>::from_raw(65_537));
        let c: Option<Fx32<0>> = a.checked_mul_to(b, Floor);
        assert_eq!(c, Some(Fx32::MAX));
        let c: Option<Fx32<0>> = a.checked_mul_to(b, Ceil);
        assert_eq!(c, None);
    }

    #[test]
    fn div_to_formats() {
        // 300 (Q24.8) / 8 (Q16.16) -> Q20.12: 37.5.
        let (distance, time) = (Fx32::<8>::from_raw(300 << 8), q16(8 << 16));
        for mode in MODES {
            let speed: Option<Fx32<12>> = distance.checked_div_to(time, mode);
            assert_eq!(speed, Some(Fx32::from_raw((37 << 12) + (1 << 11))));
            // Same format in and out is checked_div.
            for (a, b) in [
                (ONE, 3 * ONE),
                (-ONE, 3 * ONE),
                (ONE, 1),
                (i32::MIN, -ONE),
                (i32::MIN, i32::MIN),
                (5, 0),
            ] {
                let c: Option<Q24> = q24(a).checked_div_to(q24(b), mode);
                assert_eq!(c, q24(a).checked_div(q24(b), mode));
            }
            let c: Option<Q16> = q24(ONE).checked_div_to(Q16::ZERO, mode);
            assert_eq!(c, None);
        }
        // 1 / 3 into Q16.16: 65536 / 3 = 21845.33
        let third = |mode| -> Option<Q16> { Q24::ONE.checked_div_to(q24(3 * ONE), mode) };
        assert_eq!(third(Floor), Some(q16(21_845)));
        assert_eq!(third(Ceil), Some(q16(21_846)));
        assert_eq!(third(NearestTiesEven), Some(q16(21_845)));
        // Integers: 1 / 2 is a tie at F = 0. Columns as MODES.
        for (a, b, want) in [
            (1, 2, [0, 1, 0, 1, 0, 1]),
            (-1, 2, [-1, 0, 0, -1, 0, 0]),
            (3, -2, [-2, -1, -1, -2, -2, -1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let c: Option<Fx32<0>> =
                    Fx32::<0>::from_raw(a).checked_div_to(Fx32::<0>::from_raw(b), mode);
                assert_eq!(c, Some(Fx32::from_raw(want)), "{a} / {b} {mode:?}");
            }
        }
        // The widest scaling up: integers into Q2.30. 2^30 / 3 = 357913941.33
        let c: Option<Fx32<30>> =
            Fx32::<0>::from_raw(1).checked_div_to(Fx32::<0>::from_raw(3), Floor);
        assert_eq!(c, Some(Fx32::from_raw(357_913_941)));
        // ... and the widest scaling down: Q2.30 by an integer into integers.
        let c: Option<Fx32<0>> = Fx32::<30>::ONE.checked_div_to(Fx32::<0>::from_raw(2), Floor);
        assert_eq!(c, Some(Fx32::from_raw(0)));
        let c: Option<Fx32<0>> = Fx32::<30>::ONE.checked_div_to(Fx32::<0>::from_raw(2), Ceil);
        assert_eq!(c, Some(Fx32::from_raw(1)));
        let c: Option<Fx32<0>> = Fx32::<30>::MIN.checked_div_to(Fx32::<0>::ONE, Floor);
        assert_eq!(c, Some(Fx32::from_raw(-2)));
        // -2 / -2^31 = 2^-30: between 0 and 1.
        let c: Option<Fx32<0>> = Fx32::<30>::MIN.checked_div_to(Fx32::<0>::MIN, Floor);
        assert_eq!(c, Some(Fx32::from_raw(0)));
        let c: Option<Fx32<0>> = Fx32::<30>::MIN.checked_div_to(Fx32::<0>::MIN, Ceil);
        assert_eq!(c, Some(Fx32::from_raw(1)));
    }

    #[test]
    fn div_to_range() {
        let tiny = Fx32::<30>::from_raw(1); // 2^-30
        for mode in MODES {
            // The numerator needs up to 2^91: None, not a wrong answer.
            let c: Option<Fx32<30>> = Fx32::<0>::MAX.checked_div_to(tiny, mode);
            assert_eq!(c, None);
            let c: Option<Fx32<30>> = Fx32::<0>::MIN.checked_div_to(tiny, mode);
            assert_eq!(c, None);
            // -8 * 2^60 is exactly i64::MIN: still out of range, both signs.
            let c: Option<Fx32<30>> = Fx32::<0>::from_raw(-8).checked_div_to(tiny, mode);
            assert_eq!(c, None);
            let c: Option<Fx32<30>> =
                Fx32::<0>::from_raw(-8).checked_div_to(Fx32::<30>::from_raw(-1), mode);
            assert_eq!(c, None);
            let c: Option<Fx32<30>> = Fx32::<0>::from_raw(7).checked_div_to(tiny, mode);
            assert_eq!(c, None);
            // 1 / 2^-30 = 2^30 fits integers; into one fractional bit it is 2^31.
            let c: Option<Fx32<0>> = Fx32::<0>::ONE.checked_div_to(tiny, mode);
            assert_eq!(c, Some(Fx32::from_raw(1 << 30)));
            let c: Option<Fx32<1>> = Fx32::<0>::ONE.checked_div_to(tiny, mode);
            assert_eq!(c, None);
            let c: Option<Fx32<1>> = Fx32::<0>::from_raw(-1).checked_div_to(tiny, mode);
            assert_eq!(c, Some(Fx32::MIN));
            // MIN / -1 in any format.
            let c: Option<Q16> = Q16::MIN.checked_div_to(q24(-ONE), mode);
            assert_eq!(c, None);
            let c: Option<Q16> = Q16::MIN.checked_div_to(q24(ONE), mode);
            assert_eq!(c, Some(Q16::MIN));
        }
    }

    #[test]
    fn saturating_div_clamps() {
        let tiny = Fx32::<30>::from_raw(1); // 2^-30
        let neg_tiny = Fx32::<30>::from_raw(-1);
        for mode in MODES {
            // A zero divisor has no value to clamp to, whatever the dividend.
            assert_eq!(q24(5).saturating_div(Q24::ZERO, mode), None);
            assert_eq!(Q24::ZERO.saturating_div(Q24::ZERO, mode), None);
            assert_eq!(Q24::MIN.saturating_div(Q24::ZERO, mode), None);
            let c: Option<Q16> = q24(ONE).saturating_div_to(Q16::ZERO, mode);
            assert_eq!(c, None);
            // In range it is checked_div; out of range it is the end on the
            // side of the sign of the quotient.
            for (a, b, clamp) in [
                (ONE, 3 * ONE, 0),
                (-ONE, 3 * ONE, 0),
                (0, -5, 0),
                (i32::MIN, i32::MIN, 0),
                (i32::MIN, ONE, 0),
                (i32::MAX, ONE, 0),
                (ONE, 1, i32::MAX),
                (ONE, -1, i32::MIN),
                (-ONE, 1, i32::MIN),
                (-ONE, -1, i32::MAX),
                (i32::MIN, -ONE, i32::MAX),
                (i32::MAX, ONE - 1, i32::MAX),
                (i32::MIN, ONE - 1, i32::MIN),
            ] {
                let got = q24(a).saturating_div(q24(b), mode);
                let checked = q24(a).checked_div(q24(b), mode);
                if clamp == 0 {
                    assert!(checked.is_some(), "{a} / {b}");
                    assert_eq!(got, checked, "{a} / {b} {mode:?}");
                } else {
                    assert_eq!(checked, None, "{a} / {b}");
                    assert_eq!(got, Some(q24(clamp)), "{a} / {b} {mode:?}");
                }
                let to: Option<Q24> = q24(a).saturating_div_to(q24(b), mode);
                assert_eq!(to, got);
            }
            // The numerator needs up to 2^91: clamped by the sign of the
            // quotient, in the four sign combinations.
            let sat = |a: i32, b: Fx32<30>| -> Option<Fx32<30>> {
                Fx32::<0>::from_raw(a).saturating_div_to(b, mode)
            };
            assert_eq!(sat(i32::MAX, tiny), Some(Fx32::MAX));
            assert_eq!(sat(i32::MIN, tiny), Some(Fx32::MIN));
            assert_eq!(sat(i32::MAX, neg_tiny), Some(Fx32::MIN));
            assert_eq!(sat(i32::MIN, neg_tiny), Some(Fx32::MAX));
            // -8 * 2^60 is exactly i64::MIN, and i64::MIN / -1 does not exist.
            assert_eq!(sat(-8, tiny), Some(Fx32::MIN));
            assert_eq!(sat(-8, neg_tiny), Some(Fx32::MAX));
            // Within i64 and beyond i32.
            assert_eq!(sat(7, tiny), Some(Fx32::MAX));
            assert_eq!(sat(-7, tiny), Some(Fx32::MIN));
            assert_eq!(sat(7, neg_tiny), Some(Fx32::MIN));
            assert_eq!(sat(-7, neg_tiny), Some(Fx32::MAX));
            assert_eq!(sat(0, neg_tiny), Some(Fx32::ZERO));
            // 1 / 2^-30 into one fractional bit is 2^31: one past MAX, and
            // exactly MIN with the other sign.
            let c: Option<Fx32<1>> = Fx32::<0>::ONE.saturating_div_to(tiny, mode);
            assert_eq!(c, Some(Fx32::MAX));
            let c: Option<Fx32<1>> = Fx32::<0>::from_raw(-1).saturating_div_to(tiny, mode);
            assert_eq!(c, Some(Fx32::MIN));
            // The divisor scaled up: Q2.30 by integers into integers.
            let c: Option<Fx32<0>> = Fx32::<30>::MIN.saturating_div_to(Fx32::<0>::ONE, mode);
            assert_eq!(c, Some(Fx32::from_raw(-2)));
        }
        // Integers: halves are ties. Columns as MODES.
        for (a, b, want) in [
            (1, 2, [0, 1, 0, 1, 0, 1]),
            (-1, 2, [-1, 0, 0, -1, 0, 0]),
            (3, -2, [-2, -1, -1, -2, -2, -1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let c = Fx32::<0>::from_raw(a).saturating_div(Fx32::from_raw(b), mode);
                assert_eq!(c, Some(Fx32::from_raw(want)), "{a} / {b} {mode:?}");
            }
        }
        // The rounding is that of checked_div_to: 1 / 3 into Q16.16.
        let third = |mode| -> Option<Q16> { Q24::ONE.saturating_div_to(q24(3 * ONE), mode) };
        assert_eq!(third(Floor), Some(q16(21_845)));
        assert_eq!(third(Ceil), Some(q16(21_846)));
    }

    #[test]
    fn checked_to_dec_range() {
        for mode in MODES {
            // Q8.24 to two digits always fits.
            assert_eq!(
                Q24::MIN.checked_to_dec::<2>(mode),
                Some(Dec32::from_raw(-12_800))
            );
            assert!(Q24::MAX.checked_to_dec::<2>(mode).is_some());
            assert_eq!(Q24::ONE.checked_to_dec::<2>(mode), Some(Dec32::ONE));
            // Integers to nine digits: only -2..=2 fit.
            assert_eq!(
                Fx32::<0>::from_raw(2).checked_to_dec::<9>(mode),
                Some(Dec32::from_raw(2_000_000_000))
            );
            assert_eq!(Fx32::<0>::from_raw(3).checked_to_dec::<9>(mode), None);
            assert_eq!(Fx32::<0>::from_raw(-3).checked_to_dec::<9>(mode), None);
            assert_eq!(Fx32::<0>::MIN.checked_to_dec::<9>(mode), None);
            assert_eq!(Fx32::<0>::MIN.checked_to_dec::<0>(mode), Some(Dec32::MIN));
        }
        assert_eq!(
            Q24::MAX.checked_to_dec::<2>(Floor),
            Some(Dec32::from_raw(12_799))
        );
        assert_eq!(
            Q24::MAX.checked_to_dec::<2>(Ceil),
            Some(Dec32::from_raw(12_800))
        );
        // Eighths to tenths: one lsb is 1.25 tenths.
        // 1717986918 * 1.25 = 2147483647.5: fits only when rounded down.
        let top = Fx32::<3>::from_raw(1_717_986_918);
        assert_eq!(top.checked_to_dec::<1>(Floor), Some(Dec32::MAX));
        assert_eq!(top.checked_to_dec::<1>(Trunc), Some(Dec32::MAX));
        for mode in [Ceil, NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(top.checked_to_dec::<1>(mode), None, "{mode:?}");
            assert_eq!(top.saturating_to_dec::<1>(mode), Dec32::MAX);
        }
        // -1717986919 * 1.25 = -2147483648.75: fits only when rounded up.
        let bottom = Fx32::<3>::from_raw(-1_717_986_919);
        assert_eq!(bottom.checked_to_dec::<1>(Ceil), Some(Dec32::MIN));
        assert_eq!(bottom.checked_to_dec::<1>(Trunc), Some(Dec32::MIN));
        for mode in [Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(bottom.checked_to_dec::<1>(mode), None, "{mode:?}");
            assert_eq!(bottom.saturating_to_dec::<1>(mode), Dec32::MIN);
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
            Fx32<16>,
            checked_exp,
            [
                (
                    1,
                    [
                        Some(65_537),
                        Some(65_538),
                        Some(65_537),
                        Some(65_537),
                        Some(65_537),
                        Some(65_537)
                    ]
                ),
                (
                    -1,
                    [
                        Some(65_535),
                        Some(65_536),
                        Some(65_535),
                        Some(65_535),
                        Some(65_535),
                        Some(65_535)
                    ]
                ),
                (
                    65_536,
                    [
                        Some(178_145),
                        Some(178_146),
                        Some(178_145),
                        Some(178_145),
                        Some(178_145),
                        Some(178_145)
                    ]
                ),
                (
                    -65_536,
                    [
                        Some(24_109),
                        Some(24_110),
                        Some(24_109),
                        Some(24_109),
                        Some(24_109),
                        Some(24_109)
                    ]
                ),
                (
                    32_768,
                    [
                        Some(108_050),
                        Some(108_051),
                        Some(108_050),
                        Some(108_051),
                        Some(108_051),
                        Some(108_051)
                    ]
                ),
                (
                    655_360,
                    [
                        Some(1_443_526_462),
                        Some(1_443_526_463),
                        Some(1_443_526_462),
                        Some(1_443_526_462),
                        Some(1_443_526_462),
                        Some(1_443_526_462)
                    ]
                ),
                (
                    -655_360,
                    [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]
                ),
                (
                    681_391,
                    [
                        Some(2_147_470_397),
                        Some(2_147_470_398),
                        Some(2_147_470_397),
                        Some(2_147_470_397),
                        Some(2_147_470_397),
                        Some(2_147_470_397)
                    ]
                ),
                (681_392, [None, None, None, None, None, None]),
                (
                    -726_817,
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    100_000,
                    [
                        Some(301_412),
                        Some(301_413),
                        Some(301_412),
                        Some(301_412),
                        Some(301_412),
                        Some(301_412)
                    ]
                ),
            ]
        );
        table!(
            Fx32<16>,
            checked_exp2,
            [
                (
                    1,
                    [
                        Some(65_536),
                        Some(65_537),
                        Some(65_536),
                        Some(65_537),
                        Some(65_537),
                        Some(65_537)
                    ]
                ),
                (
                    -1,
                    [
                        Some(65_535),
                        Some(65_536),
                        Some(65_535),
                        Some(65_535),
                        Some(65_535),
                        Some(65_535)
                    ]
                ),
                (
                    32_768,
                    [
                        Some(92_681),
                        Some(92_682),
                        Some(92_681),
                        Some(92_682),
                        Some(92_682),
                        Some(92_682)
                    ]
                ),
                (
                    -32_768,
                    [
                        Some(46_340),
                        Some(46_341),
                        Some(46_340),
                        Some(46_341),
                        Some(46_341),
                        Some(46_341)
                    ]
                ),
                (
                    983_039,
                    [
                        Some(2_147_460_935),
                        Some(2_147_460_936),
                        Some(2_147_460_935),
                        Some(2_147_460_935),
                        Some(2_147_460_935),
                        Some(2_147_460_935)
                    ]
                ),
                (983_040, [None, None, None, None, None, None]),
                (
                    -1_114_112,
                    [Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)]
                ),
                (
                    -1_048_576,
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    123_456,
                    [
                        Some(241_856),
                        Some(241_857),
                        Some(241_856),
                        Some(241_856),
                        Some(241_856),
                        Some(241_856)
                    ]
                ),
                (
                    -500_000,
                    [
                        Some(330),
                        Some(331),
                        Some(330),
                        Some(331),
                        Some(331),
                        Some(331)
                    ]
                ),
            ]
        );
        table!(
            Fx32<16>,
            checked_exp10,
            [
                (
                    1,
                    [
                        Some(65_538),
                        Some(65_539),
                        Some(65_538),
                        Some(65_538),
                        Some(65_538),
                        Some(65_538)
                    ]
                ),
                (
                    -1,
                    [
                        Some(65_533),
                        Some(65_534),
                        Some(65_533),
                        Some(65_534),
                        Some(65_534),
                        Some(65_534)
                    ]
                ),
                (
                    32_768,
                    [
                        Some(207_243),
                        Some(207_244),
                        Some(207_243),
                        Some(207_243),
                        Some(207_243),
                        Some(207_243)
                    ]
                ),
                (
                    -65_536,
                    [
                        Some(6_553),
                        Some(6_554),
                        Some(6_553),
                        Some(6_554),
                        Some(6_554),
                        Some(6_554)
                    ]
                ),
                (
                    262_144,
                    [
                        Some(655_360_000),
                        Some(655_360_000),
                        Some(655_360_000),
                        Some(655_360_000),
                        Some(655_360_000),
                        Some(655_360_000)
                    ]
                ),
                (
                    295_000,
                    [
                        Some(2_078_847_847),
                        Some(2_078_847_848),
                        Some(2_078_847_847),
                        Some(2_078_847_847),
                        Some(2_078_847_847),
                        Some(2_078_847_847)
                    ]
                ),
                (295_936, [None, None, None, None, None, None]),
                (
                    -200_000,
                    [Some(58), Some(59), Some(58), Some(58), Some(58), Some(58)]
                ),
                (
                    295_144,
                    [
                        Some(2_089_392_202),
                        Some(2_089_392_203),
                        Some(2_089_392_202),
                        Some(2_089_392_203),
                        Some(2_089_392_203),
                        Some(2_089_392_203)
                    ]
                ),
            ]
        );
        table!(
            Fx32<30>,
            checked_exp,
            [
                (
                    536_870_912,
                    [
                        Some(1_770_300_984),
                        Some(1_770_300_985),
                        Some(1_770_300_984),
                        Some(1_770_300_984),
                        Some(1_770_300_984),
                        Some(1_770_300_984)
                    ]
                ),
                (
                    -1_073_741_824,
                    [
                        Some(395_007_542),
                        Some(395_007_543),
                        Some(395_007_542),
                        Some(395_007_542),
                        Some(395_007_542),
                        Some(395_007_542)
                    ]
                ),
                (
                    744_261_117,
                    [
                        Some(2_147_483_646),
                        Some(2_147_483_647),
                        Some(2_147_483_646),
                        Some(2_147_483_646),
                        Some(2_147_483_646),
                        Some(2_147_483_646)
                    ]
                ),
                (744_261_118, [None, None, None, None, None, None]),
                (
                    -2_147_483_648,
                    [
                        Some(145_315_153),
                        Some(145_315_154),
                        Some(145_315_153),
                        Some(145_315_154),
                        Some(145_315_154),
                        Some(145_315_154)
                    ]
                ),
                (2_147_483_647, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Fx32<0>,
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
            Fx32<0>,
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
            Fx32<0>,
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
        // e^x for x one step from zero in Fx32<30> is 2^30 ± 1 + 2^-31: the
        // true value is closer to a representable value than the error
        // bound, so a directed mode steps one value outward.
        let one = 1 << 30;
        table!(
            Fx32<30>,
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
                // The last raw values on each side for which this happens
                // (the excess a^2 / 2^31 is below the error bound 2^-26),
                // and the first for which it does not.
                (
                    5,
                    [
                        Some(one + 4),
                        Some(one + 6),
                        Some(one + 4),
                        Some(one + 5),
                        Some(one + 5),
                        Some(one + 5)
                    ]
                ),
                (
                    6,
                    [
                        Some(one + 6),
                        Some(one + 7),
                        Some(one + 6),
                        Some(one + 6),
                        Some(one + 6),
                        Some(one + 6)
                    ]
                ),
                (
                    -4,
                    [
                        Some(one - 5),
                        Some(one - 3),
                        Some(one - 5),
                        Some(one - 4),
                        Some(one - 4),
                        Some(one - 4)
                    ]
                ),
                (
                    -5,
                    [
                        Some(one - 5),
                        Some(one - 4),
                        Some(one - 5),
                        Some(one - 5),
                        Some(one - 5),
                        Some(one - 5)
                    ]
                ),
            ]
        );
        // Large results of Fx32<30> that fall, by chance, within the error
        // allowance of a representable value (found by an exhaustive scan).
        // 2^x = 1989874046.000000014: Floor steps one value down.
        table!(
            Fx32<30>,
            checked_exp2,
            [(
                955_662_402,
                [
                    Some(1_989_874_045),
                    Some(1_989_874_047),
                    Some(1_989_874_045),
                    Some(1_989_874_046),
                    Some(1_989_874_046),
                    Some(1_989_874_046)
                ]
            )]
        );
        // e^x = 1605825021.999999993: Ceil steps one value up.
        table!(
            Fx32<30>,
            checked_exp,
            [(
                432_168_282,
                [
                    Some(1_605_825_021),
                    Some(1_605_825_023),
                    Some(1_605_825_021),
                    Some(1_605_825_022),
                    Some(1_605_825_022),
                    Some(1_605_825_022)
                ]
            )]
        );
        for mode in MODES {
            // Exact points.
            assert_eq!(q16(0).checked_exp(mode), Some(Q16::ONE));
            assert_eq!(q16(0).checked_exp2(mode), Some(Q16::ONE));
            assert_eq!(q16(0).checked_exp10(mode), Some(Q16::ONE));
            assert_eq!(q16(14 << 16).checked_exp2(mode), Some(q16(1 << 30)));
            assert_eq!(q16(-16 << 16).checked_exp2(mode), Some(q16(1)));
            assert_eq!(q16(4 << 16).checked_exp10(mode), Some(q16(10_000 << 16)));
            assert_eq!(q16(5 << 16).checked_exp10(mode), None);
            assert_eq!(Fx32::<30>::ZERO.checked_exp(mode), Some(Fx32::<30>::ONE));
            assert_eq!(
                Fx32::<0>::from_raw(30).checked_exp2(mode),
                Some(Fx32::from_raw(one))
            );
            assert_eq!(
                Fx32::<0>::from_raw(9).checked_exp10(mode),
                Some(Fx32::from_raw(1_000_000_000))
            );
            // Far below and far above the range.
            let zero_or_one = Some(q16((mode == Ceil) as i32));
            assert_eq!(q16(i32::MIN).checked_exp(mode), zero_or_one);
            assert_eq!(q16(i32::MIN).checked_exp2(mode), zero_or_one);
            assert_eq!(q16(i32::MIN).checked_exp10(mode), zero_or_one);
            assert_eq!(q16(i32::MAX).checked_exp(mode), None);
            assert_eq!(q16(i32::MAX).checked_exp2(mode), None);
            assert_eq!(q16(i32::MAX).checked_exp10(mode), None);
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

    /// Documented behaviour: a true result within the allowance of a
    /// representable value makes a directed mode step outward. Two of the
    /// 30 such arguments of `checked_log2` in `Fx32<30>` above 2^27.
    #[test]
    fn log2_directed_modes_step_outward_by_chance() {
        use Rounding::*;
        let log2 = |raw, m| Fx32::<30>::from_raw(raw).checked_log2(m).map(|x| x.raw());
        // 239 783 477.000 000 001 0 steps.
        assert_eq!(log2(1_253_500_795, Floor), Some(239_783_476));
        assert_eq!(log2(1_253_500_795, Trunc), Some(239_783_476));
        assert_eq!(log2(1_253_500_795, Ceil), Some(239_783_478));
        assert_eq!(log2(1_253_500_795, NearestTiesEven), Some(239_783_477));
        // -103 188 187.999 999 998 2 steps: just above a value.
        assert_eq!(log2(1_004_547_412, Floor), Some(-103_188_189));
        assert_eq!(log2(1_004_547_412, Ceil), Some(-103_188_187));
        assert_eq!(log2(1_004_547_412, Trunc), Some(-103_188_187));
        assert_eq!(log2(1_004_547_412, NearestTiesEven), Some(-103_188_188));
        // Faithful, not correctly rounded: 553 760 355.500 000 000 6 steps
        // of ln, beside a tie, goes to the lower neighbour.
        let ln = |raw, m| Fx32::<30>::from_raw(raw).checked_ln(m).map(|x| x.raw());
        for m in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(ln(1_798_367_124, m), Some(553_760_355));
        }
    }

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
            Fx32<30>,
            checked_ln,
            [(
                145_315_154,
                [
                    Some(i32::MIN),
                    Some(i32::MIN + 1),
                    Some(i32::MIN + 1),
                    Some(i32::MIN + 1),
                    Some(i32::MIN + 1),
                    Some(i32::MIN + 1)
                ]
            )]
        );
        table!(
            Fx32<16>,
            checked_ln,
            [
                (
                    1,
                    [
                        Some(-726_818),
                        Some(-726_817),
                        Some(-726_817),
                        Some(-726_817),
                        Some(-726_817),
                        Some(-726_817)
                    ]
                ),
                (
                    2,
                    [
                        Some(-681_392),
                        Some(-681_391),
                        Some(-681_391),
                        Some(-681_391),
                        Some(-681_391),
                        Some(-681_391)
                    ]
                ),
                (
                    3,
                    [
                        Some(-654_819),
                        Some(-654_818),
                        Some(-654_818),
                        Some(-654_819),
                        Some(-654_819),
                        Some(-654_819)
                    ]
                ),
                (
                    65_535,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    65_536,
                    [Some(0), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    65_537,
                    [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]
                ),
                (
                    131_072,
                    [
                        Some(45_426),
                        Some(45_427),
                        Some(45_426),
                        Some(45_426),
                        Some(45_426),
                        Some(45_426)
                    ]
                ),
                (
                    178_145,
                    [
                        Some(65_535),
                        Some(65_536),
                        Some(65_535),
                        Some(65_536),
                        Some(65_536),
                        Some(65_536)
                    ]
                ),
                (
                    1_073_741_824,
                    [
                        Some(635_965),
                        Some(635_966),
                        Some(635_965),
                        Some(635_965),
                        Some(635_965),
                        Some(635_965)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(681_391),
                        Some(681_392),
                        Some(681_391),
                        Some(681_391),
                        Some(681_391),
                        Some(681_391)
                    ]
                ),
                (
                    12_345,
                    [
                        Some(-109_403),
                        Some(-109_402),
                        Some(-109_402),
                        Some(-109_402),
                        Some(-109_402),
                        Some(-109_402)
                    ]
                ),
                (
                    40_000,
                    [
                        Some(-32_357),
                        Some(-32_356),
                        Some(-32_356),
                        Some(-32_356),
                        Some(-32_356),
                        Some(-32_356)
                    ]
                ),
            ]
        );
        table!(
            Fx32<16>,
            checked_log2,
            [
                (
                    1,
                    [
                        Some(-1_048_576),
                        Some(-1_048_576),
                        Some(-1_048_576),
                        Some(-1_048_576),
                        Some(-1_048_576),
                        Some(-1_048_576)
                    ]
                ),
                (
                    3,
                    [
                        Some(-944_704),
                        Some(-944_703),
                        Some(-944_703),
                        Some(-944_704),
                        Some(-944_704),
                        Some(-944_704)
                    ]
                ),
                (
                    65_535,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    65_537,
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    98_304,
                    [
                        Some(38_336),
                        Some(38_337),
                        Some(38_336),
                        Some(38_336),
                        Some(38_336),
                        Some(38_336)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(983_039),
                        Some(983_040),
                        Some(983_039),
                        Some(983_040),
                        Some(983_040),
                        Some(983_040)
                    ]
                ),
                (
                    655_360,
                    [
                        Some(217_705),
                        Some(217_706),
                        Some(217_705),
                        Some(217_706),
                        Some(217_706),
                        Some(217_706)
                    ]
                ),
                (
                    5,
                    [
                        Some(-896_407),
                        Some(-896_406),
                        Some(-896_406),
                        Some(-896_406),
                        Some(-896_406),
                        Some(-896_406)
                    ]
                ),
            ]
        );
        table!(
            Fx32<16>,
            checked_log10,
            [
                (
                    1,
                    [
                        Some(-315_653),
                        Some(-315_652),
                        Some(-315_652),
                        Some(-315_653),
                        Some(-315_653),
                        Some(-315_653)
                    ]
                ),
                (
                    3,
                    [
                        Some(-284_385),
                        Some(-284_384),
                        Some(-284_384),
                        Some(-284_384),
                        Some(-284_384),
                        Some(-284_384)
                    ]
                ),
                (
                    65_535,
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    65_537,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    131_072,
                    [
                        Some(19_728),
                        Some(19_729),
                        Some(19_728),
                        Some(19_728),
                        Some(19_728),
                        Some(19_728)
                    ]
                ),
                (
                    6_553_600,
                    [
                        Some(131_072),
                        Some(131_072),
                        Some(131_072),
                        Some(131_072),
                        Some(131_072),
                        Some(131_072)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(295_924),
                        Some(295_925),
                        Some(295_924),
                        Some(295_925),
                        Some(295_925),
                        Some(295_925)
                    ]
                ),
                (
                    6_554,
                    [
                        Some(-65_535),
                        Some(-65_534),
                        Some(-65_534),
                        Some(-65_534),
                        Some(-65_534),
                        Some(-65_534)
                    ]
                ),
            ]
        );
        table!(
            Fx32<30>,
            checked_ln,
            [
                (1, [None, None, None, None, None, None]),
                (
                    2_147_483_647,
                    [
                        Some(744_261_117),
                        Some(744_261_118),
                        Some(744_261_117),
                        Some(744_261_117),
                        Some(744_261_117),
                        Some(744_261_117)
                    ]
                ),
                (
                    536_870_912,
                    [
                        Some(-744_261_118),
                        Some(-744_261_117),
                        Some(-744_261_117),
                        Some(-744_261_118),
                        Some(-744_261_118),
                        Some(-744_261_118)
                    ]
                ),
                (145_315_153, [None, None, None, None, None, None]),
                (134_217_728, [None, None, None, None, None, None]),
                (3, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Fx32<30>,
            checked_log2,
            [
                (
                    1_073_741_823,
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    1_073_741_825,
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    2_147_483_647,
                    [
                        Some(1_073_741_823),
                        Some(1_073_741_824),
                        Some(1_073_741_823),
                        Some(1_073_741_823),
                        Some(1_073_741_823),
                        Some(1_073_741_823)
                    ]
                ),
                (
                    759_250_125,
                    [
                        Some(-536_870_912),
                        Some(-536_870_911),
                        Some(-536_870_911),
                        Some(-536_870_912),
                        Some(-536_870_912),
                        Some(-536_870_912)
                    ]
                ),
                (
                    268_435_457,
                    [
                        Some(-2_147_483_643),
                        Some(-2_147_483_642),
                        Some(-2_147_483_642),
                        Some(-2_147_483_642),
                        Some(-2_147_483_642),
                        Some(-2_147_483_642)
                    ]
                ),
                (3, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Fx32<30>,
            checked_log10,
            [
                (
                    1_073_741_823,
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    1_073_741_825,
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    2_147_483_647,
                    [
                        Some(323_228_496),
                        Some(323_228_497),
                        Some(323_228_496),
                        Some(323_228_496),
                        Some(323_228_496),
                        Some(323_228_496)
                    ]
                ),
                (
                    107_374_182,
                    [
                        Some(-1_073_741_826),
                        Some(-1_073_741_825),
                        Some(-1_073_741_825),
                        Some(-1_073_741_826),
                        Some(-1_073_741_826),
                        Some(-1_073_741_826)
                    ]
                ),
                (
                    10_737_419,
                    [
                        Some(-2_147_483_615),
                        Some(-2_147_483_614),
                        Some(-2_147_483_614),
                        Some(-2_147_483_615),
                        Some(-2_147_483_615),
                        Some(-2_147_483_615)
                    ]
                ),
                (7, [None, None, None, None, None, None]),
            ]
        );
        table!(
            Fx32<0>,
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
                (
                    1_000,
                    [Some(6), Some(7), Some(6), Some(7), Some(7), Some(7)]
                ),
            ]
        );
        table!(
            Fx32<0>,
            checked_log2,
            [
                (3, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
                (5, [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]),
                (6, [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]),
                (7, [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]),
                (
                    1_000,
                    [Some(9), Some(10), Some(9), Some(10), Some(10), Some(10)]
                ),
            ]
        );
        table!(
            Fx32<0>,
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
            Fx32<24>,
            checked_ln,
            [
                (
                    1,
                    [
                        Some(-279_097_920),
                        Some(-279_097_919),
                        Some(-279_097_919),
                        Some(-279_097_919),
                        Some(-279_097_919),
                        Some(-279_097_919)
                    ]
                ),
                (
                    45_605_201,
                    [
                        Some(16_777_215),
                        Some(16_777_216),
                        Some(16_777_215),
                        Some(16_777_216),
                        Some(16_777_216),
                        Some(16_777_216)
                    ]
                ),
                (
                    2_147_483_647,
                    [
                        Some(81_403_559),
                        Some(81_403_560),
                        Some(81_403_559),
                        Some(81_403_560),
                        Some(81_403_560),
                        Some(81_403_560)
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
            Fx32<16>,
            [
                (
                    (131072, 32768),
                    [
                        Some(92681),
                        Some(92682),
                        Some(92681),
                        Some(92682),
                        Some(92682),
                        Some(92682)
                    ]
                ),
                (
                    (196608, 32768),
                    [
                        Some(113511),
                        Some(113512),
                        Some(113511),
                        Some(113512),
                        Some(113512),
                        Some(113512)
                    ]
                ),
                (
                    (655360, 16384),
                    [
                        Some(116541),
                        Some(116542),
                        Some(116541),
                        Some(116541),
                        Some(116541),
                        Some(116541)
                    ]
                ),
                (
                    (32768, 32768),
                    [
                        Some(46340),
                        Some(46341),
                        Some(46340),
                        Some(46341),
                        Some(46341),
                        Some(46341)
                    ]
                ),
                (
                    (98304, 163840),
                    [
                        Some(180595),
                        Some(180596),
                        Some(180595),
                        Some(180596),
                        Some(180596),
                        Some(180596)
                    ]
                ),
                (
                    (131072, -32768),
                    [
                        Some(46340),
                        Some(46341),
                        Some(46340),
                        Some(46341),
                        Some(46341),
                        Some(46341)
                    ]
                ),
                (
                    (475136, 114688),
                    [
                        Some(2099285),
                        Some(2099286),
                        Some(2099285),
                        Some(2099285),
                        Some(2099285),
                        Some(2099285)
                    ]
                ),
                (
                    (1966080000, 32768),
                    [
                        Some(11351168),
                        Some(11351169),
                        Some(11351168),
                        Some(11351168),
                        Some(11351168),
                        Some(11351168)
                    ]
                ),
                (
                    (178145, 205887),
                    [
                        Some(1516530),
                        Some(1516531),
                        Some(1516530),
                        Some(1516530),
                        Some(1516530),
                        Some(1516530)
                    ]
                ),
                (
                    (65537, 2147483647),
                    [
                        Some(108050),
                        Some(108051),
                        Some(108050),
                        Some(108050),
                        Some(108050),
                        Some(108050)
                    ]
                ),
                (
                    (65535, -2147483648),
                    [
                        Some(108051),
                        Some(108052),
                        Some(108051),
                        Some(108051),
                        Some(108051),
                        Some(108051)
                    ]
                ),
                (
                    (65535, 2147483647),
                    [
                        Some(39749),
                        Some(39750),
                        Some(39749),
                        Some(39749),
                        Some(39749),
                        Some(39749)
                    ]
                ),
                (
                    (131072, 950272),
                    [
                        Some(1518500249),
                        Some(1518500250),
                        Some(1518500249),
                        Some(1518500250),
                        Some(1518500250),
                        Some(1518500250)
                    ]
                ),
                ((131072, 1015808), [None, None, None, None, None, None]),
                ((7, -98304), [None, None, None, None, None, None]),
                (
                    (32768, 1343488),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (2147483647, 32768),
                    [
                        Some(11863283),
                        Some(11863284),
                        Some(11863283),
                        Some(11863283),
                        Some(11863283),
                        Some(11863283)
                    ]
                ),
                ((2147483647, 65537), [None, None, None, None, None, None]),
                (
                    (2147483647, 65535),
                    [
                        Some(2147142978),
                        Some(2147142979),
                        Some(2147142978),
                        Some(2147142978),
                        Some(2147142978),
                        Some(2147142978)
                    ]
                ),
                (
                    (1, 1),
                    [
                        Some(65524),
                        Some(65525),
                        Some(65524),
                        Some(65525),
                        Some(65525),
                        Some(65525)
                    ]
                ),
                (
                    (2147483647, 1),
                    [
                        Some(65546),
                        Some(65547),
                        Some(65546),
                        Some(65546),
                        Some(65546),
                        Some(65546)
                    ]
                ),
                (
                    (2147483647, -1),
                    [
                        Some(65525),
                        Some(65526),
                        Some(65525),
                        Some(65526),
                        Some(65526),
                        Some(65526)
                    ]
                ),
                (
                    (3, -1),
                    [
                        Some(65545),
                        Some(65546),
                        Some(65545),
                        Some(65546),
                        Some(65546),
                        Some(65546)
                    ]
                ),
            ]
        );
        table!(
            Fx32<30>,
            [
                (
                    (1610612736, 536870912),
                    [
                        Some(1315059792),
                        Some(1315059793),
                        Some(1315059792),
                        Some(1315059792),
                        Some(1315059792),
                        Some(1315059792)
                    ]
                ),
                (
                    (536870912, 536870912),
                    [
                        Some(759250124),
                        Some(759250125),
                        Some(759250124),
                        Some(759250125),
                        Some(759250125),
                        Some(759250125)
                    ]
                ),
                (
                    (2147483647, 536870912),
                    [
                        Some(1518500249),
                        Some(1518500250),
                        Some(1518500249),
                        Some(1518500250),
                        Some(1518500250),
                        Some(1518500250)
                    ]
                ),
                (
                    (2147483647, 1073741825),
                    [None, None, None, None, None, None]
                ),
                (
                    (1, 1),
                    [
                        Some(1073741803),
                        Some(1073741804),
                        Some(1073741803),
                        Some(1073741803),
                        Some(1073741803),
                        Some(1073741803)
                    ]
                ),
                (
                    (536870912, 2147483647),
                    [
                        Some(268435456),
                        Some(268435457),
                        Some(268435456),
                        Some(268435456),
                        Some(268435456),
                        Some(268435456)
                    ]
                ),
                (
                    (536870912, -2147483647),
                    [None, None, None, None, None, None]
                ),
                (
                    (1073754169, 2147483647),
                    [
                        Some(1073766514),
                        Some(1073766515),
                        Some(1073766514),
                        Some(1073766514),
                        Some(1073766514),
                        Some(1073766514)
                    ]
                ),
                (
                    (1073741000, -2147483648),
                    [
                        Some(1073743472),
                        Some(1073743473),
                        Some(1073743472),
                        Some(1073743472),
                        Some(1073743472),
                        Some(1073743472)
                    ]
                ),
                (
                    (805306368, -1073741825),
                    [
                        Some(1431655765),
                        Some(1431655766),
                        Some(1431655765),
                        Some(1431655766),
                        Some(1431655766),
                        Some(1431655766)
                    ]
                ),
            ]
        );
        table!(
            Fx32<1>,
            [
                (
                    (4, 1),
                    [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]
                ),
                (
                    (4, -1),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (5, 3),
                    [Some(7), Some(8), Some(7), Some(8), Some(8), Some(8)]
                ),
                (
                    (2147483647, 1),
                    [
                        Some(65535),
                        Some(65536),
                        Some(65535),
                        Some(65536),
                        Some(65536),
                        Some(65536)
                    ]
                ),
                (
                    (3, 5),
                    [Some(5), Some(6), Some(5), Some(6), Some(6), Some(6)]
                ),
                (
                    (1, 1),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (1, -1),
                    [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]
                ),
                (
                    (1, -41),
                    [
                        Some(2965820),
                        Some(2965821),
                        Some(2965820),
                        Some(2965821),
                        Some(2965821),
                        Some(2965821)
                    ]
                ),
                (
                    (1, 61),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1, 63),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1, 65),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1, 67),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                ((2147483647, 3), [None, None, None, None, None, None]),
                (
                    (2001, 5),
                    [
                        Some(63324639),
                        Some(63324640),
                        Some(63324639),
                        Some(63324640),
                        Some(63324640),
                        Some(63324640)
                    ]
                ),
            ]
        );
    }

    /// Documented behaviour: a true result within the allowance of a
    /// representable value makes a directed mode step outward. Two of the
    /// eight such positive arguments of `sin` and `cos` in `Fx32<30>`.
    #[test]
    fn trig_directed_modes_step_outward_by_chance() {
        use Rounding::*;
        let x = Fx32::<30>::from_raw(791_898_973);
        // 794 722 457.000 000 002 5 steps: just above a value.
        assert_eq!(x.cos(Floor).raw(), 794_722_456);
        assert_eq!(x.cos(Trunc).raw(), 794_722_456);
        assert_eq!(x.cos(Ceil).raw(), 794_722_458);
        assert_eq!(x.cos(NearestTiesEven).raw(), 794_722_457);
        let x = Fx32::<30>::from_raw(880_035_395);
        // 784 766 458.999 999 999 0 steps: just below a value.
        assert_eq!(x.sin(Floor).raw(), 784_766_458);
        assert_eq!(x.sin(Ceil).raw(), 784_766_460);
        assert_eq!(x.sin(NearestTiesEven).raw(), 784_766_459);
        // -337 806 298.500 000 000 06 steps: beside the middle of two
        // values, the nearest modes may take either.
        let x = Fx32::<30>::from_raw(2_030_272_424);
        for mode in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(x.cos(mode).raw(), -337_806_298);
        }
        assert_eq!(x.cos(Floor).raw(), -337_806_299);
        assert_eq!(x.cos(Ceil).raw(), -337_806_298);
    }

    /// Points found by a directed search (continued fractions of the
    /// tangent of a whole or half number of steps), where the true result
    /// is within the error allowance of a rounding boundary.
    #[test]
    fn atan2_modes_beside_a_boundary() {
        use Rounding::*;
        let at = |y: i32, x: i32, mode| {
            Fx32::<30>::from_raw(y)
                .checked_atan2(Fx32::from_raw(x), mode)
                .map(Fx32::raw)
        };
        // 1 372 222 123.000 000 000 058 steps: just above a value.
        let (y, x) = (1_728_466_178, 521_099_581);
        assert_eq!(at(y, x, Floor), Some(1_372_222_122));
        assert_eq!(at(y, x, Ceil), Some(1_372_222_124));
        assert_eq!(at(y, x, NearestTiesEven), Some(1_372_222_123));
        // 313 705 849.499 999 999 972 steps: just below the middle.
        let (y, x) = (633_113_839, 2_104_989_872);
        assert_eq!(at(y, x, Floor), Some(313_705_849));
        assert_eq!(at(y, x, Ceil), Some(313_705_850));
        for mode in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(at(y, x, mode), Some(313_705_850));
        }
        // In a coarser format too: 5.999 999 999 999 999 990 6 steps.
        let at = |mode| {
            Fx32::<16>::from_raw(196_608)
                .checked_atan2(Fx32::from_raw(2_147_483_642), mode)
                .map(Fx32::raw)
        };
        assert_eq!(at(Floor), Some(5));
        assert_eq!(at(Ceil), Some(7));
        assert_eq!(at(NearestTiesEven), Some(6));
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
            Fx32<0>,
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
                    (-1499591369, 648258640),
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (-46548, -653766),
                    [Some(-4), Some(-3), Some(-3), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (31936245, -1986441000),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (48141, 705365),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-1847456881, -324187610),
                    [Some(-2), Some(-1), Some(-1), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (-33083, -112244),
                    [Some(-3), Some(-2), Some(-2), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (367397621, -1197944432),
                    [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)]
                ),
                (
                    (-30626, 166133),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-347295166, 174744556),
                    [Some(-2), Some(-1), Some(-1), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (15330, -290555),
                    [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)]
                ),
                (
                    (-1340583739, 911008802),
                    [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)]
                ),
                (
                    (-49912, -184723),
                    [Some(-3), Some(-2), Some(-2), Some(-3), Some(-3), Some(-3)]
                ),
                (
                    (136237410, 1190688536),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (56518, 852217),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-594499240, 1201859104),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-44079, 210760),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (108218145, 1611203271),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (52123, 159122),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (-1833088306, 51251132),
                    [Some(-2), Some(-1), Some(-1), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (-22293, 386110),
                    [Some(-1), Some(0), Some(0), Some(0), Some(0), Some(0)]
                ),
            ]
        );
        table!(
            Fx32<16>,
            [
                (
                    (1, 1),
                    [
                        Some(51471),
                        Some(51472),
                        Some(51471),
                        Some(51472),
                        Some(51472),
                        Some(51472)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-51472),
                        Some(-51471),
                        Some(-51471),
                        Some(-51472),
                        Some(-51472),
                        Some(-51472)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(154415),
                        Some(154416),
                        Some(154415),
                        Some(154416),
                        Some(154416),
                        Some(154416)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-154416),
                        Some(-154415),
                        Some(-154415),
                        Some(-154416),
                        Some(-154416),
                        Some(-154416)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(102943),
                        Some(102944),
                        Some(102943),
                        Some(102944),
                        Some(102944),
                        Some(102944)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-102944),
                        Some(-102943),
                        Some(-102943),
                        Some(-102944),
                        Some(-102944),
                        Some(-102944)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(205887),
                        Some(205888),
                        Some(205887),
                        Some(205887),
                        Some(205887),
                        Some(205887)
                    ]
                ),
                (
                    (3, 4),
                    [
                        Some(42172),
                        Some(42173),
                        Some(42172),
                        Some(42172),
                        Some(42172),
                        Some(42172)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-60772),
                        Some(-60771),
                        Some(-60771),
                        Some(-60771),
                        Some(-60771),
                        Some(-60771)
                    ]
                ),
                (
                    (65536, 1),
                    [
                        Some(102942),
                        Some(102943),
                        Some(102942),
                        Some(102943),
                        Some(102943),
                        Some(102943)
                    ]
                ),
                (
                    (-65536, 21846),
                    [
                        Some(-81857),
                        Some(-81856),
                        Some(-81856),
                        Some(-81857),
                        Some(-81857),
                        Some(-81857)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(154415),
                        Some(154416),
                        Some(154415),
                        Some(154416),
                        Some(154416),
                        Some(154416)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-154416),
                        Some(-154415),
                        Some(-154415),
                        Some(-154416),
                        Some(-154416),
                        Some(-154416)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-51472),
                        Some(-51471),
                        Some(-51471),
                        Some(-51472),
                        Some(-51472),
                        Some(-51472)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(205887),
                        Some(205888),
                        Some(205887),
                        Some(205887),
                        Some(205887),
                        Some(205887)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-205888),
                        Some(-205887),
                        Some(-205887),
                        Some(-205887),
                        Some(-205887),
                        Some(-205887)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(102943),
                        Some(102944),
                        Some(102943),
                        Some(102944),
                        Some(102944),
                        Some(102944)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(1536),
                        Some(1537),
                        Some(1536),
                        Some(1536),
                        Some(1536),
                        Some(1536)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-1536),
                        Some(-1535),
                        Some(-1535),
                        Some(-1536),
                        Some(-1536),
                        Some(-1536)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(29975),
                        Some(29976),
                        Some(29975),
                        Some(29975),
                        Some(29975),
                        Some(29975)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-29975),
                        Some(-29974),
                        Some(-29974),
                        Some(-29975),
                        Some(-29975),
                        Some(-29975)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(51215),
                        Some(51216),
                        Some(51215),
                        Some(51215),
                        Some(51215),
                        Some(51215)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-51215),
                        Some(-51214),
                        Some(-51214),
                        Some(-51215),
                        Some(-51215),
                        Some(-51215)
                    ]
                ),
                (
                    (-47403134, 722481616),
                    [
                        Some(-4294),
                        Some(-4293),
                        Some(-4293),
                        Some(-4294),
                        Some(-4294),
                        Some(-4294)
                    ]
                ),
                (
                    (16711, 378000),
                    [
                        Some(2895),
                        Some(2896),
                        Some(2895),
                        Some(2895),
                        Some(2895),
                        Some(2895)
                    ]
                ),
                (
                    (838787215, 405315533),
                    [
                        Some(73443),
                        Some(73444),
                        Some(73443),
                        Some(73444),
                        Some(73444),
                        Some(73444)
                    ]
                ),
                (
                    (54055, -760164),
                    [
                        Some(201235),
                        Some(201236),
                        Some(201235),
                        Some(201235),
                        Some(201235),
                        Some(201235)
                    ]
                ),
                (
                    (1460150526, 1909890774),
                    [
                        Some(42777),
                        Some(42778),
                        Some(42777),
                        Some(42777),
                        Some(42777),
                        Some(42777)
                    ]
                ),
                (
                    (58746, -775947),
                    [
                        Some(200935),
                        Some(200936),
                        Some(200935),
                        Some(200935),
                        Some(200935),
                        Some(200935)
                    ]
                ),
                (
                    (865401654, 1382656421),
                    [
                        Some(36650),
                        Some(36651),
                        Some(36650),
                        Some(36651),
                        Some(36651),
                        Some(36651)
                    ]
                ),
                (
                    (9069, 569550),
                    [
                        Some(1043),
                        Some(1044),
                        Some(1043),
                        Some(1043),
                        Some(1043),
                        Some(1043)
                    ]
                ),
                (
                    (-657107395, 1892571189),
                    [
                        Some(-21901),
                        Some(-21900),
                        Some(-21900),
                        Some(-21901),
                        Some(-21901),
                        Some(-21901)
                    ]
                ),
                (
                    (27646, -343731),
                    [
                        Some(200627),
                        Some(200628),
                        Some(200627),
                        Some(200628),
                        Some(200628),
                        Some(200628)
                    ]
                ),
                (
                    (476395832, -27088374),
                    [
                        Some(106666),
                        Some(106667),
                        Some(106666),
                        Some(106666),
                        Some(106666),
                        Some(106666)
                    ]
                ),
                (
                    (-8335, 157000),
                    [
                        Some(-3476),
                        Some(-3475),
                        Some(-3475),
                        Some(-3476),
                        Some(-3476),
                        Some(-3476)
                    ]
                ),
                (
                    (-1083986045, 1595245232),
                    [
                        Some(-39115),
                        Some(-39114),
                        Some(-39114),
                        Some(-39115),
                        Some(-39115),
                        Some(-39115)
                    ]
                ),
                (
                    (-44413, -350786),
                    [
                        Some(-197634),
                        Some(-197633),
                        Some(-197633),
                        Some(-197634),
                        Some(-197634),
                        Some(-197634)
                    ]
                ),
                (
                    (-218238462, 212342801),
                    [
                        Some(-52370),
                        Some(-52369),
                        Some(-52369),
                        Some(-52369),
                        Some(-52369),
                        Some(-52369)
                    ]
                ),
                (
                    (-29642, 757162),
                    [
                        Some(-2565),
                        Some(-2564),
                        Some(-2564),
                        Some(-2564),
                        Some(-2564),
                        Some(-2564)
                    ]
                ),
                (
                    (1650095621, 1965940573),
                    [
                        Some(45762),
                        Some(45763),
                        Some(45762),
                        Some(45762),
                        Some(45762),
                        Some(45762)
                    ]
                ),
                (
                    (-25973, -700513),
                    [
                        Some(-203459),
                        Some(-203458),
                        Some(-203458),
                        Some(-203459),
                        Some(-203459),
                        Some(-203459)
                    ]
                ),
                (
                    (-1390634256, -1145312790),
                    [
                        Some(-148096),
                        Some(-148095),
                        Some(-148095),
                        Some(-148095),
                        Some(-148095),
                        Some(-148095)
                    ]
                ),
                (
                    (61594, -283775),
                    [
                        Some(191879),
                        Some(191880),
                        Some(191879),
                        Some(191880),
                        Some(191880),
                        Some(191880)
                    ]
                ),
            ]
        );
        table!(
            Fx32<24>,
            [
                (
                    (1, 1),
                    [
                        Some(13176794),
                        Some(13176795),
                        Some(13176794),
                        Some(13176795),
                        Some(13176795),
                        Some(13176795)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-13176795),
                        Some(-13176794),
                        Some(-13176794),
                        Some(-13176795),
                        Some(-13176795),
                        Some(-13176795)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(39530383),
                        Some(39530384),
                        Some(39530383),
                        Some(39530384),
                        Some(39530384),
                        Some(39530384)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-39530384),
                        Some(-39530383),
                        Some(-39530383),
                        Some(-39530384),
                        Some(-39530384),
                        Some(-39530384)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(26353589),
                        Some(26353590),
                        Some(26353589),
                        Some(26353589),
                        Some(26353589),
                        Some(26353589)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-26353590),
                        Some(-26353589),
                        Some(-26353589),
                        Some(-26353589),
                        Some(-26353589),
                        Some(-26353589)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(52707178),
                        Some(52707179),
                        Some(52707178),
                        Some(52707179),
                        Some(52707179),
                        Some(52707179)
                    ]
                ),
                (
                    (3, 4),
                    [
                        Some(10796157),
                        Some(10796158),
                        Some(10796157),
                        Some(10796157),
                        Some(10796157),
                        Some(10796157)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-15557433),
                        Some(-15557432),
                        Some(-15557432),
                        Some(-15557432),
                        Some(-15557432),
                        Some(-15557432)
                    ]
                ),
                (
                    (16777216, 1),
                    [
                        Some(26353588),
                        Some(26353589),
                        Some(26353588),
                        Some(26353588),
                        Some(26353588),
                        Some(26353588)
                    ]
                ),
                (
                    (-16777216, 5592406),
                    [
                        Some(-20955511),
                        Some(-20955510),
                        Some(-20955510),
                        Some(-20955510),
                        Some(-20955510),
                        Some(-20955510)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(39530383),
                        Some(39530384),
                        Some(39530383),
                        Some(39530384),
                        Some(39530384),
                        Some(39530384)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-39530384),
                        Some(-39530383),
                        Some(-39530383),
                        Some(-39530384),
                        Some(-39530384),
                        Some(-39530384)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-13176795),
                        Some(-13176794),
                        Some(-13176794),
                        Some(-13176795),
                        Some(-13176795),
                        Some(-13176795)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(52707178),
                        Some(52707179),
                        Some(52707178),
                        Some(52707179),
                        Some(52707179),
                        Some(52707179)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-52707179),
                        Some(-52707178),
                        Some(-52707178),
                        Some(-52707179),
                        Some(-52707179),
                        Some(-52707179)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(26353589),
                        Some(26353590),
                        Some(26353589),
                        Some(26353589),
                        Some(26353589),
                        Some(26353589)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(393275),
                        Some(393276),
                        Some(393275),
                        Some(393275),
                        Some(393275),
                        Some(393275)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-393141),
                        Some(-393140),
                        Some(-393140),
                        Some(-393141),
                        Some(-393141),
                        Some(-393141)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(7673636),
                        Some(7673637),
                        Some(7673636),
                        Some(7673637),
                        Some(7673637),
                        Some(7673637)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-7673480),
                        Some(-7673479),
                        Some(-7673479),
                        Some(-7673479),
                        Some(-7673479),
                        Some(-7673479)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(13111068),
                        Some(13111069),
                        Some(13111068),
                        Some(13111068),
                        Some(13111068),
                        Some(13111068)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-13110937),
                        Some(-13110936),
                        Some(-13110936),
                        Some(-13110936),
                        Some(-13110936),
                        Some(-13110936)
                    ]
                ),
                (
                    (-1018995515, -2129901735),
                    [
                        Some(-45220546),
                        Some(-45220545),
                        Some(-45220545),
                        Some(-45220546),
                        Some(-45220546),
                        Some(-45220546)
                    ]
                ),
                (
                    (44288, 500185),
                    [
                        Some(1481645),
                        Some(1481646),
                        Some(1481645),
                        Some(1481645),
                        Some(1481645),
                        Some(1481645)
                    ]
                ),
                (
                    (1029867649, 254570184),
                    [
                        Some(22287972),
                        Some(22287973),
                        Some(22287972),
                        Some(22287972),
                        Some(22287972),
                        Some(22287972)
                    ]
                ),
                (
                    (38815, 624862),
                    [
                        Some(1040824),
                        Some(1040825),
                        Some(1040824),
                        Some(1040825),
                        Some(1040825),
                        Some(1040825)
                    ]
                ),
                (
                    (-454751059, -427595642),
                    [
                        Some(-39014206),
                        Some(-39014205),
                        Some(-39014205),
                        Some(-39014205),
                        Some(-39014205),
                        Some(-39014205)
                    ]
                ),
                (
                    (-15569, -766100),
                    [
                        Some(-52366272),
                        Some(-52366271),
                        Some(-52366271),
                        Some(-52366272),
                        Some(-52366272),
                        Some(-52366272)
                    ]
                ),
                (
                    (2081631501, -255005647),
                    [
                        Some(28398655),
                        Some(28398656),
                        Some(28398655),
                        Some(28398655),
                        Some(28398655),
                        Some(28398655)
                    ]
                ),
                (
                    (-36719, 377712),
                    [
                        Some(-1625876),
                        Some(-1625875),
                        Some(-1625875),
                        Some(-1625876),
                        Some(-1625876),
                        Some(-1625876)
                    ]
                ),
                (
                    (432620297, -1707766624),
                    [
                        Some(48544654),
                        Some(48544655),
                        Some(48544654),
                        Some(48544654),
                        Some(48544654),
                        Some(48544654)
                    ]
                ),
                (
                    (-25883, -623004),
                    [
                        Some(-52010562),
                        Some(-52010561),
                        Some(-52010561),
                        Some(-52010562),
                        Some(-52010562),
                        Some(-52010562)
                    ]
                ),
                (
                    (1928220229, 488497824),
                    [
                        Some(22190810),
                        Some(22190811),
                        Some(22190810),
                        Some(22190811),
                        Some(22190811),
                        Some(22190811)
                    ]
                ),
                (
                    (-47104, -176360),
                    [
                        Some(-48328366),
                        Some(-48328365),
                        Some(-48328365),
                        Some(-48328365),
                        Some(-48328365),
                        Some(-48328365)
                    ]
                ),
                (
                    (489922588, -583413592),
                    [
                        Some(40988053),
                        Some(40988054),
                        Some(40988053),
                        Some(40988054),
                        Some(40988054),
                        Some(40988054)
                    ]
                ),
                (
                    (-33334, -564749),
                    [
                        Some(-51718061),
                        Some(-51718060),
                        Some(-51718060),
                        Some(-51718060),
                        Some(-51718060),
                        Some(-51718060)
                    ]
                ),
                (
                    (1498672678, -146074153),
                    [
                        Some(27983698),
                        Some(27983699),
                        Some(27983698),
                        Some(27983699),
                        Some(27983699),
                        Some(27983699)
                    ]
                ),
                (
                    (61298, 259427),
                    [
                        Some(3892763),
                        Some(3892764),
                        Some(3892763),
                        Some(3892763),
                        Some(3892763),
                        Some(3892763)
                    ]
                ),
                (
                    (-1778611810, -1010361446),
                    [
                        Some(-35020774),
                        Some(-35020773),
                        Some(-35020773),
                        Some(-35020773),
                        Some(-35020773),
                        Some(-35020773)
                    ]
                ),
                (
                    (-23216, -951706),
                    [
                        Some(-52297995),
                        Some(-52297994),
                        Some(-52297994),
                        Some(-52297995),
                        Some(-52297995),
                        Some(-52297995)
                    ]
                ),
                (
                    (-593768651, 1778742595),
                    [
                        Some(-5405331),
                        Some(-5405330),
                        Some(-5405330),
                        Some(-5405331),
                        Some(-5405331),
                        Some(-5405331)
                    ]
                ),
                (
                    (12606, -666851),
                    [
                        Some(52390063),
                        Some(52390064),
                        Some(52390063),
                        Some(52390064),
                        Some(52390064),
                        Some(52390064)
                    ]
                ),
            ]
        );
        table!(
            Fx32<29>,
            [
                (
                    (1, 1),
                    [
                        Some(421657428),
                        Some(421657429),
                        Some(421657428),
                        Some(421657428),
                        Some(421657428),
                        Some(421657428)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-421657429),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428)
                    ]
                ),
                (
                    (1, -1),
                    [
                        Some(1264972284),
                        Some(1264972285),
                        Some(1264972284),
                        Some(1264972285),
                        Some(1264972285),
                        Some(1264972285)
                    ]
                ),
                (
                    (-1, -1),
                    [
                        Some(-1264972285),
                        Some(-1264972284),
                        Some(-1264972284),
                        Some(-1264972285),
                        Some(-1264972285),
                        Some(-1264972285)
                    ]
                ),
                (
                    (1, 0),
                    [
                        Some(843314856),
                        Some(843314857),
                        Some(843314856),
                        Some(843314857),
                        Some(843314857),
                        Some(843314857)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-843314857),
                        Some(-843314856),
                        Some(-843314856),
                        Some(-843314857),
                        Some(-843314857),
                        Some(-843314857)
                    ]
                ),
                (
                    (0, -1),
                    [
                        Some(1686629713),
                        Some(1686629714),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713)
                    ]
                ),
                (
                    (3, 4),
                    [
                        Some(345477027),
                        Some(345477028),
                        Some(345477027),
                        Some(345477027),
                        Some(345477027),
                        Some(345477027)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-497837830),
                        Some(-497837829),
                        Some(-497837829),
                        Some(-497837829),
                        Some(-497837829),
                        Some(-497837829)
                    ]
                ),
                (
                    (536870912, 1),
                    [
                        Some(843314855),
                        Some(843314856),
                        Some(843314855),
                        Some(843314856),
                        Some(843314856),
                        Some(843314856)
                    ]
                ),
                (
                    (-536870912, 178956971),
                    [
                        Some(-670576343),
                        Some(-670576342),
                        Some(-670576342),
                        Some(-670576343),
                        Some(-670576343),
                        Some(-670576343)
                    ]
                ),
                (
                    (i32::MAX, i32::MIN),
                    [
                        Some(1264972284),
                        Some(1264972285),
                        Some(1264972284),
                        Some(1264972285),
                        Some(1264972285),
                        Some(1264972285)
                    ]
                ),
                (
                    (i32::MIN, i32::MIN),
                    [
                        Some(-1264972285),
                        Some(-1264972284),
                        Some(-1264972284),
                        Some(-1264972285),
                        Some(-1264972285),
                        Some(-1264972285)
                    ]
                ),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-421657429),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428),
                        Some(-421657428)
                    ]
                ),
                (
                    (1, i32::MIN),
                    [
                        Some(1686629712),
                        Some(1686629713),
                        Some(1686629712),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713)
                    ]
                ),
                (
                    (-1, i32::MIN),
                    [
                        Some(-1686629713),
                        Some(-1686629712),
                        Some(-1686629712),
                        Some(-1686629713),
                        Some(-1686629713),
                        Some(-1686629713)
                    ]
                ),
                (
                    (i32::MAX, 1),
                    [
                        Some(843314856),
                        Some(843314857),
                        Some(843314856),
                        Some(843314856),
                        Some(843314856),
                        Some(843314856)
                    ]
                ),
                (
                    (5, i32::MAX),
                    [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (3001, 128000),
                    [
                        Some(12584800),
                        Some(12584801),
                        Some(12584800),
                        Some(12584801),
                        Some(12584801),
                        Some(12584801)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-12580511),
                        Some(-12580510),
                        Some(-12580510),
                        Some(-12580511),
                        Some(-12580511),
                        Some(-12580511)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(245556373),
                        Some(245556374),
                        Some(245556373),
                        Some(245556373),
                        Some(245556373),
                        Some(245556373)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-245551336),
                        Some(-245551335),
                        Some(-245551335),
                        Some(-245551335),
                        Some(-245551335),
                        Some(-245551335)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(419554176),
                        Some(419554177),
                        Some(419554176),
                        Some(419554177),
                        Some(419554177),
                        Some(419554177)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-419549966),
                        Some(-419549965),
                        Some(-419549965),
                        Some(-419549966),
                        Some(-419549966),
                        Some(-419549966)
                    ]
                ),
                (
                    (-1430043578, 1167964438),
                    [
                        Some(-475632739),
                        Some(-475632738),
                        Some(-475632738),
                        Some(-475632739),
                        Some(-475632739),
                        Some(-475632739)
                    ]
                ),
                (
                    (20883, -113072),
                    [
                        Some(1588581129),
                        Some(1588581130),
                        Some(1588581129),
                        Some(1588581129),
                        Some(1588581129),
                        Some(1588581129)
                    ]
                ),
                (
                    (1302775549, -31001750),
                    [
                        Some(856088198),
                        Some(856088199),
                        Some(856088198),
                        Some(856088198),
                        Some(856088198),
                        Some(856088198)
                    ]
                ),
                (
                    (-57940, -931400),
                    [
                        Some(-1653275334),
                        Some(-1653275333),
                        Some(-1653275333),
                        Some(-1653275334),
                        Some(-1653275334),
                        Some(-1653275334)
                    ]
                ),
                (
                    (1246030726, -119228019),
                    [
                        Some(894530099),
                        Some(894530100),
                        Some(894530099),
                        Some(894530099),
                        Some(894530099),
                        Some(894530099)
                    ]
                ),
                (
                    (-14774, 395442),
                    [
                        Some(-20048563),
                        Some(-20048562),
                        Some(-20048562),
                        Some(-20048562),
                        Some(-20048562),
                        Some(-20048562)
                    ]
                ),
                (
                    (2096107500, -581384443),
                    [
                        Some(988572009),
                        Some(988572010),
                        Some(988572009),
                        Some(988572009),
                        Some(988572009),
                        Some(988572009)
                    ]
                ),
                (
                    (-7744, -620098),
                    [
                        Some(-1679925431),
                        Some(-1679925430),
                        Some(-1679925430),
                        Some(-1679925430),
                        Some(-1679925430),
                        Some(-1679925430)
                    ]
                ),
                (
                    (-1173188228, -1302637091),
                    [
                        Some(-1293017117),
                        Some(-1293017116),
                        Some(-1293017116),
                        Some(-1293017116),
                        Some(-1293017116),
                        Some(-1293017116)
                    ]
                ),
                (
                    (-11961, 975818),
                    [
                        Some(-6580317),
                        Some(-6580316),
                        Some(-6580316),
                        Some(-6580317),
                        Some(-6580317),
                        Some(-6580317)
                    ]
                ),
                (
                    (1462159467, 657035705),
                    [
                        Some(616582771),
                        Some(616582772),
                        Some(616582771),
                        Some(616582771),
                        Some(616582771),
                        Some(616582771)
                    ]
                ),
                (
                    (-43312, -545664),
                    [
                        Some(-1644104822),
                        Some(-1644104821),
                        Some(-1644104821),
                        Some(-1644104821),
                        Some(-1644104821),
                        Some(-1644104821)
                    ]
                ),
                (
                    (1759979401, 1074345106),
                    [
                        Some(549080763),
                        Some(549080764),
                        Some(549080763),
                        Some(549080763),
                        Some(549080763),
                        Some(549080763)
                    ]
                ),
                (
                    (59777, -299802),
                    [
                        Some(1580969608),
                        Some(1580969609),
                        Some(1580969608),
                        Some(1580969608),
                        Some(1580969608),
                        Some(1580969608)
                    ]
                ),
                (
                    (583437893, 952729978),
                    [
                        Some(294998028),
                        Some(294998029),
                        Some(294998028),
                        Some(294998028),
                        Some(294998028),
                        Some(294998028)
                    ]
                ),
                (
                    (55878, 634962),
                    [
                        Some(47124377),
                        Some(47124378),
                        Some(47124377),
                        Some(47124377),
                        Some(47124377),
                        Some(47124377)
                    ]
                ),
                (
                    (-1465202095, 2117901455),
                    [
                        Some(-324921511),
                        Some(-324921510),
                        Some(-324921510),
                        Some(-324921510),
                        Some(-324921510),
                        Some(-324921510)
                    ]
                ),
                (
                    (-58315, -414605),
                    [
                        Some(-1611609897),
                        Some(-1611609896),
                        Some(-1611609896),
                        Some(-1611609896),
                        Some(-1611609896),
                        Some(-1611609896)
                    ]
                ),
                (
                    (669405851, 1878908650),
                    [
                        Some(183745651),
                        Some(183745652),
                        Some(183745651),
                        Some(183745651),
                        Some(183745651),
                        Some(183745651)
                    ]
                ),
                (
                    (-24665, -499190),
                    [
                        Some(-1660124454),
                        Some(-1660124453),
                        Some(-1660124453),
                        Some(-1660124453),
                        Some(-1660124453),
                        Some(-1660124453)
                    ]
                ),
            ]
        );
        table!(
            Fx32<30>,
            [
                (
                    (1, 1),
                    [
                        Some(843314856),
                        Some(843314857),
                        Some(843314856),
                        Some(843314857),
                        Some(843314857),
                        Some(843314857)
                    ]
                ),
                (
                    (-1, 1),
                    [
                        Some(-843314857),
                        Some(-843314856),
                        Some(-843314856),
                        Some(-843314857),
                        Some(-843314857),
                        Some(-843314857)
                    ]
                ),
                ((1, -1), [None, None, None, None, None, None]),
                ((-1, -1), [None, None, None, None, None, None]),
                (
                    (1, 0),
                    [
                        Some(1686629713),
                        Some(1686629714),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713)
                    ]
                ),
                (
                    (-1, 0),
                    [
                        Some(-1686629714),
                        Some(-1686629713),
                        Some(-1686629713),
                        Some(-1686629713),
                        Some(-1686629713),
                        Some(-1686629713)
                    ]
                ),
                ((0, -1), [None, None, None, None, None, None]),
                (
                    (3, 4),
                    [
                        Some(690954054),
                        Some(690954055),
                        Some(690954054),
                        Some(690954054),
                        Some(690954054),
                        Some(690954054)
                    ]
                ),
                (
                    (-4, 3),
                    [
                        Some(-995675659),
                        Some(-995675658),
                        Some(-995675658),
                        Some(-995675659),
                        Some(-995675659),
                        Some(-995675659)
                    ]
                ),
                (
                    (1073741824, 1),
                    [
                        Some(1686629712),
                        Some(1686629713),
                        Some(1686629712),
                        Some(1686629712),
                        Some(1686629712),
                        Some(1686629712)
                    ]
                ),
                (
                    (-1073741824, 357913942),
                    [
                        Some(-1341152686),
                        Some(-1341152685),
                        Some(-1341152685),
                        Some(-1341152685),
                        Some(-1341152685),
                        Some(-1341152685)
                    ]
                ),
                ((i32::MAX, i32::MIN), [None, None, None, None, None, None]),
                ((i32::MIN, i32::MIN), [None, None, None, None, None, None]),
                (
                    (i32::MIN, i32::MAX),
                    [
                        Some(-843314857),
                        Some(-843314856),
                        Some(-843314856),
                        Some(-843314857),
                        Some(-843314857),
                        Some(-843314857)
                    ]
                ),
                ((1, i32::MIN), [None, None, None, None, None, None]),
                ((-1, i32::MIN), [None, None, None, None, None, None]),
                (
                    (i32::MAX, 1),
                    [
                        Some(1686629712),
                        Some(1686629713),
                        Some(1686629712),
                        Some(1686629713),
                        Some(1686629713),
                        Some(1686629713)
                    ]
                ),
                (
                    (3001, 128000),
                    [
                        Some(25169601),
                        Some(25169602),
                        Some(25169601),
                        Some(25169602),
                        Some(25169602),
                        Some(25169602)
                    ]
                ),
                (
                    (-3000, 128001),
                    [
                        Some(-25161022),
                        Some(-25161021),
                        Some(-25161021),
                        Some(-25161021),
                        Some(-25161021),
                        Some(-25161021)
                    ]
                ),
                (
                    (63001, 128000),
                    [
                        Some(491112746),
                        Some(491112747),
                        Some(491112746),
                        Some(491112747),
                        Some(491112747),
                        Some(491112747)
                    ]
                ),
                (
                    (-63000, 128001),
                    [
                        Some(-491102671),
                        Some(-491102670),
                        Some(-491102670),
                        Some(-491102670),
                        Some(-491102670),
                        Some(-491102670)
                    ]
                ),
                (
                    (127001, 128000),
                    [
                        Some(839108353),
                        Some(839108354),
                        Some(839108353),
                        Some(839108353),
                        Some(839108353),
                        Some(839108353)
                    ]
                ),
                (
                    (-127000, 128001),
                    [
                        Some(-839099932),
                        Some(-839099931),
                        Some(-839099931),
                        Some(-839099932),
                        Some(-839099932),
                        Some(-839099932)
                    ]
                ),
                (
                    (-2055585614, -1549406328),
                    [None, None, None, None, None, None]
                ),
                ((-14469, -163401), [None, None, None, None, None, None]),
                (
                    (-2027251502, -1233601395),
                    [None, None, None, None, None, None]
                ),
                (
                    (-2481, 318722),
                    [
                        Some(-8358067),
                        Some(-8358066),
                        Some(-8358066),
                        Some(-8358066),
                        Some(-8358066),
                        Some(-8358066)
                    ]
                ),
                (
                    (-1584526469, 7082165),
                    [
                        Some(-1681830572),
                        Some(-1681830571),
                        Some(-1681830571),
                        Some(-1681830572),
                        Some(-1681830572),
                        Some(-1681830572)
                    ]
                ),
                ((-25734, -970123), [None, None, None, None, None, None]),
                (
                    (1601187863, 1187584914),
                    [
                        Some(1001409110),
                        Some(1001409111),
                        Some(1001409110),
                        Some(1001409111),
                        Some(1001409111),
                        Some(1001409111)
                    ]
                ),
                ((-64506, -420259), [None, None, None, None, None, None]),
                (
                    (-1407260129, 967197742),
                    [
                        Some(-1040080731),
                        Some(-1040080730),
                        Some(-1040080730),
                        Some(-1040080730),
                        Some(-1040080730),
                        Some(-1040080730)
                    ]
                ),
                (
                    (-49348, 318692),
                    [
                        Some(-164953968),
                        Some(-164953967),
                        Some(-164953967),
                        Some(-164953967),
                        Some(-164953967),
                        Some(-164953967)
                    ]
                ),
                (
                    (1187515947, -1903432556),
                    [None, None, None, None, None, None]
                ),
                (
                    (-15387, 112898),
                    [
                        Some(-145445380),
                        Some(-145445379),
                        Some(-145445379),
                        Some(-145445380),
                        Some(-145445380),
                        Some(-145445380)
                    ]
                ),
                (
                    (-1875316555, -956980812),
                    [None, None, None, None, None, None]
                ),
                (
                    (59778, -9833),
                    [
                        Some(1861683986),
                        Some(1861683987),
                        Some(1861683986),
                        Some(1861683987),
                        Some(1861683987),
                        Some(1861683987)
                    ]
                ),
                (
                    (1903817426, 1460287953),
                    [
                        Some(984067052),
                        Some(984067053),
                        Some(984067052),
                        Some(984067053),
                        Some(984067053),
                        Some(984067053)
                    ]
                ),
                (
                    (-29588, 698926),
                    [
                        Some(-45428150),
                        Some(-45428149),
                        Some(-45428149),
                        Some(-45428150),
                        Some(-45428150),
                        Some(-45428150)
                    ]
                ),
                (
                    (-1625121328, -248600909),
                    [
                        Some(-1849620488),
                        Some(-1849620487),
                        Some(-1849620487),
                        Some(-1849620487),
                        Some(-1849620487),
                        Some(-1849620487)
                    ]
                ),
                ((-46519, -39264), [None, None, None, None, None, None]),
                (
                    (-307783033, 1189416434),
                    [
                        Some(-271886267),
                        Some(-271886266),
                        Some(-271886266),
                        Some(-271886267),
                        Some(-271886267),
                        Some(-271886267)
                    ]
                ),
                ((30456, -448879), [None, None, None, None, None, None]),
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
            Fx32<16>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [65535, 65536, 65535, 65536, 65536, 65536]
                ),
                (
                    2,
                    [1, 2, 1, 2, 2, 2],
                    [65535, 65536, 65535, 65536, 65536, 65536]
                ),
                (
                    3,
                    [2, 3, 2, 3, 3, 3],
                    [65535, 65536, 65535, 65536, 65536, 65536]
                ),
                (
                    100,
                    [99, 100, 99, 100, 100, 100],
                    [65535, 65536, 65535, 65536, 65536, 65536]
                ),
                (
                    32768,
                    [31419, 31420, 31419, 31420, 31420, 31420],
                    [57513, 57514, 57513, 57513, 57513, 57513]
                ),
                (
                    65536,
                    [55146, 55147, 55146, 55147, 55147, 55147],
                    [35409, 35410, 35409, 35409, 35409, 35409]
                ),
                (
                    98304,
                    [65371, 65372, 65371, 65372, 65372, 65372],
                    [4635, 4636, 4635, 4636, 4636, 4636]
                ),
                (
                    102944,
                    [65535, 65536, 65535, 65536, 65536, 65536],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    102943,
                    [65535, 65536, 65535, 65536, 65536, 65536],
                    [0, 1, 0, 1, 1, 1]
                ),
                (
                    205887,
                    [0, 1, 0, 0, 0, 0],
                    [-65536, -65535, -65535, -65536, -65536, -65536]
                ),
                (
                    205888,
                    [-1, 0, 0, -1, -1, -1],
                    [-65536, -65535, -65535, -65536, -65536, -65536]
                ),
                (
                    308831,
                    [-65536, -65535, -65535, -65536, -65536, -65536],
                    [-1, 0, 0, 0, 0, 0]
                ),
                (
                    411775,
                    [0, 1, 0, 0, 0, 0],
                    [65535, 65536, 65535, 65536, 65536, 65536]
                ),
                (
                    1048576,
                    [-18869, -18868, -18868, -18868, -18868, -18868],
                    [-62762, -62761, -62761, -62761, -62761, -62761]
                ),
                (
                    -1048576,
                    [18868, 18869, 18868, 18868, 18868, 18868],
                    [-62762, -62761, -62761, -62761, -62761, -62761]
                ),
                (
                    123456789,
                    [-59939, -59938, -59938, -59939, -59939, -59939],
                    [26501, 26502, 26501, 26502, 26502, 26502]
                ),
                (
                    -123456789,
                    [59938, 59939, 59938, 59939, 59939, 59939],
                    [26501, 26502, 26501, 26502, 26502, 26502]
                ),
                (
                    2147483647,
                    [60807, 60808, 60807, 60808, 60808, 60808],
                    [24441, 24442, 24441, 24442, 24442, 24442]
                ),
                (
                    -2147483648,
                    [-60808, -60807, -60807, -60808, -60808, -60808],
                    [24440, 24441, 24440, 24441, 24441, 24441]
                ),
                (
                    1877075573,
                    [-1, 0, 0, 0, 0, 0],
                    [-65536, -65535, -65535, -65536, -65536, -65536]
                ),
            ]
        );
        table!(
            Fx32<30>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [
                        1073741823, 1073741824, 1073741823, 1073741824, 1073741824, 1073741824
                    ]
                ),
                (
                    2,
                    [1, 2, 1, 2, 2, 2],
                    [
                        1073741823, 1073741824, 1073741823, 1073741824, 1073741824, 1073741824
                    ]
                ),
                (
                    1000,
                    [999, 1000, 999, 1000, 1000, 1000],
                    [
                        1073741823, 1073741824, 1073741823, 1073741824, 1073741824, 1073741824
                    ]
                ),
                (
                    536870912,
                    [
                        514779252, 514779253, 514779252, 514779252, 514779252, 514779252
                    ],
                    [
                        942297100, 942297101, 942297100, 942297101, 942297101, 942297101
                    ]
                ),
                (
                    1073741824,
                    [
                        903522590, 903522591, 903522590, 903522590, 903522590, 903522590
                    ],
                    [
                        580145183, 580145184, 580145183, 580145183, 580145183, 580145183
                    ]
                ),
                (
                    -1073741824,
                    [
                        -903522591, -903522590, -903522590, -903522590, -903522590, -903522590
                    ],
                    [
                        580145183, 580145184, 580145183, 580145183, 580145183, 580145183
                    ]
                ),
                (
                    843314856,
                    [
                        759250124, 759250125, 759250124, 759250125, 759250125, 759250125
                    ],
                    [
                        759250125, 759250126, 759250125, 759250125, 759250125, 759250125
                    ]
                ),
                (
                    843314857,
                    [
                        759250125, 759250126, 759250125, 759250125, 759250125, 759250125
                    ],
                    [
                        759250124, 759250125, 759250124, 759250125, 759250125, 759250125
                    ]
                ),
                (
                    1686629713,
                    [
                        1073741823, 1073741824, 1073741823, 1073741824, 1073741824, 1073741824
                    ],
                    [0, 1, 0, 0, 0, 0]
                ),
                (
                    1686629714,
                    [
                        1073741823, 1073741824, 1073741823, 1073741824, 1073741824, 1073741824
                    ],
                    [-1, 0, 0, -1, -1, -1]
                ),
                (
                    2147483647,
                    [
                        976350678, 976350679, 976350678, 976350678, 976350678, 976350678
                    ],
                    [
                        -446834263, -446834262, -446834262, -446834262, -446834262, -446834262
                    ]
                ),
                (
                    -2147483648,
                    [
                        -976350678, -976350677, -976350677, -976350678, -976350678, -976350678
                    ],
                    [
                        -446834264, -446834263, -446834263, -446834263, -446834263, -446834263
                    ]
                ),
                (
                    1234567890,
                    [
                        979976715, 979976716, 979976715, 979976715, 979976715, 979976715
                    ],
                    [
                        438824728, 438824729, 438824728, 438824728, 438824728, 438824728
                    ]
                ),
            ]
        );
        table!(
            Fx32<0>,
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
                (1234567891, [0, 1, 0, 0, 0, 0], [-1, 0, 0, -1, -1, -1]),
            ]
        );
        table!(
            Fx32<24>,
            [
                (
                    1,
                    [0, 1, 0, 1, 1, 1],
                    [16777215, 16777216, 16777215, 16777216, 16777216, 16777216]
                ),
                (
                    4096,
                    [4095, 4096, 4095, 4096, 4096, 4096],
                    [16777215, 16777216, 16777215, 16777216, 16777216, 16777216]
                ),
                (
                    16777216,
                    [14117540, 14117541, 14117540, 14117540, 14117540, 14117540],
                    [9064768, 9064769, 9064768, 9064768, 9064768, 9064768]
                ),
                (
                    26353589,
                    [16777215, 16777216, 16777215, 16777216, 16777216, 16777216],
                    [0, 1, 0, 0, 0, 0]
                ),
                (
                    26353590,
                    [16777215, 16777216, 16777215, 16777216, 16777216, 16777216],
                    [-1, 0, 0, -1, -1, -1]
                ),
                (
                    52707178,
                    [0, 1, 0, 1, 1, 1],
                    [
                        -16777216, -16777215, -16777215, -16777216, -16777216, -16777216
                    ]
                ),
                (
                    52707179,
                    [-1, 0, 0, 0, 0, 0],
                    [
                        -16777216, -16777215, -16777215, -16777216, -16777216, -16777216
                    ]
                ),
                (
                    395303839,
                    [
                        -16777216, -16777215, -16777215, -16777216, -16777216, -16777216
                    ],
                    [0, 1, 0, 0, 0, 0]
                ),
                (
                    2147483647,
                    [12097006, 12097007, 12097006, 12097006, 12097006, 12097006],
                    [
                        -11624863, -11624862, -11624862, -11624862, -11624862, -11624862
                    ]
                ),
                (
                    -2147483648,
                    [
                        -12097006, -12097005, -12097005, -12097005, -12097005, -12097005
                    ],
                    [
                        -11624863, -11624862, -11624862, -11624863, -11624863, -11624863
                    ]
                ),
                (
                    -987654321,
                    [
                        -12283466, -12283465, -12283465, -12283466, -12283466, -12283466
                    ],
                    [
                        -11427662, -11427661, -11427661, -11427661, -11427661, -11427661
                    ]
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
        // approximate path; and exponents whose product with the logarithm
        // carries out of its two lower words.
        table!(
            Fx32<30>,
            [
                (
                    (-1143579162, 11),
                    [
                        Some(-2147483648),
                        Some(-2147483647),
                        Some(-2147483647),
                        Some(-2147483648),
                        Some(-2147483648),
                        Some(-2147483648)
                    ]
                ),
                (
                    (-1041865385, -23),
                    [
                        Some(-2147483648),
                        Some(-2147483647),
                        Some(-2147483647),
                        Some(-2147483647),
                        Some(-2147483647),
                        Some(-2147483647)
                    ]
                ),
            ]
        );
        table!(
            Fx32<30>,
            [
                (
                    (-1073741475, -2132553),
                    [
                        Some(-2147483648),
                        Some(-2147483647),
                        Some(-2147483647),
                        Some(-2147483648),
                        Some(-2147483648),
                        Some(-2147483648)
                    ]
                ),
                (
                    (-1073741821, -248087039),
                    [
                        None,
                        Some(-2147483648),
                        Some(-2147483648),
                        Some(-2147483648),
                        Some(-2147483648),
                        Some(-2147483648)
                    ]
                ),
                (
                    (1073741733, 2093745474),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (1073741928, 1832027456),
                    [None, None, None, None, None, None]
                ),
                (
                    (1073741733, -2093745474),
                    [None, None, None, None, None, None]
                ),
            ]
        );
        table!(
            Fx32<24>,
            [((16777219, 992348246), [None, None, None, None, None, None]),]
        );
        table!(
            Fx32<16>,
            [
                (
                    (98_304, 2),
                    [
                        Some(147_456),
                        Some(147_456),
                        Some(147_456),
                        Some(147_456),
                        Some(147_456),
                        Some(147_456)
                    ]
                ),
                (
                    (98_304, 3),
                    [
                        Some(221_184),
                        Some(221_184),
                        Some(221_184),
                        Some(221_184),
                        Some(221_184),
                        Some(221_184)
                    ]
                ),
                (
                    (-98_304, 3),
                    [
                        Some(-221_184),
                        Some(-221_184),
                        Some(-221_184),
                        Some(-221_184),
                        Some(-221_184),
                        Some(-221_184)
                    ]
                ),
                (
                    (98_304, 20),
                    [
                        Some(217_924_025),
                        Some(217_924_026),
                        Some(217_924_025),
                        Some(217_924_025),
                        Some(217_924_025),
                        Some(217_924_025)
                    ]
                ),
                (
                    (98_304, -3),
                    [
                        Some(19_418),
                        Some(19_419),
                        Some(19_418),
                        Some(19_418),
                        Some(19_418),
                        Some(19_418)
                    ]
                ),
                (
                    (-98_304, -3),
                    [
                        Some(-19_419),
                        Some(-19_418),
                        Some(-19_418),
                        Some(-19_418),
                        Some(-19_418),
                        Some(-19_418)
                    ]
                ),
                (
                    (65_537, 65_536),
                    [
                        Some(178_143),
                        Some(178_144),
                        Some(178_143),
                        Some(178_144),
                        Some(178_144),
                        Some(178_144)
                    ]
                ),
                (
                    (65_535, 65_536),
                    [
                        Some(24_109),
                        Some(24_110),
                        Some(24_109),
                        Some(24_109),
                        Some(24_109),
                        Some(24_109)
                    ]
                ),
                (
                    (65_537, -65_536),
                    [
                        Some(24_109),
                        Some(24_110),
                        Some(24_109),
                        Some(24_110),
                        Some(24_110),
                        Some(24_110)
                    ]
                ),
                (
                    (1, 2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                ((1, -1), [None, None, None, None, None, None]),
                ((1, -2), [None, None, None, None, None, None]),
                ((-1, -1), [None, None, None, None, None, None]),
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
                ((2_147_483_647, 2), [None, None, None, None, None, None]),
                (
                    (2_147_483_647, -1),
                    [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)]
                ),
                (
                    (-2_147_483_648, 1),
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
                    (-2_147_483_648, -1),
                    [Some(-2), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)]
                ),
                (
                    (46_341, 2),
                    [
                        Some(32_768),
                        Some(32_769),
                        Some(32_768),
                        Some(32_768),
                        Some(32_768),
                        Some(32_768)
                    ]
                ),
                (
                    (98_304, -1),
                    [
                        Some(43_690),
                        Some(43_691),
                        Some(43_690),
                        Some(43_691),
                        Some(43_691),
                        Some(43_691)
                    ]
                ),
                (
                    (131_072, 14),
                    [
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824)
                    ]
                ),
                ((131_072, 15), [None, None, None, None, None, None]),
                (
                    (-131_072, 15),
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
                    (32_768, 16),
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (32_768, 17),
                    [Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)]
                ),
                (
                    (32_768, -14),
                    [
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824),
                        Some(1_073_741_824)
                    ]
                ),
                ((32_768, -15), [None, None, None, None, None, None]),
                (
                    (65_600, 1_000),
                    [
                        Some(173_935),
                        Some(173_936),
                        Some(173_935),
                        Some(173_936),
                        Some(173_936),
                        Some(173_936)
                    ]
                ),
                (
                    (65_600, -1_000),
                    [
                        Some(24_692),
                        Some(24_693),
                        Some(24_692),
                        Some(24_693),
                        Some(24_693),
                        Some(24_693)
                    ]
                ),
                (
                    (65_000, -1_000),
                    [
                        Some(241_576_069),
                        Some(241_576_070),
                        Some(241_576_069),
                        Some(241_576_070),
                        Some(241_576_070),
                        Some(241_576_070)
                    ]
                ),
                (
                    (-65_600, 1_001),
                    [
                        Some(-174_106),
                        Some(-174_105),
                        Some(-174_105),
                        Some(-174_106),
                        Some(-174_106),
                        Some(-174_106)
                    ]
                ),
                ((65_543, 100_000), [None, None, None, None, None, None]),
                (
                    (65_529, 100_000),
                    [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]
                ),
                ((65_537, 726_817), [None, None, None, None, None, None]),
                ((65_537, 726_818), [None, None, None, None, None, None]),
                (
                    (3, 2),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
                (
                    (300, 3),
                    [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
                ),
            ]
        );
        table!(
            Fx32<30>,
            [
                (
                    (1_610_612_736, 1),
                    [
                        Some(1_610_612_736),
                        Some(1_610_612_736),
                        Some(1_610_612_736),
                        Some(1_610_612_736),
                        Some(1_610_612_736),
                        Some(1_610_612_736)
                    ]
                ),
                ((1_610_612_736, 2), [None, None, None, None, None, None]),
                ((-1_610_612_736, 2), [None, None, None, None, None, None]),
                (
                    (1_073_741_825, 1_073_741_824),
                    [None, None, None, None, None, None]
                ),
                (
                    (1_073_741_823, 1_073_741_824),
                    [
                        Some(395_007_541),
                        Some(395_007_542),
                        Some(395_007_541),
                        Some(395_007_542),
                        Some(395_007_542),
                        Some(395_007_542)
                    ]
                ),
                (
                    (1_073_741_825, -1_073_741_824),
                    [
                        Some(395_007_542),
                        Some(395_007_543),
                        Some(395_007_542),
                        Some(395_007_542),
                        Some(395_007_542),
                        Some(395_007_542)
                    ]
                ),
                (
                    (1_073_741_825, 2_147_483_647),
                    [None, None, None, None, None, None]
                ),
                (
                    (1_073_741_823, -2_147_483_648),
                    [None, None, None, None, None, None]
                ),
                (
                    (1_073_741_827, 123_456_789),
                    [
                        Some(1_516_013_001),
                        Some(1_516_013_002),
                        Some(1_516_013_001),
                        Some(1_516_013_001),
                        Some(1_516_013_001),
                        Some(1_516_013_001)
                    ]
                ),
                (
                    (-1_073_741_827, 123_456_789),
                    [
                        Some(-1_516_013_002),
                        Some(-1_516_013_001),
                        Some(-1_516_013_001),
                        Some(-1_516_013_001),
                        Some(-1_516_013_001),
                        Some(-1_516_013_001)
                    ]
                ),
                (
                    (536_870_912, 1),
                    [
                        Some(536_870_912),
                        Some(536_870_912),
                        Some(536_870_912),
                        Some(536_870_912),
                        Some(536_870_912),
                        Some(536_870_912)
                    ]
                ),
                (
                    (536_870_912, 2),
                    [
                        Some(268_435_456),
                        Some(268_435_456),
                        Some(268_435_456),
                        Some(268_435_456),
                        Some(268_435_456),
                        Some(268_435_456)
                    ]
                ),
                (
                    (536_870_912, 30),
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                (
                    (536_870_912, 31),
                    [Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)]
                ),
                ((536_870_912, -1), [None, None, None, None, None, None]),
                ((1_518_500_250, 2), [None, None, None, None, None, None]),
                (
                    (1_518_500_249, 2),
                    [
                        Some(2_147_483_645),
                        Some(2_147_483_646),
                        Some(2_147_483_645),
                        Some(2_147_483_645),
                        Some(2_147_483_645),
                        Some(2_147_483_645)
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
            ]
        );
        table!(
            Fx32<0>,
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
                ((-2, 32), [None, None, None, None, None, None]),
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
                    (7, 11),
                    [
                        Some(1_977_326_743),
                        Some(1_977_326_743),
                        Some(1_977_326_743),
                        Some(1_977_326_743),
                        Some(1_977_326_743),
                        Some(1_977_326_743)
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
                ((-46_341, 2), [None, None, None, None, None, None]),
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
                    (-1, -6),
                    [Some(1), Some(1), Some(1), Some(1), Some(1), Some(1)]
                ),
                ((1_291, 3), [None, None, None, None, None, None]),
                ((-1_291, 3), [None, None, None, None, None, None]),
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
            ]
        );
    }

    #[test]
    fn saturating_forms_clamp_on_the_side_of_the_true_result() {
        type X = Fx32<16>;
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
            X::ONE.saturating_rescale::<24>(Rounding::Floor),
            Fx32::<24>::ONE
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
            X::MAX.saturating_rescale::<24>(Rounding::Floor),
            Fx32::<24>::MAX
        );
        assert_eq!(
            X::MIN.saturating_rescale::<24>(Rounding::Floor),
            Fx32::<24>::MIN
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
        type X = Fx32<16>;
        type Y = Fx32<30>;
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
        type X = Fx32<3>;
        type Y = Fx32<5>;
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
}
