//! The 128-bit rounding kernels of the 64-bit types.
//!
//! [`Fx64`](crate::Fx64) and [`Dec64`](crate::Dec64) need products and scaled
//! numerators of a magnitude up to 2^126. They are held in the native `i128`.
//! A shift is rounded here; a division is rounded by the reciprocal kernels
//! of `src/convert.rs`, and [`div_round_wide`] is the plain division they
//! are tested and proved against. A quotient whose divisor exceeds 64 bits is
//! taken in two divisions and rounded by [`round_magnitude_wide`]; a square
//! root is rounded by [`sqrt_round_wide`].

use crate::Rounding;
use crate::convert::{Reciprocal, div_nz, isqrt_rem};

/// Rounds a quotient given by its floor `q` and its remainder `0 <= r < d`,
/// for a dividend whose sign is `negative`.
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= r < d: d - r is in (0, d]; r != 0 where q + 1 is taken, so it is at most the ceiling of the exact quotient, which fits"
)]
const fn round_quotient(q: i128, r: i128, d: i128, negative: bool, mode: Rounding) -> i128 {
    if r == 0 {
        return q;
    }
    // The floor is `q`; the other candidate is `q + 1`.
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil => true,
        Rounding::Trunc => negative,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            // Compare r with d - r instead of 2r with d: no overflow.
            let rest = d - r;
            if r > rest {
                true
            } else if r < rest {
                false
            } else {
                match mode {
                    Rounding::NearestTiesAway => !negative,
                    Rounding::NearestTiesEven => q & 1 != 0,
                    _ => true,
                }
            }
        }
    };
    q + up as i128
}

/// `n / d` rounded per `mode`, for `d > 0`. The result is at most `|n|` in
/// magnitude, so it cannot overflow.
#[cfg(any(test, kani))]
#[inline]
pub(crate) const fn div_round_wide(n: i128, d: i128, mode: Rounding) -> i128 {
    // d > 0, so neither can fail: the early return is unreachable. The
    // checked forms leave no panic path where the compiler cannot see it.
    let (Some(q), Some(r)) = (n.checked_div_euclid(d), n.checked_rem_euclid(d)) else {
        return 0;
    };
    round_quotient(q, r, d, n.is_negative(), mode)
}

/// `n / 2^k` rounded per `mode`, for `k <= 126`.
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "d = 2^k with k <= 126: d - 1 >= 0"
)]
pub(crate) const fn shr_round_wide(n: i128, k: u32, mode: Rounding) -> i128 {
    let d = 1i128 << k;
    round_quotient(n >> k, n & (d - 1), d, n.is_negative(), mode)
}

/// The rounded quotient, from the quotient `q` and the remainder `r < d` of
/// the magnitudes, for a quotient whose sign is `negative`. Precondition:
/// `q < 2^126`, so that the next integer fits with its sign.
///
/// It serves the quotients whose divisor exceeds 64 bits: the callers
/// divide twice and join the two remainders (`docs/math/wide.md`, W6).
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r < d by the precondition: d - r is in (0, d]; q < 2^126, so q + 1 fits an i128 and has an opposite"
)]
pub(crate) const fn round_magnitude_wide(
    q: u128,
    r: u128,
    d: u128,
    negative: bool,
    mode: Rounding,
) -> i128 {
    // The candidates are q and q + 1, in magnitude.
    let away = if r == 0 {
        false
    } else {
        match mode {
            Rounding::Floor => negative,
            Rounding::Ceil => !negative,
            Rounding::Trunc => false,
            Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
                // Compare r with d - r instead of 2r with d: no overflow.
                let rest = d - r;
                if r > rest {
                    true
                } else if r < rest {
                    false
                } else {
                    match mode {
                        Rounding::NearestTiesAway => true,
                        Rounding::NearestTiesEven => q & 1 != 0,
                        _ => !negative,
                    }
                }
            }
        }
    };
    let mag = (q + away as u128).cast_signed();
    if negative { -mag } else { mag }
}

/// Integer square root with remainder of a 128-bit value: the largest `q`
/// with `q * q <= n`, and `n - q * q` (which is at most `2 * q`).
///
/// A value of one word is the root of that word ([`isqrt_rem`]). A larger
/// one is shifted left by an even count until its high word is at least
/// `2^62`; the root of that word, one division by it and one correction
/// give the root of the shifted value ([`isqrt_normalized`]), and the
/// root of `n` is that root shifted right by half the count. The
/// remainder is `n` less the square of the root. No step on the whole
/// width: see `docs/math/sqrt.md`.
pub(crate) const fn isqrt_rem_wide(n: u128) -> (u128, u128) {
    #[expect(clippy::cast_possible_truncation, reason = "the two words of a u128")]
    let (hi, lo) = ((n >> 64) as u64, n as u64);
    if hi == 0 {
        let (q, rem) = isqrt_rem(lo);
        return (q as u128, rem as u128);
    }
    let shift = hi.leading_zeros() & !1;
    let q = (isqrt_normalized(n << shift) >> (shift / 2)) as u128;
    // q is the root of n: q * q <= n, and the product is exact.
    (q, n.wrapping_sub(q.wrapping_mul(q)))
}

