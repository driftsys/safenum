//! Exact i128 specification of rounded division, written independently of
//! the implementation: it checks a candidate quotient against the definition
//! of each mode instead of recomputing it.

pub mod big;
pub mod faithful;

use safenum::{ParseDecError, Rounding};

/// Is `q` the correct rounding of the exact rational `n / d` under `mode`?
pub fn is_rounded_quotient(n: i128, d: i128, mode: Rounding, q: i128) -> bool {
    assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    match mode {
        Rounding::Floor => q * d <= n && n < (q + 1) * d,
        Rounding::Ceil => (q - 1) * d < n && n <= q * d,
        Rounding::Trunc => {
            let (an, aq) = (n.abs(), q.abs());
            aq * d <= an && an < (aq + 1) * d && (q == 0 || (q < 0) == (n < 0))
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let twice_err = (2 * n - 2 * q * d).abs();
            if twice_err < d {
                true
            } else if twice_err == d {
                match mode {
                    // Away from zero: the candidate is the larger magnitude.
                    Rounding::NearestTiesAway => (q * d).abs() > n.abs(),
                    // Towards +infinity: the candidate is the upper one.
                    Rounding::NearestTiesUp => q * d > n,
                    _ => q % 2 == 0,
                }
            } else {
                false
            }
        }
    }
}

/// Is `r` the correct rounding of the real square root of `n` under `mode`?
/// Checked from the definition, by squaring. A root is never on a midpoint,
/// so the nearest modes share one condition.
pub fn is_rounded_sqrt(n: u128, mode: Rounding, r: u128) -> bool {
    match mode {
        Rounding::Floor | Rounding::Trunc => r * r <= n && n < (r + 1) * (r + 1),
        Rounding::Ceil => n <= r * r && (r == 0 || (r - 1) * (r - 1) < n),
        _ => {
            // (r - 1/2)^2 < n < (r + 1/2)^2, multiplied by 4.
            4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n)
        }
    }
}

pub const MODES: [Rounding; 6] = [
    Rounding::Floor,
    Rounding::Ceil,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
    Rounding::NearestTiesUp,
];

/// `Some(x)` when `x` is an `i32`, as the `checked_` operations return it.
pub fn fit(x: i128) -> Option<i128> {
    (x == sat(x)).then_some(x)
}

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

/// An independent reading of decimal text with `d` digits, in i128.
pub fn parse_ref(text: &str, d: u32) -> Result<i128, ParseDecError> {
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) if !f.is_empty() => (i, f),
        Some(_) => return Err(ParseDecError::Invalid),
        None => (body, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int.is_empty() || !digits(int) || !digits(frac) {
        return Err(ParseDecError::Invalid);
    }
    if frac.len() > d as usize {
        return Err(ParseDecError::TooManyDigits);
    }
    let mut all = String::from(int);
    all.push_str(frac);
    all.extend(std::iter::repeat_n('0', d as usize - frac.len()));
    // Long inputs are out of range whatever their digits; keep i128 safe.
    let trimmed = all.trim_start_matches('0');
    if trimmed.len() > 30 {
        return Err(ParseDecError::OutOfRange);
    }
    let mag: i128 = if trimmed.is_empty() {
        0
    } else {
        trimmed.parse().map_err(|_| ParseDecError::Invalid)?
    };
    fit(if neg { -mag } else { mag }).ok_or(ParseDecError::OutOfRange)
}
