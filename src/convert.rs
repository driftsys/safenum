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