/// The integer square root of a 128-bit value whose high word is at least
/// `2^62`.
///
/// With the value written `hi * 2^64 + a1 * 2^32 + a0`, the root `s1` of
/// `hi` and its remainder `r1`: the quotient `q` of `r1 * 2^32 + a1` by
/// `2 * s1`, with remainder `u`, gives the candidate `s1 * 2^32 + q`,
/// which is the root or one more. It is one more exactly when
/// `u * 2^32 + a0 < q * q`. The division is taken on the halves, so that
/// its dividend fits one word.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "twice the remainder is even, so the low bit of a1 is added without a carry; u is a u64, so the left side of the test is below 2^97, and q * q is the product of two u64; s1 is a u64 that is not zero, so s1 * 2^32 + q fits a u128 and exceeds the one that may be taken off"
)]
pub(crate) const fn isqrt_normalized(n: u128) -> u64 {
    #[expect(clippy::cast_possible_truncation, reason = "the two words of a u128")]
    let (hi, lo) = ((n >> 64) as u64, n as u64);
    let (s1, r1) = isqrt_rem_word(hi);
    let (a1, a0) = (lo >> 32, lo & 0xffff_ffff);
    // floor((r1 * 2^32 + a1) / (2 * s1)), from the halves.
    // r1 <= 2 * s1 < 2^33 and a1 < 2^32: the sum is below 2^64. The
    // product q * s1 is at most the dividend, and the remainder below
    // s1, so twice it fits. None of the three wraps.
    let half = (r1 << 31).wrapping_add(a1 >> 1);
    let q = div_nz(half, s1);
    let u = (half.wrapping_sub(q.wrapping_mul(s1)) << 1) + (a1 & 1);
    let over = (((u as u128) << 32) + a0 as u128) < (q as u128) * (q as u128);
    let root = ((s1 as u128) << 32) + q as u128 - over as u128;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the root of a u128, below 2^64"
    )]
    {
        root as u64
    }
}

/// The integer square root with remainder of a word that is at least
/// `2^62`: the step of [`isqrt_normalized`] on half the width, from the
/// root of the high half ([`isqrt_rem_half`]). Its division is one of 32
/// bits.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "twice the remainder is even, so the low bit of b1 is added without a carry; u is a u32, so the left side of the test is below 2^49, and q * q is the product of two u32; s0 is at least 2^15, so s0 * 2^16 + q fits a u64 and exceeds the one that may be taken off"
)]
pub(crate) const fn isqrt_rem_word(n: u64) -> (u64, u64) {
    #[expect(clippy::cast_possible_truncation, reason = "the two halves of a u64")]
    let (hi, lo) = ((n >> 32) as u32, n as u32);
    let (s0, r0) = isqrt_rem_half(hi);
    let (b1, b0) = (lo >> 16, lo & 0xffff);
    // As in `isqrt_normalized`, on half the width: none of these wraps.
    let half = (r0 << 15).wrapping_add(b1 >> 1);
    let q = match half.checked_div(s0) {
        Some(q) => q,
        None => 0,
    };
    let u = (half.wrapping_sub(q.wrapping_mul(s0)) << 1) + (b1 & 1);
    let over = (((u as u64) << 16) + b0 as u64) < (q as u64) * (q as u64);
    let s1 = ((s0 as u64) << 16) + q as u64 - over as u64;
    // s1 is the root of n: s1 * s1 <= n.
    (s1, n.wrapping_sub(s1.wrapping_mul(s1)))
}

/// The integer square root with remainder of a half word that is at least
/// `2^30`: the sixteen steps of [`isqrt_rem`], on 32 bits.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is below 2^31 and has no bit at or below the current one, so the sums fit; the remainder is tested against t before the subtraction"
)]
pub(crate) const fn isqrt_rem_half(n: u32) -> (u32, u32) {
    let (mut rem, mut q, mut bit) = (n, 0u32, 1u32 << 30);
    while bit != 0 {
        let t = q + bit;
        q >>= 1;
        if rem >= t {
            rem -= t;
            q += bit;
        }
        bit >>= 2;
    }
    (q, rem)
}

/// The square root of `n`, rounded per `mode`, by the rule of
/// [`sqrt_round`](crate::convert::sqrt_round): exact when the remainder is
/// zero, above the midpoint exactly when the remainder exceeds the root,
/// never on a midpoint. The result is at most `2^64`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is the root of a u128, below 2^64"
)]
pub(crate) const fn sqrt_round_wide(n: u128, mode: Rounding) -> u128 {
    let (q, rem) = isqrt_rem_wide(n);
    let up = match mode {
        Rounding::Floor | Rounding::Trunc => false,
        Rounding::Ceil => rem != 0,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => rem > q,
    };
    q + up as u128
}

