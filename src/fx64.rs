use crate::exp64::{fx_exp, fx_exp2, fx_exp10};
use crate::int128::Sum;
use crate::log64::{fx_ln, fx_log2, fx_log10};
use crate::pow64::{fx_pow, fx_powi};
use crate::{
    Dec64, Fx32, Rounding,
    angle::{degrees_wide, radians_wide},
    atan64::{fx_atan2, fx_atan2_turns},
    convert::{
        Reciprocal, at, clamp_i64, div_nz, div_round, div_round_wide_run, midpoint_i64, shr_round,
    },
    int128::{
        fit_i64, interp_product, interp_round_run, interp_round_wide, round_magnitude_wide,
        sat_i64, shr_round_wide, sqrt_round_wide,
    },
    trig64::{fx_sin_cos, fx_sin_cos_pair, fx_sin_cos_turns, fx_sin_cos_turns_pair},
};

/// Binary fixed-point on 64 bits: `value = raw * 2^-F`, stored in an `i64`.
///
/// `F` is the number of fractional bits and must be at most 62; a larger
/// `F` is a build error as soon as a value is constructed. The range is
/// `i64::MIN * 2^-F ..= i64::MAX * 2^-F`.
///
/// It is the wide companion of [`Fx32`], for values that need more range
/// or more resolution than 32 bits hold: an accumulated distance, a time in
/// nanoseconds, an intermediate result. Products and quotients go through
/// 128-bit integers and are rounded once, and so are the square root, the
/// reciprocal and the hypotenuse. The exponentials, the logarithms, the sine,
/// the cosine and the arctangent have their own 64-bit kernels; the powers
/// exist for the 32-bit types only.
///
/// ```
/// use safenum::{Fx64, Rounding};
/// let a = Fx64::<32>::checked_from_int(3_000_000).unwrap();
/// let b = Fx64::<32>::from_raw(1 << 31); // 0.5
/// let p = a.checked_mul(b, Rounding::NearestTiesEven).unwrap();
/// assert_eq!(p, Fx64::checked_from_int(1_500_000).unwrap());
/// ```
///
/// ```compile_fail
/// // F = 63 is out of range: the value 1 would not fit.
/// let _ = safenum::Fx64::<63>::from_raw(1);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fx64<const F: u32>(pub(crate) i64);

impl<const F: u32> Fx64<F> {
    pub(crate) const SCALE_OK: () = assert!(F <= 62, "Fx64<F>: F must be at most 62");
    /// `2^F`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        1i64 << F
    };
    /// The value 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// The value 1.
    pub const ONE: Self = Self::from_raw(Self::SCALE);
    /// The smallest value, `i64::MIN * 2^-F`.
    pub const MIN: Self = Self::from_raw(i64::MIN);
    /// The largest value, `i64::MAX * 2^-F`.
    pub const MAX: Self = Self::from_raw(i64::MAX);

    /// Build from the raw scaled integer.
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

    /// The value equal to the integer `int`, or `None` if `int * 2^F` does
    /// not fit.
    pub const fn checked_from_int(int: i64) -> Option<Self> {
        let () = Self::SCALE_OK;
        // |int| <= 2^63 and F <= 62: within 2^125.
        match fit_i64((int as i128) << F) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// [`checked_from_int`](Self::checked_from_int), clamped to `MIN` or
    /// `MAX` when the integer does not fit.
    ///
    /// ```
    /// use safenum::Fx64;
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::Fx64;
    ///
    /// let xs = [Fx64::<8>::MAX, Fx64::<8>::ONE, Fx64::<8>::MIN];
    /// // MAX + 1 does not fit, the three together do.
    /// assert_eq!(Fx64::<8>::checked_sum(&xs), Some(Fx64::<8>::from_raw(Fx64::<8>::ONE.raw() - 1)));
    /// assert_eq!(Fx64::<8>::checked_sum(&[Fx64::<8>::MAX, Fx64::<8>::ONE]), None);
    /// assert_eq!(Fx64::<8>::checked_sum(&[]), Some(Fx64::<8>::ZERO));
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
    /// use safenum::Fx64;
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// // Three terms of 0.004 each: 0.012, where three rounded products give 0.
    /// let x = Fx64::<8>::from_raw(16);
    /// let y = Fx64::<8>::from_raw(6);
    /// let dot = Fx64::<8>::checked_dot(&[x, x, x], &[y, y, y], Rounding::Floor);
    /// assert_eq!(dot, Some(Fx64::<8>::from_raw(1)));
    /// assert_eq!(Fx64::<8>::checked_dot(&[x], &[y, y], Rounding::Floor), None);
    /// // Four products of 2^126: the total passes 128 bits and is refused.
    /// let m = Fx64::<8>::MIN;
    /// assert_eq!(Fx64::<8>::checked_dot(&[m; 4], &[m; 4], Rounding::Floor), None);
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
            Some(total) => shr_round_wide(total, F, mode),
            None => sum.bound(),
        })
    }

    /// [`checked_dot`](Self::checked_dot), clamped to `MIN` or `MAX` when
    /// the rounded total does not fit. `None` only if the lengths differ: a
    /// product of two slices of different lengths has no value to clamp.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::Fx64;
    /// let x = Fx64::<16>::from_raw(-250);
    /// assert_eq!(x.signum(), -1);
    /// assert_eq!(Fx64::<16>::ZERO.signum(), 0);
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
    /// use safenum::Fx64;
    /// let (a, b) = (Fx64::<16>::from_raw(-300), Fx64::<16>::from_raw(200));
    /// assert_eq!(a.checked_abs_diff(b), Some(Fx64::from_raw(500)));
    /// assert_eq!(b.checked_abs_diff(a), a.checked_abs_diff(b));
    /// assert_eq!(Fx64::<16>::MIN.checked_abs_diff(Fx64::MAX), None);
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
    /// use safenum::{Fx64, Rounding};
    /// let (a, b) = (Fx64::<16>::from_raw(10), Fx64::<16>::from_raw(13));
    /// assert_eq!(a.midpoint(b, Rounding::Floor).raw(), 11);
    /// assert_eq!(a.midpoint(b, Rounding::NearestTiesEven).raw(), 12);
    /// let (lo, hi) = (Fx64::<16>::MIN, Fx64::<16>::MAX);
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

    /// The exact product rounded to `F` fractional bits, before the range
    /// check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both factors are i64 values: |a * b| <= 2^126, exact in i128"
    )]
    const fn mul_wide(self, rhs: Self, mode: Rounding) -> i128 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^126: exact in i128.
        shr_round_wide((self.0 as i128) * (rhs.0 as i128), F, mode)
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
        reason = "|a * b| <= 2^126 and |c| * 2^F <= 2^125: the sum is within i128"
    )]
    const fn mul_add_wide(self, rhs: Self, addend: Self, mode: Rounding) -> i128 {
        let () = Self::SCALE_OK;
        // |a * b| <= 2^126 and |c| * 2^F <= 2^125: the sum is exact in
        // i128.
        let sum = (self.0 as i128) * (rhs.0 as i128) + (addend.0 as i128) * (Self::SCALE as i128);
        shr_round_wide(sum, F, mode)
    }

    /// `self * rhs + addend`, rounded once per `mode`: the product is formed
    /// exactly, the addend is added exactly, and only the sum is rounded.
    /// The mode applies to the sum, which matters for `Trunc` and for the
    /// ties of the nearest modes, and a product that is out of range alone
    /// is not refused when the sum fits. `None` if the rounded sum does not
    /// fit.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    ///
    /// let (a, b, c) = (Fx64::<8>::from_raw(321), Fx64::<8>::from_raw(897), Fx64::<8>::from_raw(3));
    /// assert_eq!(a.checked_mul_add(b, c, Rounding::Floor), Some(Fx64::<8>::from_raw(1127)));
    /// // The product alone is out of range, the sum is not.
    /// let max = Fx64::<8>::MAX;
    /// let two = Fx64::<8>::from_raw(2 * Fx64::<8>::ONE.raw());
    /// assert_eq!(max.checked_mul(two, Rounding::Floor), None);
    /// assert_eq!(max.checked_mul_add(two, Fx64::<8>::MIN, Rounding::Floor), Some(Fx64::<8>::from_raw(max.raw() - 1)));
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
        reason = "|num| <= 2^63 * 2^62 = 2^125: its opposite fits"
    )]
    const fn div_wide(self, rhs: Self, mode: Rounding) -> Option<i128> {
        let () = Self::SCALE_OK;
        if rhs.0 == 0 {
            return None;
        }
        // |a * 2^F| <= 2^125. A negative divisor negates both terms: the
        // same rational, over a positive integer.
        let num = (self.0 as i128) << F;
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

    /// The product `self * rhs` with `OUT` fractional bits, rounded per
    /// `mode`, before the range check. A result outside the `i64` range has
    /// the right sign but not necessarily the right magnitude.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "both factors are i64 values: |a * b| <= 2^126, exact in i128; F and G are at most 62; each difference is taken in the branch where it is not negative"
    )]
    const fn mul_to_wide<const G: u32, const OUT: u32>(self, rhs: Fx64<G>, mode: Rounding) -> i128 {
        let () = Self::SCALE_OK;
        let () = Fx64::<G>::SCALE_OK;
        let () = Fx64::<OUT>::SCALE_OK;
        // |a * b| <= 2^126, with F + G <= 124 fractional bits.
        let prod = (self.0 as i128) * (rhs.0 as i128);
        let bits = F + G;
        if OUT <= bits {
            shr_round_wide(prod, bits - OUT, mode)
        } else if fit_i64(prod).is_some() {
            // |prod| <= 2^63 and the shift is at most 62: within 2^125.
            prod << (OUT - bits)
        } else {
            // Shifting left by at least one bit only moves further out.
            prod
        }
    }

    /// Product of two formats into a third: `Fx64<F> * Fx64<G> -> Fx64<OUT>`,
    /// or `None` if the rounded product does not fit.
    ///
    /// The exact product is rounded once per `mode` to `OUT` fractional
    /// bits. When `OUT` has at least `F + G` bits the product is exact and
    /// `mode` is unused.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let distance = Fx64::<40>::from_raw(3 << 39); // 1.5
    /// let factor = Fx64::<20>::from_raw(5 << 18); // 1.25
    /// let scaled: Option<Fx64<32>> = distance.checked_mul_to(factor, Rounding::Floor);
    /// assert_eq!(scaled, Some(Fx64::from_raw(15 << 29))); // 1.875
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 63 is out of range.
    /// use safenum::{Fx64, Rounding};
    /// let a = Fx64::<16>::ONE;
    /// let _: Option<Fx64<63>> = a.checked_mul_to(Fx64::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_mul_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx64<G>,
        mode: Rounding,
    ) -> Option<Fx64<OUT>> {
        match fit_i64(self.mul_to_wide::<G, OUT>(rhs, mode)) {
            Some(raw) => Some(Fx64(raw)),
            None => None,
        }
    }

    /// Product of two formats into a third, rounded once per `mode` and
    /// clamped to the range of the result. See [`Self::checked_mul_to`].
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let big = Fx64::<8>::MAX;
    /// let p: Fx64<8> = big.saturating_mul_to(Fx64::<60>::from_raw(-(3 << 60)), Rounding::Floor);
    /// assert_eq!(p, Fx64::MIN);
    /// ```
    pub const fn saturating_mul_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx64<G>,
        mode: Rounding,
    ) -> Fx64<OUT> {
        Fx64(sat_i64(self.mul_to_wide::<G, OUT>(rhs, mode)))
    }

    /// The quotient `Fx64<F> / Fx64<G>` rounded per `mode` to `OUT`
    /// fractional bits, before the range check. `None` on a zero divisor
    /// only. A quotient too large for the 128-bit working is returned as
    /// `i128::MAX` or `i128::MIN`, by its sign: it is far outside `i64`
    /// either way. Such a value is a marker to range-check or clamp, not a
    /// number to compute with.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "OUT, G and F are at most 62 and each difference is taken in the branch where it is not negative, so e <= 124 and 1 <= k <= 62; the numerator is below 2^127 after the test on `room`, so it has an opposite; q * d <= a; low < 2^k <= 2^62, d <= 2^63 and r < d: low * d + r < 2^125, and d * 2^k <= 2^125"
    )]
    const fn div_to_wide<const G: u32, const OUT: u32>(
        self,
        rhs: Fx64<G>,
        mode: Rounding,
    ) -> Option<i128> {
        let () = Self::SCALE_OK;
        let () = Fx64::<G>::SCALE_OK;
        let () = Fx64::<OUT>::SCALE_OK;
        if rhs.0 == 0 {
            return None;
        }
        // The magnitudes, and the sign of the quotient.
        let (a, d) = (self.0.unsigned_abs(), rhs.0.unsigned_abs());
        let negative = self.0.is_negative() != rhs.0.is_negative();
        // raw_out = a * 2^(OUT + G - F) / b, with the exponent in -62..=124.
        let up = OUT + G;
        if up >= F {
            let e = up - F;
            // a * 2^e stays below 2^127 when a has no bit at or above
            // `room`. Otherwise the quotient by d <= 2^63 is at least 2^64:
            // out of range whatever the rounding.
            let room = 127 - e;
            if room < 64 && a >> room != 0 {
                return Some(if negative { i128::MIN } else { i128::MAX });
            }
            let num = ((a as u128) << e).cast_signed();
            let num = if negative { -num } else { num };
            Some(div_round_wide_run(num, d, mode))
        } else {
            // The divisor d * 2^k exceeds 64 bits: divide by d, then by
            // 2^k, and round on the joined remainder (W6).
            let k = F - up;
            let q = div_nz(a, d);
            let r = a - q * d;
            let low = q & ((1u64 << k) - 1);
            Some(round_magnitude_wide(
                (q >> k) as u128,
                (low as u128) * (d as u128) + r as u128,
                (d as u128) << k,
                negative,
                mode,
            ))
        }
    }

    /// Quotient of two formats into a third: `Fx64<F> / Fx64<G> -> Fx64<OUT>`,
    /// rounded per `mode`. `None` on a zero divisor or when the rounded
    /// quotient does not fit.
    ///
    /// The exact quotient is rounded once; there is no intermediate
    /// rounding whatever the three formats are.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let distance = Fx64::<20>::from_raw(300 << 20); // 300
    /// let time = Fx64::<40>::from_raw(8 << 40); // 8
    /// let speed: Option<Fx64<32>> = distance.checked_div_to(time, Rounding::Floor);
    /// assert_eq!(speed, Some(Fx64::from_raw(75 << 31))); // 37.5
    /// ```
    ///
    /// ```compile_fail
    /// // The result format is checked too: OUT = 63 is out of range.
    /// use safenum::{Fx64, Rounding};
    /// let a = Fx64::<16>::ONE;
    /// let _: Option<Fx64<63>> = a.checked_div_to(Fx64::<16>::ONE, Rounding::Floor);
    /// ```
    pub const fn checked_div_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx64<G>,
        mode: Rounding,
    ) -> Option<Fx64<OUT>> {
        match self.div_to_wide::<G, OUT>(rhs, mode) {
            Some(q) => match fit_i64(q) {
                Some(raw) => Some(Fx64(raw)),
                None => None,
            },
            None => None,
        }
    }

    /// Quotient of two formats into a third, rounded once per `mode` and
    /// clamped to the range of the result. `None` on a zero divisor only: a
    /// quotient by zero has no value to clamp to.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let x = Fx64::<20>::from_raw(300 << 20); // 300
    /// let tiny = Fx64::<40>::from_raw(1); // 2^-40
    /// let q: Option<Fx64<32>> = x.saturating_div_to(tiny, Rounding::Floor);
    /// assert_eq!(q, Some(Fx64::MAX)); // 300 * 2^40 does not fit
    /// let q: Option<Fx64<32>> = x.saturating_div_to(Fx64::<40>::ZERO, Rounding::Floor);
    /// assert_eq!(q, None);
    /// ```
    pub const fn saturating_div_to<const G: u32, const OUT: u32>(
        self,
        rhs: Fx64<G>,
        mode: Rounding,
    ) -> Option<Fx64<OUT>> {
        match self.div_to_wide::<G, OUT>(rhs, mode) {
            Some(q) => Some(Fx64(sat_i64(q))),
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
    /// use safenum::{Fx64, Rounding};
    /// let two = Fx64::<32>::checked_from_int(2).unwrap();
    /// // sqrt(2) = 1.41421356237... = 6074000999.95 / 2^32
    /// assert_eq!(two.checked_sqrt(Rounding::Floor).unwrap().raw(), 6_074_000_999);
    /// assert_eq!(two.checked_sqrt(Rounding::NearestTiesEven).unwrap().raw(), 6_074_001_000);
    /// assert_eq!(Fx64::<32>::from_raw(-1).checked_sqrt(Rounding::Floor), None);
    /// ```
    pub const fn checked_sqrt(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 < 0 {
            return None;
        }
        // raw < 2^63 and F <= 62: the radicand is below 2^125, its root below
        // 2^63 even when rounded up, so the result always fits.
        let radicand = (self.0.unsigned_abs() as u128) << F;
        match fit_i64(sqrt_round_wide(radicand, mode).cast_signed()) {
            Some(raw) => Some(Self(raw)),
            None => None,
        }
    }

    /// The reciprocal `1 / self`, correctly rounded per `mode`. `None` for
    /// zero, or when the rounded result does not fit.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let four = Fx64::<32>::checked_from_int(4).unwrap();
    /// assert_eq!(four.checked_recip(Rounding::Floor).unwrap().raw(), 1 << 30); // 0.25
    /// let three = Fx64::<32>::checked_from_int(3).unwrap();
    /// // 1/3 = 1431655765.33 / 2^32
    /// assert_eq!(three.checked_recip(Rounding::Ceil).unwrap().raw(), 1_431_655_766);
    /// assert_eq!(Fx64::<32>::ZERO.checked_recip(Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "F <= 62: 2 * F <= 124 and 2^(2F) has an opposite"
    )]
    pub const fn checked_recip(self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        if self.0 == 0 {
            return None;
        }
        // The raw result is 2^(2F) / raw, and 2^(2F) <= 2^124. A negative
        // divisor negates both terms: the same rational, over a positive
        // integer.
        let num = 1i128 << (2 * F);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<40>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// assert_eq!(q(3).checked_hypot(q(-4), Rounding::Floor), Some(q(5)));
    /// // sqrt(2) = 6074000999.95 / 2^32
    /// assert_eq!(q(1).checked_hypot(q(1), Rounding::Floor).unwrap().raw(), 6_074_000_999);
    /// assert_eq!(Fx64::<32>::MAX.checked_hypot(Fx64::MAX, Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::Fx64;
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::Fx64;
    ///
    /// let (a, b) = (Fx64::<8>::from_raw(-700), Fx64::<8>::from_raw(300));
    /// // -7 = -3 * 3 + 2: the remainder is never negative.
    /// assert_eq!(a.checked_div_euclid(b), Some(-3));
    /// assert_eq!(a.checked_rem_euclid(b), Some(Fx64::<8>::from_raw(200)));
    /// assert_eq!(a.checked_div_euclid(Fx64::<8>::ZERO), None);
    /// // The one quotient that does not fit.
    /// assert_eq!(Fx64::<8>::MIN.checked_div_euclid(Fx64::<8>::from_raw(-1)), None);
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
    /// use safenum::Fx64;
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::Fx64;
    ///
    /// let turn = Fx64::<8>::from_raw(360_00);
    /// assert_eq!(Fx64::<8>::from_raw(-90_00).checked_rem_euclid(turn), Some(Fx64::<8>::from_raw(270_00)));
    /// assert_eq!(Fx64::<8>::from_raw(450_00).checked_rem_euclid(turn), Some(Fx64::<8>::from_raw(90_00)));
    /// assert_eq!(Fx64::<8>::MIN.checked_rem_euclid(Fx64::<8>::from_raw(-1)), Some(Fx64::<8>::ZERO));
    /// // By zero there is no remainder.
    /// assert_eq!(turn.checked_rem_euclid(Fx64::<8>::ZERO), None);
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
        let () = Self::SCALE_OK;
        shr_round(self.0, F, mode)
    }

    /// The fractional part, exact: what is left of the value once its
    /// integer part, rounded towards zero, is taken away. It has the sign of
    /// the value (or is zero), its magnitude is below 1, and
    /// `round_to_int(Trunc) + fract()` is the value. This is the convention
    /// of `f64::fract`.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    ///
    /// let x = Fx64::<8>::from_raw(0x0c80);
    /// assert_eq!(x.fract(), Fx64::<8>::from_raw(0x80));
    /// assert_eq!(Fx64::<8>::ONE.fract(), Fx64::<8>::ZERO);
    /// // A negative value has a negative fractional part.
    /// let y = Fx64::<8>::from_raw(-0x0c80);
    /// assert_eq!(y.round_to_int(Rounding::Trunc), -12);
    /// assert_eq!(y.fract(), Fx64::<8>::from_raw(-0x80));
    /// ```
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the divisor is ONE = 2^F >= 1: never zero, never -1"
    )]
    pub const fn fract(self) -> Self {
        Self(self.0 % Self::ONE.0)
    }

    /// The same value with `F2` fractional bits: exact towards more bits,
    /// rounded per `mode` towards fewer. `None` if it does not fit.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "each difference is taken in the branch where it is not negative"
    )]
    pub const fn checked_rescale<const F2: u32>(self, mode: Rounding) -> Option<Fx64<F2>> {
        let () = Self::SCALE_OK;
        let () = Fx64::<F2>::SCALE_OK;
        let wide = if F2 >= F {
            // |raw| <= 2^63 and the shift is at most 62: within 2^125.
            (self.0 as i128) << (F2 - F)
        } else {
            shr_round_wide(self.0 as i128, F - F2, mode)
        };
        match fit_i64(wide) {
            Some(raw) => Some(Fx64(raw)),
            None => None,
        }
    }

    /// [`checked_rescale`](Self::checked_rescale), clamped to the `MIN` or
    /// `MAX` of the new format when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    ///
    /// let m = Rounding::Floor;
    /// assert_eq!(Fx64::<16>::ONE.saturating_rescale::<24>(m), Fx64::<24>::ONE);
    /// assert_eq!(Fx64::<16>::MAX.saturating_rescale::<24>(m), Fx64::<24>::MAX);
    /// assert_eq!(Fx64::<16>::MIN.saturating_rescale::<24>(m), Fx64::<24>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_rescale<const F2: u32>(self, mode: Rounding) -> Fx64<F2> {
        match self.checked_rescale::<F2>(mode) {
            Some(v) => v,
            None if self.0.is_negative() => Fx64::<F2>::MIN,
            None => Fx64::<F2>::MAX,
        }
    }

    /// The same value as an [`Fx32`] with the same number of bits, or
    /// `None` if it does not fit 32 bits. Exact: to change the number of
    /// bits as well, rescale first. A build error for `F > 30`, which
    /// `Fx32` does not have.
    ///
    /// ```compile_fail
    /// let _ = safenum::Fx64::<40>::ZERO.checked_to_fx32();
    /// ```
    #[inline]
    pub const fn checked_to_fx32(self) -> Option<Fx32<F>> {
        Fx32::from_wide(self.0)
    }

    /// [`checked_to_fx32`](Self::checked_to_fx32), clamped to the `MIN` or `MAX`
    /// of the 32-bit type when the value does not fit it.
    ///
    /// ```
    /// use safenum::{Fx32, Fx64};
    ///
    /// assert_eq!(Fx64::<16>::ONE.saturating_to_fx32(), Fx32::<16>::ONE);
    /// assert_eq!(Fx64::<16>::MAX.saturating_to_fx32(), Fx32::<16>::MAX);
    /// assert_eq!(Fx64::<16>::MIN.saturating_to_fx32(), Fx32::<16>::MIN);
    /// ```
    #[inline]
    pub const fn saturating_to_fx32(self) -> Fx32<F> {
        match self.checked_to_fx32() {
            Some(v) => v,
            None if self.0.is_negative() => Fx32::<F>::MIN,
            None => Fx32::<F>::MAX,
        }
    }

    /// The exact numerator of the decimal conversion, rounded per `mode`,
    /// before the range check.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|raw| <= 2^63 and the scale 10^D is at most 10^18: the product is below 2^123"
    )]
    const fn to_dec_wide<const D: u32>(self, mode: Rounding) -> i128 {
        let () = Self::SCALE_OK;
        // |raw| * 10^D <= 2^63 * 10^18 < 2^123.
        shr_round_wide((self.0 as i128) * (Dec64::<D>::SCALE as i128), F, mode)
    }

    /// The nearest decimal per `mode`: `round(raw * 10^D / 2^F)`, or `None`
    /// if it does not fit.
    pub const fn checked_to_dec<const D: u32>(self, mode: Rounding) -> Option<Dec64<D>> {
        match fit_i64(self.to_dec_wide::<D>(mode)) {
            Some(raw) => Some(Dec64(raw)),
            None => None,
        }
    }

    /// The nearest decimal per `mode`, clamped to the range of `Dec64<D>`.
    pub const fn saturating_to_dec<const D: u32>(self, mode: Rounding) -> Dec64<D> {
        Dec64(sat_i64(self.to_dec_wide::<D>(mode)))
    }

    /// The value rounded per `mode` to `DIGITS` decimal digits, ready to
    /// print: the result implements [`core::fmt::Display`]. The 64-bit form
    /// of [`Fx32::display`], with the same text for a value that fits 32
    /// bits.
    ///
    /// A binary value has no `Display` of its own, because printing it in
    /// decimal is a rounding, and a rounding takes a mode. `DIGITS` must be
    /// at most 18 (compile-time check). The text is exact when
    /// `DIGITS >= F`, since `2^-F` has `F` decimal digits. Unlike
    /// [`Self::checked_to_dec`], this cannot fail: the rounded value is
    /// held on 128 bits.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// // 2 / 3 in Q32.32: 0.66666666651144623756...
    /// let x = Fx64::<32>::from_raw(2_863_311_530);
    /// assert_eq!(x.display::<12>(Rounding::NearestTiesEven).to_string(), "0.666666666511");
    /// assert_eq!(x.display::<12>(Rounding::Ceil).to_string(), "0.666666666512");
    /// let eighth = Fx64::<3>::from_raw(-5); // -0.625, exact with three digits
    /// assert_eq!(eighth.display::<3>(Rounding::Floor).to_string(), "-0.625");
    /// assert_eq!(eighth.display::<0>(Rounding::Floor).to_string(), "-1");
    /// // Beyond what an `Fx32` holds.
    /// let big = Fx64::<8>::from_raw(256_000_000_000_064);
    /// assert_eq!(big.display::<2>(Rounding::Floor).to_string(), "1000000000000.25");
    /// ```
    ///
    /// ```compile_fail
    /// // DIGITS = 19 is out of range.
    /// use safenum::{Fx64, Rounding};
    /// let _ = Fx64::<16>::ONE.display::<19>(Rounding::Floor);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|raw| <= 2^63 and the scale 10^DIGITS is at most 10^18: the product is below 2^123"
    )]
    pub const fn display<const DIGITS: u32>(self, mode: Rounding) -> FxDisplay64<DIGITS> {
        let () = Self::SCALE_OK;
        FxDisplay64(shr_round_wide(
            (self.0 as i128) * (FxDisplay64::<DIGITS>::SCALE as i128),
            F,
            mode,
        ))
    }
}

