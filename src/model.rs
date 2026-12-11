//! Models of the operations, for Kani proofs of code that calls this crate.
//!
//! Compiled under `cfg(kani)` only. A harness in a calling crate replaces an
//! operation by its model:
//!
//! ```ignore
//! #[kani::proof]
//! #[kani::stub(safenum::Fx32::checked_div, safenum::model::fx::checked_div)]
//! fn duty_cycle_is_handled() { /* ... */ }
//! ```
//!
//! A model has the signature of the operation and returns **any** value that
//! the predicate of the same name in [`allows`] accepts. The predicates state
//! what the harnesses of this crate prove of the real operation, for
//! `Fx32<24>` and `Dec32<2>`; a model called in another format fails an
//! assertion. A proof that passes with a model therefore holds for the real
//! operation, as far as the harness behind the predicate reaches (see
//! "Models for callers" in the guide).
//!
//! The models whose name ends in `_exact` state more than one harness
//! proves in one piece; their documentation says what they rest on.

use crate::{Dec32, Fx32, Rounding};

/// What each model allows: predicates on raw values.
///
/// `out` is the raw value of the result, `None` where the operation gives
/// `None`. Each predicate is asserted of the real operation by a harness of
/// this crate.
pub mod allows {
    use crate::Rounding;

    /// A value is zero or has the sign of the quotient `a / b`.
    const fn quotient_sign(a: i32, b: i32, v: i32) -> bool {
        (a != 0 || v == 0) && (v == 0 || (v < 0) == ((a < 0) != (b < 0)))
    }

    /// A checked quotient: `None` for a zero divisor; a result is zero for a
    /// zero dividend, and otherwise zero or of the sign of the quotient.
    /// Nothing on its magnitude: see [`div_exact`].
    pub const fn div(a: i32, b: i32, out: Option<i32>) -> bool {
        match out {
            None => true,
            Some(v) => b != 0 && quotient_sign(a, b, v),
        }
    }

    /// A saturating quotient: as [`div`], and `None` only for a zero
    /// divisor.
    pub const fn saturating_div(a: i32, b: i32, out: Option<i32>) -> bool {
        match out {
            None => b == 0,
            Some(v) => b != 0 && quotient_sign(a, b, v),
        }
    }

    /// A quotient by an integer: `None` exactly for a zero divisor and for
    /// `MIN / -1`; a result is not larger than the dividend in magnitude.
    pub const fn div_int(a: i32, k: i32, out: Option<i32>) -> bool {
        match out {
            None => k == 0 || (a == i32::MIN && k == -1),
            Some(v) => {
                k != 0 && !(a == i32::MIN && k == -1) && v.unsigned_abs() <= a.unsigned_abs()
            }
        }
    }

    /// A reciprocal: `None` exactly when `is_none` (zero, or a result out of
    /// range, which depends on the format); a result is zero or of the sign
    /// of the argument.
    pub const fn recip(a: i32, is_none: bool, out: Option<i32>) -> bool {
        match out {
            None => is_none,
            Some(v) => !is_none && (v == 0 || (v < 0) == (a < 0)),
        }
    }

    /// An exponential (`exp`, `exp2`, `exp10`), with `one` the raw value of
    /// 1: never negative; `None` only for a positive argument, and always
    /// for `MAX`; one for zero; for `MIN`, zero, or one step when rounding
    /// up. Nothing else on the value.
    pub const fn exp(a: i32, one: i32, mode: Rounding, out: Option<i32>) -> bool {
        match out {
            None => a > 0,
            Some(v) => {
                v >= 0
                    && a != i32::MAX
                    && (a != 0 || v == one)
                    && (a != i32::MIN || v == matches!(mode, Rounding::Ceil) as i32)
            }
        }
    }

    /// A logarithm (`ln`, `log2`, `log10`): `None` for an argument that is
    /// not positive. Nothing on the value.
    pub const fn log(a: i32, out: Option<i32>) -> bool {
        a > 0 || out.is_none()
    }

