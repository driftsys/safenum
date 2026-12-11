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

/// The highest power of four that is at most `n`, the bit the 128-bit
/// square root starts from; zero for `n = 0`. The 128-bit form of
/// [`sqrt_start`](crate::convert::sqrt_start).
pub(crate) const fn sqrt_start_wide(n: u128) -> u128 {
    // A shift by 128, for n = 0, has no result: no bit to start from.
    match (1u128 << 126).checked_shr(n.leading_zeros() & !1) {
        Some(bit) => bit,
        None => 0,
    }
}

/// Integer square root with remainder of a 128-bit value: the largest `q`
/// with `q * q <= n`, and `n - q * q` (which is at most `2 * q`).
///
/// The digit-by-digit method of [`isqrt_rem`](crate::convert::isqrt_rem) on
/// twice the width, no division and no multiplication. The loop starts at
/// the highest power of four in `n` ([`sqrt_start_wide`]) and runs once per
/// bit of the root: half the bit length of `n`, rounded up, so 64 times at
/// most and not at all for zero.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is below 2^127 and has no bit at or below `bit`, so both sums fit; rem >= t is tested before the subtraction"
)]
pub(crate) const fn isqrt_rem_wide(n: u128) -> (u128, u128) {
    let mut rem = n;
    let mut q = 0u128;
    let mut bit = sqrt_start_wide(n);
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

/// `x` clamped to the `i64` range.
#[inline]
pub(crate) const fn sat_i64(x: i128) -> i64 {
    match fit_i64(x) {
        Some(v) => v,
        None if x.is_negative() => i64::MIN,
        None => i64::MAX,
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

    /// The 128-bit loop starts at the highest power of four in the radicand,
    /// so it runs once per bit of the root.
    #[test]
    fn sqrt_start_wide_is_the_highest_power_of_four() {
        for (n, start) in [
            (0u128, 0u128),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 4),
            (15, 4),
            (16, 16),
            (u64::MAX as u128, 1 << 62),
            (1 << 64, 1 << 64),
            (1 << 125, 1 << 124),
            ((1 << 126) - 1, 1 << 124),
            (1 << 126, 1 << 126),
            (1 << 127, 1 << 126),
            (u128::MAX, 1 << 126),
        ] {
            assert_eq!(sqrt_start_wide(n), start, "{n}");
        }
        // Every bit length: the start is a power of four, at most n, and
        // four times it is above n.
        for k in 0..128u32 {
            let ones = u128::MAX >> (127 - k);
            for n in [1u128 << k, (1 << k) | 1, ones] {
                let start = sqrt_start_wide(n);
                assert!(start.is_power_of_two() && start.trailing_zeros() & 1 == 0);
                assert!(start <= n && n / 4 < start, "{n}");
                // The steps of the loop: one per bit of the root.
                let steps = start.trailing_zeros() / 2 + 1;
                assert_eq!(steps, (k + 2) / 2, "{n}");
                assert_eq!(128 - isqrt_rem_wide(n).0.leading_zeros(), steps, "{n}");
            }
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
}
