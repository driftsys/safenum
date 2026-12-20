//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the faithful functions of the 32-bit types.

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
use big::{Base, Big, exp_ref, log_ref};
use faithful::{
    angle_ref, check_atan2, check_atan2_turns, check_faithful, check_faithful_signed, check_trig,
    check_trig_turns, exp_window, log_eta, pow_spec, powi_spec, turn_eighths, turns_exact,
};
use safenum::{Dec32, Fx32, Rounding};
use shared::*;

/// Arguments for the exponentials of a format with scale `den`: the edge
/// grid, every integer and its neighbours, and a sample of the window in
/// which the result is neither zero nor out of range.
fn exp_args(base: Base, den: u64, seed: u64) -> Vec<i32> {
    let mut v = small_grid();
    for k in -45i64..=45 {
        for o in [-1, 0, 1] {
            if let Ok(x) = i32::try_from(k * den as i64 + o) {
                v.push(x);
            }
        }
    }
    let (lo, hi) = exp_window(base, den);
    let span = (hi as i64 - lo as i64) as u64 + 1;
    let mut r = Rng(seed | 1);
    for _ in 0..400 {
        v.push((lo as i64 + (r.next() % span) as i64) as i32);
        v.push(r.i32());
    }
    v.extend([lo, hi]);
    v
}