/// A 64-bit binary value rounded to `DIGITS` decimal digits, made by
/// [`Fx64::display`]. Its `Display` writes the sign, the integer part and
/// exactly `DIGITS` fractional digits (`-12.34`, `0.05`, `7` for
/// `DIGITS = 0`); a value that rounds to zero is written without a sign.
/// Every formatter flag is ignored: width, fill, precision and `+`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FxDisplay64<const DIGITS: u32>(i128);

impl<const DIGITS: u32> FxDisplay64<DIGITS> {
    const SCALE: u64 = {
        assert!(
            DIGITS <= 18,
            "FxDisplay64<DIGITS>: DIGITS must be at most 18"
        );
        10u64.pow(DIGITS)
    };

    /// The division by the scale, prepared when the program is compiled.
    const BY: Reciprocal = Reciprocal::exact(Self::SCALE);

    /// The rounded value in units of `10^-DIGITS`: at most
    /// `2^63 * 10^DIGITS` in magnitude.
    pub const fn scaled(self) -> i128 {
        self.0
    }
}

impl<const DIGITS: u32> core::fmt::Display for FxDisplay64<DIGITS> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The integer part is at most 2^63, the magnitude of the lowest raw
        // value: it is written from the low half of the quotient.
        let (int, frac) = Self::BY.div_rem_wide(self.0.unsigned_abs());
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the quotient is at most 2^63: |scaled| <= 2^63 * 10^DIGITS"
        )]
        let int = int as u64;
        let sign = if self.0 < 0 { "-" } else { "" };
        if DIGITS == 0 {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{frac:0width$}", width = DIGITS as usize)
        }
    }
}

/// Trigonometry.
impl<const F: u32> Fx64<F> {
    /// The sine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-45)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-44)` of a step. `sin(0)` is
    /// zero, and the magnitude never exceeds one nor that of `self`.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let x = Fx64::<32>::checked_from_int(1).unwrap();
    /// // sin(1) = 0.84147098..., that is 3614090360.28 steps.
    /// assert_eq!(x.sin(Rounding::Floor).raw(), 3_614_090_360);
    /// assert_eq!(x.sin(Rounding::Ceil).raw(), 3_614_090_361);
    /// assert_eq!(Fx64::<32>::ZERO.sin(Rounding::Floor), Fx64::ZERO);
    /// ```
    pub const fn sin(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(fx_sin_cos(self.0, F, false, mode))
    }

    /// The cosine of `self`, an angle in radians. Never `None`: the result
    /// is within one in magnitude.
    ///
    /// The result is faithful, with the bound of [`sin`](Self::sin).
    /// `cos(0)` is one, and the magnitude never exceeds one.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let x = Fx64::<32>::checked_from_int(1).unwrap();
    /// // cos(1) = 0.54030230..., that is 2320580733.66 steps.
    /// assert_eq!(x.cos(Rounding::Floor).raw(), 2_320_580_733);
    /// assert_eq!(x.cos(Rounding::Ceil).raw(), 2_320_580_734);
    /// assert_eq!(Fx64::<32>::ZERO.cos(Rounding::Floor), Fx64::ONE);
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
    /// use safenum::{Fx64, Rounding};
    /// let x = Fx64::<32>::ONE;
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
    /// use safenum::{Fx64, Rounding};
    /// let one = Fx64::<32>::ONE;
    /// // An eighth of a turn: sin(pi / 4) = 0.70710678..., that is 3037000499.9 steps.
    /// let eighth = Fx64::<32>::from_raw(one.raw() / 8);
    /// assert_eq!(eighth.sin_turns(Rounding::Floor).raw(), 3_037_000_499);
    /// assert_eq!(eighth.sin_turns(Rounding::Ceil).raw(), 3_037_000_500);
    /// // The quarter turns are exact, in every mode.
    /// let quarter = Fx64::<32>::from_raw(one.raw() / 4);
    /// assert_eq!(quarter.sin_turns(Rounding::Floor), one);
    /// assert_eq!(one.sin_turns(Rounding::Ceil), Fx64::ZERO);
    /// // A whole turn changes nothing.
    /// let further = Fx64::<32>::from_raw(5 * one.raw() + one.raw() / 8);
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
    /// use safenum::{Fx64, Rounding};
    /// let one = Fx64::<32>::ONE;
    /// let eighth = Fx64::<32>::from_raw(one.raw() / 8);
    /// assert_eq!(eighth.cos_turns(Rounding::Floor).raw(), 3_037_000_499);
    /// // The quarter turns are exact, in every mode.
    /// let quarter = Fx64::<32>::from_raw(one.raw() / 4);
    /// assert_eq!(Fx64::<32>::ZERO.cos_turns(Rounding::Floor), one);
    /// assert_eq!(quarter.cos_turns(Rounding::Ceil), Fx64::ZERO);
    /// assert_eq!(Fx64::<32>::from_raw(one.raw() / 2).cos_turns(Rounding::Floor).raw(), -one.raw());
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
    /// use safenum::{Fx64, Rounding};
    /// let eighth = Fx64::<32>::from_raw(Fx64::<32>::ONE.raw() / 8);
    /// let (sin, cos) = eighth.sin_cos_turns(Rounding::Ceil);
    /// assert_eq!((sin, cos), (eighth.sin_turns(Rounding::Ceil), eighth.cos_turns(Rounding::Ceil)));
    /// assert_eq!(sin.raw(), 3_037_000_500);
    /// ```
    pub const fn sin_cos_turns(self, mode: Rounding) -> (Self, Self) {
        let () = Self::SCALE_OK;
        let (sin, cos) = fx_sin_cos_turns_pair(self.0, F, mode);
        (Self(sin), Self(cos))
    }

