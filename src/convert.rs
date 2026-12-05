use crate::Rounding;

/// Saturate an `i64` into the `i32` range.
#[inline]
pub const fn sat_i32(x: i64) -> i32 {
    if x > i32::MAX as i64 {
        i32::MAX
    } else if x < i32::MIN as i64 {
        i32::MIN
    } else {
        x as i32
    }
}

/// Divide `num` by `den`, rounding the exact quotient according to `mode`.
///
/// Returns `None` if `den == 0`, or if the sign normalisation overflows
/// (`den < 0` and either operand is `i64::MIN`). Otherwise the result is
/// exact to the mode: for `Floor`/`Trunc` it is the floor/truncation of
/// `num / den`; for the nearest modes it is the integer closest to
/// `num / den`, with the tie rule of the mode.
///
/// Correct for negative operands (unlike `(x + d / 2) / d`), with no
/// intermediate overflow.
#[inline]
pub const fn div_round(num: i64, den: i64, mode: Rounding) -> Option<i64> {
    if den > 0 {
        Some(div_round_pos(num, den, mode))
    } else if den == 0 {
        None
    } else {
        match (num.checked_neg(), den.checked_neg()) {
            (Some(n), Some(d)) => Some(div_round_pos(n, d, mode)),
            _ => None,
        }
    }
}

/// [`div_round`] for a divisor known to be positive. Precondition: `d > 0`.
///
/// One hardware division; with a constant `d` the compiler replaces it by a
/// multiplication.
#[inline]
pub(crate) const fn div_round_pos(n: i64, d: i64, mode: Rounding) -> i64 {
    // d > 0, so neither `/` nor `%` can overflow. The pair compiles to one
    // division (and stays cheap for the model checker, unlike n - t * d).
    let t = n / d; // truncated quotient
    let rem = n % d; // same sign as n, |rem| < d
    if rem == 0 {
        return t;
    }
    // Floor quotient q and remainder r in (0, d). rem != 0 implies d >= 2,
    // so |t| <= 2^62 and neither t - 1 nor q + 1 can overflow.
    let (q, r) = if rem.is_negative() {
        (t - 1, rem + d)
    } else {
        (t, rem)
    };
    match mode {
        Rounding::Floor => q,
        Rounding::Trunc => t,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven => {
            let rest = d - r; // in (0, d); avoids the overflow of 2 * r
            if r < rest {
                q
            } else if r > rest {
                q + 1
            } else {
                round_tie(n, q, mode)
            }
        }
    }
}