/// The six results for one argument, checked against the contract and
/// against each other.
fn exp_results_chk(what: &str, y: &big::Big, call: impl Fn(Rounding) -> Option<i32>) {
    for m in MODES {
        if let Err(e) = check_faithful(call(m), y, m) {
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

fn fx_exp_chk<const F: u32>() {
    let den = 1u64 << F;
    for base in BASES {
        for raw in exp_args(base, den, F as u64 * 977 + base as u64) {
            let y = exp_ref(base, raw as i64, den, den);
            let x = Fx32::<F>::from_raw(raw);
            let call = |m| match base {
                Base::Two => x.checked_exp2(m).map(|r| r.raw()),
                Base::E => x.checked_exp(m).map(|r| r.raw()),
                Base::Ten => x.checked_exp10(m).map(|r| r.raw()),
            };
            exp_results_chk(&format!("Fx32<{F}> {base:?} {raw}"), &y, call);
            // Exact points: every mode returns the value itself.
            let n = raw as i64 >> F;
            let exact = match base {
                _ if raw as i64 != n << F => None,
                Base::Two if (0..=30).contains(&(n + F as i64)) => Some(1i128 << (n + F as i64)),
                Base::E if raw == 0 => Some(1 << F),
                Base::Ten if (0..=9).contains(&n) => Some(10i128.pow(n as u32) << F),
                _ => None,
            };
            if let Some(v) = exact.filter(|&v| v <= i32::MAX as i128) {
                for m in MODES {
                    assert_eq!(call(m), Some(v as i32), "Fx32<{F}> {base:?} {raw} {m:?}");
                }
            }
        }
    }
}

fn dec_exp_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for base in BASES {
        for raw in exp_args(base, den, D as u64 * 7919 + base as u64) {
            let y = exp_ref(base, raw as i64, den, den);
            let x = Dec32::<D>::from_raw(raw);
            let call = |m| match base {
                Base::Two => x.checked_exp2(m).map(|r| r.raw()),
                Base::E => x.checked_exp(m).map(|r| r.raw()),
                Base::Ten => x.checked_exp10(m).map(|r| r.raw()),
            };
            exp_results_chk(&format!("Dec32<{D}> {base:?} {raw}"), &y, call);
            // Integer arguments of 2^x: the exact power, rounded once. Of
            // 10^x: exact when representable. e^0 = 1.
            if raw as i64 % den as i64 == 0 {
                let n = raw as i64 / den as i64;
                for m in MODES {
                    let want = match base {
                        Base::Two if (0..40).contains(&n) => Some(p10(D) << n),
                        Base::Two if (-100..0).contains(&n) => Some(rnd(p10(D), 1 << -n, m)),
                        Base::E if n == 0 => Some(p10(D)),
                        Base::Ten if (0..=9).contains(&(n + D as i64)) => {
                            Some(p10((n + D as i64) as u32))
                        }
                        _ => None,
                    };
                    if let Some(w) = want {
                        let w = (w <= i32::MAX as i128).then_some(w as i32);
                        assert_eq!(call(m), w, "Dec32<{D}> {base:?} {raw} {m:?}");
                    }
                }
            }
        }
    }
}

/// Arguments for the logarithms of a format with scale `den`: the positive
/// edge grid, the neighbours of every power of two and of ten of the
/// format, the values around one, and pseudo-random values of every size.
fn log_args(den: u64, seed: u64) -> Vec<i32> {
    let mut v: Vec<i64> = small_grid().into_iter().map(i64::from).collect();
    v.extend(1..=300);
    for k in 0..40u32 {
        for o in -2i64..=2 {
            // den * 2^k, den / 2^k, den * 10^j and den / 10^j, and the same
            // for the raw integer itself.
            v.push(((den as u128) << k).min(1 << 40) as i64 + o);
            v.push((den >> k.min(63)) as i64 + o);
            v.push((1i64 << k.min(40)) + o);
            if k < 10 {
                v.push((den as u128 * 10u128.pow(k)).min(1 << 40) as i64 + o);
                v.push((den / 10u64.pow(k)) as i64 + o);
                v.push(10i64.pow(k) + o);
            }
        }
    }
    for o in -300i64..=300 {
        v.push(den as i64 + o);
    }
    let mut r = Rng(seed | 1);
    for _ in 0..300 {
        let x = r.next();
        v.push(((x >> 33) >> (x % 31)) as i64);
    }
    v.retain(|&x| x >= 1 && x <= i32::MAX as i64);
    v.into_iter().map(|x| x as i32).collect()
}

/// The six results for one argument, checked against the contract and
/// against each other.
fn log_results_chk(
    what: &str,
    (neg, y): &(bool, Big),
    eta: &Big,
    call: impl Fn(Rounding) -> Option<i32>,
) {
    for m in MODES {
        if let Err(e) = check_faithful_signed(call(m), *neg, y, m, eta) {
            panic!("{what} {m:?}: {e}");
        }
    }
    if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
        assert!(hi - lo <= 2, "{what}: floor {lo}, ceil {hi}");
        for m in NEAREST.into_iter().chain([Trunc]) {
            let n = call(m).expect("between two results that fit");
            assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
        }
    }
}

fn fx_log_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in log_args(den, F as u64 * 4409 + 3) {
        let x = Fx32::<F>::from_raw(raw);
        for base in BASES {
            let y = log_ref(base, raw as u64, den, den);
            let call = |m| match base {
                Base::Two => x.checked_log2(m).map(|r| r.raw()),
                Base::E => x.checked_ln(m).map(|r| r.raw()),
                Base::Ten => x.checked_log10(m).map(|r| r.raw()),
            };
            log_results_chk(
                &format!("Fx32<{F}> {base:?} {raw}"),
                &y,
                &log_eta(den),
                call,
            );
        }
    }
    for m in MODES {
        for raw in [0, -1, -(1 << F), i32::MIN] {
            let x = Fx32::<F>::from_raw(raw);
            assert_eq!(x.checked_ln(m), None);
            assert_eq!(x.checked_log2(m), None);
            assert_eq!(x.checked_log10(m), None);
        }
        // Exact points: every mode returns the value itself, or None when
        // it is not a value of the format.
        assert_eq!(Fx32::<F>::ONE.checked_ln(m), Some(Fx32::ZERO));
        for e in 0..=30i64 {
            let want = i32::try_from((e - F as i64) << F).ok();
            let got = Fx32::<F>::from_raw(1 << e).checked_log2(m).map(|r| r.raw());
            assert_eq!(got, want, "Fx32<{F}> log2(2^{e}/2^{F}) {m:?}");
        }
        for k in 0..=9u32 {
            let Some(x) = Fx32::<F>::checked_from_int(10i32.pow(k)) else {
                continue;
            };
            let want = i32::try_from((k as i64) << F).ok();
            assert_eq!(
                x.checked_log10(m).map(|r| r.raw()),
                want,
                "Fx32<{F}> log10(10^{k}) {m:?}"
            );
        }
    }
}