    /// The angle of the point `(x, self)`, in radians: `atan2(self, x)`, in
    /// `(-pi, pi]`, with `self` the ordinate. `None` when both are zero,
    /// and when the angle does not fit (only in
    /// `Fx64<62>`, beyond 2 radians).
    ///
    /// The result is faithful: a nearest mode is within `(1/2 + 2^-59)` of
    /// a step of the true value; `Floor` never returns a value above it and
    /// `Ceil` never one below, within `(1 + 2^-58)` of a step. The angle of
    /// a point of the positive `x` axis is zero, exactly.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let q = |n| Fx64::<32>::checked_from_int(n).unwrap();
    /// // pi / 4 = 0.78539816..., that is 3373259426.15 steps.
    /// assert_eq!(q(1).checked_atan2(q(1), Rounding::Floor).unwrap().raw(), 3_373_259_426);
    /// assert_eq!(q(1).checked_atan2(q(1), Rounding::Ceil).unwrap().raw(), 3_373_259_427);
    /// // -pi / 2 = -1.57079632..., that is -6746518852.26 steps.
    /// assert_eq!(q(-3).checked_atan2(q(0), Rounding::Floor).unwrap().raw(), -6_746_518_853);
    /// assert_eq!(q(0).checked_atan2(q(5), Rounding::Ceil), Some(q(0)));
    /// assert_eq!(q(0).checked_atan2(q(0), Rounding::Floor), None);
    /// // pi is not a value of Fx64<62>.
    /// let one = Fx64::<62>::ONE;
    /// assert_eq!(Fx64::<62>::ZERO.checked_atan2(one.checked_neg().unwrap(), Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<62>;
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
    /// use safenum::{Fx64, Rounding};
    /// let one = Fx64::<32>::ONE;
    /// // atan(1) = pi / 4, that is 3373259426.15 steps.
    /// assert_eq!(one.atan(Rounding::Floor).raw(), 3_373_259_426);
    /// assert_eq!(one.checked_neg().unwrap().atan(Rounding::Floor).raw(), -3_373_259_427);
    /// assert_eq!(Fx64::<32>::ZERO.atan(Rounding::Ceil), Fx64::ZERO);
    /// ```
    pub const fn atan(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match fx_atan2(self.0, Self::SCALE, F, mode) {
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |n: i64| Fx64::<32>::checked_from_int(n).unwrap();
    /// let one = Fx64::<32>::ONE.raw();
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |n: i64| Fx64::<32>::checked_from_int(n).unwrap();
    /// assert_eq!(q(1).atan_turns(Rounding::Floor).raw(), Fx64::<32>::ONE.raw() / 8);
    /// // atan(2) is 0.17620819... turn, that is 756808418.38 steps.
    /// assert_eq!(q(2).atan_turns(Rounding::Floor).raw(), 756_808_418);
    /// assert_eq!(q(-2).atan_turns(Rounding::Floor).raw(), -756_808_419);
    /// assert_eq!(Fx64::<32>::ZERO.atan_turns(Rounding::Ceil), Fx64::ZERO);
    /// ```
    pub const fn atan_turns(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        match fx_atan2_turns(self.0, Self::SCALE, F, mode) {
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
    /// use safenum::{Fx64, Rounding};
    /// let one = Fx64::<16>::ONE;
    /// // 180 / pi, that is 3754936.21 steps.
    /// assert_eq!(one.checked_to_degrees(Rounding::Floor).unwrap().raw(), 3_754_936);
    /// assert_eq!(one.checked_to_degrees(Rounding::Ceil).unwrap().raw(), 3_754_937);
    /// assert_eq!(one.checked_neg().unwrap().checked_to_degrees(Rounding::Floor).unwrap().raw(), -3_754_937);
    /// assert_eq!(Fx64::<16>::MAX.checked_to_degrees(Rounding::Floor), None);
    /// assert_eq!(Fx64::<16>::MAX.saturating_to_degrees(Rounding::Floor), Fx64::MAX);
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
    /// use safenum::{Fx64, Rounding};
    /// let half_turn = Fx64::<16>::checked_from_int(180).unwrap();
    /// // pi, that is 205887.42 steps.
    /// assert_eq!(half_turn.to_radians(Rounding::Floor).raw(), 205_887);
    /// assert_eq!(half_turn.to_radians(Rounding::Ceil).raw(), 205_888);
    /// assert_eq!(half_turn.checked_neg().unwrap().to_radians(Rounding::Trunc).raw(), -205_887);
    /// assert_eq!(Fx64::<16>::ZERO.to_radians(Rounding::Ceil), Fx64::ZERO);
    /// ```
    #[inline]
    pub const fn to_radians(self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        Self(radians_wide(self.0, mode))
    }
}

/// Interpolation.
impl<const F: u32> Fx64<F> {
    /// Linear interpolation from `self` (at `t = 0`) to `to` (at `t = 1`):
    /// `self + (to - self) * t`, rounded once per `mode`. `None` if `t` is
    /// outside `[0, 1]`.
    ///
    /// The result is the exact interpolated value rounded once. It lies
    /// between the two ends, so it always fits, and it does not decrease
    /// when `t` moves towards the larger end. The weight has its own format.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let a = Fx64::<32>::checked_from_int(10).unwrap();
    /// let b = Fx64::<32>::checked_from_int(20).unwrap();
    /// let quarter = Fx64::<40>::from_raw(1 << 38); // 0.25
    /// let x = a.checked_lerp(b, quarter, Rounding::NearestTiesEven).unwrap();
    /// assert_eq!(x.raw(), 12 << 32 | 1 << 31); // 12.5
    /// let two = Fx64::<40>::checked_from_int(2).unwrap();
    /// assert_eq!(a.checked_lerp(b, two, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the product is masked to its T low bits, and T <= 62"
    )]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "T <= 62: 2^T - 1 does not underflow"
    )]
    pub const fn checked_lerp<const T: u32>(
        self,
        to: Self,
        t: Fx64<T>,
        mode: Rounding,
    ) -> Option<Self> {
        let () = Self::SCALE_OK;
        let () = Fx64::<T>::SCALE_OK;
        if t.0 < 0 || t.0 > Fx64::<T>::SCALE {
            return None;
        }
        // 0 <= t <= 1: both are their own magnitude. The division by 2^T is
        // a shift, and its remainder the bits shifted out.
        let den = Fx64::<T>::SCALE.unsigned_abs();
        let m = interp_product(self.0, to.0, t.0.unsigned_abs());
        let (q, r) = (m >> T, (m & (den as u128 - 1)) as u64);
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
    /// use safenum::{Fx64, Rounding};
    /// type X = Fx64<8>;
    /// type Y = Fx64<40>;
    /// let xs = [X::from_raw(0), X::from_raw(256), X::from_raw(1024)]; // 0, 1, 4
    /// let ys = [Y::from_raw(0), Y::from_raw(1 << 40), Y::from_raw(2 << 40)]; // 0, 1, 2
    /// let y = X::from_raw(640).checked_interp(&xs, &ys, Rounding::Floor).unwrap(); // x = 2.5
    /// assert_eq!(y.raw(), 3 << 39); // 1.5
    /// assert_eq!(X::from_raw(1025).checked_interp(&xs, &ys, Rounding::Floor), None);
    /// ```
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n >= 1 after the test above; lo + bit < 2^(k + 1) with 2^k <= n, a slice length, below half the range of usize; lo is an index below n"
    )]
    pub const fn checked_interp<const G: u32>(
        self,
        xs: &[Self],
        ys: &[Fx64<G>],
        mode: Rounding,
    ) -> Option<Fx64<G>> {
        let () = Self::SCALE_OK;
        let () = Fx64::<G>::SCALE_OK;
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
        Some(Fx64(interp_round_run(y0.0, y1.0, num, den, mode)))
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
    /// use safenum::{Fx64, Rounding};
    /// type X = Fx64<8>;
    /// type Y = Fx64<16>;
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
        ys: &[Fx64<G>],
        mode: Rounding,
    ) -> Option<Fx64<G>> {
        let held = match (xs.first(), xs.last()) {
            (Some(first), Some(last)) => Self(clamp_i64(self.0, first.0, last.0)),
            _ => self,
        };
        held.checked_interp(xs, ys, mode)
    }
}

/// The faithful functions.
impl<const F: u32> Fx64<F> {
    /// The exponential `e^self`, faithfully rounded per `mode`. `None` when
    /// the result does not fit.
    ///
    /// Faithful means: a nearest mode returns one of the two values around
    /// the true result, within `(1/2 + 2^-34)` of a step; `Floor` and
    /// `Trunc` never return a value above the true result, `Ceil` never one
    /// below, within `(1 + 2^-33)` of a step. `e^0` is exactly one.
    ///
    /// ```
    /// use safenum::{Fx64, Rounding};
    /// let one = Fx64::<48>::ONE;
    /// // e = 2.718281828459045... = 765128314358509.14 / 2^48
    /// assert_eq!(one.checked_exp(Rounding::Floor).unwrap().raw(), 765_128_314_358_509);
    /// assert_eq!(one.checked_exp(Rounding::Ceil).unwrap().raw(), 765_128_314_358_510);
    /// assert_eq!(Fx64::<48>::ZERO.checked_exp(Rounding::Ceil), Some(one));
    /// assert_eq!(Fx64::<48>::MAX.checked_exp(Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// assert_eq!(q(3).checked_exp2(Rounding::Floor), Some(q(8)));
    /// assert_eq!(q(-2).checked_exp2(Rounding::Ceil).unwrap().raw(), 1 << 30); // 0.25
    /// // 2^0.5 = 1.41421356... = 6074000999.95 / 2^32
    /// let half = Fx64::<32>::from_raw(1 << 31);
    /// assert_eq!(half.checked_exp2(Rounding::NearestTiesEven).unwrap().raw(), 6_074_001_000);
    /// assert_eq!(q(31).checked_exp2(Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// assert_eq!(q(9).checked_exp10(Rounding::Floor), Some(q(1_000_000_000)));
    /// assert_eq!(q(10).checked_exp10(Rounding::Floor), None);
    /// // 10^-1 is not a binary value: it is rounded.
    /// let tenth = q(-1).checked_exp10(Rounding::Floor).unwrap();
    /// assert_eq!(tenth.raw(), 429_496_729); // 0.1 * 2^32 = 429496729.6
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    /// let two = Fx64::<48>::checked_from_int(2).unwrap();
    /// // ln 2 = 0.693147... = 195103586505167.47 / 2^48
    /// assert_eq!(two.checked_ln(Rounding::Floor).unwrap().raw(), 195_103_586_505_167);
    /// assert_eq!(two.checked_ln(Rounding::Ceil).unwrap().raw(), 195_103_586_505_168);
    /// let half = Fx64::<48>::from_raw(1 << 47);
    /// assert_eq!(half.checked_ln(Rounding::Trunc).unwrap().raw(), -195_103_586_505_167);
    /// assert_eq!(Fx64::<48>::ONE.checked_ln(Rounding::Ceil), Some(Fx64::ZERO));
    /// assert_eq!(Fx64::<48>::ZERO.checked_ln(Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<62>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// assert_eq!(q(8).checked_log2(Rounding::Floor), Some(q(3)));
    /// assert_eq!(Fx64::<32>::from_raw(1 << 30).checked_log2(Rounding::Ceil), Some(q(-2)));
    /// // log2 3 = 1.58496250... = 6807362105.98 / 2^32
    /// assert_eq!(q(3).checked_log2(Rounding::NearestTiesEven).unwrap().raw(), 6_807_362_106);
    /// assert_eq!(q(-8).checked_log2(Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<62>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<40>::checked_from_int(i).unwrap();
    /// assert_eq!(q(1000).checked_log10(Rounding::Floor), Some(q(3)));
    /// // log10 2 = 0.30102999... = 330985980541.9 / 2^40
    /// assert_eq!(q(2).checked_log10(Rounding::Floor).unwrap().raw(), 330_985_980_541);
    /// assert_eq!(q(0).checked_log10(Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<62>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// assert_eq!(q(-3).checked_powi(3, Rounding::Floor), Some(q(-27)));
    /// // 2^-2 = 0.25
    /// assert_eq!(q(2).checked_powi(-2, Rounding::Floor).unwrap().raw(), 1 << 30);
    /// // 1.5^41 = 16585998.48... = 71236321049161692.19 / 2^32
    /// let x = Fx64::<32>::from_raw(3 << 31);
    /// assert_eq!(x.checked_powi(41, Rounding::Floor).unwrap().raw(), 71_236_321_049_161_692);
    /// assert_eq!(x.checked_powi(41, Rounding::Ceil).unwrap().raw(), 71_236_321_049_161_693);
    /// assert_eq!(q(2000).checked_powi(3, Rounding::Floor), None);
    /// assert_eq!(Fx64::<32>::ZERO.checked_powi(-1, Rounding::Floor), None);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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
    /// use safenum::{Fx64, Rounding};
    /// let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
    /// let half = Fx64::<32>::from_raw(1 << 31);
    /// // 4^0.5 = 2 and 4^-0.5 = 0.5, exactly.
    /// assert_eq!(q(4).checked_pow(half, Rounding::Floor), Some(q(2)));
    /// assert_eq!(q(4).checked_pow(half.checked_neg().unwrap(), Rounding::Ceil), Some(half));
    /// // 2^0.5 = 1.41421356..., that is 6074000999.95 steps.
    /// assert_eq!(q(2).checked_pow(half, Rounding::Floor).unwrap().raw(), 6_074_000_999);
    /// assert_eq!(q(2).checked_pow(half, Rounding::Ceil).unwrap().raw(), 6_074_001_000);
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
    /// use safenum::{Fx64, Rounding};
    ///
    /// type X = Fx64<16>;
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

impl<const F: u32> Default for Fx64<F> {
    fn default() -> Self {
        Self::ZERO
    }
}

impl<const F: u32> Fx32<F> {
    /// The same value on 64 bits, with the same number of fractional bits.
    /// Exact, and it always fits.
    ///
    /// ```
    /// use safenum::{Fx32, Fx64};
    /// let x = Fx32::<16>::from_raw(-98_765);
    /// assert_eq!(x.to_fx64(), Fx64::<16>::from_raw(-98_765));
    /// assert_eq!(x.to_fx64().checked_to_fx32(), Some(x));
    /// ```
    #[inline]
    pub const fn to_fx64(self) -> Fx64<F> {
        Fx64::from_raw(self.raw() as i64)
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

    type Q32 = Fx64<32>;

    #[test]
    fn constants_and_integers() {
        assert_eq!(Q32::SCALE, 1 << 32);
        assert_eq!(Q32::ONE.raw(), 1 << 32);
        assert_eq!(Fx64::<62>::ONE.raw(), 1 << 62);
        assert_eq!(Fx64::<0>::ONE.raw(), 1);
        assert_eq!(Q32::ZERO, Q32::default());
        assert_eq!((Q32::MIN.raw(), Q32::MAX.raw()), (i64::MIN, i64::MAX));
        assert_eq!(Q32::checked_from_int(3), Some(Q32::from_raw(3 << 32)));
        assert_eq!(Q32::checked_from_int(-3), Some(Q32::from_raw(-3 << 32)));
        assert_eq!(
            Q32::checked_from_int((1 << 31) - 1),
            Some(Q32::from_raw(((1 << 31) - 1) << 32))
        );
        assert_eq!(Q32::checked_from_int(1 << 31), None);
        assert_eq!(Q32::checked_from_int(-(1 << 31)), Some(Q32::MIN));
        assert_eq!(Q32::checked_from_int(-(1 << 31) - 1), None);
        assert_eq!(Q32::checked_from_int(i64::MIN), None);
        assert_eq!(Q32::checked_from_int(i64::MAX), None);
        assert_eq!(Fx64::<0>::checked_from_int(i64::MIN), Some(Fx64::MIN));
        assert_eq!(Fx64::<0>::checked_from_int(i64::MAX), Some(Fx64::MAX));
        assert_eq!(Fx64::<62>::checked_from_int(1), Some(Fx64::ONE));
        assert_eq!(Fx64::<62>::checked_from_int(2), None);
        assert_eq!(Fx64::<62>::checked_from_int(-2), Some(Fx64::MIN));
    }

    #[test]
    fn sums_are_exact_or_refused() {
        let (a, b) = (Q32::from_raw(5), Q32::from_raw(-7));
        assert_eq!(a.checked_add(b), Some(Q32::from_raw(-2)));
        assert_eq!(a.checked_sub(b), Some(Q32::from_raw(12)));
        assert_eq!(Q32::MAX.checked_add(Q32::from_raw(1)), None);
        assert_eq!(Q32::MIN.checked_sub(Q32::from_raw(1)), None);
        assert_eq!(Q32::MAX.checked_add(Q32::ZERO), Some(Q32::MAX));
        assert_eq!(Q32::MAX.saturating_add(Q32::from_raw(1)), Q32::MAX);
        assert_eq!(Q32::MIN.saturating_add(Q32::from_raw(-1)), Q32::MIN);
        assert_eq!(Q32::MIN.saturating_sub(Q32::from_raw(1)), Q32::MIN);
        assert_eq!(Q32::MAX.saturating_sub(Q32::from_raw(-1)), Q32::MAX);
        assert_eq!(a.saturating_add(b), Q32::from_raw(-2));
        assert_eq!(a.saturating_sub(b), Q32::from_raw(12));
        assert_eq!(a.checked_neg(), Some(Q32::from_raw(-5)));
        assert_eq!(Q32::MIN.checked_neg(), None);
        assert_eq!(Q32::MAX.checked_neg(), Some(Q32::from_raw(i64::MIN + 1)));
        assert_eq!(b.checked_abs(), Some(Q32::from_raw(7)));
        assert_eq!(a.checked_abs(), Some(a));
        assert_eq!(Q32::MIN.checked_abs(), None);
        assert!(b < a && Q32::MIN < Q32::MAX);
    }

    #[test]
    fn mul_rounds_once() {
        // In Fx64<1>: 1.5 * 0.5 = 0.75 = 1.5 steps; in Fx64<2>:
        // 0.75 * 0.75 = 2.25 steps.
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let mul1 = |a: i64, b: i64| {
                let (a, b) = (Fx64::<1>::from_raw(a), Fx64::<1>::from_raw(b));
                assert_eq!(a.checked_mul(b, mode), Some(a.saturating_mul(b, mode)));
                a.checked_mul(b, mode).map(Fx64::raw)
            };
            assert_eq!(mul1(3, 1), at(R_1_5), "{mode:?}");
            assert_eq!(mul1(-3, 1), at(R_M1_5), "{mode:?}");
            assert_eq!(mul1(3, -1), at(R_M1_5), "{mode:?}");
            assert_eq!(mul1(-3, -1), at(R_1_5), "{mode:?}");
            assert_eq!(mul1(5, 1), at(R_2_5), "{mode:?}");
            assert_eq!(mul1(6, 4), Some(12), "{mode:?}");
            let mul2 = |a: i64, b: i64| {
                Fx64::<2>::from_raw(a)
                    .checked_mul(Fx64::from_raw(b), mode)
                    .map(Fx64::raw)
            };
            assert_eq!(mul2(3, 3), at(R_2_25), "{mode:?}");
            assert_eq!(mul2(-3, 3), at(R_M2_25), "{mode:?}");
        }
    }