    /// An integer power, with `one` the raw value of 1: one for the
    /// exponent zero; for the base zero, zero with a positive exponent and
    /// `None` with a negative one. Nothing else on the value.
    pub const fn powi(a: i32, n: i32, one: i32, out: Option<i32>) -> bool {
        if n == 0 {
            matches!(out, Some(v) if v == one)
        } else if a == 0 {
            if n > 0 {
                matches!(out, Some(0))
            } else {
                out.is_none()
            }
        } else {
            true
        }
    }

    /// A power of the base zero, with `one` the raw value of 1 and `e` the
    /// raw exponent: zero for a positive exponent, `None` for a negative
    /// one, one for zero. Nothing for another base.
    pub const fn pow(a: i32, e: i32, one: i32, out: Option<i32>) -> bool {
        if a != 0 {
            true
        } else if e > 0 {
            matches!(out, Some(0))
        } else if e < 0 {
            out.is_none()
        } else {
            matches!(out, Some(v) if v == one)
        }
    }

    /// A sine: zero at zero. Nothing else on the value.
    pub const fn sin(a: i32, out: i32) -> bool {
        a != 0 || out == 0
    }

    /// A cosine, with `one` the raw value of 1: one at zero. Nothing else
    /// on the value.
    pub const fn cos(a: i32, one: i32, out: i32) -> bool {
        a != 0 || out == one
    }

    /// An arctangent of `y / x`: `None` at the origin, zero on the positive
    /// `x` axis. Nothing else on the value.
    pub const fn atan2(y: i32, x: i32, out: Option<i32>) -> bool {
        if y != 0 {
            true
        } else if x == 0 {
            out.is_none()
        } else if x > 0 {
            matches!(out, Some(0))
        } else {
            true
        }
    }

    /// `w` is the exact quotient `a * scale / b` rounded by `mode`, for a
    /// divisor that is not zero: the definition of each mode, stated on
    /// `err = (exact - w) * |b|`, and two of its consequences, stated apart
    /// because a solver does not find them: the quotient of magnitudes is
    /// at most `scale` when `|a| <= |b|` and at least `scale` when
    /// `|a| >= |b|`.
    pub const fn div_exact(a: i32, b: i32, scale: i64, mode: Rounding, w: i64) -> bool {
        // The same quotient with a positive divisor.
        let (n, d) = if b < 0 {
            (-(a as i128) * scale as i128, -(b as i128))
        } else {
            (a as i128 * scale as i128, b as i128)
        };
        let err = n - w as i128 * d;
        let rounded = match mode {
            Rounding::Floor => 0 <= err && err < d,
            Rounding::Ceil => -d < err && err <= 0,
            Rounding::Trunc => -d < err && err < d && (err == 0 || (err < 0) == (n < 0)),
            Rounding::NearestTiesAway => {
                -d <= 2 * err && 2 * err <= d && (2 * err != d || n < 0) && (2 * err != -d || n > 0)
            }
            Rounding::NearestTiesEven => {
                -d <= 2 * err && 2 * err <= d && ((2 * err != d && 2 * err != -d) || w % 2 == 0)
            }
            Rounding::NearestTiesUp => -d <= 2 * err && 2 * err < d,
        };
        let (ma, mb, mw) = (a.unsigned_abs(), b.unsigned_abs(), w.unsigned_abs());
        rounded && (ma > mb || mw <= scale as u64) && (ma < mb || mw >= scale as u64)
    }
}

/// Any optional raw value.
fn any_out() -> Option<i32> {
    if kani::any() { Some(kani::any()) } else { None }
}

/// A raw value inside an `i32`, or `None`.
fn fit(w: i64) -> Option<i32> {
    if i32::MIN as i64 <= w && w <= i32::MAX as i64 {
        Some(w as i32)
    } else {
        None
    }
}

/// Models of the operations of [`Fx32`], proved for `Fx32<24>`.
pub mod fx {
    use super::{Fx32, Rounding, allows, any_out, fit};

    /// The format the predicates are proved for.
    fn proved<const F: u32>() {
        assert!(F == 24, "safenum::model::fx is proved for Fx32<24> only");
    }

    /// `1.0`, raw.
    const ONE: i32 = 1 << 24;