fn dec_log_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in log_args(den, D as u64 * 6151 + 5) {
        let x = Dec32::<D>::from_raw(raw);
        for base in BASES {
            let y = log_ref(base, raw as u64, den, den);
            let call = |m| match base {
                Base::Two => x.checked_log2(m).map(|r| r.raw()),
                Base::E => x.checked_ln(m).map(|r| r.raw()),
                Base::Ten => x.checked_log10(m).map(|r| r.raw()),
            };
            log_results_chk(
                &format!("Dec32<{D}> {base:?} {raw}"),
                &y,
                &log_eta(den),
                call,
            );
        }
    }
    for m in MODES {
        for raw in [0, -1, -(den as i32), i32::MIN] {
            let x = Dec32::<D>::from_raw(raw);
            assert_eq!(x.checked_ln(m), None);
            assert_eq!(x.checked_log2(m), None);
            assert_eq!(x.checked_log10(m), None);
        }
        assert_eq!(
            Dec32::<D>::from_raw(den as i32).checked_ln(m),
            Some(Dec32::ZERO)
        );
        for k in 0..=9i64 {
            let want = i32::try_from((k - D as i64) * den as i64).ok();
            let got = Dec32::<D>::from_raw(10i32.pow(k as u32)).checked_log10(m);
            assert_eq!(
                got.map(|r| r.raw()),
                want,
                "Dec32<{D}> log10(10^{k}/10^{D}) {m:?}"
            );
        }
        // 2^k for k from -D up: 2^k * 10^D is an integer.
        for k in -(D as i64)..=30 {
            let raw = if k >= 0 {
                (den as i128) << k
            } else {
                5i128.pow(-k as u32) * 10i128.pow(D - (-k) as u32)
            };
            let Ok(raw) = i32::try_from(raw) else {
                continue;
            };
            let want = i32::try_from(k * den as i64).ok();
            let got = Dec32::<D>::from_raw(raw).checked_log2(m).map(|r| r.raw());
            assert_eq!(got, want, "Dec32<{D}> log2(2^{k}) {m:?}");
        }
    }
}

