//! A 256-bit reference for the functions of the 64-bit types, independent
//! of the library: the numerator of a mixed-format quotient reaches
//! `2^63 * 10^36`, beyond an `i128`, and so does the square of a rounded
//! root. Nothing here is shared with the implementation: the product is the
//! schoolbook one, the division takes one bit at a time, and the root is
//! found by bisection.

#![allow(
    dead_code,
    reason = "shared by the integration tests: each uses a part"
)]

use safenum::Rounding;
use std::cmp::Ordering;

/// An unsigned 256-bit integer. The derived order compares `hi` first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct U256 {
    hi: u128,
    lo: u128,
}

/// What a result too large to matter is replaced by: far outside `i64`,
/// with its sign.
pub const FAR: i128 = 1 << 126;

impl U256 {
    pub const fn new(lo: u128) -> Self {
        Self { hi: 0, lo }
    }

    /// The exact product of two 128-bit values.
    pub fn mul(a: u128, b: u128) -> Self {
        const LOW: u128 = u64::MAX as u128;
        let (a1, a0) = (a >> 64, a & LOW);
        let (b1, b0) = (b >> 64, b & LOW);
        let (ll, lh, hl, hh) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
        let mid = (ll >> 64) + (lh & LOW) + (hl & LOW);
        Self {
            hi: hh + (lh >> 64) + (hl >> 64) + (mid >> 64),
            lo: (ll & LOW) | (mid << 64),
        }
    }

    pub fn add(self, rhs: Self) -> Self {
        let (lo, carry) = self.lo.overflowing_add(rhs.lo);
        let hi = self
            .hi
            .checked_add(rhs.hi)
            .and_then(|hi| hi.checked_add(carry as u128))
            .expect("the sum fits 256 bits");
        Self { hi, lo }
    }

    /// `self - rhs`, for `self >= rhs`.
    pub fn sub(self, rhs: Self) -> Self {
        assert!(self >= rhs);
        let (lo, borrow) = self.lo.overflowing_sub(rhs.lo);
        Self {
            hi: self.hi - rhs.hi - borrow as u128,
            lo,
        }
    }

    fn bit(self, i: u32) -> u128 {
        if i >= 128 {
            (self.hi >> (i - 128)) & 1
        } else {
            (self.lo >> i) & 1
        }
    }

    /// The quotient and the remainder by `0 < d < 2^127`, one bit at a time.
    pub fn div_rem(self, d: u128) -> (Self, u128) {
        assert!(d != 0 && d < 1 << 127);
        let (mut q, mut rem) = (Self::new(0), 0u128);
        for i in (0..256).rev() {
            // rem < d < 2^127: the shift keeps every bit.
            rem = (rem << 1) | self.bit(i);
            if rem >= d {
                rem -= d;
                if i >= 128 {
                    q.hi |= 1 << (i - 128);
                } else {
                    q.lo |= 1 << i;
                }
            }
        }
        (q, rem)
    }

    /// The value with its sign, or [`FAR`] with its sign beyond `2^126`.
    fn signed(self, negative: bool) -> i128 {
        let mag = if self.hi != 0 || self.lo > FAR as u128 {
            FAR
        } else {
            self.lo as i128
        };
        if negative { -mag } else { mag }
    }
}

/// `-n / d` or `n / d` rounded per `mode`, computed: the quotient and the
/// remainder of the magnitudes, then the mode on twice the remainder.
/// Results beyond `2^126` are [`FAR`], with their sign.
pub fn round_256(negative: bool, n: U256, d: u128, mode: Rounding) -> i128 {
    let (q, r) = n.div_rem(d);
    let away = r != 0
        && match mode {
            Rounding::Floor => negative,
            Rounding::Ceil => !negative,
            Rounding::Trunc => false,
            _ => match (2 * r).cmp(&d) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => match mode {
                    Rounding::NearestTiesAway => true,
                    Rounding::NearestTiesUp => !negative,
                    _ => q.lo & 1 == 1,
                },
            },
        };
    q.add(U256::new(away as u128)).signed(negative)
}

/// Is `q` the correct rounding of `-n / d` or `n / d` under `mode`? The
/// definition of each mode, read on the remainder `n - q d` with its sign.
pub fn is_rounded_256(negative: bool, n: U256, d: u128, mode: Rounding, q: i128) -> bool {
    assert!(d != 0 && d < 1 << 127);
    let qd = U256::mul(q.unsigned_abs(), d);
    // The remainder, as a sign and a magnitude.
    let (below, mag) = if negative != (q < 0) && q != 0 {
        // The candidate is on the other side of zero.
        (negative, n.add(qd))
    } else if n >= qd {
        (negative, n.sub(qd))
    } else {
        (!negative, qd.sub(n))
    };
    if mag >= U256::new(d) {
        return false;
    }
    let (mag, zero) = (mag.lo, mag.lo == 0);
    match mode {
        Rounding::Floor => zero || !below,
        Rounding::Ceil => zero || below,
        // Towards zero: the remainder has the sign of the numerator.
        Rounding::Trunc => zero || below == negative,
        _ => match mag.cmp(&(d - mag)) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => match mode {
                // Away from zero: q d is beyond n, seen from zero.
                Rounding::NearestTiesAway => below != negative,
                // Towards +infinity: q d is above n.
                Rounding::NearestTiesUp => below,
                _ => q % 2 == 0,
            },
        },
    }
}

