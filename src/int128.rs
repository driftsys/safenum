//! The 128-bit rounding kernels of the 64-bit types.
//!
//! [`Fx64`](crate::Fx64) and [`Dec64`](crate::Dec64) need products and scaled
//! numerators of a magnitude up to 2^126. They are held in the native `i128`.
//! A shift is rounded here; a division is rounded by the reciprocal kernels
//! of `src/convert.rs`, and [`div_round_wide`] is the plain division they
//! are tested and proved against.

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
