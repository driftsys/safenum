//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the arithmetic, the roots and interpolation of the 32-bit types.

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
use safenum::{Dec32, Fx32, Rounding, div_round};
use shared::*;

/// Reference square root: the floor by bisection, then the mode.
fn sqrt_ref(n: u128, m: Rounding) -> u128 {
    let (mut lo, mut hi) = (0u128, 1u128 << 33);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if mid * mid <= n { lo = mid } else { hi = mid }
    }
    match m {
        Floor | Trunc => lo,
        Ceil => lo + u128::from(lo * lo != n),
        // Above the midpoint when n > (lo + 1/2)^2, multiplied by 4.
        _ => lo + u128::from(4 * n > (2 * lo + 1) * (2 * lo + 1)),
    }
}

fn matches_sqrt_ref(n: u128, m: Rounding, r: u128) -> bool {
    r == sqrt_ref(n, m)
}

fn mul_to_chk<const F: u32, const G: u32, const OUT: u32>() {
    let ps = pairs(F as u64 * 1009 + G as u64 * 37 + OUT as u64);
    for m in MODES {
        for &(a, b) in &ps {
            let got = Fx32::<F>::from_raw(a)
                .saturating_mul_to::<G, OUT>(Fx32::<G>::from_raw(b), m)
                .raw();
            let prod = a as i128 * b as i128;
            let exact = if OUT >= F + G {
                prod * p2(OUT - F - G)
            } else {
                rnd(prod, p2(F + G - OUT), m)
            };
            assert_eq!(
                got,
                sat(exact),
                "mul_to F={F} G={G} OUT={OUT} a={a} b={b} {m:?}"
            );
            assert_eq!(
                Fx32::<F>::from_raw(a)
                    .checked_mul_to::<G, OUT>(Fx32::<G>::from_raw(b), m)
                    .map(|x| x.raw()),
                fits(exact).then_some(exact as i32),
                "checked_mul_to F={F} G={G} OUT={OUT} a={a} b={b} {m:?}"
            );
        }
    }
}

fn div_to_chk<const F: u32, const G: u32, const OUT: u32>() {
    let ps = pairs(F as u64 * 2003 + G as u64 * 41 + OUT as u64);
    for m in MODES {
        for &(a, b) in &ps {
            let got = Fx32::<F>::from_raw(a)
                .checked_div_to::<G, OUT>(Fx32::<G>::from_raw(b), m)
                .map(|x| x.raw());
            let exp = if b == 0 {
                None
            } else {
                // (a 2^-F) / (b 2^-G) 2^OUT, as one rational
                let e = rnd(a as i128 * p2(G + OUT), b as i128 * p2(F), m);
                fits(e).then_some(e as i32)
            };
            assert_eq!(got, exp, "div_to F={F} G={G} OUT={OUT} a={a} b={b} {m:?}");
            let clamped = Fx32::<F>::from_raw(a)
                .saturating_div_to::<G, OUT>(Fx32::<G>::from_raw(b), m)
                .map(|x| x.raw());
            let exp = (b != 0).then(|| sat(rnd(a as i128 * p2(G + OUT), b as i128 * p2(F), m)));
            assert_eq!(
                clamped, exp,
                "saturating_div_to F={F} G={G} OUT={OUT} a={a} b={b} {m:?}"
            );
            if F == G && G == OUT {
                let same = Fx32::<F>::from_raw(a).checked_div(Fx32::<F>::from_raw(b), m);
                assert_eq!(got, same.map(|x| x.raw()));
                let same = Fx32::<F>::from_raw(a).saturating_div(Fx32::<F>::from_raw(b), m);
                assert_eq!(clamped, same.map(|x| x.raw()));
            }
        }
    }
}