/// The one integer that [`is_rounded_256`] accepts, or [`FAR`] with its
/// sign when the quotient is beyond `2^70`.
pub fn exact_round_256(negative: bool, n: U256, d: u128, mode: Rounding) -> i128 {
    let (floor, _) = n.div_rem(d);
    if floor > U256::new(1 << 70) {
        return floor.signed(negative).signum() * FAR;
    }
    let near = floor.signed(negative);
    let mut found = None;
    for q in near - 2..=near + 2 {
        if is_rounded_256(negative, n, d, mode, q) {
            assert!(found.is_none(), "two rounded quotients");
            found = Some(q);
        }
    }
    found.expect("a rounded quotient beside the floor")
}

fn square(x: u128) -> U256 {
    U256::mul(x, x)
}

/// Is `r` the correct rounding of the real square root of `n` under `mode`?
/// From the definition, by squaring. A root is never on a midpoint, so the
/// nearest modes share one condition.
pub fn is_rounded_sqrt_256(n: u128, mode: Rounding, r: u128) -> bool {
    let whole = U256::new(n);
    match mode {
        Rounding::Floor | Rounding::Trunc => square(r) <= whole && whole < square(r + 1),
        Rounding::Ceil => whole <= square(r) && (r == 0 || square(r - 1) < whole),
        _ => {
            // (r - 1/2)^2 < n < (r + 1/2)^2, multiplied by 4.
            let four = U256::mul(n, 4);
            four < square(2 * r + 1) && (r == 0 || square(2 * r - 1) < four)
        }
    }
}

/// The square root of `n` rounded per `mode`, computed: the floor by
/// bisection, then the mode.
pub fn sqrt_ref_256(n: u128, mode: Rounding) -> u128 {
    let whole = U256::new(n);
    let (mut lo, mut hi) = (0u128, 1u128 << 64);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if square(mid) <= whole {
            lo = mid
        } else {
            hi = mid
        }
    }
    match mode {
        Rounding::Floor | Rounding::Trunc => lo,
        Rounding::Ceil => lo + u128::from(square(lo) != whole),
        // Above the midpoint when n > (lo + 1/2)^2, multiplied by 4.
        _ => lo + u128::from(U256::mul(n, 4) > square(2 * lo + 1)),
    }
}

/// The reference against itself, and against 128-bit arithmetic where that
/// is enough.
#[test]
fn reference_256_is_sound() {
    let top = u128::MAX;
    // (2^128 - 1)^2 = 2^256 - 2^129 + 1.
    assert_eq!(U256::mul(top, top), U256 { hi: top - 1, lo: 1 });
    assert_eq!(
        U256::mul(1 << 100, 1 << 100).div_rem(1 << 100).0,
        U256::new(1 << 100)
    );
    for (a, b) in [
        (0u128, 5u128),
        (7, 9),
        (u64::MAX as u128, u64::MAX as u128),
        (1 << 100, 12_345),
        (10u128.pow(36), (1 << 63) - 1),
    ] {
        let p = U256::mul(a, b);
        if let Some(small) = a.checked_mul(b) {
            assert_eq!(p, U256::new(small));
        }
        if b != 0 {
            assert_eq!(p.div_rem(b), (U256::new(a), 0));
            assert_eq!(p.add(U256::new(b - 1)).div_rem(b), (U256::new(a), b - 1));
            assert_eq!(p.add(U256::new(b - 1)).sub(U256::new(b - 1)), p);
        }
    }
    let modes = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];
    // Halves and thirds of each sign, against the tables of the unit tests.
    for (n, d, want) in [
        (7i128, 2u128, [3i128, 4, 3, 4, 4, 4]),
        (-7, 2, [-4, -3, -3, -4, -4, -3]),
        (5, 2, [2, 3, 2, 3, 2, 3]),
        (-5, 2, [-3, -2, -2, -3, -2, -2]),
        (7, 3, [2, 3, 2, 2, 2, 2]),
        (-8, 3, [-3, -2, -2, -3, -3, -3]),
        (-1, 2, [-1, 0, 0, -1, 0, 0]),
        (6, 3, [2; 6]),
        (0, 3, [0; 6]),
    ] {
        for (mode, want) in modes.into_iter().zip(want) {
            let (neg, mag) = (n < 0, U256::new(n.unsigned_abs()));
            assert_eq!(round_256(neg, mag, d, mode), want, "{n} / {d} {mode:?}");
            assert_eq!(
                exact_round_256(neg, mag, d, mode),
                want,
                "{n} / {d} {mode:?}"
            );
        }
    }
    for mode in modes {
        let huge = U256::mul(1 << 127, 1 << 100);
        assert_eq!(round_256(true, huge, 3, mode), -FAR);
        assert_eq!(exact_round_256(false, huge, 3, mode), FAR);
        for n in [0u128, 1, 2, 3, 4, 99, 1 << 126, (1 << 127) + 5, top] {
            let r = sqrt_ref_256(n, mode);
            assert!(is_rounded_sqrt_256(n, mode, r), "{n} {mode:?}");
            assert!(!is_rounded_sqrt_256(n, mode, r + 1), "{n} {mode:?}");
            assert!(
                r == 0 || !is_rounded_sqrt_256(n, mode, r - 1),
                "{n} {mode:?}"
            );
        }
    }
    assert_eq!(sqrt_ref_256(top, Rounding::Floor), u64::MAX as u128);
    assert_eq!(sqrt_ref_256(top, Rounding::Ceil), 1 << 64);
}