/// `x` as an `i64`, or `None` if it does not fit.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the cast follows the test that x fits"
)]
pub(crate) const fn fit_i64(x: i128) -> Option<i64> {
    if x >= i64::MIN as i128 && x <= i64::MAX as i128 {
        Some(x as i64)
    } else {
        None
    }
}

/// An exact sum of 128-bit terms, however many: the sum modulo `2^128` and
/// the number of times it went round. The true sum is
/// `low + wraps * 2^128`, so it is `low` exactly when `wraps` is zero.
#[derive(Clone, Copy)]
pub(crate) struct Sum {
    low: i128,
    wraps: i64,
}

impl Sum {
    /// The empty sum.
    pub(crate) const ZERO: Self = Self { low: 0, wraps: 0 };

    /// The sum with one more term. Precondition: fewer than `2^63` terms
    /// in all, which every slice satisfies.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "one step per term at most, and a slice has fewer than 2^63 terms"
    )]
    pub(crate) const fn add(self, term: i128) -> Self {
        let (low, wrapped) = self.low.overflowing_add(term);
        // A positive term that goes round leaves `low` short of `2^128`; a
        // negative one leaves it over by as much.
        let wraps = if !wrapped {
            self.wraps
        } else if term < 0 {
            self.wraps - 1
        } else {
            self.wraps + 1
        };
        Self { low, wraps }
    }

    /// The sum, or `None` if it leaves an `i128`. A partial sum that left
    /// and came back is not refused.
    #[inline]
    pub(crate) const fn total(self) -> Option<i128> {
        if self.wraps == 0 {
            Some(self.low)
        } else {
            None
        }
    }

    /// The end of the `i128` range on the side of a sum that left it: the
    /// smallest `i128` for a sum below the range, the largest otherwise.
    /// Meant for a sum whose [`total`](Self::total) is `None`.
    #[inline]
    pub(crate) const fn bound(self) -> i128 {
        if self.wraps.is_negative() {
            i128::MIN
        } else {
            i128::MAX
        }
    }
}

/// `x` clamped to the `i64` range.
#[inline]
pub(crate) const fn sat_i64(x: i128) -> i64 {
    match fit_i64(x) {
        Some(v) => v,
        None if x.is_negative() => i64::MIN,
        None => i64::MAX,
    }
}

/// The product `|y1 - y0| * num` of an interpolation. The two factors are
/// below `2^64`, so it cannot overflow.
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the distance of two i64 and num are both below 2^64: the product is below 2^128"
)]
pub(crate) const fn interp_product(y0: i64, y1: i64, num: u64) -> u128 {
    y1.abs_diff(y0) as u128 * num as u128
}

/// `y0 + (y1 - y0) * num / den` rounded per `mode`, from the quotient `q`
/// and the remainder `r < den` of [`interp_product`] by `den`. For
/// `0 <= num <= den` and `den > 0`, which the callers ensure.
///
/// As on 32 bits ([`interp_round`](crate::convert::interp_round)), the
/// rounding applies to the value itself, not to the step from `y0`. The
/// value lies between `y0` and `y1`, so it always fits.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the result lies between y0 and y1, two i64"
)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "num <= den, which the callers ensure, gives q <= |y1 - y0| < 2^64: the sums with y0 stay below 2^65 in magnitude; r < den where den - r is taken"
)]
pub(crate) const fn interp_round_wide(
    y0: i64,
    y1: i64,
    q: u128,
    r: u64,
    den: u64,
    mode: Rounding,
) -> i64 {
    // q < 2^64: it keeps its value as an i128.
    let q = q.cast_signed();
    // The exact value is base + rem / den with 0 <= rem < den: for a falling
    // slope the floor of -m / den is -q - 1 when r != 0, and rem = den - r.
    let (base, rem) = if y1 >= y0 {
        (y0 as i128 + q, r)
    } else if r == 0 {
        (y0 as i128 - q, 0)
    } else {
        (y0 as i128 - q - 1, den - r)
    };
    round_quotient(base, rem as i128, den as i128, base < 0, mode) as i64
}

/// `y0 + (y1 - y0) * num / den` rounded per `mode`, for a denominator
/// known only when the program runs: the 128-bit product is divided with
/// a reciprocal computed without a division. `y0` for `den = 0`, which the
/// callers exclude.
///
/// Under the model checker the division is the plain one
/// ([`div_rem_plain`]), as for
/// [`div_round_wide_run`](crate::convert::div_round_wide_run).
#[inline]
pub(crate) const fn interp_round_run(y0: i64, y1: i64, num: u64, den: u64, mode: Rounding) -> i64 {
    if den == 0 {
        return y0;
    }
    let m = interp_product(y0, y1, num);
    #[cfg(kani)]
    let (q, r) = div_rem_plain(m, den);
    #[cfg(not(kani))]
    let (q, r) = match Reciprocal::of(den) {
        Some(by) => by.div_rem_wide(m),
        // Unreachable: the divisor is not zero.
        None => return y0,
    };
    interp_round_wide(y0, y1, q, r, den, mode)
}

