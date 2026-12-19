//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the faithful functions of the 64-bit types.

#[path = "common/big.rs"]
mod big;
#[path = "common/faithful.rs"]
mod faithful;
#[cfg(feature = "float")]
#[path = "common/float.rs"]
mod float;
#[macro_use]
#[path = "common/grid.rs"]
mod shared;
#[path = "common/wide.rs"]
mod wide;

use Rounding::*;
use big::{Base, Big, log_ref};
use faithful::{
    angle_ref, check_atan2_turns_wide, check_atan2_wide, check_exp_wide, check_faithful_wide,
    check_trig_turns_wide, check_trig_wide, exp_ref_wide, exp_window_wide, log_eta_wide,
    pow_spec_wide, powi_spec_wide, turn_eighths, turns_exact,
};
use safenum::{Dec64, Fx64, Rounding};
use shared::*;

/// Arguments for the 64-bit exponentials of a format with scale `den`:
/// small values, every integer and its neighbours, and a sample of the
/// window in which the result is neither zero nor out of range.
fn exp_args64(base: Base, den: u64, seed: u64) -> Vec<i64> {
    let mut v: Vec<i64> = small_grid().into_iter().map(i64::from).collect();
    v.extend([i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX]);
    for k in -140i128..=70 {
        for o in [-1, 0, 1] {
            if let Ok(x) = i64::try_from(k * den as i128 + o) {
                v.push(x);
            }
        }
    }
    let (lo, hi) = exp_window_wide(base, den);
    let span = (hi as i128 - lo as i128) as u128 + 1;
    let mut r = Rng(seed | 1);
    for _ in 0..120 {
        v.push((lo as i128 + (r.next() as u128 % span) as i128) as i64);
        v.push(r.i64());
    }
    v.extend([lo, hi]);
    v
}

/// The six results for one argument, checked against the contract and
/// against each other.
fn exp_results_chk64(what: &str, y: &big::Big, call: impl Fn(Rounding) -> Option<i64>) {
    for m in MODES {
        if let Err(e) = check_exp_wide(call(m), y, m) {
            panic!("{what} {m:?}: {e}");
        }
    }
    assert_eq!(
        call(Trunc),
        call(Floor),
        "{what}: a positive value truncates down"
    );
    if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
        assert!(hi - lo <= 2, "{what}: floor {lo}, ceil {hi}");
        for m in NEAREST {
            let n = call(m).expect("between two results that fit");
            assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
        }
    }
}

fn fx_exp_chk64<const F: u32>() {
    let den = 1u64 << F;
    for base in BASES {
        for raw in exp_args64(base, den, F as u64 * 977 + base as u64) {
            let y = exp_ref_wide(base, raw, den);
            let x = Fx64::<F>::from_raw(raw);
            let call = |m| match base {
                Base::Two => x.checked_exp2(m).map(|r| r.raw()),
                Base::E => x.checked_exp(m).map(|r| r.raw()),
                Base::Ten => x.checked_exp10(m).map(|r| r.raw()),
            };
            exp_results_chk64(&format!("Fx64<{F}> {base:?} {raw}"), &y, call);
            // Exact points: every mode returns the value itself.
            let n = raw >> F;
            let exact = match base {
                _ if raw != n << F => None,
                Base::Two if (0..=62).contains(&(n + F as i64)) => Some(1i128 << (n + F as i64)),
                Base::E if raw == 0 => Some(1 << F),
                Base::Ten if (0..=18).contains(&n) => Some(10i128.pow(n as u32) << F),
                _ => None,
            };
            if let Some(v) = exact.filter(|&v| v <= i64::MAX as i128) {
                for m in MODES {
                    assert_eq!(call(m), Some(v as i64), "Fx64<{F}> {base:?} {raw} {m:?}");
                }
            }
        }
    }
}

