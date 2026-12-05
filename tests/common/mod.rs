//! Exact i128 specification of rounded division, written independently of
//! the implementation: it checks a candidate quotient against the definition
//! of each mode instead of recomputing it.

use safenum::Rounding;

/// Is `q` the correct rounding of the exact rational `n / d` under `mode`?
pub fn is_rounded_quotient(n: i128, d: i128, mode: Rounding, q: i128) -> bool {
    assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    match mode {
        Rounding::Floor => q * d <= n && n < (q + 1) * d,
        Rounding::Trunc => {
            let (an, aq) = (n.abs(), q.abs());
            aq * d <= an && an < (aq + 1) * d && (q == 0 || (q < 0) == (n < 0))
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven => {
            let twice_err = (2 * n - 2 * q * d).abs();
            if twice_err < d {
                true
            } else if twice_err == d {
                match mode {
                    // Away from zero: the candidate is the larger magnitude.
                    Rounding::NearestTiesAway => (q * d).abs() > n.abs(),
                    _ => q % 2 == 0,
                }
            } else {
                false
            }
        }
    }
}

pub const MODES: [Rounding; 4] = [
    Rounding::Floor,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
];

pub fn sat(x: i128) -> i128 {
    x.clamp(i32::MIN as i128, i32::MAX as i128)
}

/// The unique integer satisfying `is_rounded_quotient`, found from the floor.
pub fn exact_round(n: i128, d: i128, mode: Rounding) -> i128 {
    let f = n.div_euclid(d);
    for q in [f - 1, f, f + 1] {
        if is_rounded_quotient(n, d, mode, q) {
            return q;
        }
    }
    unreachable!("no rounded quotient near the floor")
}