fn dec_mul_to_chk<const D: u32, const D2: u32, const OUT: u32>() {
    let ps = pairs(D as u64 * 3001 + D2 as u64 * 43 + OUT as u64);
    for m in MODES {
        for &(a, b) in &ps {
            let got = Dec32::<D>::from_raw(a)
                .checked_mul_to::<D2, OUT>(Dec32::<D2>::from_raw(b), m)
                .map(|x| x.raw());
            let prod = a as i128 * b as i128;
            let exact = if OUT >= D + D2 {
                prod * p10(OUT - D - D2)
            } else {
                rnd(prod, p10(D + D2 - OUT), m)
            };
            assert_eq!(
                got,
                fits(exact).then_some(exact as i32),
                "dec mul_to D={D} D2={D2} OUT={OUT} a={a} b={b} {m:?}"
            );
            if D == D2 && D2 == OUT {
                let (x, y) = (Dec32::<D>::from_raw(a), Dec32::<D>::from_raw(b));
                assert_eq!(got, x.checked_mul(y, m).map(|v| v.raw()));
                let clamped = exact.clamp(i32::MIN as i128, i32::MAX as i128);
                assert_eq!(x.saturating_mul(y, m).raw() as i128, clamped);
            }
        }
    }
}

fn dec_div_to_chk<const D: u32, const D2: u32, const OUT: u32>() {
    let ps = pairs(D as u64 * 4001 + D2 as u64 * 47 + OUT as u64);
    for m in MODES {
        for &(a, b) in &ps {
            let got = Dec32::<D>::from_raw(a)
                .checked_div_to::<D2, OUT>(Dec32::<D2>::from_raw(b), m)
                .map(|x| x.raw());
            let exp = if b == 0 {
                None
            } else {
                // (a 10^-D) / (b 10^-D2) 10^OUT, as one rational
                let e = rnd(a as i128 * p10(D2 + OUT), b as i128 * p10(D), m);
                fits(e).then_some(e as i32)
            };
            assert_eq!(
                got, exp,
                "dec div_to D={D} D2={D2} OUT={OUT} a={a} b={b} {m:?}"
            );
            if D == D2 && D2 == OUT {
                let same = Dec32::<D>::from_raw(a).checked_div(Dec32::<D>::from_raw(b), m);
                assert_eq!(got, same.map(|x| x.raw()));
            }
        }
    }
}

