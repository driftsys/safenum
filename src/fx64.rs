use crate::{
    Dec64, Fx32, Rounding,
    atan64::fx_atan2,
    convert::{div_round, div_round_wide_run, shr_round},
    int128::{fit_i64, sat_i64, shr_round_wide},
    trig64::fx_sin_cos,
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
/// 128-bit integers and are rounded once. The sine, the cosine and the
/// arctangent have their own 64-bit kernels; the other mathematical
/// functions (square root, exponentials, ...) exist for the 32-bit types
/// only.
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
}
