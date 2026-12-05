use crate::{
    Fx, Rounding,
    convert::{div_round, sat_i32},
};

/// Exact decimal: `value = raw * 10^-D`, stored in an `i32`.
///
/// `D` must be at most 9 (checked at compile time). Example: `Dec<2>(1234)`
/// is 12.34.
///
/// No general multiplication: go through [`Fx`] if you need one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dec<const D: u32>(pub(crate) i32);

impl<const D: u32> Dec<D> {
    const SCALE_OK: () = assert!(D <= 9, "Dec<D>: D must be at most 9");
    /// `10^D`, resolved at compile time.
    pub const SCALE: i64 = {
        let () = Self::SCALE_OK;
        10i64.pow(D)
    };
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(i32::MIN);
    pub const MAX: Self = Self(i32::MAX);

    /// Build from the raw scaled integer.
    #[inline]
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    /// The raw scaled integer.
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

    /// `None` for `i32::MIN`.
    #[inline]
    pub const fn checked_neg(self) -> Option<Self> {
        match self.0.checked_neg() {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// `None` for `i32::MIN`.
    #[inline]
    pub const fn checked_abs(self) -> Option<Self> {
        match self.0.checked_abs() {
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

    /// Round to an integer number of units (for display), per `mode`.
    /// Never fails: `|raw / 10^D| <= |raw|`.
    pub const fn round_to_int(self, mode: Rounding) -> i32 {
        match div_round(self.0 as i64, Self::SCALE, mode) {
            Some(v) => sat_i32(v),
            None => 0, // unreachable: SCALE > 0 and |raw| < 2^31
        }
    }

    /// Convert to binary fixed point with `F` fractional bits.
    ///
    /// `F` must be at most 30 (compile-time check). Result is the `Fx<F>`
    /// nearest to the value in the sense of `mode`, saturating at the `i32`
    /// range. When not saturated, `Floor`/`Trunc` err by less than one
    /// `2^-F` and the nearest modes by at most `2^-(F+1)`.
    pub const fn to_fx<const F: u32>(self, mode: Rounding) -> Fx<F> {
        let () = Fx::<F>::SCALE_OK;
        // |raw| <= 2^31 and F <= 30, so the shift stays below 2^61.
        let num = (self.0 as i64) << F;
        match div_round(num, Self::SCALE, mode) {
            Some(v) => Fx(sat_i32(v)),
            None => Fx(0), // unreachable: SCALE > 0
        }
    }
}
