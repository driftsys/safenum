//! Exact checks of the float conversions (feature `float`).
//!
//! A float is compared with a rational on integers, in i128: nothing here
//! rounds. A result is checked against the definition of its mode, from the
//! two floats that bracket the exact value, found with `next_up` and
//! `next_down` of the standard library.

#![allow(dead_code, reason = "each test binary uses its own part")]

use safenum::Rounding;
use std::cmp::Ordering;

/// The two formats, as far as the checks need them.
pub trait Float: Copy + PartialEq + core::fmt::Debug {
    fn up(self) -> Self;
    fn down(self) -> Self;
    /// The same value as an `f64`: exact for both formats.
    fn wide(self) -> f64;
    /// Whether the last bit of the significand is zero.
    fn even(self) -> bool;
    fn is_positive_zero(self) -> bool;
}

impl Float for f64 {
    fn up(self) -> Self {
        self.next_up()
    }
    fn down(self) -> Self {
        self.next_down()
    }
    fn wide(self) -> f64 {
        self
    }
    fn even(self) -> bool {
        self.to_bits() & 1 == 0
    }
    fn is_positive_zero(self) -> bool {
        self.to_bits() == 0
    }
}

impl Float for f32 {
    fn up(self) -> Self {
        self.next_up()
    }
    fn down(self) -> Self {
        self.next_down()
    }
    fn wide(self) -> f64 {
        self as f64
    }
    fn even(self) -> bool {
        self.to_bits() & 1 == 0
    }
    fn is_positive_zero(self) -> bool {
        self.to_bits() == 0
    }
}

/// A finite `f64` as a signed integer times a power of two.
pub fn parts(x: f64) -> (i128, i32) {
    assert!(x.is_finite(), "{x} is not finite");
    let bits = x.to_bits();
    let fraction = (bits & ((1 << 52) - 1)) as i128;
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let (m, e) = if biased == 0 {
        (fraction, -1074)
    } else {
        (fraction + (1 << 52), biased - 1075)
    };
    (if x.is_sign_negative() { -m } else { m }, e)
}

/// Compares `m * 2^e` with `n / d`, for `d > 0`.
fn cmp_scaled(m: i128, e: i32, n: i128, d: i128) -> Ordering {
    assert!(d > 0);
    if e >= 0 {
        (m.checked_mul(d).unwrap().checked_shl(e as u32).unwrap()).cmp(&n)
    } else {
        let k = (-e) as u32;
        assert!(
            k < 127 && n.unsigned_abs().leading_zeros() > k,
            "2^{k} * {n}"
        );
        (m.checked_mul(d).unwrap()).cmp(&(n << k))
    }
}

/// Compares a float with `n / d`.
fn cmp(x: f64, n: i128, d: i128) -> Ordering {
    let (m, e) = parts(x);
    cmp_scaled(m, e, n, d)
}

/// Checks that `got` is the rounding in `mode` of `n / d` to the format of
/// `got`, for `d > 0`.
pub fn check_to_float<T: Float>(got: T, n: i128, d: i128, mode: Rounding, what: &str) {
    if n == 0 {
        assert!(got.is_positive_zero(), "{what}: zero gives {got:?}");
        return;
    }
    let (lo, hi) = match cmp(got.wide(), n, d) {
        Ordering::Equal => return,
        Ordering::Less => (got, got.up()),
        Ordering::Greater => (got.down(), got),
    };
    // The value is strictly between two neighbouring floats.
    assert_eq!(cmp(lo.wide(), n, d), Ordering::Less, "{what}: {got:?}");
    assert_eq!(cmp(hi.wide(), n, d), Ordering::Greater, "{what}: {got:?}");
    // Which is nearer: the sign of 2v - (lo + hi), the sum taken exactly.
    let ((ml, el), (mh, eh)) = (parts(lo.wide()), parts(hi.wide()));
    let e = el.min(eh);
    let sum = (ml << (el - e)) + (mh << (eh - e));
    let nearest = |tie: T| match cmp_scaled(sum, e, 2 * n, d) {
        // lo + hi < 2v: the value is above the midpoint.
        Ordering::Less => hi,
        Ordering::Greater => lo,
        Ordering::Equal => tie,
    };
    let want = match mode {
        Rounding::Floor => lo,
        Rounding::Ceil => hi,
        Rounding::Trunc => {
            if n < 0 {
                hi
            } else {
                lo
            }
        }
        Rounding::NearestTiesAway => nearest(if n < 0 { lo } else { hi }),
        Rounding::NearestTiesUp => nearest(hi),
        Rounding::NearestTiesEven => nearest(if lo.even() { lo } else { hi }),
    };
    assert_eq!(
        got, want,
        "{what}: {n}/{d} {mode:?} between {lo:?} and {hi:?}"
    );
}

/// The rounding in `mode` of `x * mult` to an integer, when it fits an
/// `i32`: what a conversion from the float `x` must return. `None` for a
/// NaN and an infinity.
pub fn from_float_ref(x: f64, mult: i128, mode: Rounding) -> Option<i32> {
    if !x.is_finite() {
        return None;
    }
    let (m, e) = parts(x);
    let n = m * mult;
    let wide = if n == 0 {
        0
    } else if e >= 0 {
        if e > 40 {
            return None;
        }
        n << e
    } else if e < -100 {
        // |n| < 2^83: the magnitude is below 2^-17, and not zero.
        match mode {
            Rounding::Floor if n < 0 => -1,
            Rounding::Ceil if n > 0 => 1,
            _ => 0,
        }
    } else {
        round_shift(n, (-e) as u32, mode)
    };
    i32::try_from(wide).ok()
}

/// The rounding in `mode` of `n / 2^k`, from the floor and the remainder.
fn round_shift(n: i128, k: u32, mode: Rounding) -> i128 {
    let d = 1i128 << k;
    let (floor, r) = (n.div_euclid(d), n.rem_euclid(d));
    if r == 0 {
        return floor;
    }
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil => true,
        Rounding::Trunc => n < 0,
        Rounding::NearestTiesAway => 2 * r > d || (2 * r == d && n > 0),
        Rounding::NearestTiesUp => 2 * r >= d,
        Rounding::NearestTiesEven => 2 * r > d || (2 * r == d && floor % 2 != 0),
    };
    floor + up as i128
}
