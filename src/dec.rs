use core::fmt;

use crate::{
    Fx32, Rounding,
    convert::{div_round, div_round_pos, sat_i32},
};

/// Exact decimal on 32 bits: `value = raw * 10^-D`, stored in an `i32`.
///
/// `D` is the number of decimal digits and must be at most 9; a larger `D`
/// is a build error as soon as a value is constructed. Example:
/// `Dec32::<2>::from_raw(1234)` is 12.34.
///
/// Addition, subtraction and comparison are exact. There is no general
/// multiplication or division between two decimals: go through [`Fx32`].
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dec32<const D: u32>(pub(crate) i32);

impl<const D: u32> Dec32<D> {
    const SCALE_OK: () = assert!(D <= 9, "Dec32<D>: D must be at most 9");
    /// `10^D`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        10i64.pow(D)
    };
    /// The value 0.
    pub const ZERO: Self = Self::from_raw(0);
    /// The value 1 (`10^D` always fits in an `i32` for `D <= 9`).
    pub const ONE: Self = Self::from_raw(Self::SCALE as i32);
    /// The smallest value, `i32::MIN * 10^-D`.
    pub const MIN: Self = Self::from_raw(i32::MIN);
    /// The largest value, `i32::MAX * 10^-D`.
    pub const MAX: Self = Self::from_raw(i32::MAX);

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
    pub const fn checked_from_int(int: i32) -> Option<Self> {
        // |int| <= 2^31 and SCALE <= 10^9: the product stays below 2^61.
        let wide = (int as i64) * Self::SCALE;
        if wide >= i32::MIN as i64 && wide <= i32::MAX as i64 {
            Some(Self(wide as i32))
        } else {
            None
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

    /// Exact product with an integer, or `None` on overflow.
    #[inline]
    pub const fn checked_mul_int(self, k: i32) -> Option<Self> {
        match self.0.checked_mul(k) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Quotient by an integer, rounded per `mode`. `None` if `k == 0` or if
    /// the result does not fit (only `MIN / -1`).
    pub const fn checked_div_int(self, k: i32, mode: Rounding) -> Option<Self> {
        match div_round(self.0 as i64, k as i64, mode) {
            Some(v) if v >= i32::MIN as i64 && v <= i32::MAX as i64 => Some(Self(v as i32)),
            _ => None,
        }
    }

    /// Round to an integer number of units (for display), per `mode`.
    /// Never fails: the magnitude of the result cannot exceed that of `raw`.
    pub const fn round_to_int(self, mode: Rounding) -> i32 {
        // SCALE >= 1, so the quotient's magnitude is at most |raw|.
        sat_i32(div_round_pos(self.0 as i64, Self::SCALE, mode))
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
    pub const fn checked_rescale<const D2: u32>(self, mode: Rounding) -> Option<Dec32<D2>> {
        let () = Dec32::<D2>::SCALE_OK;
        if D2 >= D {
            // Factor <= 10^9 and |raw| <= 2^31: the product stays below 2^61.
            // The power is a compile-time constant of this instantiation.
            let wide = (self.0 as i64) * const { 10i64.pow(D2.saturating_sub(D)) };
            if wide >= i32::MIN as i64 && wide <= i32::MAX as i64 {
                Some(Dec32(wide as i32))
            } else {
                None
            }
        } else {
            let step = const { 10i64.pow(D.saturating_sub(D2)) };
            let v = div_round_pos(self.0 as i64, step, mode);
            Some(Dec32(sat_i32(v)))
        }
    }

    /// Convert to binary fixed point with `F` fractional bits.
    ///
    /// `F` must be at most 30 (compile-time check). The result is the value
    /// rounded to a multiple of `2^-F` per `mode`, saturating at the `i32`
    /// range. When not saturated, `Floor`/`Trunc` err by less than `2^-F`
    /// and the nearest modes by at most `2^-(F+1)`.
    ///
    /// ```compile_fail
    /// // F = 31 is out of range.
    /// use safenum::{Dec32, Rounding};
    /// let _ = Dec32::<2>::from_raw(1).to_fx::<31>(Rounding::Floor);
    /// ```
    pub const fn to_fx<const F: u32>(self, mode: Rounding) -> Fx32<F> {
        let () = Fx32::<F>::SCALE_OK;
        // |raw| <= 2^31 and F <= 30, so the shift stays within 2^61.
        let num = (self.0 as i64) << F;
        Fx32(sat_i32(div_round_pos(num, Self::SCALE, mode)))
    }
}

impl<const D: u32> Default for Dec32<D> {
    fn default() -> Self {
        Self::ZERO
    }
}

/// Exact decimal text: sign, integer part, and exactly `D` fractional digits
/// (`-12.34`, `0.05`, `7` for `D = 0`). Width, fill and precision flags of
/// the formatter are ignored.
impl<const D: u32> fmt::Display for Dec32<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mag = self.0.unsigned_abs() as u64;
        let scale = Self::SCALE as u64;
        let (int, frac) = (mag / scale, mag % scale);
        let sign = if self.0 < 0 { "-" } else { "" };
        if D == 0 {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{frac:0width$}", width = D as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::format;

    use super::*;
    use crate::Rounding::{Floor, NearestTiesAway, NearestTiesEven, Trunc};

    type D2 = Dec32<2>;
    const fn d2(raw: i32) -> D2 {
        D2::from_raw(raw)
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
        for mode in [Floor, Trunc, NearestTiesAway, NearestTiesEven] {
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
        let one: Fx32<24> = D2::ONE.to_fx(NearestTiesEven);
        assert_eq!(one.raw(), 1 << 24);
        let quarter: Fx32<24> = d2(25).to_fx(Floor);
        assert_eq!(quarter.raw(), 1 << 22);
        let minus_half: Fx32<16> = d2(-50).to_fx(Trunc);
        assert_eq!(minus_half.raw(), -(1 << 15));
        // 0.01 * 2^24 = 167772.16
        assert_eq!(d2(1).to_fx::<24>(Floor).raw(), 167_772);
        assert_eq!(d2(1).to_fx::<24>(NearestTiesEven).raw(), 167_772);
        assert_eq!(d2(-1).to_fx::<24>(Floor).raw(), -167_773);
        assert_eq!(d2(-1).to_fx::<24>(Trunc).raw(), -167_772);
        // 0.1 * 2^8 = 25.6
        assert_eq!(Dec32::<1>::from_raw(1).to_fx::<8>(Floor).raw(), 25);
        assert_eq!(
            Dec32::<1>::from_raw(1).to_fx::<8>(NearestTiesAway).raw(),
            26
        );
        // 0.5 at F = 0 is a tie.
        assert_eq!(Dec32::<1>::from_raw(5).to_fx::<0>(NearestTiesEven).raw(), 0);
        assert_eq!(Dec32::<1>::from_raw(5).to_fx::<0>(NearestTiesAway).raw(), 1);
        assert_eq!(
            Dec32::<1>::from_raw(15).to_fx::<0>(NearestTiesEven).raw(),
            2
        );
        assert_eq!(
            Dec32::<1>::from_raw(-5).to_fx::<0>(NearestTiesAway).raw(),
            -1
        );
    }

    #[test]
    fn to_fx_saturates() {
        // Q8.24 holds [-128, 128).
        assert_eq!(d2(12_799).to_fx::<24>(Floor).raw(), 2_147_315_875);
        assert_eq!(d2(12_800).to_fx::<24>(Floor), Fx32::MAX);
        assert_eq!(d2(-12_800).to_fx::<24>(Floor), Fx32::MIN);
        assert_eq!(d2(-12_801).to_fx::<24>(Floor), Fx32::MIN);
        assert_eq!(D2::MAX.to_fx::<24>(NearestTiesEven), Fx32::MAX);
        assert_eq!(D2::MIN.to_fx::<24>(NearestTiesEven), Fx32::MIN);
        assert_eq!(Dec32::<0>::MAX.to_fx::<30>(Trunc), Fx32::MAX);
        assert_eq!(Dec32::<0>::MIN.to_fx::<30>(Trunc), Fx32::MIN);
        // F = 0, D = 0 never saturates.
        assert_eq!(Dec32::<0>::MAX.to_fx::<0>(Floor), Fx32::MAX);
        assert_eq!(Dec32::<0>::MIN.to_fx::<0>(Floor), Fx32::MIN);
    }

    #[test]
    fn display() {
        assert_eq!(format!("{}", d2(1234)), "12.34");
        assert_eq!(format!("{}", d2(-1234)), "-12.34");
        assert_eq!(format!("{}", d2(5)), "0.05");
        assert_eq!(format!("{}", d2(-5)), "-0.05");
        assert_eq!(format!("{}", d2(0)), "0.00");
        assert_eq!(format!("{}", d2(100)), "1.00");
        assert_eq!(format!("{}", D2::MAX), "21474836.47");
        assert_eq!(format!("{}", D2::MIN), "-21474836.48");
        assert_eq!(format!("{}", Dec32::<0>::from_raw(-7)), "-7");
        assert_eq!(format!("{}", Dec32::<0>::MIN), "-2147483648");
        assert_eq!(format!("{}", Dec32::<9>::from_raw(1)), "0.000000001");
        assert_eq!(format!("{}", Dec32::<9>::MIN), "-2.147483648");
        assert_eq!(format!("{}", Dec32::<9>::MAX), "2.147483647");
        assert_eq!(format!("{}", Dec32::<3>::from_raw(-1_050)), "-1.050");
    }
}