    /// Model of [`Fx32::checked_div`]: [`allows::div`].
    pub fn checked_div<const F: u32>(a: Fx32<F>, b: Fx32<F>, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::div(a.raw(), b.raw(), out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::saturating_div`]: [`allows::saturating_div`].
    pub fn saturating_div<const F: u32>(
        a: Fx32<F>,
        b: Fx32<F>,
        _mode: Rounding,
    ) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::saturating_div(a.raw(), b.raw(), out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_div`] that states its value:
    /// [`allows::div_exact`], `None` exactly for a zero divisor or a
    /// quotient outside the range.
    ///
    /// No single harness proves this. It rests on `fx24_div_value` (the
    /// operation is `div_round` of the scaled operands), on
    /// `div_round_rounding` (`div_round` rounds the quotient of the language
    /// by the definition of each mode), on the division of the language,
    /// and on the algebra that joins them, which no tool checked; the unit,
    /// oracle, grid and fuzz tests compare the operation with this
    /// definition.
    pub fn checked_div_exact<const F: u32>(
        a: Fx32<F>,
        b: Fx32<F>,
        mode: Rounding,
    ) -> Option<Fx32<F>> {
        proved::<F>();
        if b.raw() == 0 {
            return None;
        }
        let w: i64 = kani::any();
        kani::assume(allows::div_exact(a.raw(), b.raw(), ONE as i64, mode, w));
        fit(w).map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_div_int`]: [`allows::div_int`].
    pub fn checked_div_int<const F: u32>(a: Fx32<F>, k: i32, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::div_int(a.raw(), k, out));
        out.map(Fx32::from_raw)
    }

    /// Whether the reciprocal of a raw `Fx32<24>` is `None`: `2^48 / raw`
    /// fits exactly when `raw` is outside `(-2^17, 2^17]`.
    pub const fn recip_is_none(raw: i32) -> bool {
        raw > -(1 << 17) && raw <= (1 << 17)
    }

    /// Model of [`Fx32::checked_recip`]: [`allows::recip`] with
    /// [`recip_is_none`].
    pub fn checked_recip<const F: u32>(a: Fx32<F>, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::recip(a.raw(), recip_is_none(a.raw()), out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_exp`], [`Fx32::checked_exp2`] and
    /// [`Fx32::checked_exp10`]: [`allows::exp`].
    pub fn checked_exp<const F: u32>(a: Fx32<F>, mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::exp(a.raw(), ONE, mode, out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_ln`], [`Fx32::checked_log2`] and
    /// [`Fx32::checked_log10`]: [`allows::log`].
    pub fn checked_log<const F: u32>(a: Fx32<F>, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::log(a.raw(), out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_powi`]: [`allows::powi`].
    pub fn checked_powi<const F: u32>(a: Fx32<F>, n: i32, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::powi(a.raw(), n, ONE, out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::checked_pow`]: [`allows::pow`].
    pub fn checked_pow<const F: u32>(a: Fx32<F>, e: Fx32<F>, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::pow(a.raw(), e.raw(), ONE, out));
        out.map(Fx32::from_raw)
    }

    /// Model of [`Fx32::sin`]: [`allows::sin`].
    pub fn sin<const F: u32>(a: Fx32<F>, _mode: Rounding) -> Fx32<F> {
        proved::<F>();
        let out: i32 = kani::any();
        kani::assume(allows::sin(a.raw(), out));
        Fx32::from_raw(out)
    }

    /// Model of [`Fx32::cos`]: [`allows::cos`].
    pub fn cos<const F: u32>(a: Fx32<F>, _mode: Rounding) -> Fx32<F> {
        proved::<F>();
        let out: i32 = kani::any();
        kani::assume(allows::cos(a.raw(), ONE, out));
        Fx32::from_raw(out)
    }

    /// Model of [`Fx32::checked_atan2`]: [`allows::atan2`].
    pub fn checked_atan2<const F: u32>(y: Fx32<F>, x: Fx32<F>, _mode: Rounding) -> Option<Fx32<F>> {
        proved::<F>();
        let out = any_out();
        kani::assume(allows::atan2(y.raw(), x.raw(), out));
        out.map(Fx32::from_raw)
    }
}

/// Models of the operations of [`Dec32`], proved for `Dec32<2>`.
pub mod dec {
    use super::{Dec32, Rounding, allows, any_out, fit};

    /// The format the predicates are proved for.
    fn proved<const D: u32>() {
        assert!(D == 2, "safenum::model::dec is proved for Dec32<2> only");
    }

    /// `1.00`, raw.
    const ONE: i32 = 100;

    /// Model of [`Dec32::checked_div`]: [`allows::div`].
    pub fn checked_div<const D: u32>(
        a: Dec32<D>,
        b: Dec32<D>,
        _mode: Rounding,
    ) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::div(a.raw(), b.raw(), out));
        out.map(Dec32::from_raw)
    }

    /// Model of [`Dec32::checked_div`] that states its value:
    /// [`allows::div_exact`], `None` exactly for a zero divisor or a
    /// quotient outside the range.
    ///
    /// No single harness proves this: it rests on `dec2_div_value`, on
    /// `div_round_rounding`, on the division of the language and on the
    /// algebra that joins them, as [`super::fx::checked_div_exact`] does.
    pub fn checked_div_exact<const D: u32>(
        a: Dec32<D>,
        b: Dec32<D>,
        mode: Rounding,
    ) -> Option<Dec32<D>> {
        proved::<D>();
        if b.raw() == 0 {
            return None;
        }
        let w: i64 = kani::any();
        kani::assume(allows::div_exact(a.raw(), b.raw(), ONE as i64, mode, w));
        fit(w).map(Dec32::from_raw)
    }

    /// Model of [`Dec32::checked_div_int`]: [`allows::div_int`].
    pub fn checked_div_int<const D: u32>(a: Dec32<D>, k: i32, _mode: Rounding) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::div_int(a.raw(), k, out));
        out.map(Dec32::from_raw)
    }

    /// Whether the reciprocal of a raw `Dec32<2>` is `None`: only for zero,
    /// since `10^4 / raw` always fits.
    pub const fn recip_is_none(raw: i32) -> bool {
        raw == 0
    }

    /// Model of [`Dec32::checked_recip`]: [`allows::recip`] with
    /// [`recip_is_none`].
    pub fn checked_recip<const D: u32>(a: Dec32<D>, _mode: Rounding) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::recip(a.raw(), recip_is_none(a.raw()), out));
        out.map(Dec32::from_raw)
    }

    /// Model of [`Dec32::checked_exp`], [`Dec32::checked_exp2`] and
    /// [`Dec32::checked_exp10`]: [`allows::exp`].
    pub fn checked_exp<const D: u32>(a: Dec32<D>, mode: Rounding) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::exp(a.raw(), ONE, mode, out));
        out.map(Dec32::from_raw)
    }

    /// Model of [`Dec32::checked_ln`], [`Dec32::checked_log2`] and
    /// [`Dec32::checked_log10`]: [`allows::log`].
    pub fn checked_log<const D: u32>(a: Dec32<D>, _mode: Rounding) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::log(a.raw(), out));
        out.map(Dec32::from_raw)
    }

    /// Model of [`Dec32::checked_powi`]: [`allows::powi`].
    pub fn checked_powi<const D: u32>(a: Dec32<D>, n: i32, _mode: Rounding) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::powi(a.raw(), n, ONE, out));
        out.map(Dec32::from_raw)
    }

    /// Model of [`Dec32::sin`]: [`allows::sin`].
    pub fn sin<const D: u32>(a: Dec32<D>, _mode: Rounding) -> Dec32<D> {
        proved::<D>();
        let out: i32 = kani::any();
        kani::assume(allows::sin(a.raw(), out));
        Dec32::from_raw(out)
    }

    /// Model of [`Dec32::cos`]: [`allows::cos`].
    pub fn cos<const D: u32>(a: Dec32<D>, _mode: Rounding) -> Dec32<D> {
        proved::<D>();
        let out: i32 = kani::any();
        kani::assume(allows::cos(a.raw(), ONE, out));
        Dec32::from_raw(out)
    }

    /// Model of [`Dec32::checked_atan2`]: [`allows::atan2`].
    pub fn checked_atan2<const D: u32>(
        y: Dec32<D>,
        x: Dec32<D>,
        _mode: Rounding,
    ) -> Option<Dec32<D>> {
        proved::<D>();
        let out = any_out();
        kani::assume(allows::atan2(y.raw(), x.raw(), out));
        out.map(Dec32::from_raw)
    }
}
