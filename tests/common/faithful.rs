#![allow(dead_code)]
//! The faithful-rounding contract of `docs/math/functions.md`, checked
//! against a high-precision value of the true result.

use super::big::{
    Big, FRAC, atan2_ref, atan2_ref_wide, degrees_ref, pi, pow_ref, powr_ref, radians_ref,
    recip_real, sin_cos_ref, sin_cos_turns_ref, split_real,
};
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
/// `2^-56 * scale` of a step, which is at most `2^-26`; up to the scale
/// `2^16`, where the short kernel serves the format, `2^-35 * scale`,
/// which is at most `2^-19`.
pub fn log_eta(scale: u64) -> Big {
    if scale <= LOG_SHORT_SCALE {
        Big::real(scale).shr(35)
    } else {
        log_eta_full(scale)
    }
}

/// The largest scale of the short kernel of the logarithms.
pub const LOG_SHORT_SCALE: u64 = 1 << 16;

/// The bound of the full kernel of the logarithms, at any scale: `2^-56 *
/// scale` of a step.
pub fn log_eta_full(scale: u64) -> Big {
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
    match rational_spec(u, v, e, negative, den) {
        Some(spec) => spec,
        None => PowiSpec::Faithful(negative, pow_ref(a as u64, den, n as i64, den)),
    }
}

/// `den * (u / v)^e`, with its sign, when the contract asks for its
/// correct rounding: `u^e` and `v^e` below 2^33, or a result that is a
/// value of the format or halfway between two.
fn rational_spec(u: u128, v: u128, e: u32, negative: bool, den: u64) -> Option<PowiSpec> {
    let (ue, ve) = u.checked_pow(e).zip(v.checked_pow(e))?;
    let num = ue.checked_mul(den as u128)?;
    let g = gcd(num, ve);
    let (num, d) = (num / g, ve / g);
    if d <= 2 || (ue < 1 << 33 && ve < 1 << 33) {
        let num = num.min(1 << 100) as i128;
        return Some(PowiSpec::Exact(
            if negative { -num } else { num },
            d as i128,
        ));
    }
    None
}

/// The integer `s` with `s^b = p`, if there is one.
fn exact_root(p: u128, b: u32) -> Option<u128> {
    (1..=p)
        .take_while(|s| s.checked_pow(b).is_some_and(|v| v <= p))
        .last()
        .filter(|s| s.pow(b) == p)
}

/// The contract of `checked_pow` for `(raw / den)^(exp / den)`:
///
/// * an integer exponent gives the contract of `checked_powi`;
/// * zero to a positive power is zero and to a negative one `None`; a
///   negative base gives `None`;
/// * with the exponent `n / b` in lowest terms and `x = (s / t)^b`, the
///   result is `(s / t)^n` under the rule of `checked_powi` for correct
///   rounding;
/// * otherwise it is faithful to the high-precision value.
pub fn pow_spec(raw: i32, exp: i32, den: u64) -> PowiSpec {
    if exp as i64 % den as i64 == 0 {
        return powi_spec(raw, (exp as i64 / den as i64) as i32, den);
    }
    if raw <= 0 {
        return PowiSpec::Fixed((raw == 0 && exp > 0).then_some(0));
    }
    let g = gcd(exp.unsigned_abs() as u128, den as u128);
    let (e, b) = (
        (exp.unsigned_abs() as u128 / g) as u32,
        (den as u128 / g) as u32,
    );
    let g = gcd(raw as u128, den as u128);
    let (p, q) = (raw as u128 / g, den as u128 / g);
    // A root of a 32-bit integer is found by a short search when b is
    // small; for a large b only one has a root.
    let root = |v: u128| {
        if v == 1 {
            Some(1)
        } else if b > 32 {
            None
        } else {
            exact_root(v, b)
        }
    };
    if let Some((s, t)) = root(p).zip(root(q)) {
        let (u, v) = if exp > 0 { (s, t) } else { (t, s) };
        if let Some(spec) = rational_spec(u, v, e, false, den) {
            return spec;
        }
    }
    PowiSpec::Faithful(false, powr_ref(raw as u64, den, exp as i64, den, den))
}

