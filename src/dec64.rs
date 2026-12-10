use core::fmt;

use crate::exp64::{dec_exp, dec_exp2, dec_exp10};
use crate::log64::{dec_ln, dec_log2, dec_log10};
use crate::pow64::{dec_pow, dec_powi};
use crate::{
    Dec32, Fx64, ParseDecError, Rounding,
    convert::{Divisor, div_round, div_round_by, div_round_wide_by, div_round_wide_run},
    int128::{fit_i64, sat_i64},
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
}
