use crate::{
    Dec64, Fx32, Rounding,
    convert::{at, div_round, div_round_wide_run, shr_round},
    int128::{
        fit_i64, interp_product, interp_round_run, interp_round_wide, sat_i64, shr_round_wide,
    },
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
/// 128-bit integers and are rounded once. The mathematical functions
/// (square root, exponentials, ...) exist for the 32-bit types only.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
        let () = Self::SCALE_OK;
        shr_round(self.0, F, mode)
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
}