#[test]
fn grid_log() {
    each!(
        fx_log_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_log_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// The checker itself: it accepts the results the contract allows and
/// rejects their neighbours.
#[test]
fn signed_checker_rejects_what_the_contract_forbids() {
    let ok =
        |got, neg, y: &Big, m| check_faithful_signed(got, neg, y, m, &Big::real(1).shr(26)).is_ok();
    let y = Big::real(23).div_u64(10); // 2.3
    for (neg, m, good) in [
        (false, Floor, 2),
        (false, Ceil, 3),
        (false, Trunc, 2),
        (false, NearestTiesEven, 2),
        (true, Floor, -3),
        (true, Ceil, -2),
        (true, Trunc, -2),
        (true, NearestTiesUp, -2),
    ] {
        for r in -5..=5 {
            assert_eq!(ok(Some(r), neg, &y, m), r == good, "{neg} {m:?} {r}");
        }
        assert!(!ok(None, neg, &y, m), "None for ±2.3 {m:?}");
    }
    // Within eta of a boundary, the two neighbours pass; outside, one.
    let tiny = Big::real(1).shr(30);
    let wide = Big::real(1).shr(20);
    let three = Big::real(3);
    for (y, floor, ceil) in [
        (three.sub(&tiny), vec![2], vec![3, 4]),
        (three.add(&tiny), vec![2, 3], vec![4]),
        (three.sub(&wide), vec![2], vec![3]),
        (three.add(&wide), vec![3], vec![4]),
    ] {
        for r in 0..=6 {
            assert_eq!(
                ok(Some(r), false, &y, Floor),
                floor.contains(&r),
                "floor {r}"
            );
            assert_eq!(ok(Some(r), false, &y, Ceil), ceil.contains(&r), "ceil {r}");
            assert_eq!(
                ok(Some(-r), true, &y, Ceil),
                floor.contains(&r),
                "ceil -{r}"
            );
            assert_eq!(
                ok(Some(-r), true, &y, Floor),
                ceil.contains(&r),
                "floor -{r}"
            );
        }
    }
    let half = Big::real(5).shr(1);
    for (y, good) in [
        (half.add(&tiny), vec![2, 3]),
        (half.sub(&tiny), vec![2, 3]),
        (half.add(&wide), vec![3]),
        (half.sub(&wide), vec![2]),
    ] {
        for r in 0..=5 {
            for m in NEAREST {
                assert_eq!(ok(Some(r), false, &y, m), good.contains(&r), "{m:?} {r}");
                assert_eq!(ok(Some(-r), true, &y, m), good.contains(&r), "{m:?} -{r}");
            }
        }
    }
    // Truncation never crosses zero, though Floor and Ceil may step there.
    assert!(ok(Some(-1), false, &tiny, Floor));
    assert!(!ok(Some(-1), false, &tiny, Trunc));
    assert!(ok(Some(0), false, &tiny, Trunc));
    assert!(ok(Some(1), true, &tiny, Ceil));
    assert!(!ok(Some(1), true, &tiny, Trunc));
    assert!(ok(Some(0), true, &tiny, Trunc));
    // None only when an allowed result is outside i32.
    let top = Big::real(1 << 31).sub(&Big::real(3).div_u64(10)); // 2^31 - 0.3
    assert!(!ok(None, false, &top, Floor));
    assert!(!ok(None, false, &top, Trunc));
    assert!(ok(None, false, &top, Ceil));
    assert!(ok(None, false, &top, NearestTiesEven));
    assert!(ok(Some(i32::MAX), false, &top, Floor));
    let bottom = Big::real(1 << 31).add(&Big::real(3).div_u64(10)); // -(2^31 + 0.3)
    assert!(ok(None, true, &bottom, Floor));
    assert!(!ok(None, true, &bottom, Ceil));
    assert!(!ok(None, true, &bottom, Trunc));
    assert!(!ok(None, true, &bottom, NearestTiesAway));
    assert!(ok(Some(i32::MIN), true, &bottom, Ceil));
    assert!(ok(None, true, &bottom.add(&Big::real(1)), NearestTiesAway));
}

/// Bases for the powers of a format with scale `den`: small integers,
/// the neighbours of one, a few powers of two and of ten of the format,
/// the ends of the range and pseudo-random values, on both sides of zero.
fn powi_bases(den: u64, seed: u64) -> Vec<i32> {
    let d = den as i64;
    let mut v: Vec<i64> = vec![0, 1, 2, 3, 5, 10, 46_341, i32::MAX as i64];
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
        v.push((r.i32() as i64).abs());
    }
    let neg: Vec<i64> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i32::MIN as i64);
    v.retain(|&x| x >= i32::MIN as i64 && x <= i32::MAX as i64);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

/// Exponents: the small ones, the ends of the range, and for a base
/// beside one the exponents that bring the result to e and to the edge of
/// the range.
fn powi_exponents(raw: i32, den: u64) -> Vec<i32> {
    let mut v = vec![0, 1, 2, 3, 9, 31, 64, i32::MAX];
    let k = (raw.unsigned_abs() as i64 - den as i64).abs().max(1);
    for mult in [1, 21] {
        v.push((mult * den as i64 / k).clamp(1, i32::MAX as i64) as i32);
    }
    let neg: Vec<i32> = v.iter().map(|&n| -n).collect();
    v.extend(neg);
    v.push(i32::MIN);
    v.sort_unstable();
    v.dedup();
    v
}

fn fx_powi_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in powi_bases(den, F as u64 * 3571 + 7) {
        for n in powi_exponents(raw, den) {
            let x = Fx32::<F>::from_raw(raw);
            let call = |m| x.checked_powi(n, m).map(|r| r.raw());
            let spec = powi_spec(raw, n, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Fx32<{F}> {raw}^{n} {m:?}: {e}");
                }
            }
            powi_modes_chk(&format!("Fx32<{F}> {raw}^{n}"), call);
        }
    }
}

fn dec_powi_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in powi_bases(den, D as u64 * 5413 + 9) {
        for n in powi_exponents(raw, den) {
            let x = Dec32::<D>::from_raw(raw);
            let call = |m| x.checked_powi(n, m).map(|r| r.raw());
            let spec = powi_spec(raw, n, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Dec32<{D}> {raw}^{n} {m:?}: {e}");
                }
            }
            powi_modes_chk(&format!("Dec32<{D}> {raw}^{n}"), call);
        }
    }
}

