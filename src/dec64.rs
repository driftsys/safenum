use core::fmt;

use crate::{
    Dec32, Fx64, ParseDecError, Rounding,
    convert::{Divisor, div_nz, div_round, div_round_by, div_round_wide_by, div_round_wide_run},
    int128::{fit_i64, round_magnitude_wide, sat_i64, sqrt_round_wide},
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
}