fn fx_ops<const F: u32>() {
    let ps = pairs(F as u64 + 12345);
    type X<const F: u32> = Fx32<F>;
    for &(a, b) in &ps {
        let (xa, xb) = (X::<F>::from_raw(a), X::<F>::from_raw(b));
        let (wa, wb) = (a as i128, b as i128);
        assert_eq!(
            xa.checked_add(xb).map(|x| x.raw()),
            fits(wa + wb).then(|| (wa + wb) as i32)
        );
        assert_eq!(
            xa.checked_sub(xb).map(|x| x.raw()),
            fits(wa - wb).then(|| (wa - wb) as i32)
        );
        assert_eq!(xa.saturating_add(xb).raw(), sat(wa + wb));
        assert_eq!(xa.saturating_sub(xb).raw(), sat(wa - wb));
        // Debug: the type with its fractional bits, around the raw integer.
        assert_eq!(format!("{xa:?}"), format!("Fx32<{F}>(raw {a})"));
        assert_eq!(format!("{xa:#?}"), format!("Fx32<{F}>(\n    raw {a},\n)"));
        assert_eq!(format!("{xa:x?}"), format!("Fx32<{F}>(raw {a:x})"));
        assert_eq!(
            xa.checked_neg().map(|x| x.raw()),
            fits(-wa).then(|| (-wa) as i32)
        );
        assert_eq!(
            xa.checked_abs().map(|x| x.raw()),
            fits(wa.abs()).then(|| wa.abs() as i32)
        );
        assert_eq!(xa.cmp(&xb), a.cmp(&b));
        assert_eq!(xa == xb, a == b);
        assert_eq!(xa.partial_cmp(&xb), a.partial_cmp(&b));
        let w = wa * p2(F);
        assert_eq!(
            X::<F>::checked_from_int(a).map(|x| x.raw()),
            fits(w).then_some(w as i32)
        );
        assert_eq!(
            xa.checked_mul_int(b).map(|x| x.raw()),
            fits(wa * wb).then(|| (wa * wb) as i32)
        );
        for m in MODES {
            let e = rnd(wa * wb, p2(F), m);
            assert_eq!(
                xa.saturating_mul(xb, m).raw(),
                sat(e),
                "smul F={F} {a} {b} {m:?}"
            );
            assert_eq!(
                xa.checked_mul(xb, m).map(|x| x.raw()),
                fits(e).then_some(e as i32),
                "cmul F={F} {a} {b} {m:?}"
            );
            let exp = if b == 0 {
                None
            } else {
                let e = rnd(wa * p2(F), wb, m);
                fits(e).then_some(e as i32)
            };
            assert_eq!(
                xa.checked_div(xb, m).map(|x| x.raw()),
                exp,
                "div F={F} {a} {b} {m:?}"
            );
            let e = rnd(wa, p2(F), m);
            assert!(fits(e));
            assert_eq!(xa.round_to_int(m), e as i32, "rti F={F} {a} {m:?}");
            let exp = if b == 0 {
                None
            } else {
                let e = rnd(wa, wb, m);
                fits(e).then_some(e as i32)
            };
            assert_eq!(
                xa.checked_div_int(b, m).map(|x| x.raw()),
                exp,
                "div_int F={F} {a} {b} {m:?}"
            );
        }
    }
    assert_eq!(X::<F>::ZERO.raw(), 0);
    assert_eq!(X::<F>::ONE.raw() as i128, p2(F));
    assert_eq!(X::<F>::SCALE as i128, p2(F));
    assert_eq!(X::<F>::MIN.raw(), i32::MIN);
    assert_eq!(X::<F>::MAX.raw(), i32::MAX);
    assert_eq!(X::<F>::default().raw(), 0);
}

fn dec_ops<const D: u32>() {
    let ps = pairs(D as u64 + 999);
    type X<const D: u32> = Dec32<D>;
    for &(a, b) in &ps {
        let (xa, xb) = (X::<D>::from_raw(a), X::<D>::from_raw(b));
        let (wa, wb) = (a as i128, b as i128);
        assert_eq!(
            xa.checked_add(xb).map(|x| x.raw()),
            fits(wa + wb).then(|| (wa + wb) as i32)
        );
        assert_eq!(
            xa.checked_sub(xb).map(|x| x.raw()),
            fits(wa - wb).then(|| (wa - wb) as i32)
        );
        assert_eq!(xa.saturating_add(xb).raw(), sat(wa + wb));
        assert_eq!(xa.saturating_sub(xb).raw(), sat(wa - wb));
        assert_eq!(
            xa.checked_neg().map(|x| x.raw()),
            fits(-wa).then(|| (-wa) as i32)
        );
        assert_eq!(
            xa.checked_abs().map(|x| x.raw()),
            fits(wa.abs()).then(|| wa.abs() as i32)
        );
        assert_eq!(xa.cmp(&xb), a.cmp(&b));
        assert_eq!(xa == xb, a == b);
        let w = wa * p10(D);
        assert_eq!(
            X::<D>::checked_from_int(a).map(|x| x.raw()),
            fits(w).then_some(w as i32)
        );
        assert_eq!(
            xa.checked_mul_int(b).map(|x| x.raw()),
            fits(wa * wb).then(|| (wa * wb) as i32)
        );
        let s = format!("{xa}");
        assert_eq!(s, disp(a, D), "display D={D} {a}");
        flags_chk(&xa, &s, a < 0, D, a.unsigned_abs());
        // Debug: the type with its digits, around the same exact text.
        assert_eq!(format!("{xa:?}"), format!("Dec32<{D}>({s})"));
        assert_eq!(format!("{xa:#?}"), format!("Dec32<{D}>(\n    {s},\n)"));
        assert_eq!(X::<D>::parse(&s), Ok(xa), "parse D={D} {a}");
        assert_eq!(s.parse(), Ok(xa));
        // parse back exactly
        let digits: String = s.chars().filter(|c| *c != '.').collect();
        assert_eq!(digits.parse::<i128>().unwrap(), wa);
        if D > 0 {
            assert_eq!(s.split('.').nth(1).unwrap().len() as u32, D);
        }
        for m in MODES {
            let exp = if b == 0 {
                None
            } else {
                let e = rnd(wa, wb, m);
                fits(e).then_some(e as i32)
            };
            let got = xa.checked_div_int(b, m).map(|x| x.raw());
            assert_eq!(got, exp, "div_int D={D} {a} {b} {m:?}");
            if got.is_none() {
                assert!(b == 0 || (a == i32::MIN && b == -1));
            }
            let e = rnd(wa, p10(D), m);
            assert!(fits(e));
            assert_eq!(xa.round_to_int(m), e as i32, "rti D={D} {a} {m:?}");
        }
    }
    assert_eq!(X::<D>::ZERO.raw(), 0);
    assert_eq!(X::<D>::ONE.raw() as i128, p10(D));
    assert_eq!(X::<D>::SCALE as i128, p10(D));
    assert_eq!(X::<D>::MIN.raw(), i32::MIN);
    assert_eq!(X::<D>::MAX.raw(), i32::MAX);
    assert_eq!(X::<D>::default().raw(), 0);
}