    #[test]
    fn mul_range() {
        for mode in MODES {
            let one = Q32::ONE;
            let above = Q32::from_raw(one.raw() + 1);
            let neg = Q32::from_raw(-one.raw());
            assert_eq!(Q32::MAX.checked_mul(one, mode), Some(Q32::MAX));
            assert_eq!(Q32::MIN.checked_mul(one, mode), Some(Q32::MIN));
            assert_eq!(Q32::MAX.checked_mul(above, mode), None);
            assert_eq!(Q32::MAX.saturating_mul(above, mode), Q32::MAX);
            assert_eq!(Q32::MIN.checked_mul(above, mode), None);
            assert_eq!(Q32::MIN.saturating_mul(above, mode), Q32::MIN);
            assert_eq!(Q32::MIN.checked_mul(neg, mode), None);
            assert_eq!(Q32::MIN.saturating_mul(neg, mode), Q32::MAX);
            assert_eq!(
                Q32::MAX.checked_mul(neg, mode),
                Some(Q32::from_raw(-i64::MAX))
            );
            // The widest products there are.
            let (lo, hi) = (Fx64::<0>::MIN, Fx64::<0>::MAX);
            assert_eq!(lo.checked_mul(lo, mode), None);
            assert_eq!(lo.saturating_mul(lo, mode), hi);
            assert_eq!(lo.saturating_mul(hi, mode), lo);
            assert_eq!(hi.saturating_mul(hi, mode), hi);
            let (lo, hi) = (Fx64::<62>::MIN, Fx64::<62>::MAX);
            // (-2) * (-2) = 4 and 2 * 2 are out; (-2) * 1 is the minimum.
            assert_eq!(lo.checked_mul(lo, mode), None);
            assert_eq!(hi.saturating_mul(hi, mode), hi);
            assert_eq!(lo.checked_mul(Fx64::ONE, mode), Some(lo));
            assert_eq!(
                Fx64::<62>::ONE.checked_mul(Fx64::ONE, mode),
                Some(Fx64::ONE)
            );
        }
    }

    #[test]
    fn div_rounds_once() {
        // In Fx64<1>: 1.5 / 2 = 0.75 = 1.5 steps; 2.5 / 2 = 2.5 steps.
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            let div = |a: i64, b: i64| {
                Fx64::<1>::from_raw(a)
                    .checked_div(Fx64::from_raw(b), mode)
                    .map(Fx64::raw)
            };
            assert_eq!(div(3, 4), at(R_1_5), "{mode:?}");
            assert_eq!(div(-3, 4), at(R_M1_5), "{mode:?}");
            assert_eq!(div(3, -4), at(R_M1_5), "{mode:?}");
            assert_eq!(div(-3, -4), at(R_1_5), "{mode:?}");
            assert_eq!(div(5, 4), at(R_2_5), "{mode:?}");
            assert_eq!(div(9, 8), at(R_2_25), "{mode:?}");
            assert_eq!(div(-9, 8), at(R_M2_25), "{mode:?}");
            assert_eq!(div(9, -8), at(R_M2_25), "{mode:?}");
            assert_eq!(div(12, 4), Some(6), "{mode:?}");
            assert_eq!(div(0, -4), Some(0), "{mode:?}");
        }
    }

    #[test]
    fn div_range() {
        for mode in MODES {
            let one = Q32::ONE;
            let neg = Q32::from_raw(-one.raw());
            assert_eq!(one.checked_div(Q32::ZERO, mode), None);
            assert_eq!(Q32::ZERO.checked_div(Q32::ZERO, mode), None);
            assert_eq!(Q32::MAX.checked_div(one, mode), Some(Q32::MAX));
            assert_eq!(Q32::MIN.checked_div(one, mode), Some(Q32::MIN));
            assert_eq!(Q32::MIN.checked_div(neg, mode), None);
            assert_eq!(
                Q32::MAX.checked_div(neg, mode),
                Some(Q32::from_raw(-i64::MAX))
            );
            assert_eq!(Q32::MAX.checked_div(Q32::from_raw(1), mode), None);
            assert_eq!(Q32::MIN.checked_div(Q32::MIN, mode), Some(one));
            // The clamped form: the same value where it fits, the end of
            // the range on the side of the sign elsewhere.
            assert_eq!(one.saturating_div(Q32::ZERO, mode), None);
            assert_eq!(Q32::MIN.saturating_div(neg, mode), Some(Q32::MAX));
            assert_eq!(
                Q32::MAX.saturating_div(Q32::from_raw(1), mode),
                Some(Q32::MAX)
            );
            assert_eq!(
                Q32::MIN.saturating_div(Q32::from_raw(1), mode),
                Some(Q32::MIN)
            );
            assert_eq!(
                Q32::MAX.saturating_div(Q32::from_raw(-1), mode),
                Some(Q32::MIN)
            );
            assert_eq!(
                Q32::MAX.saturating_div(neg, mode),
                Q32::MAX.checked_div(neg, mode)
            );
            assert_eq!(
                Q32::from_raw(7).saturating_div(Q32::from_raw(3), mode),
                Q32::from_raw(7).checked_div(Q32::from_raw(3), mode)
            );
            assert_eq!(one.checked_div(neg, mode), Some(neg));
            // The widest numerator, MIN * 2^62, over the widest divisors.
            let (lo, hi) = (Fx64::<62>::MIN, Fx64::<62>::MAX);
            assert_eq!(lo.checked_div(lo, mode), Some(Fx64::ONE));
            assert_eq!(hi.checked_div(hi, mode), Some(Fx64::ONE));
            assert_eq!(lo.checked_div(Fx64::ONE, mode), Some(lo));
            assert_eq!(lo.checked_div(Fx64::from_raw(1), mode), None);
            assert_eq!(hi.checked_div(Fx64::from_raw(-1), mode), None);
        }
        // MAX / MIN in Fx64<62> is just above -1: -2^62 + 1/2 step.
        let (lo, hi) = (Fx64::<62>::MIN, Fx64::<62>::MAX);
        let q = |mode| hi.checked_div(lo, mode).map(Fx64::raw);
        let m1 = -(1i64 << 62);
        assert_eq!(MODES.map(q), [m1, m1 + 1, m1 + 1, m1, m1, m1 + 1].map(Some));
    }

