#![allow(dead_code)]
//! The faithful-rounding contract of `docs/math/functions.md`, checked
//! against a high-precision value of the true result.

use super::big::{Big, FRAC, pow_ref};
use safenum::Rounding;
use std::cmp::Ordering;
use std::format;
use std::string::String;

/// The error bound of the exponential kernels, as a power of two: the
/// approximation is within `2^-ETA_LOG2` of a step.
pub const ETA_LOG2: u32 = 25;

/// Allowance for the error of the reference itself, far below `eta`.
const SLACK_LOG2: u32 = 150;

fn pow2(neg_exp: u32) -> Big {
    Big::from_u64(1).shl(FRAC - neg_exp)
}

fn le(a: &Big, b: &Big) -> bool {
    a.cmp(b) != Ordering::Greater
}

/// Does `got` honour the contract for a positive true result `y` (a
/// fixed-point real, in steps of the output format)?
///
/// With `eta` the smaller of `2^-25` and `2^-56 y`:
///
/// * nearest: `|r - y| <= 1/2 + eta`;
/// * `Floor`, `Trunc`: `r <= y` and `y - r < 1 + 2 eta`;
/// * `Ceil`: `r >= y` and `r - y < 1 + 2 eta`;
/// * `Ceil` never returns zero;
/// * `None` only when a result allowed by these bounds would be above
///   `i32::MAX`.
///
/// When `y` is further than `2 eta` from a rounding boundary, exactly one
/// value passes: the correctly rounded one.
pub fn check_faithful(got: Option<i32>, y: &Big, mode: Rounding) -> Result<(), String> {
    let slack = pow2(SLACK_LOG2);
    // The bound is 2^-25 of a step for the largest results; the error is
    // in fact relative, at most 2^-56 of the result for the approximation
    // and twice that for the outward step of a directed mode.
    let smaller = |a: Big, b: Big| if le(&a, &b) { a } else { b };
    let eta = smaller(pow2(ETA_LOG2), y.shr(56));
    let two_eta = smaller(pow2(ETA_LOG2 - 1), y.shr(55));
    let half = pow2(1);
    let one = pow2(0);
    let nearest = matches!(
        mode,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp
    );
    let Some(r) = got else {
        // The smallest true value for which the mode may reach 2^31.
        let top = Big::real(1 << 31);
        let reach = match mode {
            Rounding::Ceil => y.add(&one).add(&two_eta),
            _ if nearest => y.add(&half).add(&eta),
            // Floor of a value below 2^31 always fits.
            _ => y.clone(),
        };
        return if le(&top, &reach.add(&slack)) {
            Ok(())
        } else {
            Err(format!("None for a result that fits ({mode:?})"))
        };
    };
    if r < 0 {
        return Err(format!("negative result {r}"));
    }
    if r == 0 && mode == Rounding::Ceil {
        return Err(String::from("Ceil returned zero for a positive value"));
    }
    let r_real = Big::real(r as u64);
    let dist = r_real.abs_diff(y);
    let above = r_real.cmp(y) == Ordering::Greater;
    let ok = match mode {
        Rounding::Floor | Rounding::Trunc => {
            if above {
                le(&dist, &slack)
            } else {
                dist.cmp(&one.add(&two_eta).add(&slack)) == Ordering::Less
            }
        }
        Rounding::Ceil => {
            if above {
                dist.cmp(&one.add(&two_eta).add(&slack)) == Ordering::Less
            } else {
                le(&dist, &slack)
            }
        }
        _ => le(&dist, &half.add(&eta)),
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{r} is outside the bound for {mode:?} (distance {:e} steps)",
            dist.shr(FRAC - 64).low_u128() as f64 / 2f64.powi(64)
        ))
    }
}

/// The raw arguments `raw / den` for which `base^x * den` is neither
/// rounded to zero nor out of range, with a margin on both sides.
pub fn exp_window(base: super::big::Base, den: u64) -> (i32, i32) {
    let log2_base = match base {
        super::big::Base::Two => 1.0,
        super::big::Base::E => std::f64::consts::LOG2_E,
        super::big::Base::Ten => std::f64::consts::LOG2_10,
    };
    let bits = (den as f64).log2();
    let lo = -(bits + 4.0) / log2_base * den as f64;
    let hi = (32.0 - bits) / log2_base * den as f64;
    (
        lo.max(i32::MIN as f64) as i32,
        hi.min(i32::MAX as f64) as i32,
    )
}