#[test]
fn grid_mul_to() {
    cross3!(
        mul_to_chk,
        [0, 1, 15, 16, 29, 30],
        [0, 1, 15, 24, 29, 30],
        [0, 1, 2, 16, 24, 29, 30]
    );
}

#[test]
fn grid_div_to() {
    cross3!(
        div_to_chk,
        [0, 1, 15, 16, 29, 30],
        [0, 1, 15, 24, 29, 30],
        [0, 1, 2, 16, 24, 29, 30]
    );
}

#[test]
fn grid_dec_mul_to() {
    cross3!(
        dec_mul_to_chk,
        [0, 1, 2, 4, 8, 9],
        [0, 1, 3, 5, 9],
        [0, 1, 2, 3, 6, 9]
    );
}

#[test]
fn grid_dec_div_to() {
    cross3!(
        dec_div_to_chk,
        [0, 1, 2, 4, 8, 9],
        [0, 1, 3, 5, 9],
        [0, 1, 2, 3, 6, 9]
    );
}

/// Square root over the grid: `None` exactly for negatives, the definition
/// otherwise, the root of a square exact in every mode, and order kept.
fn fx_sqrt_chk<const F: u32>() {
    let mut g = grid();
    g.sort_unstable();
    for m in MODES {
        let mut prev = 0;
        for &a in &g {
            let got = Fx32::<F>::from_raw(a).checked_sqrt(m);
            if a < 0 {
                assert_eq!(got, None, "F={F} a={a} {m:?}");
                continue;
            }
            let r = got.expect("non-negative").raw();
            assert!(
                r >= 0 && matches_sqrt_ref((a as u128) << F, m, r as u128),
                "F={F} a={a} {m:?} -> {r}"
            );
            assert!(r >= prev, "F={F} a={a} {m:?}: not monotonic");
            prev = r;
        }
    }
    // A representable root comes back exactly, in every mode.
    // Roots k * 2^ceil(F/2) have a representable square.
    for r in [0i64, 1, 2, 3, 5, 255, 4096, 32_767, 46_340].map(|k| k << F.div_ceil(2)) {
        let sq = (r * r) >> F;
        if (sq << F) == r * r && sq <= i32::MAX as i64 {
            for m in MODES {
                assert_eq!(
                    Fx32::<F>::from_raw(sq as i32)
                        .checked_sqrt(m)
                        .map(|x| x.raw() as i64),
                    Some(r),
                    "F={F} r={r} {m:?}"
                );
            }
        }
    }
}