    #[test]
    fn integer_factors() {
        let a = Q32::from_raw(7);
        assert_eq!(a.checked_mul_int(-3), Some(Q32::from_raw(-21)));
        assert_eq!(Q32::MAX.checked_mul_int(2), None);
        assert_eq!(Q32::MIN.checked_mul_int(-1), None);
        assert_eq!(Q32::MIN.checked_mul_int(1), Some(Q32::MIN));
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied().map(Q32::from_raw);
            assert_eq!(Q32::from_raw(3).checked_div_int(2, mode), at(R_1_5));
            assert_eq!(Q32::from_raw(-3).checked_div_int(2, mode), at(R_M1_5));
            assert_eq!(Q32::from_raw(3).checked_div_int(-2, mode), at(R_M1_5));
            assert_eq!(Q32::from_raw(9).checked_div_int(4, mode), at(R_2_25));
            // 2.5 and -2.5 tell the three nearest modes apart.
            assert_eq!(Q32::from_raw(5).checked_div_int(2, mode), at(R_2_5));
            assert_eq!(Q32::from_raw(-5).checked_div_int(2, mode), at(R_M2_5));
            assert_eq!(a.checked_div_int(0, mode), None);
            assert_eq!(Q32::MIN.checked_div_int(-1, mode), None);
            assert_eq!(Q32::MIN.checked_div_int(1, mode), Some(Q32::MIN));
        }
    }

    #[test]
    fn round_to_int_and_rescale() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            assert_eq!(Some(Fx64::<1>::from_raw(3).round_to_int(mode)), at(R_1_5));
            assert_eq!(Some(Fx64::<1>::from_raw(-3).round_to_int(mode)), at(R_M1_5));
            assert_eq!(Some(Fx64::<2>::from_raw(9).round_to_int(mode)), at(R_2_25));
            assert_eq!(Some(Fx64::<1>::from_raw(5).round_to_int(mode)), at(R_2_5));
            assert_eq!(Some(Fx64::<1>::from_raw(-5).round_to_int(mode)), at(R_M2_5));
            assert_eq!(Fx64::<0>::MIN.round_to_int(mode), i64::MIN);
            assert_eq!(Fx64::<62>::MIN.round_to_int(mode), -2);
            assert_eq!(Fx64::<62>::from_raw(-(1 << 62)).round_to_int(mode), -1);
            // Towards fewer bits: 1.5 and 2.25 steps.
            let down = |raw: i64| {
                Fx64::<2>::from_raw(raw)
                    .checked_rescale::<0>(mode)
                    .map(Fx64::raw)
            };
            assert_eq!(down(6), at(R_1_5));
            assert_eq!(down(-6), at(R_M1_5));
            assert_eq!(down(10), at(R_2_5));
            assert_eq!(down(9), at(R_2_25));
            assert_eq!(down(-9), at(R_M2_25));
            // Towards more bits: exact, or refused.
            let up = |raw: i64| {
                Fx64::<0>::from_raw(raw)
                    .checked_rescale::<62>(mode)
                    .map(Fx64::raw)
            };
            assert_eq!(up(1), Some(1 << 62));
            assert_eq!(up(-2), Some(i64::MIN));
            assert_eq!(up(2), None);
            assert_eq!(up(-3), None);
            assert_eq!(up(i64::MAX), None);
            assert_eq!(up(i64::MIN), None);
            assert_eq!(Q32::MAX.checked_rescale::<32>(mode), Some(Q32::MAX));
            assert_eq!(
                Fx64::<62>::MIN.checked_rescale::<0>(mode),
                Some(Fx64::from_raw(-2))
            );
        }
    }

    #[test]
    fn between_32_and_64_bits() {
        for raw in [0, 1, -1, i32::MAX, i32::MIN] {
            let narrow = Fx32::<30>::from_raw(raw);
            assert_eq!(narrow.to_fx64().raw(), raw as i64);
            assert_eq!(narrow.to_fx64().checked_to_fx32(), Some(narrow));
        }
        let fits = |raw: i64| Fx64::<16>::from_raw(raw).checked_to_fx32().map(Fx32::raw);
        assert_eq!(fits(i32::MAX as i64), Some(i32::MAX));
        assert_eq!(fits(i32::MIN as i64), Some(i32::MIN));
        assert_eq!(fits(i32::MAX as i64 + 1), None);
        assert_eq!(fits(i32::MIN as i64 - 1), None);
        assert_eq!(fits(i64::MAX), None);
        assert_eq!(fits(i64::MIN), None);
    }

    #[test]
    fn to_dec_rounds_once() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 1.5 in Fx64<1> to no digit; 0.125 * 18 = 2.25 to no digit.
            let to0 = |raw: i64| {
                let x = Fx64::<1>::from_raw(raw);
                assert_eq!(x.checked_to_dec::<0>(mode), Some(x.saturating_to_dec(mode)));
                x.checked_to_dec::<0>(mode).map(Dec64::raw)
            };
            assert_eq!(to0(3), at(R_1_5));
            assert_eq!(to0(-3), at(R_M1_5));
            assert_eq!(to0(5), at(R_2_5));
            let eighths = |raw: i64| {
                Fx64::<3>::from_raw(raw)
                    .checked_to_dec::<0>(mode)
                    .map(Dec64::raw)
            };
            assert_eq!(eighths(18), at(R_2_25));
            assert_eq!(eighths(-18), at(R_M2_25));
            // 0.125 has three digits: exact from there on.
            let x = Fx64::<3>::from_raw(1);
            assert_eq!(x.checked_to_dec::<3>(mode), Some(Dec64::from_raw(125)));
            assert_eq!(
                x.checked_to_dec::<18>(mode),
                Some(Dec64::from_raw(125_000_000_000_000_000))
            );
            // Out of the decimal range.
            let (lo, hi) = (Fx64::<0>::MIN, Fx64::<0>::MAX);
            assert_eq!(hi.checked_to_dec::<1>(mode), None);
            assert_eq!(hi.saturating_to_dec::<1>(mode), Dec64::MAX);
            assert_eq!(lo.checked_to_dec::<18>(mode), None);
            assert_eq!(lo.saturating_to_dec::<18>(mode), Dec64::MIN);
            assert_eq!(hi.checked_to_dec::<0>(mode), Some(Dec64::MAX));
            assert_eq!(lo.checked_to_dec::<0>(mode), Some(Dec64::MIN));
            // The finest binary format never leaves the coarsest decimal.
            assert_eq!(
                Fx64::<62>::MIN.checked_to_dec::<18>(mode),
                Some(Dec64::from_raw(-2_000_000_000_000_000_000))
            );
        }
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
                let got = Fx64::<1>::from_raw(raw).display::<0>(mode).to_string();
                assert_eq!(got, want, "{raw} {mode:?}");
            }
        }
        // 2^32 / 3 steps of 2^-32: 0.33333333325572311878..., and its
        // opposite, with twelve digits.
        for (raw, want) in [
            (
                1_431_655_765,
                [
                    "0.333333333255",
                    "0.333333333256",
                    "0.333333333255",
                    "0.333333333256",
                    "0.333333333256",
                    "0.333333333256",
                ],
            ),
            (
                -1_431_655_765,
                [
                    "-0.333333333256",
                    "-0.333333333255",
                    "-0.333333333255",
                    "-0.333333333256",
                    "-0.333333333256",
                    "-0.333333333256",
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = Fx64::<32>::from_raw(raw).display::<12>(mode).to_string();
                assert_eq!(got, want, "{mode:?}");
            }
        }
        // 5 / 2^32 = 0.00000000116: the sign survives only if a digit does.
        for (mode, want) in MODES.into_iter().zip([
            "-0.00000001",
            "0.00000000",
            "0.00000000",
            "0.00000000",
            "0.00000000",
            "0.00000000",
        ]) {
            let got = Fx64::<32>::from_raw(-5).display::<8>(mode).to_string();
            assert_eq!(got, want, "{mode:?}");
        }
        for mode in MODES {
            // Exact when DIGITS >= F: 2^-F has F decimal digits.
            assert_eq!(
                Fx64::<3>::from_raw(-5).display::<5>(mode).to_string(),
                "-0.62500"
            );
            assert_eq!(
                Fx64::<18>::from_raw(1).display::<18>(mode).to_string(),
                "0.000003814697265625"
            );
            assert_eq!(Fx64::<0>::from_raw(-7).display::<0>(mode).to_string(), "-7");
            assert_eq!(
                Fx64::<0>::from_raw(7).display::<2>(mode).to_string(),
                "7.00"
            );
            assert_eq!(Fx64::<32>::ZERO.display::<3>(mode).to_string(), "0.000");
            // The ends of the widest range, with the most digits: no
            // failure, where `checked_to_dec` has no result.
            assert_eq!(
                Fx64::<0>::MIN.display::<18>(mode).to_string(),
                "-9223372036854775808.000000000000000000"
            );
            assert_eq!(
                Fx64::<0>::MAX.display::<18>(mode).to_string(),
                "9223372036854775807.000000000000000000"
            );
            assert_eq!(
                Fx64::<0>::MIN.display::<0>(mode).to_string(),
                "-9223372036854775808"
            );
            assert_eq!(
                Fx64::<62>::MIN.display::<18>(mode).to_string(),
                "-2.000000000000000000"
            );
            assert_eq!(
                Fx64::<0>::MIN.display::<18>(mode).scaled(),
                -9_223_372_036_854_775_808_000_000_000_000_000_000
            );
            // Formatter flags are ignored.
            let d = Fx64::<32>::ONE.display::<2>(mode);
            assert_eq!(
                std::format!("{d:>9}|{d:+}|{d:.5}|{d:07}"),
                "1.00|1.00|1.00|1.00"
            );
        }
        // MAX of Q2.62 is 2 - 2^-62 = 1.99999999999999999978...: the carry
        // reaches the integer part.
        let max = Fx64::<62>::MAX;
        assert_eq!(max.display::<18>(Floor).to_string(), "1.999999999999999999");
        assert_eq!(max.display::<18>(Ceil).to_string(), "2.000000000000000000");
        assert_eq!(
            max.display::<18>(NearestTiesEven).to_string(),
            "2.000000000000000000"
        );
        assert_eq!(max.display::<17>(Trunc).to_string(), "1.99999999999999999");
        // Leading zeros of the fraction are kept: 1 / 1024 = 0.0009765625.
        let small = Fx64::<10>::from_raw(1);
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

    /// A value that fits 32 bits is written as `Fx32::display` writes it.
    #[test]
    fn display_is_the_32_bit_text() {
        extern crate std;
        use std::string::ToString;
        for raw in [0, 1, -1, 5, -5, 21_845, -21_845, 65_535, i32::MAX, i32::MIN] {
            for mode in MODES {
                let narrow = crate::Fx32::<16>::from_raw(raw);
                assert_eq!(
                    narrow.to_fx64().display::<4>(mode).to_string(),
                    narrow.display::<4>(mode).to_string(),
                    "{raw} {mode:?}"
                );
                let narrow = crate::Fx32::<30>::from_raw(raw);
                assert_eq!(
                    narrow.to_fx64().display::<9>(mode).to_string(),
                    narrow.display::<9>(mode).to_string(),
                    "{raw} {mode:?}"
                );
                assert_eq!(
                    i128::from(narrow.display::<0>(mode).scaled()),
                    narrow.to_fx64().display::<0>(mode).scaled(),
                    "{raw} {mode:?}"
                );
            }
        }
    }

    /// The sine and the cosine through the type: values from an independent
    /// computation with 760 bits, one column per mode. The last rows are the
    /// raw values beside a multiple of pi / 2 and the ends of the range.
    #[test]
    fn trig_known_values() {
        type T = Fx64<32>;
        let rows: &[(i64, [i64; 6], [i64; 6])] = &[
            (
                1,
                [0, 1, 0, 1, 1, 1],
                [
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_296,
                    4_294_967_296,
                ],
            ),
            (
                100,
                [99, 100, 99, 100, 100, 100],
                [
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_296,
                    4_294_967_296,
                ],
            ),
            (
                2_147_483_648,
                [
                    2_059_117_009,
                    2_059_117_010,
                    2_059_117_009,
                    2_059_117_009,
                    2_059_117_009,
                    2_059_117_009,
                ],
                [
                    3_769_188_402,
                    3_769_188_403,
                    3_769_188_402,
                    3_769_188_403,
                    3_769_188_403,
                    3_769_188_403,
                ],
            ),
            (
                4_294_967_296,
                [
                    3_614_090_360,
                    3_614_090_361,
                    3_614_090_360,
                    3_614_090_360,
                    3_614_090_360,
                    3_614_090_360,
                ],
                [
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_734,
                    2_320_580_734,
                ],
            ),
            (
                6_442_450_944,
                [
                    4_284_208_345,
                    4_284_208_346,
                    4_284_208_345,
                    4_284_208_345,
                    4_284_208_345,
                    4_284_208_345,
                ],
                [
                    303_813_967,
                    303_813_968,
                    303_813_967,
                    303_813_968,
                    303_813_968,
                    303_813_968,
                ],
            ),
            (
                -4_294_967_296,
                [
                    -3_614_090_361,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                ],
                [
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_734,
                    2_320_580_734,
                ],
            ),
            (
                13_498_468_644,
                [
                    -5_430_939, -5_430_938, -5_430_938, -5_430_938, -5_430_938, -5_430_938,
                ],
                [
                    -4_294_963_863,
                    -4_294_963_862,
                    -4_294_963_862,
                    -4_294_963_862,
                    -4_294_963_862,
                    -4_294_963_862,
                ],
            ),
            (
                2_774_851_117_601_566_901,
                [
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_296,
                    4_294_967_296,
                ],
                [0, 1, 0, 0, 0, 0],
            ),
            (
                2_774_851_117_601_566_902,
                [
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_295,
                    4_294_967_296,
                    4_294_967_296,
                    4_294_967_296,
                ],
                [-1, 0, 0, -1, -1, -1],
            ),
            (
                -2_774_851_117_601_566_901,
                [
                    -4_294_967_296,
                    -4_294_967_295,
                    -4_294_967_295,
                    -4_294_967_296,
                    -4_294_967_296,
                    -4_294_967_296,
                ],
                [0, 1, 0, 0, 0, 0],
            ),
            (
                9_223_372_036_854_775_807,
                [
                    -4_171_745_440,
                    -4_171_745_439,
                    -4_171_745_439,
                    -4_171_745_440,
                    -4_171_745_440,
                    -4_171_745_440,
                ],
                [
                    1_021_412_777,
                    1_021_412_778,
                    1_021_412_777,
                    1_021_412_777,
                    1_021_412_777,
                    1_021_412_777,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                [
                    4_171_745_439,
                    4_171_745_440,
                    4_171_745_439,
                    4_171_745_439,
                    4_171_745_439,
                    4_171_745_439,
                ],
                [
                    1_021_412_778,
                    1_021_412_779,
                    1_021_412_778,
                    1_021_412_778,
                    1_021_412_778,
                    1_021_412_778,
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
        type T = Fx64<32>;
        let rows: &[(i64, i64, [Option<i64>; 6])] = &[
            (
                4_294_967_296,
                4_294_967_296,
                [
                    Some(3_373_259_426),
                    Some(3_373_259_427),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                ],
            ),
            (
                -4_294_967_296,
                4_294_967_296,
                [
                    Some(-3_373_259_427),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                ],
            ),
            (
                4_294_967_296,
                -4_294_967_296,
                [
                    Some(10_119_778_278),
                    Some(10_119_778_279),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                ],
            ),
            (
                -4_294_967_296,
                -4_294_967_296,
                [
                    Some(-10_119_778_279),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                ],
            ),
            (
                4_294_967_296,
                0,
                [
                    Some(6_746_518_852),
                    Some(6_746_518_853),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                ],
            ),
            (
                -4_294_967_296,
                0,
                [
                    Some(-6_746_518_853),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                ],
            ),
            (
                0,
                -4_294_967_296,
                [
                    Some(13_493_037_704),
                    Some(13_493_037_705),
                    Some(13_493_037_704),
                    Some(13_493_037_705),
                    Some(13_493_037_705),
                    Some(13_493_037_705),
                ],
            ),
            (
                1,
                4_294_967_296,
                [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(10_119_778_278),
                    Some(10_119_778_279),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                1,
                [
                    Some(-6_746_518_853),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
                    Some(-6_746_518_852),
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
                2_147_483_648,
                [
                    1_991_351_317,
                    1_991_351_318,
                    1_991_351_317,
                    1_991_351_318,
                    1_991_351_318,
                    1_991_351_318,
                ],
            ),
            (
                4_294_967_296,
                [
                    3_373_259_426,
                    3_373_259_427,
                    3_373_259_426,
                    3_373_259_426,
                    3_373_259_426,
                    3_373_259_426,
                ],
            ),
            (
                -4_294_967_296,
                [
                    -3_373_259_427,
                    -3_373_259_426,
                    -3_373_259_426,
                    -3_373_259_426,
                    -3_373_259_426,
                    -3_373_259_426,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                [
                    6_746_518_850,
                    6_746_518_851,
                    6_746_518_850,
                    6_746_518_850,
                    6_746_518_850,
                    6_746_518_850,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                [
                    -6_746_518_851,
                    -6_746_518_850,
                    -6_746_518_850,
                    -6_746_518_850,
                    -6_746_518_850,
                    -6_746_518_850,
                ],
            ),
        ];
        for &(raw, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(T::from_raw(raw).atan(mode).raw(), w, "atan({raw}) {mode:?}");
            }
        }
    }

    #[test]
    fn lerp_known_values() {
        // Q16.16 ends 10 and 20; weight in Q.8.
        let (a, b) = (
            Fx64::<16>::from_raw(10 << 16),
            Fx64::<16>::from_raw(20 << 16),
        );
        let w = |raw| Fx64::<8>::from_raw(raw);
        for mode in MODES {
            assert_eq!(a.checked_lerp(b, w(0), mode), Some(a));
            assert_eq!(a.checked_lerp(b, w(256), mode), Some(b));
            assert_eq!(
                a.checked_lerp(b, w(128), mode),
                Some(Fx64::<16>::from_raw(15 << 16))
            );
            assert_eq!(
                b.checked_lerp(a, w(64), mode),
                Some(Fx64::<16>::from_raw(35 << 15))
            );
            assert_eq!(a.checked_lerp(a, w(77), mode), Some(a));
            // The weight must be in [0, 1].
            assert_eq!(a.checked_lerp(b, w(-1), mode), None);
            assert_eq!(a.checked_lerp(b, w(257), mode), None);
            assert_eq!(a.checked_lerp(b, w(i64::MIN), mode), None);
            assert_eq!(a.checked_lerp(b, w(i64::MAX), mode), None);
            // The widest pair of ends never overflows.
            let (lo, hi) = (
                Fx64::<16>::from_raw(i64::MIN),
                Fx64::<16>::from_raw(i64::MAX),
            );
            assert_eq!(lo.checked_lerp(hi, w(256), mode), Some(hi));
            assert_eq!(hi.checked_lerp(lo, w(256), mode), Some(lo));
        }
        // Raw ends 0 and 1, weight 1/4, 1/2, 3/4: 0.25, 0.5, 0.75 of a step.
        // Columns follow MODES.
        let (z, one) = (Fx64::<16>::from_raw(0), Fx64::<16>::from_raw(1));
        for (t, want) in [
            (64, [0, 1, 0, 0, 0, 0]),
            (128, [0, 1, 0, 1, 0, 1]),
            (192, [0, 1, 0, 1, 1, 1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    z.checked_lerp(one, w(t), mode),
                    Some(Fx64::<16>::from_raw(want)),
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
                    z.checked_lerp(Fx64::<16>::from_raw(-1), w(t), mode),
                    Some(Fx64::<16>::from_raw(want)),
                    "{t} {mode:?}"
                );
            }
        }
        // A weight format with no fractional bit only has 0 and 1.
        let w0 = |raw| Fx64::<0>::from_raw(raw);
        assert_eq!(a.checked_lerp(b, w0(0), Floor), Some(a));
        assert_eq!(a.checked_lerp(b, w0(1), Floor), Some(b));
        assert_eq!(a.checked_lerp(b, w0(2), Floor), None);
    }

    #[test]
    fn interp_known_values() {
        // x in Q.8 at 0, 1, 4; y in Q16.16 at 0, 3, -3 (raw values).
        let xs = [
            Fx64::<8>::from_raw(0),
            Fx64::from_raw(256),
            Fx64::from_raw(1024),
        ];
        let ys = [
            Fx64::<16>::from_raw(0),
            Fx64::<16>::from_raw(3),
            Fx64::<16>::from_raw(-3),
        ];
        let at = |x: i64, mode| Fx64::<8>::from_raw(x).checked_interp(&xs, &ys, mode);
        for mode in MODES {
            // The points of the table.
            assert_eq!(at(0, mode), Some(Fx64::<16>::from_raw(0)));
            assert_eq!(at(256, mode), Some(Fx64::<16>::from_raw(3)));
            assert_eq!(at(1024, mode), Some(Fx64::<16>::from_raw(-3)));
            // An exact interior point: the middle of the second segment.
            assert_eq!(at(640, mode), Some(Fx64::<16>::from_raw(0)));
            // Outside: no extrapolation.
            assert_eq!(at(-1, mode), None);
            assert_eq!(at(1025, mode), None);
            assert_eq!(at(i64::MIN, mode), None);
            assert_eq!(at(i64::MAX, mode), None);
            // Malformed tables.
            assert_eq!(
                Fx64::<8>::from_raw(0).checked_interp(&xs[..0], &ys[..0], mode),
                None
            );
            assert_eq!(
                Fx64::<8>::from_raw(0).checked_interp(&xs, &ys[..2], mode),
                None
            );
            assert_eq!(
                Fx64::<8>::from_raw(0).checked_interp(&xs[..2], &ys, mode),
                None
            );
            // One point: only that point is inside.
            assert_eq!(
                Fx64::<8>::from_raw(0).checked_interp(&xs[..1], &ys[..1], mode),
                Some(Fx64::<16>::from_raw(0))
            );
            assert_eq!(
                Fx64::<8>::from_raw(1).checked_interp(&xs[..1], &ys[..1], mode),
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
                assert_eq!(
                    at(x, mode),
                    Some(Fx64::<16>::from_raw(want)),
                    "{x} {mode:?}"
                );
            }
        }
        // The last segment is used for its right end, and the first for its
        // left end, with full-range points.
        let xs = [Fx64::<8>::from_raw(i64::MIN), Fx64::from_raw(i64::MAX)];
        let ys = [
            Fx64::<16>::from_raw(i64::MAX),
            Fx64::<16>::from_raw(i64::MIN),
        ];
        assert_eq!(xs[0].checked_interp(&xs, &ys, Floor), Some(ys[0]));
        assert_eq!(xs[1].checked_interp(&xs, &ys, Floor), Some(ys[1]));
        assert_eq!(
            Fx64::<8>::from_raw(i64::MAX - 1).checked_interp(&xs, &ys, Floor),
            Some(Fx64::<16>::from_raw(i64::MIN + 1))
        );
        // Repeated points: no panic, and a table value comes back.
        let xs = [Fx64::<8>::from_raw(5), Fx64::from_raw(5)];
        let ys = [Fx64::<16>::from_raw(1), Fx64::<16>::from_raw(9)];
        assert_eq!(
            xs[0].checked_interp(&xs, &ys, Floor),
            Some(Fx64::<16>::from_raw(9))
        );
        // Points out of order: two adjacent entries that bracket the abscissa.
        let xs = [
            Fx64::<8>::from_raw(0),
            Fx64::from_raw(9),
            Fx64::from_raw(4),
            Fx64::from_raw(10),
        ];
        let ys = [
            Fx64::<16>::from_raw(0),
            Fx64::<16>::from_raw(90),
            Fx64::<16>::from_raw(40),
            Fx64::<16>::from_raw(100),
        ];
        assert_eq!(
            Fx64::<8>::from_raw(6).checked_interp(&xs, &ys, Floor),
            Some(Fx64::<16>::from_raw(60))
        );
        assert_eq!(
            Fx64::<8>::from_raw(2).checked_interp(&xs, &ys, Floor),
            Some(Fx64::<16>::from_raw(20))
        );
    }

    #[test]
    fn lerp_beyond_32_bits() {
        // Ends beyond 32 bits and the finest weight format, where the
        // product needs 128 bits. Columns as MODES.
        let w = |raw| Fx64::<62>::from_raw(raw);
        let x = |raw| Fx64::<32>::from_raw(raw);
        let big = 1i64 << 50;
        for (a, b, t, want) in [
            (0, 1, 1i64 << 61, [0, 1, 0, 1, 0, 1]),
            (0, 1, (1 << 61) + 1, [0, 1, 0, 1, 1, 1]),
            (0, 1, (1 << 61) - 1, [0, 1, 0, 0, 0, 0]),
            (0, -1, 1 << 61, [-1, 0, 0, -1, 0, 0]),
            (
                big,
                big + 3,
                1 << 61,
                [big + 1, big + 2, big + 1, big + 2, big + 2, big + 2],
            ),
            (
                -big,
                -big - 3,
                1 << 61,
                [-big - 2, -big - 1, -big - 1, -big - 2, -big - 2, -big - 1],
            ),
            (i64::MIN, i64::MAX, 1 << 61, [-1, 0, 0, -1, 0, 0]),
            (i64::MAX, i64::MIN, 1 << 61, [-1, 0, 0, -1, 0, 0]),
            (i64::MIN, i64::MAX, 1 << 62, [i64::MAX; 6]),
            (i64::MAX, i64::MIN, 1 << 62, [i64::MIN; 6]),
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
        assert_eq!(x(0).checked_lerp(x(1), w((1 << 62) + 1), Floor), None);
        assert_eq!(x(0).checked_lerp(x(1), w(i64::MAX), Floor), None);
    }

    #[test]
    fn interp_beyond_32_bits() {
        // A segment whose length does not fit an i64, on both axes: the
        // table is the line y = -x - 1 (the complement of x), so every point
        // is exact.
        let xs = [Fx64::<8>::from_raw(i64::MIN), Fx64::from_raw(i64::MAX)];
        let ys = [Fx64::<40>::from_raw(i64::MAX), Fx64::from_raw(i64::MIN)];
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
                    Fx64::<8>::from_raw(x).checked_interp(&xs, &ys, mode),
                    Some(Fx64::from_raw(!x)),
                    "{x} {mode:?}"
                );
            }
        }
        // A third of a step on a segment of 3 * 2^40 points. Columns as
        // MODES.
        let xs = [Fx64::<8>::from_raw(0), Fx64::from_raw(3 << 40)];
        let ys = [Fx64::<40>::from_raw(0), Fx64::from_raw(1)];
        for (x, want) in [
            (1i64 << 40, [0, 1, 0, 0, 0, 0]),
            (2 << 40, [0, 1, 0, 1, 1, 1]),
            (3 << 39, [0, 1, 0, 1, 0, 1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Fx64::<8>::from_raw(x).checked_interp(&xs, &ys, mode),
                    Some(Fx64::from_raw(want)),
                    "{x} {mode:?}"
                );
            }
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
        // exp, Fx64<32>
        let rows: &[(i64, i128, bool)] = &[
            (4_294_967_296, 11_674_931_554, true),
            (-4_294_967_296, 1_580_030_168, true),
            (2_147_483_648, 7_081_203_937, true),
            (86_973_087_744, 2_675_611_905_813_205_694, false),
            (-93_200_790_324, 1, true),
            (
                186_831_077_376,
                33_478_795_460_074_122_785_834_121_677,
                true,
            ),
            (
                187_690_070_835,
                40_891_093_112_910_565_657_883_860_165,
                true,
            ),
        ];
        known("exp Fx64<32>", rows, |r, m| {
            Fx64::<32>::from_raw(r).checked_exp(m).map(Fx64::raw)
        });
        // exp, Fx64<62>
        let rows: &[(i64, i128, bool)] = &[
            (2_305_843_009_213_693_952, 7_603_384_832_371_617_573, true),
            (-8_070_450_532_247_928_832, 801_390_865_377_409_348, false),
            (3_195_898_410_770_179_817, 9_222_014_635_687_789_874, false),
            (3_196_577_161_300_663_871, 9_223_372_036_854_775_720, false),
        ];
        known("exp Fx64<62>", rows, |r, m| {
            Fx64::<62>::from_raw(r).checked_exp(m).map(Fx64::raw)
        });
        // exp, Fx64<0>
        let rows: &[(i64, i128, bool)] = &[
            (1, 2, true),
            (5, 148, false),
            (43, 4_727_839_468_229_346_561, false),
            (44, 12_851_600_114_359_308_275, true),
        ];
        known("exp Fx64<0>", rows, |r, m| {
            Fx64::<0>::from_raw(r).checked_exp(m).map(Fx64::raw)
        });
        // exp2, Fx64<32>
        let rows: &[(i64, i128, bool)] = &[
            (2_147_483_648, 6_074_000_999, true),
            (-2_147_483_648, 3_037_000_499, true),
            (133_139_691_208, 9_216_981_096_671_581_390, false),
            (-135_291_469_824, 1, false),
            (-143_881_404_416, 0, false),
        ];
        known("exp2 Fx64<32>", rows, |r, m| {
            Fx64::<32>::from_raw(r).checked_exp2(m).map(Fx64::raw)
        });
        // exp10, Fx64<48>
        let rows: &[(i64, i128, bool)] = &[
            (140_737_488_355_328, 890_102_030_748_522, false),
            (-703_687_441_776_640, 890_102_030_748, true),
            (1_196_268_651_020_288, 5_005_411_555_257_448_869, true),
            (1_294_784_892_869_017, 11_205_720_655_989_024_476, true),
        ];
        known("exp10 Fx64<48>", rows, |r, m| {
            Fx64::<48>::from_raw(r).checked_exp10(m).map(Fx64::raw)
        });
    }

    #[test]
    fn log_known_values() {
        // ln, Fx64<32>
        let rows: &[(i64, i128, bool)] = &[
            (8_589_934_592, 2_977_044_471, true),
            (2_147_483_648, -2_977_044_472, false),
            (42_949_672_960, 9_889_527_670, true),
            (4_294_970_302_477_107, 59_337_169_030, false),
            (4_294, -59_338_133_429, false),
            (1, -95_265_423_099, true),
            (9_223_372_036_854_775_807, 92_288_378_626, false),
        ];
        known("ln Fx64<32>", rows, |r, m| {
            Fx64::<32>::from_raw(r).checked_ln(m).map(Fx64::raw)
        });
        // ln, Fx64<62>
        let rows: &[(i64, i128, bool)] = &[
            (6_917_529_027_641_081_856, 1_869_877_770_022_570_994, true),
            (1_383_505_805_528_216_371, -5_552_344_548_276_732_346, false),
            (645_636_042_579_834_306, -9_067_095_170_384_927_862, true),
            (599_519_182_395_560_427, -9_408_857_869_420_253_246, false),
            (3, -193_121_329_069_317_927_818, true),
        ];
        known("ln Fx64<62>", rows, |r, m| {
            Fx64::<62>::from_raw(r).checked_ln(m).map(Fx64::raw)
        });
        // log2, Fx64<48>
        let rows: &[(i64, i128, bool)] = &[
            (844_424_930_131_968, 446_127_282_977_750, true),
            (84_442_493_013_196, -488_912_350_165_148, true),
            (2_814_749_767_106_560, 935_039_633_142_894, false),
            (281_474_976_710_657, 1, false),
        ];
        known("log2 Fx64<48>", rows, |r, m| {
            Fx64::<48>::from_raw(r).checked_log2(m).map(Fx64::raw)
        });
        // log10, Fx64<40>
        let rows: &[(i64, i128, bool)] = &[
            (2_199_023_255_552, 330_985_980_541, true),
            (549_755_813_888, -330_985_980_542, false),
            (8_796_093_022_208_000_000, 7_590_027_708_281, true),
            (7, -12_310_244_100_070, false),
        ];
        known("log10 Fx64<40>", rows, |r, m| {
            Fx64::<40>::from_raw(r).checked_log10(m).map(Fx64::raw)
        });
    }

    #[test]
    fn exp_exact_points_and_ends() {
        use Rounding::*;
        let q = |i: i64| Fx64::<32>::from_raw(i << 32);
        for m in [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ] {
            assert_eq!(Fx64::<32>::ZERO.checked_exp(m), Some(Fx64::ONE));
            assert_eq!(Fx64::<62>::ZERO.checked_exp(m), Some(Fx64::ONE));
            assert_eq!(q(30).checked_exp2(m), Some(q(1 << 30)));
            assert_eq!(q(31).checked_exp2(m), None);
            assert_eq!(q(-32).checked_exp2(m).map(Fx64::raw), Some(1));
            assert_eq!(q(9).checked_exp10(m), Some(q(1_000_000_000)));
            assert_eq!(q(10).checked_exp10(m), None);
            assert_eq!(
                Fx64::<0>::from_raw(18).checked_exp10(m).map(Fx64::raw),
                Some(10i64.pow(18))
            );
            assert_eq!(Fx64::<0>::from_raw(19).checked_exp10(m), None);
            assert_eq!(
                Fx64::<0>::from_raw(62).checked_exp2(m).map(Fx64::raw),
                Some(1 << 62)
            );
            assert_eq!(Fx64::<0>::from_raw(63).checked_exp2(m), None);
            // Far below one step: zero, or one step upward.
            let tiny = Some(Fx64::from_raw((m == Ceil) as i64));
            assert_eq!(Fx64::<32>::MIN.checked_exp(m), tiny);
            assert_eq!(Fx64::<32>::MIN.checked_exp2(m), tiny);
            assert_eq!(Fx64::<32>::MIN.checked_exp10(m), tiny);
            assert_eq!(q(-200).checked_exp2(m), tiny);
            assert_eq!(Fx64::<32>::MAX.checked_exp(m), None);
            assert_eq!(Fx64::<32>::MAX.checked_exp2(m), None);
            assert_eq!(Fx64::<32>::MAX.checked_exp10(m), None);
        }
        // 2^-33 is half a step, exactly: the argument is an integer, so the
        // power is rounded once.
        let half_step = q(-33);
        assert_eq!(
            half_step.checked_exp2(NearestTiesEven).map(Fx64::raw),
            Some(0)
        );
        assert_eq!(
            half_step.checked_exp2(NearestTiesAway).map(Fx64::raw),
            Some(1)
        );
        assert_eq!(half_step.checked_exp2(Floor).map(Fx64::raw), Some(0));
        // Beside zero in the finest format, e^x exceeds 1 + x by less than
        // the allowance: Floor steps outward, within the bound.
        let one = 1i64 << 62;
        let x = Fx64::<62>::from_raw(1);
        assert_eq!(x.checked_exp(Floor).map(Fx64::raw), Some(one));
        assert_eq!(x.checked_exp(Ceil).map(Fx64::raw), Some(one + 2));
        assert_eq!(x.checked_exp(NearestTiesEven).map(Fx64::raw), Some(one + 1));
    }

    #[test]
    fn log_exact_points_and_ends() {
        use Rounding::*;
        let q = |i: i64| Fx64::<32>::from_raw(i << 32);
        for m in [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ] {
            assert_eq!(Fx64::<32>::ONE.checked_ln(m), Some(Fx64::ZERO));
            assert_eq!(q(1 << 30).checked_log2(m), Some(q(30)));
            assert_eq!(Fx64::<32>::from_raw(1).checked_log2(m), Some(q(-32)));
            assert_eq!(q(1_000_000_000).checked_log10(m), Some(q(9)));
            assert_eq!(Fx64::<62>::from_raw(1).checked_log2(m), None); // -62
            for x in [Fx64::<32>::ZERO, q(-1), Fx64::MIN] {
                assert_eq!(x.checked_ln(m), None);
                assert_eq!(x.checked_log2(m), None);
                assert_eq!(x.checked_log10(m), None);
            }
        }
        // ln of the smallest value of Fx64<62> is about -42.98: outside the
        // range of the format, which ends at -2.
        assert_eq!(Fx64::<62>::from_raw(1).checked_ln(Floor), None);
        assert_eq!(Fx64::<62>::from_raw(1).checked_ln(Ceil), None);
    }

    #[test]
    fn sqrt_known_values() {
        // Columns as MODES. Fx64<32>: sqrt(2) = 6074000999.95 steps,
        // sqrt(3) = 7439101573.74.
        for (raw, want) in [
            (0i64, [0i64; 6]),
            (1 << 32, [1 << 32; 6]),
            (4 << 32, [2 << 32; 6]),
            (1 << 30, [1 << 31; 6]),
            (
                2 << 32,
                [
                    6_074_000_999,
                    6_074_001_000,
                    6_074_000_999,
                    6_074_001_000,
                    6_074_001_000,
                    6_074_001_000,
                ],
            ),
            (
                3 << 32,
                [
                    7_439_101_573,
                    7_439_101_574,
                    7_439_101_573,
                    7_439_101_574,
                    7_439_101_574,
                    7_439_101_574,
                ],
            ),
            // One raw step: sqrt(2^-32) = 2^-16 exactly.
            (1, [65_536; 6]),
            // sqrt(2^31 - 2^-32) = 46340.95: 199032864766430.25 steps.
            (
                i64::MAX,
                [
                    199_032_864_766_430,
                    199_032_864_766_431,
                    199_032_864_766_430,
                    199_032_864_766_430,
                    199_032_864_766_430,
                    199_032_864_766_430,
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Q32::from_raw(raw).checked_sqrt(mode),
                    Some(Q32::from_raw(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for mode in MODES {
            assert_eq!(Q32::from_raw(-1).checked_sqrt(mode), None);
            assert_eq!(Q32::MIN.checked_sqrt(mode), None);
            // Fx64<0> is the integer square root; Fx64<62> has the widest
            // radicand.
            assert_eq!(
                Fx64::<0>::from_raw(144).checked_sqrt(mode).map(Fx64::raw),
                Some(12)
            );
            assert_eq!(Fx64::<62>::ONE.checked_sqrt(mode), Some(Fx64::<62>::ONE));
        }
        // sqrt(2^63 - 1) = 3037000499.98, and the largest result:
        // sqrt(2 - 2^-62) in Fx64<62> = 6521908912666391105.5000000001 steps.
        // Columns as MODES.
        let top0 = [
            3_037_000_499i64,
            3_037_000_500,
            3_037_000_499,
            3_037_000_500,
            3_037_000_500,
            3_037_000_500,
        ];
        let top62 = [
            6_521_908_912_666_391_105i64,
            6_521_908_912_666_391_106,
            6_521_908_912_666_391_105,
            6_521_908_912_666_391_106,
            6_521_908_912_666_391_106,
            6_521_908_912_666_391_106,
        ];
        for (k, mode) in MODES.into_iter().enumerate() {
            assert_eq!(
                Fx64::<0>::MAX.checked_sqrt(mode).map(Fx64::raw),
                top0.get(k).copied(),
                "{mode:?}"
            );
            assert_eq!(
                Fx64::<62>::MAX.checked_sqrt(mode).map(Fx64::raw),
                top62.get(k).copied(),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn recip_known_values() {
        // Columns as MODES. Fx64<32>: 1/3 = 1431655765.33 steps.
        for (raw, want) in [
            (1i64 << 32, [1i64 << 32; 6]),
            (2 << 32, [1 << 31; 6]),
            (1 << 31, [2 << 32; 6]),
            (-(1 << 32), [-(1 << 32); 6]),
            (
                3 << 32,
                [
                    1_431_655_765,
                    1_431_655_766,
                    1_431_655_765,
                    1_431_655_765,
                    1_431_655_765,
                    1_431_655_765,
                ],
            ),
            (
                -(3 << 32),
                [
                    -1_431_655_766,
                    -1_431_655_765,
                    -1_431_655_765,
                    -1_431_655_765,
                    -1_431_655_765,
                    -1_431_655_765,
                ],
            ),
            // 2^64 / 3 = 6148914691236517205.33: the largest result of a
            // positive raw value.
            (
                3,
                [
                    6_148_914_691_236_517_205,
                    6_148_914_691_236_517_206,
                    6_148_914_691_236_517_205,
                    6_148_914_691_236_517_205,
                    6_148_914_691_236_517_205,
                    6_148_914_691_236_517_205,
                ],
            ),
            // 2^64 / MAX = 2.0000000000000000002.
            (i64::MAX, [2, 3, 2, 2, 2, 2]),
            // 2^64 / MIN = -2 exactly.
            (i64::MIN, [-2; 6]),
            // 2^64 / -2 = -2^63: the smallest value, exactly.
            (-2, [i64::MIN; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    Q32::from_raw(raw).checked_recip(mode),
                    Some(Q32::from_raw(want)),
                    "{raw} {mode:?}"
                );
            }
        }
        for (k, mode) in MODES.into_iter().enumerate() {
            assert_eq!(Q32::ZERO.checked_recip(mode), None);
            // 2^64 and 2^63 are out of range; so is -2^64.
            assert_eq!(Q32::from_raw(1).checked_recip(mode), None);
            assert_eq!(Q32::from_raw(2).checked_recip(mode), None);
            assert_eq!(Q32::from_raw(-1).checked_recip(mode), None);
            // Ties, with one fractional bit: 4 / 8 is half a step.
            let half = |raw: i64| Fx64::<1>::from_raw(raw).checked_recip(mode).map(Fx64::raw);
            assert_eq!(half(8), [0, 1, 0, 1, 0, 1].get(k).copied(), "{mode:?}");
            assert_eq!(half(-8), [-1, 0, 0, -1, 0, 0].get(k).copied(), "{mode:?}");
            // Fx64<0>: 1 / 3 is 0 or 1 by rounding.
            let third = Fx64::<0>::from_raw(3).checked_recip(mode).map(Fx64::raw);
            assert_eq!(third, [0, 1, 0, 0, 0, 0].get(k).copied(), "{mode:?}");
            assert_eq!(Fx64::<0>::ONE.checked_recip(mode), Some(Fx64::ONE));
            // Fx64<62>, the widest numerator, 2^124: 1 / 1 = 1; 1 / 0.5 = 2
            // is out of range and 1 / -0.5 = -2 is MIN.
            assert_eq!(Fx64::<62>::ONE.checked_recip(mode), Some(Fx64::ONE));
            assert_eq!(Fx64::<62>::from_raw(1 << 61).checked_recip(mode), None);
            assert_eq!(
                Fx64::<62>::from_raw(-(1 << 61)).checked_recip(mode),
                Some(Fx64::MIN)
            );
            // 2^124 / (2^63 - 1) = 2305843009213693952.25.
            assert_eq!(
                Fx64::<62>::MAX.checked_recip(mode).map(Fx64::raw),
                [0i64, 1, 0, 0, 0, 0]
                    .get(k)
                    .map(|up| 2_305_843_009_213_693_952 + up),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn hypot_known_values() {
        let q = |i: i64| Q32::from_raw(i << 32);
        let raw = Q32::from_raw;
        // The largest leg whose doubled square has a root below 2^63:
        // sqrt(2) * 6521908912666391106 = 9223372036854775807.4.
        let edge = raw(6_521_908_912_666_391_106);
        for (k, mode) in MODES.into_iter().enumerate() {
            for (a, b) in [(3, 4), (-3, 4), (3, -4), (-3, -4), (4, 3)] {
                assert_eq!(q(a).checked_hypot(q(b), mode), Some(q(5)), "{mode:?}");
            }
            assert_eq!(q(0).checked_hypot(q(0), mode), Some(q(0)));
            assert_eq!(q(-7).checked_hypot(q(0), mode), Some(q(7)));
            assert_eq!(Q32::MAX.checked_hypot(q(0), mode), Some(Q32::MAX));
            // The magnitude of MIN is 2^63: out of range, alone or not.
            assert_eq!(Q32::MIN.checked_hypot(q(0), mode), None);
            assert_eq!(q(0).checked_hypot(Q32::MIN, mode), None);
            assert_eq!(Q32::MIN.checked_hypot(Q32::MIN, mode), None);
            assert_eq!(Q32::MAX.checked_hypot(Q32::MAX, mode), None);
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
                    Fx64::<62>::from_raw(a)
                        .checked_hypot(Fx64::from_raw(b), mode)
                        .map(Fx64::raw),
                    want.map(Fx64::raw)
                );
            }
            // The check is on the rounded result: a length just above MAX
            // fits when rounded down. sqrt(MAX^2 + 1) = MAX + 5e-20.
            let down = matches!(mode, Floor | Trunc);
            assert_eq!(
                Q32::MAX.checked_hypot(raw(1), mode),
                (mode != Ceil).then_some(Q32::MAX),
                "{mode:?}"
            );
            assert_eq!(
                edge.checked_hypot(edge, mode),
                down.then_some(Q32::MAX),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn mul_to_formats() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 1.5 (40 bits) * 1.25 (20 bits) -> 32 bits: 1.875.
            let (x, y) = (Fx64::<40>::from_raw(3 << 39), Fx64::<20>::from_raw(5 << 18));
            let p: Option<Fx64<32>> = x.checked_mul_to(y, mode);
            assert_eq!(p, Some(Fx64::from_raw(15 << 29)));
            // The same format in and out is checked_mul.
            for (a, b) in [
                (3i64 << 31, 5i64 << 30),
                (-7, 1 << 31),
                (i64::MAX, 1 << 32),
                (i64::MIN, -1 << 32),
                (i64::MAX, i64::MAX),
            ] {
                let (a, b) = (Q32::from_raw(a), Q32::from_raw(b));
                assert_eq!(a.checked_mul_to::<32, 32>(b, mode), a.checked_mul(b, mode));
                assert_eq!(
                    a.saturating_mul_to::<32, 32>(b, mode),
                    a.saturating_mul(b, mode)
                );
            }
            // 0.75 (2 bits) * 0.625 (3 bits) = 15/32: 7.5 steps of 4 bits,
            // 0.47 of an integer, exact on 5 bits and on 7.
            let mul = |a: i64, b: i64| {
                let (a, b) = (Fx64::<2>::from_raw(a), Fx64::<3>::from_raw(b));
                (
                    a.checked_mul_to::<3, 4>(b, mode).map(Fx64::raw),
                    a.checked_mul_to::<3, 0>(b, mode).map(Fx64::raw),
                    a.checked_mul_to::<3, 5>(b, mode).map(Fx64::raw),
                    a.checked_mul_to::<3, 7>(b, mode).map(Fx64::raw),
                )
            };
            assert_eq!(
                mul(3, 5),
                (
                    at([7, 8, 7, 8, 8, 8]),
                    at([0, 1, 0, 0, 0, 0]),
                    Some(15),
                    Some(60)
                ),
                "{mode:?}"
            );
            assert_eq!(
                mul(-3, 5),
                (
                    at([-8, -7, -7, -8, -8, -7]),
                    at([-1, 0, 0, 0, 0, 0]),
                    Some(-15),
                    Some(-60)
                ),
                "{mode:?}"
            );
            assert_eq!(mul(3, -5), mul(-3, 5));
            assert_eq!(mul(-3, -5), mul(3, 5));
            // The widest shift down, 124 bits: 1 * 1, and -2 * -2 = 4.
            let one = Fx64::<62>::ONE;
            assert_eq!(one.checked_mul_to::<62, 0>(one, mode), Some(Fx64::ONE));
            let min = Fx64::<62>::MIN;
            assert_eq!(
                min.checked_mul_to::<62, 0>(min, mode),
                Some(Fx64::from_raw(4))
            );
            // 1.5 * 0.5 on 124 bits is 0.75 of an integer.
            let p: Option<Fx64<0>> =
                Fx64::<62>::from_raw(3 << 61).checked_mul_to(Fx64::<62>::from_raw(1 << 61), mode);
            assert_eq!(p.map(Fx64::raw), at([0, 1, 0, 1, 1, 1]), "{mode:?}");
            // The widest shift up, 62 bits: integers into Fx64<62>.
            let int = Fx64::<0>::from_raw;
            assert_eq!(
                int(1).checked_mul_to::<0, 62>(int(1), mode),
                Some(Fx64::ONE)
            );
            assert_eq!(
                int(-1).checked_mul_to::<0, 62>(int(1), mode),
                Some(Fx64::from_raw(-1 << 62))
            );
        }
    }

    #[test]
    fn mul_to_range() {
        let int = Fx64::<0>::from_raw;
        for mode in MODES {
            // Fx64<62>: -2 * -2 = 4 does not fit, 2 * -(2 - step) does.
            let (min, max) = (Fx64::<62>::MIN, Fx64::<62>::MAX);
            assert_eq!(min.checked_mul_to::<62, 62>(min, mode), None);
            assert_eq!(min.saturating_mul_to::<62, 62>(min, mode), Fx64::MAX);
            assert_eq!(min.checked_mul_to::<62, 62>(max, mode), None);
            assert_eq!(min.saturating_mul_to::<62, 62>(max, mode), Fx64::MIN);
            // Scaling up a product that already left 64 bits, of each sign.
            assert_eq!(int(i64::MAX).checked_mul_to::<0, 1>(int(2), mode), None);
            assert_eq!(
                int(i64::MAX).saturating_mul_to::<0, 1>(int(2), mode),
                Fx64::MAX
            );
            assert_eq!(int(i64::MIN).checked_mul_to::<0, 1>(int(2), mode), None);
            assert_eq!(
                int(i64::MIN).saturating_mul_to::<0, 1>(int(2), mode),
                Fx64::MIN
            );
            assert_eq!(
                int(i64::MIN).saturating_mul_to::<0, 62>(int(-1), mode),
                Fx64::MAX
            );
            // ... and one that leaves by the scaling: 2^62 doubled is 2^63,
            // -2^62 doubled is MIN; 2^50 on 62 more bits is far out.
            assert_eq!(int(1 << 62).checked_mul_to::<0, 1>(int(1), mode), None);
            assert_eq!(
                int(1 << 62).saturating_mul_to::<0, 1>(int(1), mode),
                Fx64::MAX
            );
            assert_eq!(
                int(-1 << 62).checked_mul_to::<0, 1>(int(1), mode),
                Some(Fx64::MIN)
            );
            assert_eq!(
                int(1 << 40).checked_mul_to::<0, 62>(int(1 << 10), mode),
                None
            );
            assert_eq!(
                int(1 << 40).saturating_mul_to::<0, 62>(int(-1 << 10), mode),
                Fx64::MIN
            );
            // The product of the two ends, 2^126, shifted down by 63: 2^63.
            // Beside it, -2^63 * (2^63 - 1) gives -(2^63 - 1) exactly.
            let end = Fx64::<62>::MIN;
            assert_eq!(
                end.checked_mul_to::<1, 0>(Fx64::<1>::MIN, mode),
                None,
                "{mode:?}"
            );
            assert_eq!(
                end.checked_mul_to::<1, 0>(Fx64::<1>::MAX, mode)
                    .map(Fx64::raw),
                Some(i64::MIN + 1),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn div_to_formats() {
        for (k, mode) in MODES.into_iter().enumerate() {
            let at = |t: [i64; 6]| t.get(k).copied();
            // 300 (20 bits) / 8 (40 bits) -> 32 bits: 37.5.
            let (x, y) = (
                Fx64::<20>::from_raw(300 << 20),
                Fx64::<40>::from_raw(8 << 40),
            );
            let q: Option<Fx64<32>> = x.checked_div_to(y, mode);
            assert_eq!(q, Some(Fx64::from_raw(75 << 31)));
            // The same format in and out is checked_div.
            for (a, b) in [
                (1i64 << 32, 3i64 << 32),
                (-1 << 32, 3 << 32),
                (1 << 32, 1),
                (i64::MIN, -1 << 32),
                (i64::MIN, i64::MIN),
                (i64::MAX, -7),
                (5, 0),
            ] {
                let (a, b) = (Q32::from_raw(a), Q32::from_raw(b));
                assert_eq!(a.checked_div_to::<32, 32>(b, mode), a.checked_div(b, mode));
                assert_eq!(
                    a.saturating_div_to::<32, 32>(b, mode),
                    a.saturating_div(b, mode)
                );
            }
            // A zero divisor, on each path.
            assert_eq!(Q32::ONE.checked_div_to::<0, 62>(Fx64::ZERO, mode), None);
            assert_eq!(Q32::ONE.saturating_div_to::<0, 62>(Fx64::ZERO, mode), None);
            assert_eq!(Q32::ONE.checked_div_to::<0, 0>(Fx64::ZERO, mode), None);
            assert_eq!(Q32::ONE.saturating_div_to::<0, 0>(Fx64::ZERO, mode), None);

            // Scaling up. Integers: 1 / 2 and 3 / -2 are ties.
            let int = Fx64::<0>::from_raw;
            let div0 = |a: i64, b: i64| int(a).checked_div_to::<0, 0>(int(b), mode).map(Fx64::raw);
            assert_eq!(div0(1, 2), at([0, 1, 0, 1, 0, 1]), "{mode:?}");
            assert_eq!(div0(-1, 2), at([-1, 0, 0, -1, 0, 0]), "{mode:?}");
            assert_eq!(div0(3, -2), at(R_M1_5), "{mode:?}");
            assert_eq!(div0(-3, -2), at(R_1_5), "{mode:?}");
            // 1 / 3 into 32 bits (1431655765.33) and into 62
            // (1537228672809129301.33).
            assert_eq!(
                int(1).checked_div_to::<0, 32>(int(3), mode).map(Fx64::raw),
                at([0, 1, 0, 0, 0, 0]).map(|up| 1_431_655_765 + up)
            );
            assert_eq!(
                int(-1).checked_div_to::<0, 62>(int(3), mode).map(Fx64::raw),
                at([-1, 0, 0, 0, 0, 0]).map(|up| -1_537_228_672_809_129_301 + up)
            );
            // The widest scaling up, by 2^124: an integer by a value near 2
            // of Fx64<62>. 2^124 / (2^63 - 1) = 2305843009213693952.25, and
            // twice that is 4611686018427387904.5000000000000000005.
            let near2 = Fx64::<62>::MAX;
            assert_eq!(
                int(1).checked_div_to::<62, 62>(near2, mode).map(Fx64::raw),
                at([0, 1, 0, 0, 0, 0]).map(|up| 2_305_843_009_213_693_952 + up)
            );
            assert_eq!(
                int(-2).checked_div_to::<62, 62>(near2, mode).map(Fx64::raw),
                at([-1, 0, 0, -1, -1, -1]).map(|up| -4_611_686_018_427_387_904 + up)
            );

            // Scaling down: the divisor is b * 2^k, beyond 64 bits. With
            // k = 2, by 1: 10 / 4 = 2.5, 9 / 4 = 2.25, 6 / 4 = 1.5.
            let down = |a: i64, b: i64| {
                Fx64::<2>::from_raw(a)
                    .checked_div_to::<0, 0>(int(b), mode)
                    .map(Fx64::raw)
            };
            assert_eq!(down(10, 1), at(R_2_5), "{mode:?}");
            assert_eq!(down(-10, 1), at(R_M2_5), "{mode:?}");
            assert_eq!(down(10, -1), at(R_M2_5), "{mode:?}");
            assert_eq!(down(-10, -1), at(R_2_5), "{mode:?}");
            assert_eq!(down(9, 1), at(R_2_25), "{mode:?}");
            assert_eq!(down(-9, 1), at(R_M2_25), "{mode:?}");
            assert_eq!(down(6, 1), at(R_1_5), "{mode:?}");
            assert_eq!(down(6, -1), at(R_M1_5), "{mode:?}");
            // By 3: 30 / 12 = 2.5 is a tie that the two remainders give
            // together; 29 / 12 = 2.42, 31 / 12 = 2.58 and 32 / 12 = 2.67
            // lie beside it; 24 / 12 is exact; 20 / 28 = 0.71.
            assert_eq!(down(30, 3), at(R_2_5), "{mode:?}");
            assert_eq!(down(-30, 3), at(R_M2_5), "{mode:?}");
            assert_eq!(down(29, 3), at([2, 3, 2, 2, 2, 2]), "{mode:?}");
            assert_eq!(down(31, 3), at([2, 3, 2, 3, 3, 3]), "{mode:?}");
            assert_eq!(down(32, -3), at([-3, -2, -2, -3, -3, -3]), "{mode:?}");
            assert_eq!(down(24, 3), Some(2), "{mode:?}");
            assert_eq!(down(-24, 3), Some(-2), "{mode:?}");
            assert_eq!(down(20, 7), at([0, 1, 0, 1, 1, 1]), "{mode:?}");
            assert_eq!(down(0, -7), Some(0), "{mode:?}");
            // The widest scaling down, by 2^62: Fx64<62> by an integer into
            // integers. 1 / 2 is a tie; -2 / 1; -2 / -2^63 = 2^-62;
            // (2 - step) / -2^63 is just below zero.
            let wide = |a: Fx64<62>, b: i64| a.checked_div_to::<0, 0>(int(b), mode).map(Fx64::raw);
            assert_eq!(wide(Fx64::ONE, 2), at([0, 1, 0, 1, 0, 1]), "{mode:?}");
            assert_eq!(wide(Fx64::MIN, 1), Some(-2), "{mode:?}");
            assert_eq!(
                wide(Fx64::MIN, i64::MIN),
                at([0, 1, 0, 0, 0, 0]),
                "{mode:?}"
            );
            assert_eq!(
                wide(Fx64::MAX, i64::MIN),
                at([-1, 0, 0, 0, 0, 0]),
                "{mode:?}"
            );
            // (2 - step) / 1 = 1.99..., and by -1.
            assert_eq!(wide(Fx64::MAX, 1), at([1, 2, 1, 2, 2, 2]), "{mode:?}");
            assert_eq!(
                wide(Fx64::MAX, -1),
                at([-2, -1, -1, -2, -2, -2]),
                "{mode:?}"
            );
            // The saturating form has the same value: nothing leaves the
            // range when scaling down.
            assert_eq!(
                Fx64::<62>::MAX
                    .saturating_div_to::<0, 0>(int(-1), mode)
                    .map(Fx64::raw),
                wide(Fx64::MAX, -1)
            );
        }
    }

    #[test]
    fn div_to_range() {
        let int = Fx64::<0>::from_raw;
        let (near2, min2) = (Fx64::<62>::MAX, Fx64::<62>::MIN);
        for mode in MODES {
            // Scaling up by 2^124, over a value near 2. 4 * 2^124 / (2^63 -
            // 1) is just above 2^63; 7 * 2^124 still fits 127 bits; 8 * 2^124
            // is 2^127 and beyond the working, like every larger numerator.
            for a in [4, 7, 8, 9, 16, 1 << 40, i64::MAX] {
                let q: Option<Fx64<62>> = int(a).checked_div_to(near2, mode);
                assert_eq!(q, None, "{a} {mode:?}");
                let q: Option<Fx64<62>> = int(a).saturating_div_to(near2, mode);
                assert_eq!(q, Some(Fx64::MAX), "{a} {mode:?}");
                let q: Option<Fx64<62>> = int(-a).saturating_div_to(near2, mode);
                assert_eq!(q, Some(Fx64::MIN), "-{a} {mode:?}");
                let q: Option<Fx64<62>> = int(a).saturating_div_to(min2, mode);
                assert_eq!(q, Some(Fx64::MIN), "{a} / -2 {mode:?}");
                let q: Option<Fx64<62>> = int(-a).saturating_div_to(min2, mode);
                assert_eq!(q, Some(Fx64::MAX), "-{a} / -2 {mode:?}");
                let q: Option<Fx64<62>> = int(-a).checked_div_to(min2, mode);
                assert_eq!(q, None, "-{a} / -2 {mode:?}");
            }
            // -4 * 2^124 / 2^63 is -2^63 exactly: the smallest value.
            let q: Option<Fx64<62>> = int(4).checked_div_to(min2, mode);
            assert_eq!(q, Some(Fx64::MIN), "{mode:?}");
            let q: Option<Fx64<62>> = int(i64::MIN).saturating_div_to(min2, mode);
            assert_eq!(q, Some(Fx64::MAX), "{mode:?}");
            let q: Option<Fx64<62>> = int(i64::MIN).saturating_div_to(near2, mode);
            assert_eq!(q, Some(Fx64::MIN), "{mode:?}");
            // Scaling up by 2^63, where every numerator fits: 2^63 * 2^63 /
            // 2^63, of each sign.
            let end = Fx64::<1>::MIN;
            assert_eq!(int(i64::MIN).checked_div_to::<1, 62>(end, mode), None);
            assert_eq!(
                int(i64::MAX).checked_div_to::<1, 62>(end, mode),
                Some(Fx64::from_raw(-i64::MAX))
            );
            assert_eq!(
                int(i64::MIN).checked_div_to::<1, 62>(Fx64::<1>::from_raw(i64::MAX), mode),
                None
            );
            // ... and by 2^64, where the largest magnitude does not.
            let end = Fx64::<2>::MIN;
            assert_eq!(int(i64::MIN).checked_div_to::<2, 62>(end, mode), None);
            assert_eq!(
                int(i64::MIN).saturating_div_to::<2, 62>(end, mode),
                Some(Fx64::MAX)
            );
            assert_eq!(
                int(i64::MAX).saturating_div_to::<2, 62>(end, mode),
                Some(Fx64::MIN)
            );
            assert_eq!(
                int(1 << 62).checked_div_to::<2, 62>(end, mode),
                Some(Fx64::MIN)
            );
            // MIN / -1 in any format, and MIN / 1.
            let q: Option<Q32> = Q32::MIN.checked_div_to(Fx64::<20>::from_raw(-1 << 20), mode);
            assert_eq!(q, None);
            let q: Option<Q32> = Q32::MIN.saturating_div_to(Fx64::<20>::from_raw(-1 << 20), mode);
            assert_eq!(q, Some(Q32::MAX));
            let q: Option<Q32> = Q32::MIN.checked_div_to(Fx64::<20>::ONE, mode);
            assert_eq!(q, Some(Q32::MIN));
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
        // Fx64<32>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((6_442_450_944, 41), 71_236_321_049_161_692, false),
            ((-6_442_450_944, 41), -71_236_321_049_161_693, true),
            ((6_442_450_944, -41), 258, true),
            ((-6_442_450_944, -41), -259, false),
            ((4_294_967_725, 100_000_000), 93_515_086_469_774, false),
            ((4_294_966_866, 100_000_000), 192_719, true),
            ((15_891_378_995, 23), 50_303_651_892_554_211_349_921, false),
            ((15_891_378_995, 24), 186_123_512_000_108_135_665_050, true),
            (
                (-15_891_378_996, 23),
                -50_303_651_965_359_975_701_375,
                false,
            ),
            ((1_288_490_188, 60), 0, false),
            ((1_288_490_188, 80), 0, false),
            ((4_294_967_297, 2_147_483_647), 7_081_203_935, true),
            ((4_294_967_295, -2_147_483_648), 7_081_203_938, false),
            ((9_223_372_036_854_775_807, -3), 0, false),
        ];
        known2("powi Fx64<32>", rows, |r, n, m| {
            Fx64::<32>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Fx64::raw)
        });
        // Fx64<62>
        let rows: &[((i64, i64), i128, bool)] = &[
            (
                (5_072_854_620_270_126_694, 7),
                8_986_871_403_940_365_911,
                true,
            ),
            (
                (5_072_854_620_270_126_694, 8),
                9_885_558_544_334_402_502,
                false,
            ),
            (
                (-5_072_854_620_270_126_695, 7),
                -8_986_871_403_940_365_925,
                true,
            ),
            ((3_228_180_212_899_171_532, 100), 1_491, true),
            ((3_228_180_212_899_171_532, 200), 0, false),
            (
                (4_611_686_018_427_387_905, 1_000_003),
                4_611_686_018_428_387_907,
                false,
            ),
            (
                (4_611_686_018_427_387_903, -1_000_003),
                4_611_686_018_428_387_907,
                false,
            ),
            (
                (4_611_686_018_427_400_249, 2_147_483_647),
                4_611_712_529_189_209_777,
                false,
            ),
            ((3, 2), 0, false),
            (
                (3, -1),
                7_089_215_977_519_551_322_153_637_654_828_504_405,
                false,
            ),
        ];
        known2("powi Fx64<62>", rows, |r, n, m| {
            Fx64::<62>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Fx64::raw)
        });
        // Fx64<1>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((3, 105), 6_174_647_883_816_081_417, true),
            ((3, 107), 13_892_957_738_586_183_190, false),
            ((-3, 105), -6_174_647_883_816_081_418, false),
            ((5, 47), 10_097_419_586_828_951_109, false),
            ((5, 48), 25_243_548_967_072_377_773, false),
        ];
        known2("powi Fx64<1>", rows, |r, n, m| {
            Fx64::<1>::from_raw(r)
                .checked_powi(n as i32, m)
                .map(Fx64::raw)
        });
    }

    #[test]
    fn pow_known_values() {
        // Fx64<32>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((8_589_934_592, 2_147_483_648), 6_074_000_999, true),
            ((12_884_901_888, 2_147_483_648), 7_439_101_573, true),
            ((42_949_672_960, 1_073_741_824), 7_637_651_909, false),
            ((2_147_483_648, 2_147_483_648), 3_037_000_499, true),
            ((8_589_934_592, -2_147_483_648), 3_037_000_499, true),
            ((6_442_450_944, 87_187_836_108), 16_129_184_880_929, true),
            (
                (6_442_450_944, 229_780_750_336),
                11_319_890_366_751_833_714,
                false,
            ),
            ((6_442_450_944, -233_216_724_173), 1, false),
            (
                (30_064_771_072, 47_287_589_928),
                8_659_429_516_308_435_014,
                true,
            ),
            (
                (30_064_771_072, 47_674_136_985),
                10_316_873_495_262_188_224,
                true,
            ),
            ((4_294_967, 14_173_392_076), 0, true),
            ((4_294_967, 15_891_378_995), 0, false),
            (
                (4_294_967_297, 4_294_967_298_147_483_648),
                5_420_969_016,
                false,
            ),
            (
                (4_294_967_295, -4_294_967_298_147_483_648),
                5_420_969_016,
                false,
            ),
            (
                (9_223_372_036_854_775_807, 4_252_017_623),
                7_439_957_044_279_829_507,
                true,
            ),
            (
                (9_223_372_036_854_775_807, 4_294_967_725),
                9_223_391_832_733_234_824,
                true,
            ),
            ((3, 2_147_483_648), 113_511, true),
            ((3, -133_143_987), 8_256_402_559, true),
        ];
        known2("pow Fx64<32>", rows, |r, e, m| {
            Fx64::<32>::from_raw(r)
                .checked_pow(Fx64::from_raw(e), m)
                .map(Fx64::raw)
        });
        // Fx64<62>
        let rows: &[((i64, i64), i128, bool)] = &[
            (
                (6_917_529_027_641_081_856, 2_305_843_009_213_693_952),
                5_648_138_799_537_240_564,
                false,
            ),
            (
                (6_917_529_027_641_081_856, 7_839_866_231_326_559_436),
                9_187_870_631_856_891_698,
                false,
            ),
            (
                (6_917_529_027_641_081_856, 7_885_983_091_510_833_315),
                9_225_199_868_821_046_422,
                false,
            ),
            (
                (1_383_505_805_528_216_371, 8_762_203_435_012_037_017),
                468_155_484_035_668_537,
                false,
            ),
            (
                (1_383_505_805_528_216_371, -2_305_843_009_213_693_952),
                8_419_748_201_412_885_080,
                true,
            ),
            (
                (4_611_686_018_427_387_905, 7_839_866_231_326_559_436),
                4_611_686_018_427_387_905,
                true,
            ),
            (
                (4_611_686_018_427_387_903, -5_995_191_823_955_604_276),
                4_611_686_018_427_387_905,
                false,
            ),
            ((3, 1_152_921_504_606_846_976), 130_970_990_521_293, false),
            ((3, 4_611_686_018_427_387), 4_422_552_454_990_678_131, true),
        ];
        known2("pow Fx64<62>", rows, |r, e, m| {
            Fx64::<62>::from_raw(r)
                .checked_pow(Fx64::from_raw(e), m)
                .map(Fx64::raw)
        });
        // Fx64<1>
        let rows: &[((i64, i64), i128, bool)] = &[
            ((3, 211), 7_562_368_328_352_674_117, false),
            ((3, 211), 7_562_368_328_352_674_117, false),
            ((5, 95), 15_965_422_192_387_909_549, true),
            ((5, 97), 39_913_555_480_969_773_873, true),
            ((1_099_511_627_776, 3), 815_238_614_083_298_888, false),
            (
                (1_099_511_627_776, 5),
                448_182_167_798_289_119_349_855_505_819,
                true,
            ),
        ];
        known2("pow Fx64<1>", rows, |r, e, m| {
            Fx64::<1>::from_raw(r)
                .checked_pow(Fx64::from_raw(e), m)
                .map(Fx64::raw)
        });
    }

    #[test]
    fn saturating_forms_clamp_on_the_side_of_the_true_result() {
        type X = Fx64<16>;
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
        assert_eq!(X::ONE.saturating_rescale::<24>(Floor), Fx64::<24>::ONE);
        // Out of range, the bound has the sign of the true result.
        assert_eq!(X::saturating_from_int(i64::MAX), X::MAX);
        assert_eq!(X::saturating_from_int(i64::MIN), X::MIN);
        assert_eq!(X::MAX.saturating_mul_int(2), X::MAX);
        assert_eq!(X::MAX.saturating_mul_int(-2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(2), X::MIN);
        assert_eq!(X::MIN.saturating_mul_int(-1), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MAX, X::ONE]), X::MAX);
        assert_eq!(X::saturating_sum(&[X::MIN, X::from_raw(-1)]), X::MIN);
        assert_eq!(X::MAX.saturating_rescale::<24>(Floor), Fx64::<24>::MAX);
        assert_eq!(X::MIN.saturating_rescale::<24>(Floor), Fx64::<24>::MIN);
        assert_eq!(X::MAX.saturating_to_fx32(), Fx32::<16>::MAX);
        assert_eq!(X::MIN.saturating_to_fx32(), Fx32::<16>::MIN);
        assert_eq!(
            X::from_raw(-7).saturating_to_fx32(),
            Fx32::<16>::from_raw(-7)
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
        type X = Fx64<16>;
        type Y = Fx64<62>;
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
        type X = Fx64<3>;
        type Y = Fx64<5>;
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