/// Does `got` honour the contract of `checked_pow`?
pub fn check_pow(
    got: Option<i32>,
    raw: i32,
    exp: i32,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    pow_spec(raw, exp, den).check(got, mode)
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

/// The bound of the sine and cosine is `2^-57` of the scale, in steps:
/// `2^-27` at the largest scale.
pub const TRIG_ETA_LOG2: u32 = 57;

/// The largest scale of the short kernel of the sine and cosine, and its
/// bound: `2^-35` of the scale, in steps, so `2^-19` at that scale.
pub const TRIG_SHORT_SCALE: u64 = 1 << 16;
pub const TRIG_SHORT_ETA_LOG2: u32 = 35;

/// The bound of the 32-bit sine and cosine in a format of scale `den`:
/// that of the kernel that serves it.
pub fn trig_eta(den: u64) -> Big {
    if den <= TRIG_SHORT_SCALE {
        Big::real(den).shr(TRIG_SHORT_ETA_LOG2)
    } else {
        Big::real(den).shr(TRIG_ETA_LOG2)
    }
}

/// Does `got` honour the contract of `sin` (or `cos`) for `raw / den`?
///
/// * `sin(0) = 0` and `cos(0) = 1`, exactly;
/// * elsewhere the result is faithful, with `eta = 2^-57` of the scale
///   (`2^-35` of it up to the scale `2^16`: [`trig_eta`]), and never of
///   the sign opposite to the true one;
/// * the magnitude never exceeds one, nor, for the sine, that of the
///   argument.
pub fn check_trig(
    got: i32,
    raw: i32,
    den: u64,
    cosine: bool,
    mode: Rounding,
) -> Result<(), String> {
    if raw == 0 {
        let want = if cosine { den as i32 } else { 0 };
        return if got == want {
            Ok(())
        } else {
            Err(format!("{got}, expected exactly {want}"))
        };
    }
    if got.unsigned_abs() as u64 > den {
        return Err(format!("{got} is above one"));
    }
    if !cosine && got.unsigned_abs() > raw.unsigned_abs() {
        return Err(format!("{got} is above the argument"));
    }
    let (negative, y) = sin_cos_ref(raw as i64, den, den, cosine);
    if got != 0 && (got < 0) != negative {
        return Err(format!("{got} has the sign opposite to the true result"));
    }
    check_faithful_signed(Some(got), negative, &y, mode, &trig_eta(den))
}

/// The bound of the full kernel of the arctangent: `eta = 2^-34`.
pub const ATAN_ETA_LOG2: u32 = 34;

/// The largest scale that the short kernel of the arctangent serves.
pub const ATAN_SHORT_SCALE: u64 = 1 << 16;

/// The bound of the arctangent in a format of scale `den`, in steps: the
/// one of the kernel that serves the format. Up to [`ATAN_SHORT_SCALE`]
/// it is six units of `2^-45` of a radian, at most `2^-26.4` of a step;
/// above, `2^-34`.
pub fn atan_eta(den: u64) -> Big {
    if den <= ATAN_SHORT_SCALE {
        Big::real(6 * den).shr(45)
    } else {
        pow2(ATAN_ETA_LOG2)
    }
}

/// Does `got` honour the contract of `checked_atan2` for the ordinate `y`
/// and the abscissa `x`, two raw values of a format of scale `den`?
///
/// * `None` for `y = x = 0`;
/// * zero, exactly, for `y = 0` and a positive `x`;
/// * elsewhere the result is faithful, with `eta = 2^-34`, never of the
///   sign opposite to `y`, and `None` only when it does not fit.
pub fn check_atan2(
    got: Option<i32>,
    y: i32,
    x: i32,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    if y == 0 && x == 0 {
        return if got.is_none() {
            Ok(())
        } else {
            Err(format!("{got:?} for the origin"))
        };
    }
    if y == 0 && x > 0 {
        return if got == Some(0) {
            Ok(())
        } else {
            Err(format!("{got:?}, expected exactly 0"))
        };
    }
    let (negative, v) = atan2_ref(y as i64, x as i64, den);
    if got.is_some_and(|r| r != 0 && (r < 0) != negative) {
        return Err(format!("{got:?} has the sign opposite to the ordinate"));
    }
    check_faithful_signed(got, negative, &v, mode, &atan_eta(den))
}

/// The bound of the 64-bit sine and cosine in a format of scale `den`:
/// `2^-108` of the scale, and `2^-61` of a step.
pub fn trig_eta_wide(den: u64) -> Big {
    Big::real(den).shr(108).add(&pow2(61))
}

/// [`check_trig`] for the 64-bit types: the same contract, with the bound
/// [`trig_eta_wide`].
pub fn check_trig_wide(
    got: i64,
    raw: i64,
    den: u64,
    cosine: bool,
    mode: Rounding,
) -> Result<(), String> {
    if raw == 0 {
        let want = if cosine { den as i64 } else { 0 };
        return if got == want {
            Ok(())
        } else {
            Err(format!("{got}, expected exactly {want}"))
        };
    }
    if got.unsigned_abs() > den {
        return Err(format!("{got} is above one"));
    }
    if !cosine && got.unsigned_abs() > raw.unsigned_abs() {
        return Err(format!("{got} is above the argument"));
    }
    let (negative, y) = sin_cos_ref(raw, den, den, cosine);
    if got != 0 && (got < 0) != negative {
        return Err(format!("{got} has the sign opposite to the true result"));
    }
    check_faithful_wide(Some(got), negative, &y, mode, &trig_eta_wide(den))
}

/// The angle of the point `(x, y)` in eighths of a turn, where it is a
/// whole number of them (an axis or a diagonal); `None` elsewhere and at
/// the origin.
pub fn turn_eighths(y: i64, x: i64) -> Option<i64> {
    let k = match (y.unsigned_abs(), x.unsigned_abs()) {
        (0, 0) => return None,
        (0, _) => 4 * (x < 0) as i64,
        (_, 0) => 2,
        (a, b) if a == b => 1 + 2 * (x < 0) as i64,
        _ => return None,
    };
    Some(if y < 0 { -k } else { k })
}

/// The contract of `checked_atan2_turns` for the ordinate `y` and the
/// abscissa `x`, two raw values of a format of scale `den`:
///
/// * `None` for `y = x = 0`, and only there;
/// * on an axis or a diagonal, the whole number of eighths of a turn,
///   rounded once per mode;
/// * elsewhere the result is faithful, with the bound of the arctangent
///   in radians, never of the sign opposite to the ordinate, and never
///   beyond the steps that hold the two eighths of a turn that bound the
///   octant of the point.
fn check_angle_turns(
    got: Option<i64>,
    y: i64,
    x: i64,
    den: u64,
    mode: Rounding,
    wide: bool,
) -> Result<(), String> {
    if y == 0 && x == 0 {
        return if got.is_none() {
            Ok(())
        } else {
            Err(format!("{got:?} for the origin"))
        };
    }
    if let Some(k) = turn_eighths(y, x) {
        let want = round_i128(k as i128 * den as i128, 8, mode);
        return if got.map(i128::from) == Some(want) {
            Ok(())
        } else {
            Err(format!("{got:?}, expected exactly {want}"))
        };
    }
    let (negative, radians) = if wide {
        atan2_ref_wide(y, x, den)
    } else {
        atan2_ref(y, x, den)
    };
    let v = radians.mul_real(&recip_real(&pi().shl(1)));
    if got.is_some_and(|r| r != 0 && (r < 0) != negative) {
        return Err(format!("{got:?} has the sign opposite to the ordinate"));
    }
    // The octant of the magnitude: k / 8 to (k + 1) / 8 of a turn.
    let k = match (y.unsigned_abs() < x.unsigned_abs(), x < 0) {
        (true, false) => 0,
        (false, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    };
    // The two ends are exact, so a rounding never passes the steps that
    // hold them: the floor of the lower end and the ceiling of the upper.
    if let Some(r) = got {
        let (low, high) = (k * den as u128 / 8, ((k + 1) * den as u128).div_ceil(8));
        if !(low..=high).contains(&(r.unsigned_abs() as u128)) {
            return Err(format!("{got:?} is outside the octant {k} of the point"));
        }
    }
    if wide {
        check_faithful_wide(got, negative, &v, mode, &atan_eta_wide(den))
    } else {
        let narrow = match got.map(i32::try_from) {
            Some(Ok(r)) => Some(r),
            Some(Err(_)) => return Err(format!("{got:?} does not fit")),
            None => None,
        };
        check_faithful_signed(narrow, negative, &v, mode, &atan_eta(den))
    }
}

/// Does `got` honour the contract of `checked_atan2_turns`, on 32 bits?
pub fn check_atan2_turns(
    got: Option<i32>,
    y: i32,
    x: i32,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    check_angle_turns(got.map(i64::from), y as i64, x as i64, den, mode, false)
}

/// [`check_atan2_turns`] for the 64-bit types.
pub fn check_atan2_turns_wide(
    got: Option<i64>,
    y: i64,
    x: i64,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    check_angle_turns(got, y, x, den, mode, true)
}

/// The exact sine (or cosine) of `raw / den` turns, in steps of the format,
/// where the angle is a whole number of quarter turns; `None` elsewhere.
pub fn turns_exact(raw: i64, den: u64, cosine: bool) -> Option<i64> {
    let n = raw as i128 * 4;
    if n % den as i128 != 0 {
        return None;
    }
    // sin: 0, 1, 0, -1; the cosine is a quarter turn ahead.
    let quarter = (n / den as i128 + cosine as i128).rem_euclid(4);
    Some([0, den as i64, 0, -(den as i64)][quarter as usize])
}

/// The contract of `sin_turns` and `cos_turns`, for a result `got` in a
/// type of `bits` bits:
///
/// * a whole number of quarter turns gives 0, 1 or -1, exactly;
/// * elsewhere the result is faithful, with the bound of the sine in
///   radians, and never of the sign opposite to the true one;
/// * the magnitude never exceeds one.
fn check_turns(
    got: i64,
    raw: i64,
    den: u64,
    cosine: bool,
    mode: Rounding,
    wide: bool,
) -> Result<(), String> {
    if let Some(want) = turns_exact(raw, den, cosine) {
        return if got == want {
            Ok(())
        } else {
            Err(format!("{got}, expected exactly {want}"))
        };
    }
    if got.unsigned_abs() > den {
        return Err(format!("{got} is above one"));
    }
    let (negative, y) = sin_cos_turns_ref(raw, den, den, cosine);
    if got != 0 && (got < 0) != negative {
        return Err(format!("{got} has the sign opposite to the true result"));
    }
    if wide {
        check_faithful_wide(Some(got), negative, &y, mode, &trig_eta_wide(den))
    } else {
        check_faithful_signed(Some(got as i32), negative, &y, mode, &trig_eta(den))
    }
}

/// Does `got` honour the contract of `sin_turns` (or `cos_turns`) for
/// `raw / den` turns, on 32 bits?
pub fn check_trig_turns(
    got: i32,
    raw: i32,
    den: u64,
    cosine: bool,
    mode: Rounding,
) -> Result<(), String> {
    check_turns(got as i64, raw as i64, den, cosine, mode, false)
}

/// [`check_trig_turns`] for the 64-bit types.
pub fn check_trig_turns_wide(
    got: i64,
    raw: i64,
    den: u64,
    cosine: bool,
    mode: Rounding,
) -> Result<(), String> {
    check_turns(got, raw, den, cosine, mode, true)
}

/// The bound of the 64-bit arctangent in a format of scale `den`: `2^-122`
/// of the scale, and `2^-61` of a step.
pub fn atan_eta_wide(den: u64) -> Big {
    Big::real(den).shr(122).add(&pow2(61))
}

/// [`check_atan2`] for the 64-bit types: the same contract, with the bound
/// [`atan_eta_wide`].
pub fn check_atan2_wide(
    got: Option<i64>,
    y: i64,
    x: i64,
    den: u64,
    mode: Rounding,
) -> Result<(), String> {
    if y == 0 && x == 0 {
        return if got.is_none() {
            Ok(())
        } else {
            Err(format!("{got:?} for the origin"))
        };
    }
    if y == 0 && x > 0 {
        return if got == Some(0) {
            Ok(())
        } else {
            Err(format!("{got:?}, expected exactly 0"))
        };
    }
    let (negative, v) = atan2_ref_wide(y, x, den);
    if got.is_some_and(|r| r != 0 && (r < 0) != negative) {
        return Err(format!("{got:?} has the sign opposite to the ordinate"));
    }
    check_faithful_wide(got, negative, &v, mode, &atan_eta_wide(den))
}

/// Allowance for the error of the reference on a result of the 64-bit
/// types, which is below 2^64: far below their `eta`.
const SLACK_WIDE_LOG2: u32 = 120;

/// The error bound of a 64-bit exponential whose true result is `y` steps:
/// the smaller of `2^-34` and `2^-97 y`.
pub fn exp_eta_wide(y: &Big) -> Big {
    let (a, b) = (pow2(34), y.shr(97));
    if le(&a, &b) { a } else { b }
}

/// The error bound of a 64-bit logarithm whose result has `scale` steps
/// per unit: `2^-99 * scale` of a step, which is at most `2^-37`.
pub fn log_eta_wide(scale: u64) -> Big {
    Big::real(scale).shr(99)
}

/// [`check_faithful_signed`] for a result of the 64-bit types: the same
/// contract, with `None` only when a result allowed by the bounds is
/// outside `i64`. A magnitude above 2^66 is far out of range: the result
/// is then `None`.
pub fn check_faithful_wide(
    got: Option<i64>,
    neg: bool,
    y: &Big,
    mode: Rounding,
    eta: &Big,
) -> Result<(), String> {
    if y.cmp(&Big::real(1).shl(66)) == Ordering::Greater {
        return if got.is_none() {
            Ok(())
        } else {
            Err(format!("{got:?} for a result far out of range"))
        };
    }
    // Everything is shifted up by 2^70, so that the comparisons are between
    // positive numbers.
    let at = |v: i128| {
        let x = ((1i128 << 70) + v) as u128;
        Big(std::vec![x as u64, (x >> 64) as u64]).shl(FRAC)
    };
    let y = if neg { at(0).sub(y) } else { at(0).add(y) };
    let slack = pow2(SLACK_WIDE_LOG2);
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
        let below = le(&lo, &at(i64::MIN as i128 - 1).add(&slack));
        let above = le(&at(i64::MAX as i128 + 1), &hi.add(&slack));
        return if below || above {
            Ok(())
        } else {
            Err(format!("None for a result that fits ({mode:?})"))
        };
    };
    if trunc && r != 0 && (r < 0) != neg {
        return Err(format!("Trunc returned {r}, of the opposite sign"));
    }
    let r_real = at(r as i128);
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

/// Does `got` honour the contract of a 64-bit exponential whose true
/// result is `y` steps, as the reference gives it? A result the reference
/// clamped to zero, or one below 2^-70 of a step, is positive and far
/// below half a step: zero, or one step under `Ceil`.
pub fn check_exp_wide(got: Option<i64>, y: &Big, mode: Rounding) -> Result<(), String> {
    if le(y, &pow2(70)) {
        let want = (mode == Rounding::Ceil) as i64;
        return if got == Some(want) {
            Ok(())
        } else {
            Err(format!("{got:?} for a tiny result, expected {want}"))
        };
    }
    check_faithful_wide(got, false, y, mode, &exp_eta_wide(y))
}

/// [`exp_window`] for the 64-bit types: the raw arguments `raw / den` for
/// which `base^x * den` is neither rounded to zero nor out of range, with
/// a margin on both sides.
pub fn exp_window_wide(base: super::big::Base, den: u64) -> (i64, i64) {
    let log2_base = match base {
        super::big::Base::Two => 1.0,
        super::big::Base::E => std::f64::consts::LOG2_E,
        super::big::Base::Ten => std::f64::consts::LOG2_10,
    };
    let bits = (den as f64).log2();
    let lo = -(bits + 4.0) / log2_base * den as f64;
    let hi = (64.0 - bits) / log2_base * den as f64;
    // A float to integer cast saturates.
    (lo as i64, hi as i64)
}

/// The reference of a 64-bit exponential, `base^(raw / den) * den`, for any
/// raw argument. An argument far outside [`exp_window_wide`] is brought
/// back to eight units above it or eighty below: the result is still far
/// above 2^66, or far below 2^-70 of a step, which is all the checker reads
/// there, and the reference is spared an exponent it was not written for.
pub fn exp_ref_wide(base: super::big::Base, raw: i64, den: u64) -> Big {
    let (lo, hi) = exp_window_wide(base, den);
    let (lo, hi) = (lo as i128 - 80 * den as i128, hi as i128 + 8 * den as i128);
    let raw = (raw as i128).clamp(lo, hi) as i64;
    super::big::exp_ref(base, raw, den, den)
}

/// What the contract of the 64-bit powers allows: [`PowiSpec`] on `i64`.
pub enum PowSpecWide {
    /// The rounding of the exact fraction `num / den`.
    Exact(i128, i128),
    /// The result is exactly this.
    Fixed(Option<i64>),
    /// The result is faithful to this magnitude, with this sign.
    Faithful(bool, Big),
}

/// Does `got` honour the contract of a 64-bit power whose true magnitude is
/// `y` steps (as clamped by the reference) and whose sign is `negative`?
/// The bound is that of the 64-bit exponentials. A magnitude below 2^-70
/// of a step gives zero, or one step away from zero in the mode that
/// rounds away from it.
pub fn check_power_wide(
    got: Option<i64>,
    negative: bool,
    y: &Big,
    mode: Rounding,
) -> Result<(), String> {
    if le(y, &pow2(70)) {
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
    check_faithful_wide(got, negative, y, mode, &exp_eta_wide(y))
}

/// `den * (u / v)^e`, with its sign, when the contract asks for its
/// correct rounding: `u^e` and `v^e` below 2^63, a square (`square`), or a
/// result that is a value of the format or halfway between two.
fn rational_spec_wide(
    u: u128,
    v: u128,
    e: u64,
    negative: bool,
    den: u64,
    square: bool,
) -> Option<PowSpecWide> {
    let power = |x: u128| match x {
        0 | 1 => Some(x),
        _ if e > 127 => None,
        _ => x.checked_pow(e as u32),
    };
    let (ue, ve) = power(u).zip(power(v))?;
    let num = ue.checked_mul(den as u128)?;
    let g = gcd(num, ve);
    let (num, d) = (num / g, ve / g);
    if d <= 2 || square || (ue < 1 << 63 && ve < 1 << 63) {
        let num = num.min(1 << 126) as i128;
        return Some(PowSpecWide::Exact(
            if negative { -num } else { num },
            d as i128,
        ));
    }
    None
}

/// The contract of the 64-bit `checked_powi` for `(raw / den)^n`: that of
/// [`powi_spec`], with correct rounding when `p^|n|` and `q^|n|` are below
/// 2^63, and for every square.
pub fn powi_spec_wide(raw: i64, n: i64, den: u64) -> PowSpecWide {
    if n == 0 {
        return PowSpecWide::Fixed(Some(den as i64));
    }
    if raw == 0 {
        return PowSpecWide::Fixed((n > 0).then_some(0));
    }
    let (a, e) = (raw.unsigned_abs() as u128, n.unsigned_abs());
    let negative = raw < 0 && n % 2 != 0;
    let g = gcd(a, den as u128);
    let (p, q) = (a / g, den as u128 / g);
    let (u, v) = if n > 0 { (p, q) } else { (q, p) };
    match rational_spec_wide(u, v, e, negative, den, n == 2) {
        Some(spec) => spec,
        None => PowSpecWide::Faithful(negative, pow_ref(a as u64, den, n, den)),
    }
}

/// The integer `s` with `s^b = p`, if there is one, for `p` below 2^64.
fn exact_root_wide(p: u128, b: u64) -> Option<u128> {
    if p == 1 {
        return Some(1);
    }
    if b >= 64 {
        return None;
    }
    let near = (p as f64).powf(1.0 / b as f64).round() as u128;
    (near.saturating_sub(2)..=near + 2).find(|s| s.checked_pow(b as u32) == Some(p))
}

/// The contract of the 64-bit `checked_pow` for `(raw / den)^(exp / den)`:
/// that of [`pow_spec`].
pub fn pow_spec_wide(raw: i64, exp: i64, den: u64) -> PowSpecWide {
    if exp as i128 % den as i128 == 0 {
        return powi_spec_wide(raw, (exp as i128 / den as i128) as i64, den);
    }
    if raw <= 0 {
        return PowSpecWide::Fixed((raw == 0 && exp > 0).then_some(0));
    }
    let g = gcd(exp.unsigned_abs() as u128, den as u128);
    let (e, b) = (
        (exp.unsigned_abs() as u128 / g) as u64,
        (den as u128 / g) as u64,
    );
    let g = gcd(raw as u128, den as u128);
    let (p, q) = (raw as u128 / g, den as u128 / g);
    if let Some((s, t)) = exact_root_wide(p, b).zip(exact_root_wide(q, b)) {
        let (u, v) = if exp > 0 { (s, t) } else { (t, s) };
        if let Some(spec) = rational_spec_wide(u, v, e, false, den, false) {
            return spec;
        }
    }
    PowSpecWide::Faithful(false, powr_ref(raw as u64, den, exp, den, den))
}

impl PowSpecWide {
    pub fn check(&self, got: Option<i64>, mode: Rounding) -> Result<(), String> {
        let expect = |want: Option<i64>| {
            if got == want {
                Ok(())
            } else {
                Err(format!("{got:?}, expected exactly {want:?}"))
            }
        };
        match self {
            PowSpecWide::Fixed(want) => expect(*want),
            PowSpecWide::Exact(num, d) => expect(i64::try_from(round_i128(*num, *d, mode)).ok()),
            PowSpecWide::Faithful(negative, y) => check_power_wide(got, *negative, y, mode),
        }
    }
}

/// `raw * 180 / pi` (`to_degrees`) or `raw * pi / 180`, correctly rounded:
/// the specification of the angle conversions, before any range check. The
/// factor is irrational, so the product of a non-zero value is never an
/// integer nor a tie, and the three nearest modes agree.
pub fn angle_ref(raw: i64, to_degrees: bool, mode: Rounding) -> i128 {
    let (negative, mag) = (raw < 0, raw.unsigned_abs());
    let x = if to_degrees {
        degrees_ref(mag)
    } else {
        radians_ref(mag)
    };
    let (int, half, exact) = split_real(&x);
    assert!(exact == (raw == 0) && half != Ordering::Equal);
    let away = !exact
        && match mode {
            Rounding::Floor => negative,
            Rounding::Ceil => !negative,
            Rounding::Trunc => false,
            _ => half == Ordering::Greater,
        };
    let mag = (int + away as u128) as i128;
    if negative { -mag } else { mag }
}