/// The error bound of a logarithm whose result has `scale` steps per unit:
/// `2^-56 * scale` of a step, which is at most `2^-26`.
pub fn log_eta(scale: u64) -> Big {
    Big::real(scale).shr(56)
}

/// Does `got` honour the contract for a true result of either sign, given
/// as a sign (`true` for negative) and a magnitude in steps of the output
/// format? With the bound `eta` of the function:
///
/// * nearest: `|r - y| <= 1/2 + eta`;
/// * `Floor`: `r <= y` and `y - r < 1 + 2 eta`;
/// * `Ceil`: `r >= y` and `r - y < 1 + 2 eta`;
/// * `Trunc`: as `Floor` for a positive `y` and as `Ceil` for a negative
///   one, and never of the opposite sign;
/// * `None` only when a result allowed by these bounds is outside `i32`.
pub fn check_faithful_signed(
    got: Option<i32>,
    neg: bool,
    y: &Big,
    mode: Rounding,
    eta: &Big,
) -> Result<(), String> {
    // Everything is shifted up by 2^40, so that the comparisons are between
    // positive numbers.
    const OFFSET: u64 = 1 << 40;
    let at = |v: i64| Big::real((OFFSET as i64 + v) as u64);
    assert!(y.cmp(&Big::real(1 << 39)) == Ordering::Less);
    let y = if neg { at(0).sub(y) } else { at(0).add(y) };
    let slack = pow2(SLACK_LOG2);
    let near = pow2(1).add(eta);
    let far = pow2(0).add(eta).add(eta);
    let trunc = mode == Rounding::Trunc;
    // Trunc is Floor or Ceil, by the sign of the true result.
    let mode = match mode {
        Rounding::Trunc if neg => Rounding::Ceil,
        Rounding::Trunc => Rounding::Floor,
        m => m,
    };
    // The interval of the reals whose integers are allowed results.
    let (lo, hi) = match mode {
        Rounding::Floor => (y.sub(&far), y.clone()),
        Rounding::Ceil => (y.clone(), y.add(&far)),
        _ => (y.sub(&near), y.add(&near)),
    };
    let Some(r) = got else {
        let below = le(&lo, &at(i32::MIN as i64 - 1).add(&slack));
        let above = le(&at(i32::MAX as i64 + 1), &hi.add(&slack));
        return if below || above {
            Ok(())
        } else {
            Err(format!("None for a result that fits ({mode:?})"))
        };
    };
    if trunc && r != 0 && (r < 0) != neg {
        return Err(format!("Trunc returned {r}, of the opposite sign"));
    }
    let r_real = at(r as i64);
    let ok = match mode {
        // The open end of the interval is strict.
        Rounding::Floor => {
            lo.cmp(&r_real.add(&slack)) == Ordering::Less && le(&r_real, &hi.add(&slack))
        }
        Rounding::Ceil => {
            le(&lo, &r_real.add(&slack)) && r_real.cmp(&hi.add(&slack)) == Ordering::Less
        }
        _ => le(&lo, &r_real.add(&slack)) && le(&r_real, &hi.add(&slack)),
    };
    if ok {
        Ok(())
    } else {
        let dist = r_real.abs_diff(&y);
        Err(format!(
            "{r} is outside the bound for {mode:?} (distance {:e} steps)",
            dist.shr(FRAC - 64).low_u128() as f64 / 2f64.powi(64)
        ))
    }
}

