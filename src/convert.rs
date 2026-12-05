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
/// (`i64::MIN` as numerator or denominator with a negative denominator).
/// Otherwise the result is exact to the mode: for `Floor`/`Trunc` it is the
/// floor/truncation of `num/den`; for the nearest modes it is the integer
/// closest to `num/den`, with the tie rule of the mode.
///
/// Implemented on the floor quotient and a non-negative remainder, so it is
/// correct for negative operands (unlike `(x + d/2) / d`).
pub const fn div_round(num: i64, den: i64, mode: Rounding) -> Option<i64> {
    if den == 0 {
        return None;
    }
    // Normalise so that d > 0.
    let (n, d) = if den < 0 {
        match (num.checked_neg(), den.checked_neg()) {
            (Some(n), Some(d)) => (n, d),
            _ => return None,
        }
    } else {
        (num, den)
    };
    // d > 0: Euclidean division is floor division with r in [0, d).
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    if r == 0 {
        return Some(q);
    }
    // Here r > 0, hence d >= 2 and q + 1 cannot overflow.
    let up = q.saturating_add(1);
    Some(match mode {
        Rounding::Floor => q,
        Rounding::Trunc => {
            if n < 0 {
                up
            } else {
                q
            }
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven => {
            let rest = d - r; // in (0, d); avoids overflow of 2*r
            if r < rest {
                q
            } else if r > rest {
                up
            } else {
                match mode {
                    // Tie: away from zero. Positive -> up, negative -> down (q).
                    Rounding::NearestTiesAway => {
                        if n < 0 {
                            q
                        } else {
                            up
                        }
                    }
                    _ => {
                        if q % 2 == 0 {
                            q
                        } else {
                            up
                        }
                    }
                }
            }
        }
    })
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
}
