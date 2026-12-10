use crate::exp64::{fx_exp, fx_exp2, fx_exp10};
use crate::log64::{fx_ln, fx_log2, fx_log10};
use crate::pow64::{fx_pow, fx_powi};
use crate::{
    Dec64, Fx32, Rounding,
    convert::{div_round, div_round_wide_run, shr_round},
    int128::{fit_i64, sat_i64, shr_round_wide},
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
}