/// `(floor(n / d), n mod d)` by the division of the language, and zeros for
/// `d = 0`: what the model checker reads in place of the reciprocal, and
/// what the tests compare the reciprocal with.
#[cfg(any(test, kani))]
pub(crate) const fn div_rem_plain(n: u128, d: u64) -> (u128, u64) {
    match (n.checked_div(d as u128), n.checked_rem(d as u128)) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a remainder is below its divisor, a u64"
        )]
        (Some(q), Some(r)) => (q, r as u64),
        _ => (0, 0),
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

    #[test]
    fn div_round_wide_table() {
        // Columns as MODES.
        for (n, d, want) in [
            (7i128, 2i128, [3i128, 4, 3, 4, 4, 4]),
            (-7, 2, [-4, -3, -3, -4, -4, -3]),
            (5, 2, [2, 3, 2, 3, 2, 3]),
            (-5, 2, [-3, -2, -2, -3, -2, -2]),
            (1, 2, [0, 1, 0, 1, 0, 1]),
            (-1, 2, [-1, 0, 0, -1, 0, 0]),
            (7, 3, [2, 3, 2, 2, 2, 2]),
            (8, 3, [2, 3, 2, 3, 3, 3]),
            (-7, 3, [-3, -2, -2, -2, -2, -2]),
            (-8, 3, [-3, -2, -2, -3, -3, -3]),
            (6, 3, [2; 6]),
            (-6, 3, [-2; 6]),
            (0, 5, [0; 6]),
            (9, 1, [9; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(div_round_wide(n, d, mode), want, "{n} / {d} {mode:?}");
            }
        }
    }

    #[test]
    fn div_round_wide_extremes() {
        let big = 1i128 << 126;
        for mode in MODES {
            assert_eq!(div_round_wide(i128::MAX, 1, mode), i128::MAX);
            assert_eq!(div_round_wide(i128::MIN, 1, mode), i128::MIN);
            assert_eq!(div_round_wide(big, big, mode), 1);
            assert_eq!(div_round_wide(-big, big, mode), -1);
            assert_eq!(div_round_wide(3 * (big / 2), big, mode) * 2, {
                // 1.5: a tie beside the largest divisor.
                match mode {
                    Floor | Trunc => 2,
                    _ => 4,
                }
            });
        }
        // A remainder beside the divisor: d - r does not overflow.
        assert_eq!(div_round_wide(i128::MAX - 1, i128::MAX, NearestTiesEven), 1);
        assert_eq!(div_round_wide(i128::MAX - 1, i128::MAX, Floor), 0);
        assert_eq!(div_round_wide(-(i128::MAX - 1), i128::MAX, Floor), -1);
        assert_eq!(div_round_wide(1, i128::MAX, NearestTiesAway), 0);
        assert_eq!(div_round_wide(1, i128::MAX, Ceil), 1);
    }

    #[test]
    fn shr_round_wide_is_the_division() {
        let values = [
            0i128,
            1,
            -1,
            2,
            3,
            -3,
            5,
            -5,
            6,
            7,
            -7,
            12,
            -12,
            (1 << 62) + 1,
            -(1 << 62) - 1,
            (1 << 100) + (1 << 99),
            -(1 << 100) - (1 << 99),
            (1 << 126) - 1,
            -(1 << 126),
            i128::MAX,
            i128::MIN,
        ];
        for n in values {
            for k in [0u32, 1, 2, 3, 31, 62, 63, 64, 100, 125, 126] {
                for mode in MODES {
                    assert_eq!(
                        shr_round_wide(n, k, mode),
                        div_round_wide(n, 1 << k, mode),
                        "{n} >> {k} {mode:?}"
                    );
                }
            }
        }
        // 5 / 4 and -5 / 4, 6 / 4 and -6 / 4 (ties). Columns as MODES.
        for (n, want) in [
            (5i128, [1i128, 2, 1, 1, 1, 1]),
            (-5, [-2, -1, -1, -1, -1, -1]),
            (6, [1, 2, 1, 2, 2, 2]),
            (-6, [-2, -1, -1, -2, -2, -1]),
            (10, [2, 3, 2, 3, 2, 3]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(shr_round_wide(n, 2, mode), want, "{n} {mode:?}");
            }
        }
    }

    #[test]
    fn round_magnitude_wide_table() {
        let ten36 = 10u128.pow(36);
        let odd = (1u128 << 100) + 1;
        let big = (1u128 << 126) - 2;
        // (q, r, d, negative): the magnitude q + r / d. Columns as MODES.
        for (q, r, d, negative, want) in [
            // 3.5 and 2.5, of each sign: ties.
            (3u128, 1u128, 2u128, false, [3i128, 4, 3, 4, 4, 4]),
            (3, 1, 2, true, [-4, -3, -3, -4, -4, -3]),
            (2, 1, 2, false, [2, 3, 2, 3, 2, 3]),
            (2, 1, 2, true, [-3, -2, -2, -3, -2, -2]),
            // 2 + 1/3 and 2 + 2/3.
            (2, 1, 3, false, [2, 3, 2, 2, 2, 2]),
            (2, 2, 3, false, [2, 3, 2, 3, 3, 3]),
            (2, 1, 3, true, [-3, -2, -2, -2, -2, -2]),
            (2, 2, 3, true, [-3, -2, -2, -3, -3, -3]),
            // Exact, and zero of either sign.
            (5, 0, 7, false, [5; 6]),
            (5, 0, 7, true, [-5; 6]),
            (0, 0, 1, true, [0; 6]),
            (0, 0, 1, false, [0; 6]),
            // A half below one.
            (0, 1, 2, false, [0, 1, 0, 1, 0, 1]),
            (0, 1, 2, true, [-1, 0, 0, -1, 0, 0]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    round_magnitude_wide(q, r, d, negative, mode),
                    want,
                    "{q} {r} {d} {negative} {mode:?}"
                );
            }
        }
        // Divisors beyond 64 bits: a tie on 10^36 beside an odd quotient,
        // one unit on each side of it, and the largest quotient there is.
        for (q, r, d, up) in [
            (
                odd,
                ten36 / 2,
                ten36,
                [false, true, false, true, true, true],
            ),
            (
                odd,
                ten36 / 2 + 1,
                ten36,
                [false, true, false, true, true, true],
            ),
            (
                odd,
                ten36 / 2 - 1,
                ten36,
                [false, true, false, false, false, false],
            ),
            (
                odd - 1,
                ten36 / 2,
                ten36,
                [false, true, false, true, false, true],
            ),
            (
                big,
                (1 << 125) - 1,
                1 << 125,
                [false, true, false, true, true, true],
            ),
            (big, 1, 1 << 125, [false, true, false, false, false, false]),
        ] {
            for (mode, up) in MODES.into_iter().zip(up) {
                let want = (q + up as u128).cast_signed();
                assert_eq!(
                    round_magnitude_wide(q, r, d, false, mode),
                    want,
                    "{q} {r} {mode:?}"
                );
                // The opposite value, by the opposite mode.
                let mirror = match mode {
                    Floor => Ceil,
                    Ceil => Floor,
                    other => other,
                };
                if mode != NearestTiesUp {
                    assert_eq!(
                        round_magnitude_wide(q, r, d, true, mirror),
                        -want,
                        "-{q} {r} {mirror:?}"
                    );
                }
            }
        }
        // A negative tie goes up, to the smaller magnitude.
        assert_eq!(
            round_magnitude_wide(odd, ten36 / 2, ten36, true, NearestTiesUp),
            -odd.cast_signed()
        );
    }

    /// On either side of the two words: at every bit length of the
    /// radicand the root has half as many bits, rounded up, and is the
    /// root.
    #[test]
    fn isqrt_rem_wide_at_every_bit_length() {
        assert_eq!(isqrt_rem_wide(0), (0, 0));
        for k in 0..128u32 {
            let ones = u128::MAX >> (127 - k);
            for n in [1u128 << k, (1 << k) | 1, ones] {
                let (q, rem) = isqrt_rem_wide(n);
                assert_eq!(128 - q.leading_zeros(), (k + 2) / 2, "{n}");
                assert_eq!(q * q + rem, n, "{n}");
                assert!(rem <= 2 * q, "{n}");
            }
        }
    }

    #[test]
    fn isqrt_rem_half_table() {
        for (n, want) in [
            (1u32 << 30, (1u32 << 15, 0u32)),
            ((1 << 30) + 1, (1 << 15, 1)),
            // 32769^2 = 2^30 + 2^16 + 1.
            ((1 << 30) + (1 << 16), (1 << 15, 1 << 16)),
            ((1 << 30) + (1 << 16) + 1, ((1 << 15) + 1, 0)),
            // 46340^2 = 2147395600, 46341^2 = 2147488281.
            (0x7fff_ffff, (46_340, 88_047)),
            (1 << 31, (46_340, 88_048)),
            // 65535^2 = 2^32 - 2^17 + 1.
            (u32::MAX - (1 << 17) + 2, (65_535, 0)),
            (u32::MAX - (1 << 17) + 1, (65_534, 131_068)),
            (u32::MAX - (1 << 17) + 3, (65_535, 1)),
            (u32::MAX, (65_535, 131_070)),
        ] {
            assert_eq!(isqrt_rem_half(n), want, "{n}");
        }
    }

    #[test]
    fn isqrt_rem_word_table() {
        for (n, want) in [
            (1u64 << 62, (1u64 << 31, 0u64)),
            ((1 << 62) + 1, (1 << 31, 1)),
            // (2^31 + 1)^2 = 2^62 + 2^32 + 1: the candidate is one more
            // than the root just below it.
            ((1 << 62) + (1 << 32), (1 << 31, 1 << 32)),
            ((1 << 62) + (1 << 32) + 1, ((1 << 31) + 1, 0)),
            // 3037000499^2 = 9223372030926249001, the root of 2^63.
            (1 << 63, (3_037_000_499, 5_928_526_807)),
            (9_223_372_030_926_249_001, (3_037_000_499, 0)),
            (9_223_372_030_926_249_000, (3_037_000_498, 6_074_000_996)),
            // The root of the high half is 65535 with the largest
            // remainder: the quotient is 2^16 and one is taken off.
            (0xffff_ffff_0000_0000, (u32::MAX as u64, u32::MAX as u64)),
            // (2^32 - 1)^2 = 2^64 - 2^33 + 1.
            (u64::MAX - (1 << 33) + 2, (u32::MAX as u64, 0)),
            (u64::MAX - (1 << 33) + 1, ((1 << 32) - 2, (1 << 33) - 4)),
            (u64::MAX, (u32::MAX as u64, (1 << 33) - 2)),
        ] {
            assert_eq!(isqrt_rem_word(n), want, "{n}");
        }
    }

    /// The root of a word from the root of its high half is the root the
    /// loop on the whole word finds, and the root of two words is the
    /// root: around squares, and on values without structure.
    #[test]
    fn isqrt_by_division_is_the_root() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            x
        };
        for _ in 0..20_000 {
            let word = next() | (1 << 62);
            assert_eq!(
                isqrt_rem_word(word),
                crate::convert::isqrt_rem(word),
                "{word}"
            );
            let root = next() | (1 << 63);
            for s in [root, root & !0xffff_ffff, root | 0xffff_ffff] {
                let square = s as u128 * s as u128;
                assert_eq!(isqrt_normalized(square), s, "{s}");
                assert_eq!(isqrt_normalized(square - 1), s - 1, "{s}");
                assert_eq!(
                    isqrt_normalized(square + next() as u128 % (2 * s as u128)),
                    s
                );
            }
            let n = ((word as u128) << 64) | next() as u128;
            let q = isqrt_normalized(n) as u128;
            assert!(q * q <= n, "{n}");
            assert!(
                (q + 1).checked_mul(q + 1).is_none_or(|above| n < above),
                "{n}"
            );
        }
    }

    #[test]
    fn isqrt_rem_wide_table() {
        let top = u64::MAX as u128;
        for (n, want) in [
            (0u128, (0u128, 0u128)),
            (1, (1, 0)),
            (2, (1, 1)),
            (3, (1, 2)),
            (4, (2, 0)),
            (15, (3, 6)),
            (16, (4, 0)),
            (17, (4, 1)),
            (99, (9, 18)),
            (1 << 64, (1 << 32, 0)),
            ((1 << 64) - 1, ((1 << 32) - 1, (1 << 33) - 2)),
            (1 << 126, (1 << 63, 0)),
            ((1 << 126) - 1, ((1 << 63) - 1, (1 << 64) - 2)),
            // sqrt(2^127) = 13043817825332782212.5.
            (
                1 << 127,
                (
                    13_043_817_825_332_782_212,
                    (1 << 127) - 13_043_817_825_332_782_212u128.pow(2),
                ),
            ),
            (top * top, (top, 0)),
            (top * top - 1, (top - 1, 2 * (top - 1))),
            // (2^64 - 1)^2 = 2^128 - 2^65 + 1.
            (u128::MAX, (top, (1 << 65) - 2)),
        ] {
            assert_eq!(isqrt_rem_wide(n), want, "{n}");
        }
    }

    #[test]
    fn isqrt_rem_wide_is_the_root() {
        // Around every square of a root with one or two bits set, and of
        // the roots beside it: the root, its square below and above.
        let check = |q: u128| {
            let square = q * q;
            assert_eq!(isqrt_rem_wide(square), (q, 0), "{q}");
            if q > 0 {
                assert_eq!(isqrt_rem_wide(square - 1), (q - 1, 2 * (q - 1)), "{q}");
                assert_eq!(isqrt_rem_wide(square + q), (q, q), "{q}");
            }
            if let Some(last) = square.checked_add(2 * q) {
                assert_eq!(isqrt_rem_wide(last), (q, 2 * q), "{q}");
            }
        };
        check(0);
        check(u64::MAX as u128);
        for i in 0..64 {
            for j in 0..=i {
                let q = (1u128 << i) | (1u128 << j);
                for q in [q - 1, q, q + 1] {
                    if q <= u64::MAX as u128 {
                        check(q);
                    }
                }
            }
        }
        // The 64-bit kernel, on its whole width.
        for n in [0u64, 1, 2, 3, 99, 1 << 62, (1 << 62) + 1, u64::MAX] {
            let (q, rem) = crate::convert::isqrt_rem(n);
            assert_eq!(isqrt_rem_wide(n as u128), (q as u128, rem as u128), "{n}");
        }
    }

    #[test]
    fn sqrt_round_wide_table() {
        let top = u64::MAX as u128;
        // Columns as MODES.
        for (n, want) in [
            (0u128, [0u128; 6]),
            (1, [1; 6]),
            // sqrt(2) = 1.41, sqrt(3) = 1.73.
            (2, [1, 2, 1, 1, 1, 1]),
            (3, [1, 2, 1, 2, 2, 2]),
            (4, [2; 6]),
            // sqrt(6) = 2.449: the remainder equals the root, below the
            // midpoint. sqrt(7) = 2.646.
            (6, [2, 3, 2, 2, 2, 2]),
            (7, [2, 3, 2, 3, 3, 3]),
            // 10^18 + 1/2 squared is 10^36 + 10^18 + 1/4.
            (
                10u128.pow(36) + 10u128.pow(18),
                [
                    10u128.pow(18),
                    10u128.pow(18) + 1,
                    10u128.pow(18),
                    10u128.pow(18),
                    10u128.pow(18),
                    10u128.pow(18),
                ],
            ),
            (
                10u128.pow(36) + 10u128.pow(18) + 1,
                [
                    10u128.pow(18),
                    10u128.pow(18) + 1,
                    10u128.pow(18),
                    10u128.pow(18) + 1,
                    10u128.pow(18) + 1,
                    10u128.pow(18) + 1,
                ],
            ),
            (top * top, [top; 6]),
            // The largest radicand: its root rounds up to 2^64.
            (u128::MAX, [top, top + 1, top, top + 1, top + 1, top + 1]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(sqrt_round_wide(n, mode), want, "{n} {mode:?}");
            }
        }
    }

    #[test]
    fn sum_counts_each_time_round() {
        let total = |terms: &[i128]| {
            let mut sum = Sum::ZERO;
            for &t in terms {
                sum = sum.add(t);
            }
            sum.total()
        };
        let (min, max) = (i128::MIN, i128::MAX);
        assert_eq!(total(&[]), Some(0));
        assert_eq!(total(&[5, -7, 3]), Some(1));
        assert_eq!(total(&[max]), Some(max));
        assert_eq!(total(&[min]), Some(min));
        // One step outside, on each side.
        assert_eq!(total(&[max, 1]), None);
        assert_eq!(total(&[min, -1]), None);
        // Out and back: the partial sum does not fit, the total does.
        assert_eq!(total(&[max, 1, -1]), Some(max));
        assert_eq!(total(&[min, -1, 1]), Some(min));
        assert_eq!(total(&[max, max, min, min]), Some(-2));
        assert_eq!(total(&[min, min, max, max]), Some(-2));
        // Twice round one way is not undone by once the other way.
        assert_eq!(total(&[max, max, max, max, min]), None);
        assert_eq!(total(&[min, min, min, max]), None);
        // A term of zero or of the other sign never counts.
        assert_eq!(total(&[max, 0, -1, 1]), Some(max));
        assert_eq!(total(&[-1, max]), Some(max - 1));
    }

    #[test]
    fn fit_and_sat_edges() {
        let (lo, hi) = (i64::MIN as i128, i64::MAX as i128);
        assert_eq!(fit_i64(lo), Some(i64::MIN));
        assert_eq!(fit_i64(hi), Some(i64::MAX));
        assert_eq!(fit_i64(lo - 1), None);
        assert_eq!(fit_i64(hi + 1), None);
        assert_eq!(fit_i64(0), Some(0));
        assert_eq!(fit_i64(-1), Some(-1));
        assert_eq!(sat_i64(lo), i64::MIN);
        assert_eq!(sat_i64(hi), i64::MAX);
        assert_eq!(sat_i64(lo - 1), i64::MIN);
        assert_eq!(sat_i64(hi + 1), i64::MAX);
        assert_eq!(sat_i64(i128::MIN), i64::MIN);
        assert_eq!(sat_i64(i128::MAX), i64::MAX);
        assert_eq!(sat_i64(-42), -42);
    }

    #[test]
    fn interp_round_run_table() {
        const TOP: u64 = u64::MAX;
        const HALF: u64 = 1 << 63;
        const BIG: i64 = 1 << 40;
        // Columns as MODES.
        for (y0, y1, num, den, want) in [
            // Ends and exact points.
            (10i64, 20i64, 0u64, 4u64, [10i64; 6]),
            (10, 20, 4, 4, [20; 6]),
            (10, 20, 2, 4, [15; 6]),
            (20, 10, 2, 4, [15; 6]),
            (7, 7, 3, 8, [7; 6]),
            // 10.25 and 10.75, rising and falling.
            (10, 11, 1, 4, [10, 11, 10, 10, 10, 10]),
            (10, 11, 3, 4, [10, 11, 10, 11, 11, 11]),
            (11, 10, 1, 4, [10, 11, 10, 11, 11, 11]),
            (11, 10, 3, 4, [10, 11, 10, 10, 10, 10]),
            // Ties at 10.5 and 11.5, rising and falling.
            (10, 11, 1, 2, [10, 11, 10, 11, 10, 11]),
            (10, 13, 1, 2, [11, 12, 11, 12, 12, 12]),
            (11, 10, 1, 2, [10, 11, 10, 11, 10, 11]),
            (13, 10, 1, 2, [11, 12, 11, 12, 12, 12]),
            // Negative values: -10.5, -10.25, -10.75, and ties -11.5, -0.5, 0.5.
            (-11, -10, 1, 2, [-11, -10, -10, -11, -10, -10]),
            (-11, -10, 1, 4, [-11, -10, -10, -11, -11, -11]),
            (-10, -11, 1, 4, [-11, -10, -10, -10, -10, -10]),
            (-10, -11, 3, 4, [-11, -10, -10, -11, -11, -11]),
            (-10, -13, 1, 2, [-12, -11, -11, -12, -12, -11]),
            (-1, 0, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (1, 0, 1, 2, [0, 1, 0, 1, 0, 1]),
            (-1, 1, 1, 4, [-1, 0, 0, -1, 0, 0]),
            (1, -1, 1, 4, [0, 1, 0, 1, 0, 1]),
            // Denominator 2^64 - 1 with remainders around 2^63: just below 1,
            // just above 1.5, just above and just below 0.5, where twice the
            // remainder does not fit 64 bits.
            (0, 1, TOP - 1, TOP, [0, 1, 0, 1, 1, 1]),
            (0, 3, HALF, TOP, [1, 2, 1, 2, 2, 2]),
            (0, 1, HALF, TOP, [0, 1, 0, 1, 1, 1]),
            (0, 1, HALF - 1, TOP, [0, 1, 0, 0, 0, 0]),
            (0, -1, HALF, TOP, [-1, 0, 0, -1, -1, -1]),
            // Beyond 32 bits: 2^40 + 0.25 and -2^40 - 0.5.
            (BIG, BIG + 1, 1, 4, [BIG, BIG + 1, BIG, BIG, BIG, BIG]),
            (
                -BIG,
                -BIG - 1,
                1,
                2,
                [-BIG - 1, -BIG, -BIG, -BIG - 1, -BIG, -BIG],
            ),
            // The widest slope, whose length does not fit an i64: a third of
            // it is exact, half of it is -0.5, and all but one part of
            // 2^64 - 1 is one step from the end.
            (i64::MIN, i64::MAX, 1, 3, [-3_074_457_345_618_258_603; 6]),
            (i64::MIN, i64::MAX, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (i64::MAX, i64::MIN, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (i64::MIN, i64::MAX, TOP - 1, TOP, [i64::MAX - 1; 6]),
            (i64::MAX, i64::MIN, TOP - 1, TOP, [i64::MIN + 1; 6]),
            (i64::MIN, i64::MAX, TOP, TOP, [i64::MAX; 6]),
            (i64::MAX, i64::MIN, TOP, TOP, [i64::MIN; 6]),
            // No denominator: the first end.
            (5, 9, 1, 0, [5; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    interp_round_run(y0, y1, num, den, mode),
                    want,
                    "{y0} {y1} {num}/{den} {mode:?}"
                );
            }
        }
    }

    /// The plain division is the one the reciprocal computes.
    #[test]
    fn div_rem_plain_is_the_reciprocal_division() {
        assert_eq!(div_rem_plain(7, 0), (0, 0));
        assert_eq!(div_rem_plain(7, 2), (3, 1));
        assert_eq!(div_rem_plain(u128::MAX, 1), (u128::MAX, 0));
        assert_eq!(div_rem_plain(u128::MAX, u64::MAX), ((1 << 64) + 1, 0));
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..2_000 {
            let n = (next() as u128) << 64 | next() as u128;
            let d = (next() >> (next() % 64)).max(1);
            let want = Reciprocal::of(d).map(|by| by.div_rem_wide(n));
            assert_eq!(Some(div_rem_plain(n, d)), want, "{n} / {d}");
        }
    }

    #[test]
    fn interp_product_reaches_the_top() {
        assert_eq!(interp_product(3, 10, 5), 35);
        assert_eq!(interp_product(10, 3, 5), 35);
        assert_eq!(interp_product(-4, -4, u64::MAX), 0);
        // (2^64 - 1)^2, the largest product: it fits 128 bits.
        assert_eq!(
            interp_product(i64::MIN, i64::MAX, u64::MAX),
            u128::MAX - (1 << 65) + 2
        );
    }
}
