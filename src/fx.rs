use crate::{
    Dec32, Rounding,
    convert::{div_round, sat_i32},
};

/// Binary fixed point: `value = raw * 2^-F`, stored in an `i32`.
///
/// `F` must be at most 30 (checked at compile time). The sign bit counts in
/// the integer part: `Fx<24>` is Q8.24 (range about +-128), `Fx<16>` is
/// Q16.16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx<const F: u32>(pub(crate) i32);

impl<const F: u32> Fx<F> {
    pub(crate) const SCALE_OK: () = assert!(F <= 30, "Fx<F>: F must be at most 30");
    /// `2^F`, resolved at compile time.
    pub const ONE_RAW: i64 = {
        let () = Self::SCALE_OK;
        1i64 << F
    };
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(i32::MIN);
    pub const MAX: Self = Self(i32::MAX);

    #[inline]
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    #[inline]
    pub const fn raw(self) -> i32 {
        self.0
    }

    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    #[inline]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }

    /// Saturating multiply, widening to `i64`; the exact product has `2F`
    /// fractional bits and is rounded back to `F` according to `mode`.
    pub const fn saturating_mul(self, rhs: Self, mode: Rounding) -> Self {
        let () = Self::SCALE_OK;
        // |a*b| <= 2^62: fits in i64.
        let prod = (self.0 as i64) * (rhs.0 as i64);
        match div_round(prod, Self::ONE_RAW, mode) {
            Some(v) => Self(sat_i32(v)),
            None => Self(0), // unreachable: ONE_RAW > 0
        }
    }

    /// Checked divide, widening to `i64`. `None` on a zero divisor or when
    /// the rounded quotient does not fit.
    pub const fn checked_div(self, rhs: Self, mode: Rounding) -> Option<Self> {
        let () = Self::SCALE_OK;
        // |a << F| <= 2^61: fits in i64.
        let num = (self.0 as i64) << F;
        match div_round(num, rhs.0 as i64, mode) {
            Some(v) => {
                if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
                    Some(Self(v as i32))
                } else {
                    None
                }
            }
            None => None,
        }
    }

    /// Convert to decimal with `D` digits.
    ///
    /// `D` must be at most 9 (compile-time check). Saturates at the `i32`
    /// range. When not saturated, `Floor`/`Trunc` err by less than `10^-D`
    /// and the nearest modes by at most `0.5 * 10^-D`.
    pub const fn to_dec<const D: u32>(self, mode: Rounding) -> Dec32<D> {
        let () = Self::SCALE_OK;
        // |raw| * 10^D <= 2^31 * 10^9 < 2^61.
        let num = (self.0 as i64) * Dec32::<D>::SCALE;
        match div_round(num, Self::ONE_RAW, mode) {
            Some(v) => Dec32(sat_i32(v)),
            None => Dec32(0), // unreachable: ONE_RAW > 0
        }
    }
}