fn dec_sqrt_chk<const D: u32>() {
    let mut g = grid();
    g.sort_unstable();
    for m in MODES {
        let mut prev = 0;
        for &a in &g {
            let got = Dec32::<D>::from_raw(a).checked_sqrt(m);
            if a < 0 {
                assert_eq!(got, None, "D={D} a={a} {m:?}");
                continue;
            }
            let r = got.expect("non-negative").raw();
            assert!(
                r >= 0 && matches_sqrt_ref(a as u128 * p10(D) as u128, m, r as u128),
                "D={D} a={a} {m:?} -> {r}"
            );
            assert!(r >= prev, "D={D} a={a} {m:?}: not monotonic");
            prev = r;
        }
    }
    for r in [0i128, 1, 2, 3, 5, 14, 255, 4096, 46_340].map(|k| k * p10(D.div_ceil(2))) {
        if (r * r) % p10(D) == 0 && r * r / p10(D) <= i32::MAX as i128 {
            for m in MODES {
                assert_eq!(
                    Dec32::<D>::from_raw((r * r / p10(D)) as i32)
                        .checked_sqrt(m)
                        .map(|x| x.raw() as i128),
                    Some(r),
                    "D={D} r={r} {m:?}"
                );
            }
        }
    }
}

/// Interpolation with a weight in `Fx32<T>`: every end pair of the small
/// grid, weights at 0, 1, the middle and around them; the result against the
/// reference, between the ends, and monotonic in the weight.
fn fx_lerp_chk<const F: u32, const T: u32>() {
    let one = 1i64 << T;
    let mut ts: Vec<i64> = vec![
        0,
        1,
        2,
        one / 3,
        one / 2 - 1,
        one / 2,
        one / 2 + 1,
        one - 2,
        one - 1,
        one,
    ];
    ts.retain(|t| (0..=one).contains(t));
    ts.sort_unstable();
    ts.dedup();
    let g = small_grid();
    for &a in &g {
        for &b in &g {
            for m in MODES {
                let mut prev: Option<i32> = None;
                for &t in &ts {
                    let got = Fx32::<F>::from_raw(a)
                        .checked_lerp(Fx32::from_raw(b), Fx32::<T>::from_raw(t as i32), m)
                        .expect("weight in range")
                        .raw();
                    let want = rnd(
                        a as i128 * one as i128 + (b as i128 - a as i128) * t as i128,
                        one as i128,
                        m,
                    );
                    assert_eq!(got as i128, want, "F={F} T={T} {a}->{b} t={t} {m:?}");
                    assert!(a.min(b) <= got && got <= a.max(b));
                    if let Some(p) = prev {
                        assert!(if a <= b { p <= got } else { p >= got }, "not monotonic");
                    }
                    prev = Some(got);
                }
                assert_eq!(prev, Some(b), "t = 1 gives the far end");
            }
        }
    }
    for m in MODES {
        let (a, b) = (Fx32::<F>::from_raw(1), Fx32::<F>::from_raw(2));
        assert_eq!(a.checked_lerp(b, Fx32::<T>::from_raw(-1), m), None);
        assert_eq!(
            a.checked_lerp(b, Fx32::<T>::from_raw(one as i32 + 1), m),
            None
        );
        assert_eq!(a.checked_lerp(b, Fx32::<T>::from_raw(i32::MAX), m), None);
        assert_eq!(a.checked_lerp(b, Fx32::<T>::from_raw(i32::MIN), m), None);
    }
}