/// The six results of one power, checked against each other.
fn powi_modes_chk(what: &str, call: impl Fn(Rounding) -> Option<i32>) {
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

#[test]
fn grid_powi() {
    each!(
        fx_powi_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_powi_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn grid_exp() {
    each!(
        fx_exp_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_exp_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// Exponents for the fractional power of `raw / den`: simple fractions,
/// integers, the smallest steps, and those that bring a base beside one to
/// the middle and to the end of the range.
fn pow_exponents(raw: i32, den: u64) -> Vec<i32> {
    let d = den as i64;
    let mut v = vec![
        0,
        1,
        3,
        d / 2,
        d / 4,
        d / 5,
        d / 3,
        d / 10,
        d + 1,
        d * 3 / 2,
        d * 2,
        d * 5 / 2,
    ];
    v.extend([d * 7, i32::MAX as i64]);
    let k = (raw as i64 - d).abs().max(1);
    for mult in [1, 21] {
        v.push((mult as i128 * d as i128 * d as i128 / k as i128).min(i64::MAX as i128) as i64);
    }
    let neg: Vec<i64> = v.iter().map(|&n| -n).collect();
    v.extend(neg);
    v.push(i32::MIN as i64);
    v.retain(|&x| x >= i32::MIN as i64 && x <= i32::MAX as i64);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

/// Bases for the fractional power: those of the integer power that are
/// not below -3, and perfect squares, fourth and fifth powers.
fn pow_bases(den: u64, seed: u64) -> Vec<i32> {
    let mut v: Vec<i64> = powi_bases(den, seed)
        .into_iter()
        .map(i64::from)
        .filter(|&x| x >= -3)
        .collect();
    let d = den as i64;
    v.extend([
        4,
        9,
        16,
        32,
        81,
        243,
        1024,
        d * 4,
        d * 9,
        d / 4,
        d * 9 / 4,
        d * 16,
        d * 32,
        d / 16,
        d * 121 / 100,
    ]);
    v.retain(|&x| x <= i32::MAX as i64);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

fn fx_pow_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in pow_bases(den, F as u64 * 2909 + 3) {
        for exp in pow_exponents(raw, den) {
            let x = Fx32::<F>::from_raw(raw);
            let call = |m| x.checked_pow(Fx32::from_raw(exp), m).map(|r| r.raw());
            let spec = pow_spec(raw, exp, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Fx32<{F}> {raw}^{exp} {m:?}: {e}");
                }
            }
            powi_modes_chk(&format!("Fx32<{F}> {raw}^{exp}"), call);
        }
    }
}

fn dec_pow_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in pow_bases(den, D as u64 * 4517 + 5) {
        for exp in pow_exponents(raw, den) {
            let x = Dec32::<D>::from_raw(raw);
            let call = |m| x.checked_pow(Dec32::from_raw(exp), m).map(|r| r.raw());
            let spec = pow_spec(raw, exp, den);
            for m in MODES {
                if let Err(e) = spec.check(call(m), m) {
                    panic!("Dec32<{D}> {raw}^{exp} {m:?}: {e}");
                }
            }
            powi_modes_chk(&format!("Dec32<{D}> {raw}^{exp}"), call);
        }
    }
}

/// The power with an exponent of the same format, in every format and
/// every mode, against its contract; and the six results of one power
/// against each other.
#[test]
fn grid_pow() {
    each!(
        fx_pow_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_pow_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// Arguments for the sine and cosine in a format of scale `den`: the
/// smallest values, the values beside each multiple of a quarter turn up
/// to three turns, the ends of the range, and a few random ones.
fn trig_args(den: u64, seed: u64) -> Vec<i32> {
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
    ];
    for k in 1..=12i128 {
        // k * pi / 2.
        let q = k * d * 15_707_963_267_948_966 / 10_000_000_000_000_000;
        v.extend([q - 1, q, q + 1, q + 2]);
    }
    let mut r = Rng(seed | 1);
    for _ in 0..12 {
        v.push((r.i32() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i32::MIN as i128);
    v.retain(|&x| x >= i32::MIN as i128 && x <= i32::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

fn fx_trig_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in trig_args(den, F as u64 * 1723 + 11) {
        let x = Fx32::<F>::from_raw(raw);
        for m in MODES {
            for (cosine, got) in [(false, x.sin(m)), (true, x.cos(m))] {
                if let Err(e) = check_trig(got.raw(), raw, den, cosine, m) {
                    panic!("Fx32<{F}> {raw} cosine {cosine} {m:?}: {e}");
                }
            }
        }
        trig_modes_chk(&format!("Fx32<{F}> sin {raw}"), raw, |m| x.sin(m).raw());
        trig_modes_chk(&format!("Fx32<{F}> cos {raw}"), raw, |m| x.cos(m).raw());
    }
}

fn dec_trig_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in trig_args(den, D as u64 * 3313 + 13) {
        let x = Dec32::<D>::from_raw(raw);
        for m in MODES {
            for (cosine, got) in [(false, x.sin(m)), (true, x.cos(m))] {
                if let Err(e) = check_trig(got.raw(), raw, den, cosine, m) {
                    panic!("Dec32<{D}> {raw} cosine {cosine} {m:?}: {e}");
                }
            }
        }
        trig_modes_chk(&format!("Dec32<{D}> sin {raw}"), raw, |m| x.sin(m).raw());
        trig_modes_chk(&format!("Dec32<{D}> cos {raw}"), raw, |m| x.cos(m).raw());
    }
}

/// The sine and cosine in every format and every mode, against their
/// contract; and the six results of one call against each other.
#[test]
fn grid_trig() {
    each!(
        fx_trig_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_trig_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// Angles in turns in a format of scale `den`: the smallest values, the
/// values beside each sixteenth and each twelfth of a turn up to two
/// turns, the same many turns away, the ends of the range, and a few
/// random ones.
fn turn_args(den: u64, seed: u64) -> Vec<i32> {
    let d = den as i128;
    let far = (i32::MAX as i128 / d - 3).max(0) * d;
    let mut v: Vec<i128> = vec![0, 1, 2, 3, 100, i32::MAX as i128];
    for part in [12, 16] {
        for k in 0..=2 * part {
            let q = k * d / part;
            v.extend([q - 1, q, q + 1, far + q - 1, far + q, far + q + 1]);
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..12 {
        v.push((r.i32() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i32::MIN as i128);
    v.retain(|&x| x >= i32::MIN as i128 && x <= i32::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

/// One angle in turns, in every mode: the contract, the pair against the
/// two calls, and the six results against each other (equal where the
/// result is exact).
fn turns_chk(
    what: &str,
    raw: i32,
    den: u64,
    single: impl Fn(bool, Rounding) -> i32,
    pair: impl Fn(Rounding) -> (i32, i32),
) {
    for m in MODES {
        for cosine in [false, true] {
            if let Err(e) = check_trig_turns(single(cosine, m), raw, den, cosine, m) {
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
        let exact = turns_exact(raw as i64, den, cosine).is_some();
        trig_modes_chk(
            &format!("{what} {raw} cosine {cosine}"),
            !exact as i32,
            |m| single(cosine, m),
        );
    }
}

fn fx_turns_chk<const F: u32>() {
    let den = 1u64 << F;
    for raw in turn_args(den, F as u64 * 1931 + 17) {
        let x = Fx32::<F>::from_raw(raw);
        turns_chk(
            &format!("Fx32<{F}> turns"),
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
            assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)), "Fx32<{F}> {raw} {m:?}");
        }
    }
}

fn dec_turns_chk<const D: u32>() {
    let den = 10u64.pow(D);
    for raw in turn_args(den, D as u64 * 3517 + 19) {
        let x = Dec32::<D>::from_raw(raw);
        turns_chk(
            &format!("Dec32<{D}> turns"),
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
            assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)), "Dec32<{D}> {raw} {m:?}");
        }
    }
}

/// The sine and cosine of an angle in turns, and the pairs, in every
/// format and every mode, against their contract.
#[test]
fn grid_turns() {
    each!(
        fx_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_turns_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// Coordinates for the arctangent in a format of scale `den`: zero, the
/// smallest values, one, the ends of the range, values whose quotients
/// fall on the ends of the table intervals, and a few random ones.
fn atan_coords(den: u64, seed: u64) -> Vec<i32> {
    let d = den as i128;
    let mut v: Vec<i128> = vec![0, 1, 2, 3, 127, 128, 129, d, d + 1, 2 * d, i32::MAX as i128];
    let mut r = Rng(seed | 1);
    for _ in 0..4 {
        v.push((r.i32() as i128).abs());
    }
    let neg: Vec<i128> = v.iter().map(|x| -x).collect();
    v.extend(neg);
    v.push(i32::MIN as i128);
    v.retain(|&x| x >= i32::MIN as i128 && x <= i32::MAX as i128);
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|x| x as i32).collect()
}

fn fx_atan_chk<const F: u32>() {
    let den = 1u64 << F;
    let coords = atan_coords(den, F as u64 * 2741 + 17);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Fx32::<F>::from_raw(y)
                    .checked_atan2(Fx32::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2(call(m), y, x, den, m) {
                    panic!("Fx32<{F}> atan2({y}, {x}) {m:?}: {e}");
                }
            }
            if y != 0 || x != 0 {
                atan_modes_chk(&format!("Fx32<{F}> atan2({y}, {x})"), y == 0 && x > 0, call);
            }
        }
        for m in MODES {
            let got = Fx32::<F>::from_raw(y).atan(m);
            assert_eq!(
                Some(got),
                Fx32::<F>::from_raw(y).checked_atan2(Fx32::ONE, m),
                "Fx32<{F}> atan({y}) {m:?}"
            );
            assert!(got.raw().unsigned_abs() <= y.unsigned_abs());
        }
    }
}

fn dec_atan_chk<const D: u32>() {
    let den = 10u64.pow(D);
    let coords = atan_coords(den, D as u64 * 4099 + 19);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Dec32::<D>::from_raw(y)
                    .checked_atan2(Dec32::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2(call(m), y, x, den, m) {
                    panic!("Dec32<{D}> atan2({y}, {x}) {m:?}: {e}");
                }
            }
            if y != 0 || x != 0 {
                atan_modes_chk(
                    &format!("Dec32<{D}> atan2({y}, {x})"),
                    y == 0 && x > 0,
                    call,
                );
            }
        }
        for m in MODES {
            let got = Dec32::<D>::from_raw(y).atan(m);
            assert_eq!(
                Some(got),
                Dec32::<D>::from_raw(y).checked_atan2(Dec32::ONE, m),
                "Dec32<{D}> atan({y}) {m:?}"
            );
            assert!(got.raw().unsigned_abs() <= y.unsigned_abs());
        }
    }
}

/// The arctangent in every format and every mode, against its contract;
/// and the six results of one call against each other.
#[test]
fn grid_atan() {
    each!(
        fx_atan_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_atan_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// Angles of the 32-bit range: the grid, a few random values, and the
/// values beside the largest one whose degrees fit.
fn angle_args(seed: u64) -> Vec<i32> {
    // The grid, then the first random values that follow it.
    let mut v: Vec<i32> = singles(seed)
        .into_iter()
        .take(grid().len() + 2000)
        .collect();
    v.extend((-3..=3).flat_map(|e| [37_480_660 + e, -37_480_660 + e]));
    v
}

/// The six results of a conversion against each other: `Floor` and `Ceil`
/// are one step apart around every other mode, and equal only at zero.
fn angle_modes_chk(what: &str, raw: i32, call: impl Fn(Rounding) -> i128) {
    let (lo, hi) = (call(Floor), call(Ceil));
    assert_eq!(hi - lo, (raw != 0) as i128, "{what}");
    assert_eq!(call(Trunc), if raw < 0 { hi } else { lo }, "{what}");
    let near = call(NearestTiesEven);
    assert!(near == lo || near == hi, "{what}");
    assert_eq!(call(NearestTiesAway), near, "{what}");
    assert_eq!(call(NearestTiesUp), near, "{what}");
}

fn angle_chk(
    what: &str,
    raw: i32,
    degrees: impl Fn(Rounding) -> (Option<i32>, i32),
    radians: impl Fn(Rounding) -> i32,
) {
    for m in MODES {
        let deg = angle_ref(raw as i64, true, m);
        let want = fits(deg).then_some(deg as i32);
        assert_eq!(
            degrees(m),
            (want, sat(deg)),
            "{what} to_degrees {raw} {m:?}"
        );
        assert_eq!(
            radians(m) as i128,
            angle_ref(raw as i64, false, m),
            "{what} to_radians {raw} {m:?}"
        );
    }
    angle_modes_chk(&format!("{what} to_radians {raw}"), raw, |m| {
        radians(m) as i128
    });
    // The clamped degrees agree with the unclamped ones where they fit.
    if degrees(Floor).0.is_some() && degrees(Ceil).0.is_some() {
        angle_modes_chk(&format!("{what} to_degrees {raw}"), raw, |m| {
            degrees(m).1 as i128
        });
    }
}

fn fx_angle_chk<const F: u32>() {
    for raw in angle_args(F as u64 * 2221 + 17) {
        let x = Fx32::<F>::from_raw(raw);
        angle_chk(
            &format!("Fx32<{F}>"),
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

fn dec_angle_chk<const D: u32>() {
    for raw in angle_args(D as u64 * 4447 + 19) {
        let x = Dec32::<D>::from_raw(raw);
        angle_chk(
            &format!("Dec32<{D}>"),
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

/// The degrees and the radians in every format and every mode, against
/// the correctly rounded product; and the six results of one call against
/// each other.
#[test]
fn grid_angle() {
    each!(
        fx_angle_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_angle_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

fn fx_atan_turns_chk<const F: u32>() {
    let den = 1u64 << F;
    let coords = atan_coords(den, F as u64 * 2903 + 23);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Fx32::<F>::from_raw(y)
                    .checked_atan2_turns(Fx32::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_turns(call(m), y, x, den, m) {
                    panic!("Fx32<{F}> atan2_turns({y}, {x}) {m:?}: {e}");
                }
            }
            // The directed modes bracket the others: one step apart, two
            // within the allowance of a value, none or one on the eight
            // directions.
            if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
                let exact = turn_eighths(y as i64, x as i64).is_some();
                assert!(
                    if exact {
                        hi - lo <= 1
                    } else {
                        hi - lo == 1 || hi - lo == 2
                    },
                    "Fx32<{F}> atan2_turns({y}, {x}): floor {lo}, ceil {hi}"
                );
                for m in NEAREST.into_iter().chain([Trunc]) {
                    assert!(call(m).is_some_and(|n| lo <= n && n <= hi), "{y} {x} {m:?}");
                }
            }
        }
        for m in MODES {
            assert_eq!(
                Some(Fx32::<F>::from_raw(y).atan_turns(m)),
                Fx32::<F>::from_raw(y).checked_atan2_turns(Fx32::ONE, m),
                "Fx32<{F}> atan_turns({y}) {m:?}"
            );
        }
    }
}

fn dec_atan_turns_chk<const D: u32>() {
    let den = 10u64.pow(D);
    let coords = atan_coords(den, D as u64 * 4133 + 29);
    for &y in &coords {
        for &x in &coords {
            let call = |m| {
                Dec32::<D>::from_raw(y)
                    .checked_atan2_turns(Dec32::from_raw(x), m)
                    .map(|v| v.raw())
            };
            for m in MODES {
                if let Err(e) = check_atan2_turns(call(m), y, x, den, m) {
                    panic!("Dec32<{D}> atan2_turns({y}, {x}) {m:?}: {e}");
                }
            }
            // The directed modes bracket the others: one step apart, two
            // within the allowance of a value, none or one on the eight
            // directions.
            if let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) {
                let exact = turn_eighths(y as i64, x as i64).is_some();
                assert!(
                    if exact {
                        hi - lo <= 1
                    } else {
                        hi - lo == 1 || hi - lo == 2
                    },
                    "Dec32<{D}> atan2_turns({y}, {x}): floor {lo}, ceil {hi}"
                );
                for m in NEAREST.into_iter().chain([Trunc]) {
                    assert!(call(m).is_some_and(|n| lo <= n && n <= hi), "{y} {x} {m:?}");
                }
            }
        }
        for m in MODES {
            assert_eq!(
                Some(Dec32::<D>::from_raw(y).atan_turns(m)),
                Dec32::<D>::from_raw(y).checked_atan2_turns(Dec32::ONE, m),
                "Dec32<{D}> atan_turns({y}) {m:?}"
            );
        }
    }
}

/// The arctangent in turns in every format and every mode, against its
/// contract; and the six results of one call against each other.
#[test]
fn grid_atan_turns() {
    each!(
        fx_atan_turns_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_atan_turns_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}