/// Does `got` honour the contract of a power whose true magnitude is `y`
/// steps (as clamped by the reference) and whose sign is `negative`? The
/// bound is that of the exponentials: `eta` is the smaller of `2^-25` and
/// `2^-56 y`. A magnitude the reference clamped is far outside the range:
/// the result is then `None` above it, and below it zero or one step away
/// from zero, by the direction of the mode.
pub fn check_power(
    got: Option<i32>,
    negative: bool,
    y: &Big,
    mode: Rounding,
) -> Result<(), String> {
    if y.is_zero() || le(y, &pow2(64)) {
        // A positive magnitude far below one step.
        let outward = if negative {
            mode == Rounding::Floor
        } else {
            mode == Rounding::Ceil
        };
        let want = match (outward, negative) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => -1,
        };
        return if got == Some(want) {
            Ok(())
        } else {
            Err(format!("{got:?} for a tiny magnitude, expected {want}"))
        };
    }
    if y.cmp(&Big::real(1 << 38)) == Ordering::Greater {
        return if got.is_none() {
            Ok(())
        } else {
            Err(format!("{got:?} for a result far out of range"))
        };
    }
    let eta = if le(&pow2(ETA_LOG2), &y.shr(56)) {
        pow2(ETA_LOG2)
    } else {
        y.shr(56)
    };
    check_faithful_signed(got, negative, y, mode, &eta)
}

/// `n / d` rounded per `mode`, for `d > 0`, from the definition of each
/// mode.
fn round_i128(n: i128, d: i128, mode: Rounding) -> i128 {
    let floor = n.div_euclid(d);
    let rem = n.rem_euclid(d);
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil => rem != 0,
        Rounding::Trunc => n < 0 && rem != 0,
        _ if 2 * rem != d => 2 * rem > d,
        Rounding::NearestTiesAway => n > 0,
        Rounding::NearestTiesEven => floor % 2 != 0,
        _ => true,
    };
    floor + up as i128
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// What the contract of `checked_powi` allows for `(raw / den)^n`.
pub enum PowiSpec {
    /// The result is this in every mode but the rounding of an exact
    /// fraction `num / den`.
    Exact(i128, i128),
    /// The result is exactly this.
    Fixed(Option<i32>),
    /// The result is faithful to this magnitude, with this sign.
    Faithful(bool, Big),
}

/// The contract of `checked_powi` for `(raw / den)^n`, with `x = p / q`
/// in lowest terms:
///
/// * `x^0` is one, `0^n` is zero for `n > 0` and `None` for `n < 0`;
/// * the result is correctly rounded (or `None` if the rounded value does
///   not fit) when `p^|n|` and `q^|n|` are below 2^33, and when the exact
///   result is a value of the format or halfway between two;
/// * otherwise it is faithful to the high-precision value, with the bound
///   of the exponentials (a correctly rounded result is faithful too).
pub fn powi_spec(raw: i32, n: i32, den: u64) -> PowiSpec {
    if n == 0 {
        return PowiSpec::Fixed(Some(den as i32));
    }
    if raw == 0 {
        return PowiSpec::Fixed((n > 0).then_some(0));
    }
    let (a, e) = (raw.unsigned_abs() as u128, n.unsigned_abs());
    let negative = raw < 0 && n % 2 != 0;
    let g = gcd(a, den as u128);
    let (p, q) = (a / g, den as u128 / g);
    // |x|^n * den = den * u^e / v^e.
    let (u, v) = if n > 0 { (p, q) } else { (q, p) };
    if let Some((ue, ve)) = u.checked_pow(e).zip(v.checked_pow(e))
        && let Some(num) = ue.checked_mul(den as u128)
    {
        let g = gcd(num, ve);
        let (num, d) = (num / g, ve / g);
        if d <= 2 || (ue < 1 << 33 && ve < 1 << 33) {
            let num = if negative {
                -(num.min(1 << 100) as i128)
            } else {
                num.min(1 << 100) as i128
            };
            return PowiSpec::Exact(num, d as i128);
        }
    }
    PowiSpec::Faithful(negative, pow_ref(a as u64, den, n as i64, den))
}

impl PowiSpec {
    pub fn check(&self, got: Option<i32>, mode: Rounding) -> Result<(), String> {
        let expect = |want: Option<i32>| {
            if got == want {
                Ok(())
            } else {
                Err(format!("{got:?}, expected exactly {want:?}"))
            }
        };
        match self {
            PowiSpec::Fixed(want) => expect(*want),
            PowiSpec::Exact(num, d) => expect(i32::try_from(round_i128(*num, *d, mode)).ok()),
            PowiSpec::Faithful(negative, y) => check_power(got, *negative, y, mode),
        }
    }
}

/// Does `got` honour the contract of `checked_powi` for `(raw / den)^n`?
pub fn check_powi(
    got: Option<i32>,
    raw: i32,
    n: i32,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    powi_spec(raw, n, den).check(got, mode)
}