fn dec_lerp_chk<const D: u32, const T: u32>() {
    let one = p10(T) as i64;
    let mut ts: Vec<i64> = vec![
        0,
        1,
        2,
        one / 3,
        one / 2 - 1,
        one / 2,
        one / 2 + 1,
        one - 2,
        one - 1,
        one,
    ];
    ts.retain(|t| (0..=one).contains(t));
    ts.sort_unstable();
    ts.dedup();
    let g = small_grid();
    for &a in &g {
        for &b in &g {
            for m in MODES {
                let mut prev: Option<i32> = None;
                for &t in &ts {
                    let got = Dec32::<D>::from_raw(a)
                        .checked_lerp(Dec32::from_raw(b), Dec32::<T>::from_raw(t as i32), m)
                        .expect("weight in range")
                        .raw();
                    let want = rnd(
                        a as i128 * one as i128 + (b as i128 - a as i128) * t as i128,
                        one as i128,
                        m,
                    );
                    assert_eq!(got as i128, want, "D={D} T={T} {a}->{b} t={t} {m:?}");
                    assert!(a.min(b) <= got && got <= a.max(b));
                    if let Some(p) = prev {
                        assert!(if a <= b { p <= got } else { p >= got }, "not monotonic");
                    }
                    prev = Some(got);
                }
                assert_eq!(prev, Some(b), "t = 1 gives the far end");
            }
        }
    }
    for m in MODES {
        let (a, b) = (Dec32::<D>::from_raw(1), Dec32::<D>::from_raw(2));
        assert_eq!(a.checked_lerp(b, Dec32::<T>::from_raw(-1), m), None);
        assert_eq!(
            a.checked_lerp(b, Dec32::<T>::from_raw(one as i32 + 1), m),
            None
        );
        assert_eq!(a.checked_lerp(b, Dec32::<T>::from_raw(i32::MAX), m), None);
        assert_eq!(a.checked_lerp(b, Dec32::<T>::from_raw(i32::MIN), m), None);
    }
}

