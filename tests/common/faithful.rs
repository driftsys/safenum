#![allow(dead_code)]
//! The faithful-rounding contract of `docs/math/functions.md`, checked
//! against a high-precision value of the true result.

use super::big::{Big, FRAC};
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
/// * nearest: `|r - y| <= 1/2 + eta`;
/// * `Floor`, `Trunc`: `r <= y` and `y - r < 1 + 2 eta`;
/// * `Ceil`: `r >= y` and `r - y < 1 + 2 eta`;
/// * `None` only when a result allowed by these bounds would be above
///   `i32::MAX`.
///
/// When `y` is further than `2 eta` from a rounding boundary, exactly one
/// value passes: the correctly rounded one.
pub fn check_faithful(got: Option<i32>, y: &Big, mode: Rounding) -> Result<(), String> {
    let slack = pow2(SLACK_LOG2);
    let eta = pow2(ETA_LOG2);
    let two_eta = pow2(ETA_LOG2 - 1);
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
            _ => y.add(&two_eta),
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
    let r_real = Big::real(r as u64);
    let dist = r_real.abs_diff(y);
    let above = r_real.cmp(y) == Ordering::Greater;
    let ok = match mode {
        Rounding::Floor | Rounding::Trunc => {
            if above {
                le(&dist, &slack)
            } else {
                dist.cmp(&one.add(&two_eta)) == Ordering::Less
            }
        }
        Rounding::Ceil => {
            if above {
                dist.cmp(&one.add(&two_eta)) == Ordering::Less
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