fn dec_exp_chk64<const D: u32>() {
    let den = 10u64.pow(D);
    for base in BASES {
        for raw in exp_args64(base, den, D as u64 * 7919 + base as u64) {
            let y = exp_ref_wide(base, raw, den);
            let x = Dec64::<D>::from_raw(raw);
            let call = |m| match base {
                Base::Two => x.checked_exp2(m).map(|r| r.raw()),
                Base::E => x.checked_exp(m).map(|r| r.raw()),
                Base::Ten => x.checked_exp10(m).map(|r| r.raw()),
            };
            exp_results_chk64(&format!("Dec64<{D}> {base:?} {raw}"), &y, call);
            // Integer arguments of 2^x: the exact power, rounded once. Of
            // 10^x: exact when representable. e^0 = 1.
            if raw % den as i64 == 0 {
                let n = raw / den as i64;
                for m in MODES {
                    let want = match base {
                        Base::Two if (0..64).contains(&n) => Some(p10(D) << n),
                        Base::Two if (-120..0).contains(&n) => Some(rnd(p10(D), 1 << -n, m)),
                        Base::E if n == 0 => Some(p10(D)),
                        Base::Ten if (0..=18).contains(&(n + D as i64)) => {
                            Some(p10((n + D as i64) as u32))
                        }
                        _ => None,
                    };
                    if let Some(w) = want {
                        let w = (w <= i64::MAX as i128).then_some(w as i64);
                        assert_eq!(call(m), w, "Dec64<{D}> {base:?} {raw} {m:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn grid_exp64() {
    each!(
        fx_exp_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec_exp_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Arguments for the 64-bit logarithms of a format with scale `den`: small
/// values, the neighbours of every power of two and of ten of the format,
/// the values around one, and pseudo-random values of every size.
fn log_args64(den: u64, seed: u64) -> Vec<i64> {
    let mut v: Vec<i128> = small_grid().into_iter().map(i128::from).collect();
    v.extend(1..=100);
    for k in 0..63u32 {
        for o in -2i128..=2 {
            // den * 2^k, den / 2^k, den * 10^j and den / 10^j, and the same
            // for the raw integer itself.
            v.push(((den as i128) << k) + o);
            v.push((den >> k) as i128 + o);
            v.push((1i128 << k) + o);
            if k < 19 {
                v.push(den as i128 * 10i128.pow(k) + o);
                v.push((den / 10u64.pow(k)) as i128 + o);
                v.push(10i128.pow(k) + o);
            }
        }
    }
    for o in -60i128..=60 {
        v.push(den as i128 + o);
    }
    v.extend([i64::MAX as i128 - 1, i64::MAX as i128]);
    let mut r = Rng(seed | 1);
    for _ in 0..150 {
        let x = r.next();
        v.push(((x >> 1) >> (x % 63)) as i128);
    }
    v.retain(|&x| x >= 1 && x <= i64::MAX as i128);
    v.into_iter().map(|x| x as i64).collect()
}

/// The six results for one argument, checked against the contract and
/// against each other.
fn log_results_chk64(
    what: &str,
    (neg, y): &(bool, Big),
    eta: &Big,
    call: impl Fn(Rounding) -> Option<i64>,
) {
    for m in MODES {
        if let Err(e) = check_faithful_wide(call(m), *neg, y, m, eta) {
            panic!("{what} {m:?}: {e}");
        }
    }
    if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
        assert!(
            hi as i128 - lo as i128 <= 2,
            "{what}: floor {lo}, ceil {hi}"
        );
        for m in NEAREST.into_iter().chain([Trunc]) {
            let n = call(m).expect("between two results that fit");
            assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
        }
    }
}

fn fx_log_chk64<const F: u32>() {
    let den = 1u64 << F;
    for raw in log_args64(den, F as u64 * 4409 + 3) {
        let x = Fx64::<F>::from_raw(raw);
        for base in BASES {
            let y = log_ref(base, raw as u64, den, den);
            let call = |m| match base {
                Base::Two => x.checked_log2(m).map(|r| r.raw()),
                Base::E => x.checked_ln(m).map(|r| r.raw()),
                Base::Ten => x.checked_log10(m).map(|r| r.raw()),
            };
            log_results_chk64(
                &format!("Fx64<{F}> {base:?} {raw}"),
                &y,
                &log_eta_wide(den),
                call,
            );
        }
    }
    for m in MODES {
        for raw in [0, -1, -(1 << F), i64::MIN] {
            let x = Fx64::<F>::from_raw(raw);
            assert_eq!(x.checked_ln(m), None);
            assert_eq!(x.checked_log2(m), None);
            assert_eq!(x.checked_log10(m), None);
        }
        // Exact points: every mode returns the value itself, or None when
        // it is not a value of the format.
        assert_eq!(Fx64::<F>::ONE.checked_ln(m), Some(Fx64::ZERO));
        for e in 0..=62i128 {
            let want = i64::try_from((e - F as i128) << F).ok();
            let got = Fx64::<F>::from_raw(1 << e).checked_log2(m).map(|r| r.raw());
            assert_eq!(got, want, "Fx64<{F}> log2(2^{e}/2^{F}) {m:?}");
        }
        for k in 0..=18u32 {
            let Some(x) = Fx64::<F>::checked_from_int(10i64.pow(k)) else {
                continue;
            };
            let want = i64::try_from((k as i128) << F).ok();
            assert_eq!(
                x.checked_log10(m).map(|r| r.raw()),
                want,
                "Fx64<{F}> log10(10^{k}) {m:?}"
            );
        }
    }
}

fn dec_log_chk64<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in log_args64(den, D as u64 * 2203 + 5) {
        let x = Dec64::<D>::from_raw(raw);
        for base in BASES {
            let y = log_ref(base, raw as u64, den, den);
            let call = |m| match base {
                Base::Two => x.checked_log2(m).map(|r| r.raw()),
                Base::E => x.checked_ln(m).map(|r| r.raw()),
                Base::Ten => x.checked_log10(m).map(|r| r.raw()),
            };
            log_results_chk64(
                &format!("Dec64<{D}> {base:?} {raw}"),
                &y,
                &log_eta_wide(den),
                call,
            );
        }
    }
    for m in MODES {
        for raw in [0, -1, -(den as i64), i64::MIN] {
            let x = Dec64::<D>::from_raw(raw);
            assert_eq!(x.checked_ln(m), None);
            assert_eq!(x.checked_log2(m), None);
            assert_eq!(x.checked_log10(m), None);
        }
        assert_eq!(Dec64::<D>::ONE.checked_ln(m), Some(Dec64::ZERO));
        for k in 0..=18i128 {
            let want = i64::try_from((k - D as i128) * den as i128).ok();
            let got = Dec64::<D>::from_raw(10i64.pow(k as u32)).checked_log10(m);
            assert_eq!(
                got.map(|r| r.raw()),
                want,
                "Dec64<{D}> log10(10^{k}/10^{D}) {m:?}"
            );
        }
        // 2^k for k from -D up: 2^k * 10^D is an integer.
        for k in -(D as i128)..=62 {
            let raw = if k >= 0 {
                (den as i128) << k
            } else {
                5i128.pow(-k as u32) * 10i128.pow(D - (-k) as u32)
            };
            let Ok(raw) = i64::try_from(raw) else {
                continue;
            };
            let want = i64::try_from(k * den as i128).ok();
            let got = Dec64::<D>::from_raw(raw).checked_log2(m).map(|r| r.raw());
            assert_eq!(got, want, "Dec64<{D}> log2(2^{k}) {m:?}");
        }
    }
}

#[test]
fn grid_log64() {
    each!(
        fx_log_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec_log_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// The float conversions (feature `float`): every `D` and every `F`, on the
/// grid, with the floats around each grid value and around each midpoint.
/// Arguments for the 64-bit sine and cosine in a format of scale `den`:
/// the smallest values, the values beside each multiple of a quarter turn
/// up to three turns (to the 17 digits of the constant), the ends of the
/// range, and a few random ones.
fn trig_args64(den: u64, seed: u64) -> Vec<i64> {
    let d = den as i128;
    let mut v: Vec<i128> = vec![
        0,
        1,
        2,
        3,
        100,
        d / 2,
        d,
        3 * d / 2,
        7 * d,
        i32::MAX as i128,
        i64::MAX as i128,
    ];
    for k in 1..=12i128 {
        // k * pi / 2.
        let q = k * d * 15_707_963_267_948_966 / 10_000_000_000_000_000;
        v.extend([q - 1, q, q + 1, q + 2]);
    }
    let mut r = Rng(seed | 1);
    for _ in 0..12 {
        v.push((r.i64() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i64::MIN as i128);
    v.retain(|&x| x >= i64::MIN as i128 && x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

/// [`trig_modes_chk`] for the 64-bit types.
fn trig_modes_chk64(what: &str, raw: i64, call: impl Fn(Rounding) -> i64) {
    let (lo, hi) = (call(Floor), call(Ceil));
    if raw == 0 {
        assert_eq!(lo, hi, "{what}");
    } else {
        assert!(
            hi - lo == 1 || hi - lo == 2,
            "{what}: floor {lo}, ceil {hi}"
        );
    }
    for m in NEAREST.into_iter().chain([Trunc]) {
        let n = call(m);
        assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
    }
}

fn fx64_trig_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in trig_args64(den, F as u64 * 1723 + 11) {
        let x = Fx64::<F>::from_raw(raw);
        for m in MODES {
            for (cosine, got) in [(false, x.sin(m)), (true, x.cos(m))] {
                if let Err(e) = check_trig_wide(got.raw(), raw, den, cosine, m) {
                    panic!("Fx64<{F}> {raw} cosine {cosine} {m:?}: {e}");
                }
            }
        }
        trig_modes_chk64(&format!("Fx64<{F}> sin {raw}"), raw, |m| x.sin(m).raw());
        trig_modes_chk64(&format!("Fx64<{F}> cos {raw}"), raw, |m| x.cos(m).raw());
    }
}

fn dec64_trig_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in trig_args64(den, D as u64 * 3313 + 13) {
        let x = Dec64::<D>::from_raw(raw);
        for m in MODES {
            for (cosine, got) in [(false, x.sin(m)), (true, x.cos(m))] {
                if let Err(e) = check_trig_wide(got.raw(), raw, den, cosine, m) {
                    panic!("Dec64<{D}> {raw} cosine {cosine} {m:?}: {e}");
                }
            }
        }
        trig_modes_chk64(&format!("Dec64<{D}> sin {raw}"), raw, |m| x.sin(m).raw());
        trig_modes_chk64(&format!("Dec64<{D}> cos {raw}"), raw, |m| x.cos(m).raw());
    }
}

/// The 64-bit sine and cosine in every format and every mode, against
/// their contract; and the six results of one call against each other.
#[test]
fn grid_trig64() {
    each!(
        fx64_trig_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_trig_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Angles in turns in a format of scale `den`: the smallest values, the
/// values beside each sixteenth and each twelfth of a turn up to two
/// turns, the same many turns away, the ends of the range, and a few
/// random ones.
fn turn_args64(den: u64, seed: u64) -> Vec<i64> {
    let d = den as i128;
    let far = (i64::MAX as i128 / d - 3).max(0) * d;
    let mut v: Vec<i128> = vec![0, 1, 2, 3, 100, i64::MAX as i128];
    for part in [12, 16] {
        for k in 0..=2 * part {
            let q = k * d / part;
            v.extend([q - 1, q, q + 1, far + q - 1, far + q, far + q + 1]);
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..12 {
        v.push((r.i64() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i64::MIN as i128);
    v.retain(|&x| x >= i64::MIN as i128 && x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

/// One angle in turns, in every mode: the contract, the pair against the
/// two calls, and the six results against each other (equal where the
/// result is exact).
fn turns_chk64(
    what: &str,
    raw: i64,
    den: u64,
    single: impl Fn(bool, Rounding) -> i64,
    pair: impl Fn(Rounding) -> (i64, i64),
) {
    for m in MODES {
        for cosine in [false, true] {
            if let Err(e) = check_trig_turns_wide(single(cosine, m), raw, den, cosine, m) {
                panic!("{what} {raw} cosine {cosine} {m:?}: {e}");
            }
        }
        assert_eq!(
            pair(m),
            (single(false, m), single(true, m)),
            "{what} {raw} {m:?}"
        );
    }
    for cosine in [false, true] {
        // The mode check takes a zero for an exact result.
        let exact = turns_exact(raw, den, cosine).is_some();
        trig_modes_chk64(
            &format!("{what} {raw} cosine {cosine}"),
            !exact as i64,
            |m| single(cosine, m),
        );
    }
}

fn fx64_turns_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in turn_args64(den, F as u64 * 1931 + 17) {
        let x = Fx64::<F>::from_raw(raw);
        turns_chk64(
            &format!("Fx64<{F}> turns"),
            raw,
            den,
            |cosine, m| {
                if cosine {
                    x.cos_turns(m)
                } else {
                    x.sin_turns(m)
                }
                .raw()
            },
            |m| {
                let (s, c) = x.sin_cos_turns(m);
                (s.raw(), c.raw())
            },
        );
        for m in MODES {
            assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)), "Fx64<{F}> {raw} {m:?}");
        }
    }
}

fn dec64_turns_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in turn_args64(den, D as u64 * 3517 + 19) {
        let x = Dec64::<D>::from_raw(raw);
        turns_chk64(
            &format!("Dec64<{D}> turns"),
            raw,
            den,
            |cosine, m| {
                if cosine {
                    x.cos_turns(m)
                } else {
                    x.sin_turns(m)
                }
                .raw()
            },
            |m| {
                let (s, c) = x.sin_cos_turns(m);
                (s.raw(), c.raw())
            },
        );
        for m in MODES {
            assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)), "Dec64<{D}> {raw} {m:?}");
        }
    }
}

/// The sine and cosine of an angle in turns, and the pairs, in every
/// format and every mode, against their contract.
#[test]
fn grid_turns64() {
    each!(
        fx64_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Coordinates for the 64-bit arctangent in a format of scale `den`: zero,
/// the smallest values, one, the ends of the range and their neighbour
/// (points beside an axis and beside a diagonal, closer to it than the
/// allowance of the kernel), values whose quotients fall on the ends of
/// the table intervals, and a few random ones.
fn atan_coords64(den: u64, seed: u64) -> Vec<i64> {
    let d = den as i128;
    let mut v: Vec<i128> = vec![
        0,
        1,
        2,
        3,
        127,
        128,
        129,
        d,
        d + 1,
        2 * d,
        i32::MAX as i128,
        i64::MAX as i128 - 1,
        i64::MAX as i128,
    ];
    let mut r = Rng(seed | 1);
    for _ in 0..4 {
        v.push((r.i64() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i64::MIN as i128);
    v.retain(|&x| x >= i64::MIN as i128 && x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

/// [`atan_modes_chk`] for the 64-bit types.
fn atan_modes_chk64(what: &str, exact: bool, call: impl Fn(Rounding) -> Option<i64>) {
    let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) else {
        return;
    };
    if exact {
        assert_eq!((lo, hi), (0, 0), "{what}");
    } else {
        assert!(
            hi - lo == 1 || hi - lo == 2,
            "{what}: floor {lo}, ceil {hi}"
        );
    }
    for m in NEAREST.into_iter().chain([Trunc]) {
        let n = call(m);
        assert!(
            n.is_some_and(|n| lo <= n && n <= hi),
            "{what} {m:?}: {n:?} outside [{lo}, {hi}]"
        );
    }
}

fn fx64_atan_chk<const F: u32>() {
    let den = 1u64 << F;
    let coords = atan_coords64(den, F as u64 * 2741 + 17);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Fx64::<F>::from_raw(y)
                    .checked_atan2(Fx64::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_wide(call(m), y, x, den, m) {
                    panic!("Fx64<{F}> atan2({y}, {x}) {m:?}: {e}");
                }
            }
            if y != 0 || x != 0 {
                atan_modes_chk64(&format!("Fx64<{F}> atan2({y}, {x})"), y == 0 && x > 0, call);
            }
        }
        for m in MODES {
            let got = Fx64::<F>::from_raw(y).atan(m);
            assert_eq!(
                Some(got),
                Fx64::<F>::from_raw(y).checked_atan2(Fx64::ONE, m),
                "Fx64<{F}> atan({y}) {m:?}"
            );
            assert!(got.raw().unsigned_abs() <= y.unsigned_abs());
        }
    }
}

fn dec64_atan_chk<const D: u32>() {
    let den = 10u64.pow(D);
    let coords = atan_coords64(den, D as u64 * 4099 + 19);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Dec64::<D>::from_raw(y)
                    .checked_atan2(Dec64::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_wide(call(m), y, x, den, m) {
                    panic!("Dec64<{D}> atan2({y}, {x}) {m:?}: {e}");
                }
            }
            if y != 0 || x != 0 {
                atan_modes_chk64(
                    &format!("Dec64<{D}> atan2({y}, {x})"),
                    y == 0 && x > 0,
                    call,
                );
            }
        }
        for m in MODES {
            let got = Dec64::<D>::from_raw(y).atan(m);
            assert_eq!(
                Some(got),
                Dec64::<D>::from_raw(y).checked_atan2(Dec64::ONE, m),
                "Dec64<{D}> atan({y}) {m:?}"
            );
            assert!(got.raw().unsigned_abs() <= y.unsigned_abs());
        }
    }
}

/// The 64-bit arctangent in every format and every mode, against its
/// contract; and the six results of one call against each other.
#[test]
fn grid_atan64() {
    each!(
        fx64_atan_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_atan_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Bases for the 64-bit powers of a format with scale `den`: small
/// integers, the neighbours of one at several distances, a few powers of
/// two and of ten of the format, the ends of the range and pseudo-random
/// values, on both sides of zero.
fn powi_bases64(den: u64, seed: u64) -> Vec<i64> {
    let d = den as i128;
    let mut v: Vec<i128> = vec![0, 1, 2, 3, 5, 10, 46_341, 3_037_000_500, i64::MAX as i128];
    v.extend([
        d - 3,
        d - 1,
        d,
        d + 1,
        d + 2,
        d + 1001,
        d * 3 / 2,
        d * 3,
        d / 3,
    ]);
    v.extend([
        d + (d >> 14),
        d + (d >> 14) - 1,
        d - (d >> 14),
        d - (d >> 14) + 1,
    ]);
    v.extend([d + (d >> 20), d - (d >> 30), d + (d >> 40)]);
    v.extend([
        d * 2,
        d * 4,
        d / 2,
        d / 8,
        d * 10,
        d / 10,
        d / 5 + 1,
        d * 7 / 10,
    ]);
    let mut r = Rng(seed | 1);
    for _ in 0..6 {
        v.push((r.i64() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i64::MIN as i128);
    v.retain(|&x| x >= i64::MIN as i128 && x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

/// Integer exponents: the small ones, the ends of the range, and for a
/// base beside one the exponents that bring the result to e and to the
/// edge of the range.
fn powi_exponents64(raw: i64, den: u64) -> Vec<i32> {
    let mut v = vec![0, 1, 2, 3, 9, 31, 63, 64, 127, i32::MAX];
    let k = (raw.unsigned_abs() as i128 - den as i128).abs().max(1);
    for mult in [1, 43] {
        v.push((mult * den as i128 / k).clamp(1, i32::MAX as i128) as i32);
    }
    let neg: Vec<i32> = v.iter().map(|&n| -n).collect();
    v.extend(neg);
    v.push(i32::MIN);
    v.sort_unstable();
    v.dedup();
    v
}

/// The six results of one 64-bit power, checked against each other.
fn powi_modes_chk64(what: &str, call: impl Fn(Rounding) -> Option<i64>) {
    if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
        assert!(lo <= hi && hi - lo <= 2, "{what}: floor {lo}, ceil {hi}");
        for m in NEAREST.into_iter().chain([Trunc]) {
            let n = call(m).expect("between two results that fit");
            assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
        }
        if lo == hi {
            // An exact result: the same in every mode.
            for m in MODES {
                assert_eq!(call(m), Some(lo), "{what} {m:?}");
            }
        }
    }
}

fn fx_powi_chk64<const F: u32>() {
    let den = 1u64 << F;
    for raw in powi_bases64(den, F as u64 * 3571 + 7) {
        for n in powi_exponents64(raw, den) {
            let x = Fx64::<F>::from_raw(raw);
            let call = |m| x.checked_powi(n, m).map(|r| r.raw());
            let spec = powi_spec_wide(raw, n as i64, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Fx64<{F}> {raw}^{n} {m:?}: {e}");
                }
            }
            powi_modes_chk64(&format!("Fx64<{F}> {raw}^{n}"), call);
        }
    }
}

fn dec_powi_chk64<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in powi_bases64(den, D as u64 * 5413 + 9) {
        for n in powi_exponents64(raw, den) {
            let x = Dec64::<D>::from_raw(raw);
            let call = |m| x.checked_powi(n, m).map(|r| r.raw());
            let spec = powi_spec_wide(raw, n as i64, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Dec64<{D}> {raw}^{n} {m:?}: {e}");
                }
            }
            powi_modes_chk64(&format!("Dec64<{D}> {raw}^{n}"), call);
        }
    }
}

/// The integer power of the 64-bit types, in every format and every mode,
/// against its contract; and the six results of one power against each
/// other.
#[test]
fn grid_powi64() {
    each!(
        fx_powi_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec_powi_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Exponents for the 64-bit fractional power of `raw / den`: simple
/// fractions, integers, the smallest steps, and those that bring a base
/// beside one to the middle and to the end of the range.
fn pow_exponents64(raw: i64, den: u64) -> Vec<i64> {
    let d = den as i128;
    let mut v: Vec<i128> = vec![0, 1, 3, d / 2, d / 4, d / 5, d / 3, d / 10, d + 1];
    v.extend([d * 3 / 2, d * 2, d * 5 / 2, d * 7, d * 63, i64::MAX as i128]);
    let k = (raw as i128 - d).abs().max(1);
    for mult in [1, 43] {
        v.push((mult * d).saturating_mul(d) / k);
        v.push(((mult * d).saturating_mul(d) / k).saturating_add(1));
    }
    let neg: Vec<i128> = v.iter().map(|&n| -n).collect();
    v.extend(neg);
    v.push(i64::MIN as i128);
    v.retain(|&x| x >= i64::MIN as i128 && x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

/// Bases for the 64-bit fractional power: those of the integer power that
/// are not below -3, and perfect squares, fourth and fifth powers.
fn pow_bases64(den: u64, seed: u64) -> Vec<i64> {
    let mut v: Vec<i128> = powi_bases64(den, seed)
        .into_iter()
        .map(i128::from)
        .filter(|&x| x >= -3)
        .collect();
    let d = den as i128;
    v.extend([4, 9, 16, 32, 81, 243, 1024, d * 4, d * 9, d / 4, d * 9 / 4]);
    v.extend([
        d * 16,
        d * 32,
        d / 16,
        d * 121 / 100,
        1 << 62,
        3_486_784_401,
    ]);
    v.retain(|&x| x <= i64::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i64).collect()
}

fn fx_pow_chk64<const F: u32>() {
    let den = 1u64 << F;
    for raw in pow_bases64(den, F as u64 * 2909 + 3) {
        for exp in pow_exponents64(raw, den) {
            let x = Fx64::<F>::from_raw(raw);
            let call = |m| x.checked_pow(Fx64::from_raw(exp), m).map(|r| r.raw());
            let spec = pow_spec_wide(raw, exp, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Fx64<{F}> {raw}^{exp} {m:?}: {e}");
                }
            }
            powi_modes_chk64(&format!("Fx64<{F}> {raw}^{exp}"), call);
        }
    }
}

fn dec_pow_chk64<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in pow_bases64(den, D as u64 * 4517 + 5) {
        for exp in pow_exponents64(raw, den) {
            let x = Dec64::<D>::from_raw(raw);
            let call = |m| x.checked_pow(Dec64::from_raw(exp), m).map(|r| r.raw());
            let spec = pow_spec_wide(raw, exp, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Dec64<{D}> {raw}^{exp} {m:?}: {e}");
                }
            }
            powi_modes_chk64(&format!("Dec64<{D}> {raw}^{exp}"), call);
        }
    }
}

/// The power with an exponent of the same format on the 64-bit types, in
/// every format and every mode, against its contract; and the six results
/// of one power against each other.
#[test]
fn grid_pow64() {
    each!(
        fx_pow_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec_pow_chk64,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Angles of the 64-bit range: the grid with a few random values, and the
/// values beside the largest one whose degrees fit.
fn angle_args64(seed: u64) -> Vec<i64> {
    let mut v = grid64(seed);
    v.extend((-3..=3).flat_map(|e| [160_978_210_179_491_619 + e, -160_978_210_179_491_619 + e]));
    v
}

fn angle_chk64(
    what: &str,
    raw: i64,
    degrees: impl Fn(Rounding) -> (Option<i64>, i64),
    radians: impl Fn(Rounding) -> i64,
) {
    let fit = |x: i128| i64::try_from(x).ok();
    let clamp = |x: i128| x.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    for m in MODES {
        let deg = angle_ref(raw, true, m);
        assert_eq!(
            degrees(m),
            (fit(deg), clamp(deg)),
            "{what} to_degrees {raw} {m:?}"
        );
        assert_eq!(
            radians(m) as i128,
            angle_ref(raw, false, m),
            "{what} to_radians {raw} {m:?}"
        );
    }
    // Floor and Ceil are one step apart around every other mode, and
    // equal only at zero.
    let (lo, hi) = (radians(Floor), radians(Ceil));
    assert_eq!(hi - lo, (raw != 0) as i64, "{what} to_radians {raw}");
    assert_eq!(
        radians(Trunc),
        if raw < 0 { hi } else { lo },
        "{what} to_radians {raw}"
    );
    let near = radians(NearestTiesEven);
    assert!(near == lo || near == hi, "{what} to_radians {raw}");
    assert_eq!(
        (radians(NearestTiesAway), radians(NearestTiesUp)),
        (near, near),
        "{what} to_radians {raw}"
    );
}

fn fx64_angle_chk<const F: u32>() {
    for raw in angle_args64(F as u64 * 2221 + 23) {
        let x = Fx64::<F>::from_raw(raw);
        angle_chk64(
            &format!("Fx64<{F}>"),
            raw,
            |m| {
                (
                    x.checked_to_degrees(m).map(|y| y.raw()),
                    x.saturating_to_degrees(m).raw(),
                )
            },
            |m| x.to_radians(m).raw(),
        );
    }
}

fn dec64_angle_chk<const D: u32>() {
    for raw in angle_args64(D as u64 * 4447 + 29) {
        let x = Dec64::<D>::from_raw(raw);
        angle_chk64(
            &format!("Dec64<{D}>"),
            raw,
            |m| {
                (
                    x.checked_to_degrees(m).map(|y| y.raw()),
                    x.saturating_to_degrees(m).raw(),
                )
            },
            |m| x.to_radians(m).raw(),
        );
    }
}

/// The 64-bit degrees and radians in every format and every mode, against
/// the correctly rounded product; and the six results of one call against
/// each other.
#[test]
fn grid_angle64() {
    each!(
        fx64_angle_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_angle_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

fn fx64_atan_turns_chk<const F: u32>() {
    let den = 1u64 << F;
    let coords = atan_coords64(den, F as u64 * 2903 + 23);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Fx64::<F>::from_raw(y)
                    .checked_atan2_turns(Fx64::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_turns_wide(call(m), y, x, den, m) {
                    panic!("Fx64<{F}> atan2_turns({y}, {x}) {m:?}: {e}");
                }
            }
            // The directed modes bracket the others: one step apart, two
            // within the allowance of a value, none or one on the eight
            // directions.
            if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
                let exact = turn_eighths(y, x).is_some();
                assert!(
                    if exact {
                        hi - lo <= 1
                    } else {
                        hi - lo == 1 || hi - lo == 2
                    },
                    "Fx64<{F}> atan2_turns({y}, {x}): floor {lo}, ceil {hi}"
                );
                for m in NEAREST.into_iter().chain([Trunc]) {
                    assert!(call(m).is_some_and(|n| lo <= n && n <= hi), "{y} {x} {m:?}");
                }
            }
        }
        for m in MODES {
            assert_eq!(
                Some(Fx64::<F>::from_raw(y).atan_turns(m)),
                Fx64::<F>::from_raw(y).checked_atan2_turns(Fx64::ONE, m),
                "Fx64<{F}> atan_turns({y}) {m:?}"
            );
        }
    }
}

fn dec64_atan_turns_chk<const D: u32>() {
    let den = 10u64.pow(D);
    let coords = atan_coords64(den, D as u64 * 4133 + 29);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Dec64::<D>::from_raw(y)
                    .checked_atan2_turns(Dec64::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_turns_wide(call(m), y, x, den, m) {
                    panic!("Dec64<{D}> atan2_turns({y}, {x}) {m:?}: {e}");
                }
            }
            // The directed modes bracket the others: one step apart, two
            // within the allowance of a value, none or one on the eight
            // directions.
            if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
                let exact = turn_eighths(y, x).is_some();
                assert!(
                    if exact {
                        hi - lo <= 1
                    } else {
                        hi - lo == 1 || hi - lo == 2
                    },
                    "Dec64<{D}> atan2_turns({y}, {x}): floor {lo}, ceil {hi}"
                );
                for m in NEAREST.into_iter().chain([Trunc]) {
                    assert!(call(m).is_some_and(|n| lo <= n && n <= hi), "{y} {x} {m:?}");
                }
            }
        }
        for m in MODES {
            assert_eq!(
                Some(Dec64::<D>::from_raw(y).atan_turns(m)),
                Dec64::<D>::from_raw(y).checked_atan2_turns(Dec64::ONE, m),
                "Dec64<{D}> atan_turns({y}) {m:?}"
            );
        }
    }
}

/// The arctangent in turns in every format and every mode, against its
/// contract; and the six results of one call against each other.
#[test]
fn grid_atan_turns64() {
    each!(
        fx64_atan_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_atan_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}