#[test]
fn grid_lerp() {
    cross2!(
        fx_lerp_chk,
        [0, 1, 16, 24, 30],
        [0, 1, 2, 7, 8, 15, 16, 24, 29, 30]
    );
    cross2!(dec_lerp_chk, [0, 2, 9], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn grid_interp() {
    interp_chk::<0, 0, 0, 0>(1);
    interp_chk::<16, 24, 2, 4>(0x9E37_79B9);
    interp_chk::<30, 0, 9, 0>(0xDEAD_BEEF_0001);
    interp_chk::<8, 30, 1, 9>(77_777);
}

/// Reciprocal over the grid: `None` for zero and out of range, the rounded
/// quotient otherwise; and never increasing on each side of zero.
fn fx_recip_chk<const F: u32>() {
    let mut g = grid();
    g.sort_unstable();
    g.dedup();
    for m in MODES {
        // The previous result on the same side of zero.
        let mut prev: Option<i128> = None;
        for &a in &g {
            let got = Fx32::<F>::from_raw(a)
                .checked_recip(m)
                .map(|x| x.raw() as i128);
            if a == 0 {
                assert_eq!(got, None);
                prev = None;
                continue;
            }
            let exact = rnd(p2(F) * p2(F), a as i128, m);
            assert_eq!(got, fits(exact).then_some(exact), "F={F} a={a} {m:?}");
            // Never increasing as the input grows, on each side of zero.
            if let (Some(p), Some(r)) = (prev, got) {
                assert!(r <= p, "F={F} a={a} {m:?}: increasing");
            }
            if got.is_some() {
                prev = got;
            }
        }
    }
}

fn dec_recip_chk<const D: u32>() {
    let mut g = grid();
    // The first raw values whose reciprocal fits, and the last that do not,
    // on both sides: around 10^(2D) / 2^31.
    let edge = (p10(D) * p10(D) / (1i128 << 31)) as i32;
    for k in -2..=2 {
        g.push(edge.saturating_add(k));
        g.push((-edge).saturating_add(k));
    }
    g.sort_unstable();
    g.dedup();
    for m in MODES {
        // The previous result on the same side of zero.
        let mut prev: Option<i128> = None;
        for &a in &g {
            let got = Dec32::<D>::from_raw(a)
                .checked_recip(m)
                .map(|x| x.raw() as i128);
            if a == 0 {
                assert_eq!(got, None);
                prev = None;
                continue;
            }
            let exact = rnd(p10(D) * p10(D), a as i128, m);
            assert_eq!(got, fits(exact).then_some(exact), "D={D} a={a} {m:?}");
            // Never increasing as the input grows, on each side of zero.
            if let (Some(p), Some(r)) = (prev, got) {
                assert!(r <= p, "D={D} a={a} {m:?}: increasing");
            }
            if got.is_some() {
                prev = got;
            }
        }
    }
}

/// Hypotenuse on every pair of the small grid and on random pairs: the
/// bisection reference, symmetry, and independence from the format.
fn hypot_chk<const F: u32, const D: u32>() {
    let g = small_grid();
    let mut ps: Vec<(i32, i32)> = pairs(F as u64 * 131 + D as u64 + 5);
    for &a in &g {
        for &b in &g {
            ps.push((a, b));
        }
    }
    for &(a, b) in &ps {
        let n = (a as i128 * a as i128 + b as i128 * b as i128) as u128;
        for m in MODES {
            let want = sqrt_ref(n, m);
            let want = (want <= i32::MAX as u128).then_some(want as i32);
            let got = Fx32::<F>::from_raw(a)
                .checked_hypot(Fx32::from_raw(b), m)
                .map(|x| x.raw());
            assert_eq!(got, want, "F={F} {a} {b} {m:?}");
            assert_eq!(
                Fx32::<F>::from_raw(b)
                    .checked_hypot(Fx32::from_raw(a), m)
                    .map(|x| x.raw()),
                want
            );
            assert_eq!(
                Dec32::<D>::from_raw(a)
                    .checked_hypot(Dec32::from_raw(b), m)
                    .map(|x| x.raw()),
                want
            );
            if let Some(r) = got {
                // Not below the longer leg.
                assert!(r as i64 >= (a as i64).abs().max((b as i64).abs()));
            }
        }
    }
}

#[test]
fn grid_recip() {
    each!(
        fx_recip_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_recip_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn grid_hypot() {
    hypot_chk::<0, 0>();
    hypot_chk::<16, 2>();
    hypot_chk::<30, 9>();
}

#[test]
fn grid_sqrt() {
    each!(
        fx_sqrt_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(dec_sqrt_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn grid_fx_ops() {
    each!(
        fx_ops,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}

#[test]
fn grid_dec_ops() {
    each!(dec_ops, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn grid_div_round() {
    let mut ex: Vec<i64> = vec![0];
    for k in 0..64 {
        let p = 1i128 << k;
        for s in [-1i128, 1] {
            for o in [-2i128, -1, 0, 1, 2] {
                for mlt in [1i128, 3] {
                    let v = s * p * mlt / if mlt == 3 { 2 } else { 1 } + o;
                    if v >= i64::MIN as i128 && v <= i64::MAX as i128 {
                        ex.push(v as i64);
                    }
                }
            }
        }
    }
    ex.push(i64::MIN);
    ex.push(i64::MAX);
    ex.sort();
    ex.dedup();
    let chk = |n: i64, d: i64| {
        for m in MODES {
            let got = div_round(n, d, m);
            let none = d == 0 || (n == i64::MIN && d == -1);
            if none {
                assert_eq!(got, None, "{n}/{d}");
            } else {
                let e = rnd(n as i128, d as i128, m);
                assert!(e >= i64::MIN as i128 && e <= i64::MAX as i128);
                assert_eq!(got, Some(e as i64), "{n}/{d} {m:?}");
            }
        }
    };
    for &n in &ex {
        for &d in &ex {
            chk(n, d);
        }
    }
    let mut r = Rng(0xdead_beef_1234_5677);
    for _ in 0..(N1 * 20) {
        let (n, d) = (r.i64(), r.i64());
        chk(n, d);
        // tie constructions
        let d2 = (d / 2).wrapping_mul(2);
        if d2 != 0 {
            let q = r.i64() >> 40;
            if let Some(n2) = q.checked_mul(d2).and_then(|x| x.checked_add(d2 / 2)) {
                chk(n2, d2);
            }
        }
    }
}