/// `round(n / 2^k, mode)` with shifts only: [`div_round`] for a power-of-two
/// divisor. Precondition: `k <= 62`.
#[inline]
pub(crate) const fn shr_round(n: i64, k: u32, mode: Rounding) -> i64 {
    if k == 0 {
        return n;
    }
    let q = n >> k; // arithmetic shift: floor quotient
    let r = n & ((1i64 << k) - 1); // remainder in [0, 2^k)
    if r == 0 {
        return q;
    }
    // k >= 1, so |q| <= 2^62 and q + 1 cannot overflow.
    let half = 1i64 << (k - 1);
    match mode {
        Rounding::Floor => q,
        Rounding::Trunc => {
            if n.is_negative() {
                q + 1
            } else {
                q
            }
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven => {
            if r < half {
                q
            } else if r > half {
                q + 1
            } else {
                round_tie(n, q, mode)
            }
        }
    }
}

/// Resolve an exact tie between the floor quotient `q` and `q + 1`, for a
/// dividend `n` (the divisor is positive, so `n` carries the sign).
#[inline]
const fn round_tie(n: i64, q: i64, mode: Rounding) -> i64 {
    let up = match mode {
        // Away from zero: up for a positive value, down (q) for a negative.
        Rounding::NearestTiesAway => n >= 0,
        // To even. Unreachable for Floor and Trunc.
        _ => q & 1 != 0,
    };
    if up { q + 1 } else { q }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rounding::{Floor, NearestTiesAway, NearestTiesEven, Trunc};

    #[test]
    fn sat_i32_edges() {
        assert_eq!(sat_i32(0), 0);
        assert_eq!(sat_i32(-1), -1);
        assert_eq!(sat_i32(i32::MAX as i64), i32::MAX);
        assert_eq!(sat_i32(i32::MAX as i64 + 1), i32::MAX);
        assert_eq!(sat_i32(i32::MIN as i64), i32::MIN);
        assert_eq!(sat_i32(i32::MIN as i64 - 1), i32::MIN);
        assert_eq!(sat_i32(i64::MAX), i32::MAX);
        assert_eq!(sat_i32(i64::MIN), i32::MIN);
    }

    /// Every sign combination and every position relative to a tie.
    #[test]
    fn div_round_table() {
        // (num, den, Floor, Trunc, TiesAway, TiesEven)
        let table = [
            (0, 4, 0, 0, 0, 0),
            (1, 4, 0, 0, 0, 0),
            (2, 4, 0, 0, 1, 0),
            (3, 4, 0, 0, 1, 1),
            (4, 4, 1, 1, 1, 1),
            (5, 4, 1, 1, 1, 1),
            (6, 4, 1, 1, 2, 2),
            (7, 4, 1, 1, 2, 2),
            (10, 4, 2, 2, 3, 2),
            (-1, 4, -1, 0, 0, 0),
            (-2, 4, -1, 0, -1, 0),
            (-3, 4, -1, 0, -1, -1),
            (-4, 4, -1, -1, -1, -1),
            (-5, 4, -2, -1, -1, -1),
            (-6, 4, -2, -1, -2, -2),
            (-10, 4, -3, -2, -3, -2),
            (2, -4, -1, 0, -1, 0),
            (6, -4, -2, -1, -2, -2),
            (7, -4, -2, -1, -2, -2),
            (-2, -4, 0, 0, 1, 0),
            (-6, -4, 1, 1, 2, 2),
            (-7, -4, 1, 1, 2, 2),
            (7, 1, 7, 7, 7, 7),
            (-7, 1, -7, -7, -7, -7),
            (7, -1, -7, -7, -7, -7),
            // Odd divisor: no tie exists.
            (1, 3, 0, 0, 0, 0),
            (2, 3, 0, 0, 1, 1),
            (-1, 3, -1, 0, 0, 0),
            (-2, 3, -1, 0, -1, -1),
        ];
        for (n, d, floor, trunc, away, even) in table {
            assert_eq!(div_round(n, d, Floor), Some(floor), "floor {n}/{d}");
            assert_eq!(div_round(n, d, Trunc), Some(trunc), "trunc {n}/{d}");
            assert_eq!(div_round(n, d, NearestTiesAway), Some(away), "away {n}/{d}");
            assert_eq!(div_round(n, d, NearestTiesEven), Some(even), "even {n}/{d}");
        }
    }

    #[test]
    fn div_round_undefined() {
        for mode in [Floor, Trunc, NearestTiesAway, NearestTiesEven] {
            assert_eq!(div_round(0, 0, mode), None);
            assert_eq!(div_round(5, 0, mode), None);
            assert_eq!(div_round(i64::MIN, -1, mode), None);
            assert_eq!(div_round(i64::MIN, -2, mode), None);
            assert_eq!(div_round(1, i64::MIN, mode), None);
            assert_eq!(div_round(i64::MIN, i64::MIN, mode), None);
        }
    }

    #[test]
    fn div_round_extremes() {
        // i64::MAX = 2 * (2^62 - 1) + 1: remainder 1 of 2 is a tie.
        let half = i64::MAX / 2;
        assert_eq!(div_round(i64::MAX, 2, Floor), Some(half));
        assert_eq!(div_round(i64::MAX, 2, Trunc), Some(half));
        assert_eq!(div_round(i64::MAX, 2, NearestTiesAway), Some(half + 1));
        assert_eq!(div_round(i64::MAX, 2, NearestTiesEven), Some(half + 1)); // half is odd
        assert_eq!(div_round(i64::MIN, 2, Floor), Some(i64::MIN / 2));
        assert_eq!(div_round(i64::MIN, 1, NearestTiesEven), Some(i64::MIN));
        assert_eq!(div_round(i64::MAX, -1, Floor), Some(-i64::MAX));
        assert_eq!(div_round(i64::MAX, i64::MAX, NearestTiesEven), Some(1));
        assert_eq!(div_round(i64::MAX - 1, i64::MAX, Floor), Some(0));
        assert_eq!(div_round(i64::MAX - 1, i64::MAX, NearestTiesEven), Some(1));
        // i64::MIN / i64::MAX = -1.0000000000000000001...
        assert_eq!(div_round(i64::MIN, i64::MAX, Floor), Some(-2));
        assert_eq!(div_round(i64::MIN, i64::MAX, Trunc), Some(-1));
        assert_eq!(div_round(i64::MIN, i64::MAX, NearestTiesAway), Some(-1));
        // Remainder just below and above half of a huge odd divisor.
        assert_eq!(div_round(half, i64::MAX, NearestTiesAway), Some(0));
        assert_eq!(div_round(half + 1, i64::MAX, NearestTiesAway), Some(1));
        assert_eq!(div_round(-half, i64::MAX, NearestTiesEven), Some(0));
        assert_eq!(div_round(-half - 1, i64::MAX, NearestTiesEven), Some(-1));
    }

    const MODES: [Rounding; 4] = [Floor, Trunc, NearestTiesAway, NearestTiesEven];

    /// shr_round agrees with div_round on every shift and around every tie.
    #[test]
    fn shr_round_matches_div_round() {
        for k in 0..=62u32 {
            let d = 1i64 << k;
            let half = d / 2;
            let base = [
                0,
                1,
                -1,
                half,
                -half,
                half + 1,
                half - 1,
                -half - 1,
                -half + 1,
                d,
            ];
            let probes = base
                .into_iter()
                .flat_map(|b| [1i64, 3, -3, 5].map(|m| b.wrapping_mul(m)));
            for n in probes.chain([i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1]) {
                for mode in MODES {
                    assert_eq!(
                        Some(shr_round(n, k, mode)),
                        div_round(n, d, mode),
                        "{n} >> {k} {mode:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn shr_round_table() {
        // n / 4: (n, Floor, Trunc, TiesAway, TiesEven)
        let table = [
            (2, 0, 0, 1, 0),
            (6, 1, 1, 2, 2),
            (10, 2, 2, 3, 2),
            (-2, -1, 0, -1, 0),
            (-6, -2, -1, -2, -2),
            (-10, -3, -2, -3, -2),
            (3, 0, 0, 1, 1),
            (-3, -1, 0, -1, -1),
            (-1, -1, 0, 0, 0),
            (8, 2, 2, 2, 2),
        ];
        for (n, floor, trunc, away, even) in table {
            assert_eq!(shr_round(n, 2, Floor), floor, "floor {n}");
            assert_eq!(shr_round(n, 2, Trunc), trunc, "trunc {n}");
            assert_eq!(shr_round(n, 2, NearestTiesAway), away, "away {n}");
            assert_eq!(shr_round(n, 2, NearestTiesEven), even, "even {n}");
        }
        for mode in MODES {
            assert_eq!(shr_round(i64::MIN, 0, mode), i64::MIN);
            assert_eq!(shr_round(i64::MAX, 0, mode), i64::MAX);
            assert_eq!(shr_round(i64::MIN, 62, mode), -2);
        }
        assert_eq!(shr_round(i64::MAX, 62, Floor), 1);
        assert_eq!(shr_round(i64::MAX, 62, NearestTiesEven), 2);
    }

    #[test]
    fn div_round_pos_matches_public() {
        for n in -60i64..=60 {
            for d in 1i64..=13 {
                for mode in MODES {
                    assert_eq!(Some(div_round_pos(n, d, mode)), div_round(n, d, mode));
                }
            }
        }
    }
}
