//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! `oracle.rs` samples a few parameter pairs deeply; this file covers every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.

#[path = "common/big.rs"]
mod big;
#[path = "common/faithful.rs"]
mod faithful;
#[cfg(feature = "float")]
#[path = "common/float.rs"]
mod float;
#[path = "common/wide.rs"]
mod wide;

use Rounding::*;
use big::{Base, Big, exp_ref, log_ref};
use faithful::{
    check_atan2, check_atan2_wide, check_exp_wide, check_faithful, check_faithful_signed,
    check_faithful_wide, check_trig, check_trig_wide, exp_ref_wide, exp_window, exp_window_wide,
    log_eta, log_eta_wide, pow_spec, pow_spec_wide, powi_spec, powi_spec_wide,
};
use safenum::{
    Dec32, Dec64, Fx32, Fx64, FxDisplay, Integrator, Integrator64, Linear, Linear64, LowPass,
    LowPass64, MovingAverage, MovingAverage64, Rounding, Signal, SignalDef64, div_round,
};
use wide::{FAR, U256, round_256, sqrt_ref_256};
const MODES: [Rounding; 6] = [
    Floor,
    Ceil,
    Trunc,
    NearestTiesAway,
    NearestTiesEven,
    NearestTiesUp,
];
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
const NEAREST: [Rounding; 3] = [NearestTiesAway, NearestTiesEven, NearestTiesUp];

fn rnd(n: i128, d: i128, m: Rounding) -> i128 {
    assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    let f = n.div_euclid(d);
    let r = n.rem_euclid(d);
    if r == 0 {
        return f;
    }
    match m {
        Floor => f,
        Ceil => f + 1,
        Trunc => {
            if n < 0 {
                f + 1
            } else {
                f
            }
        }
        _ => {
            if 2 * r < d {
                f
            } else if 2 * r > d {
                f + 1
            } else if m == NearestTiesAway {
                if n >= 0 { f + 1 } else { f }
            } else if m == NearestTiesUp {
                f + 1
            } else if f % 2 == 0 {
                f
            } else {
                f + 1
            }
        }
    }
}
fn sat(x: i128) -> i32 {
    x.clamp(i32::MIN as i128, i32::MAX as i128) as i32
}
fn fits(x: i128) -> bool {
    x >= i32::MIN as i128 && x <= i32::MAX as i128
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn i32(&mut self) -> i32 {
        let x = self.next();
        let v = (x >> 32) as i32;
        match x & 7 {
            0 => v >> 16,
            1 => v >> 24,
            2 => v >> 8,
            3 => (v >> 20).wrapping_add(i32::MAX),
            4 => (v >> 20).wrapping_add(i32::MIN),
            _ => v,
        }
    }
    fn i64(&mut self) -> i64 {
        let x = self.next();
        let v = self.next() as i64;
        match x & 7 {
            0 => v >> 32,
            1 => v >> 48,
            2 => v >> 16,
            3 => (v >> 50).wrapping_add(i64::MAX),
            4 => (v >> 50).wrapping_add(i64::MIN),
            _ => v,
        }
    }
}

fn grid() -> Vec<i32> {
    let mut v: Vec<i64> = vec![0, i32::MIN as i64, i32::MAX as i64];
    for k in 0..32 {
        let p = 1i64 << k;
        for s in [-1, 1] {
            for o in [-2, -1, 0, 1, 2] {
                v.push(s * p + o);
                v.push(s * 3 * (p / 2) + o);
            }
        }
    }
    let mut p = 1i64;
    for _ in 0..10 {
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                for mlt in [1, 2, 5, 15, 25] {
                    v.push((s * p * mlt) + o);
                    v.push(s * p * mlt / 2 + o);
                }
            }
        }
        p *= 10;
    }
    let mut out: Vec<i32> = v
        .into_iter()
        .filter(|x| fits(*x as i128))
        .map(|x| x as i32)
        .collect();
    out.sort();
    out.dedup();
    out
}
fn small_grid() -> Vec<i32> {
    let mut v: Vec<i64> = vec![
        0,
        1,
        -1,
        2,
        -2,
        3,
        -3,
        5,
        -5,
        7,
        -7,
        i32::MIN as i64,
        i32::MAX as i64,
        i32::MIN as i64 + 1,
        i32::MAX as i64 - 1,
    ];
    for k in [1, 7, 8, 14, 15, 16, 23, 24, 29, 30, 31] {
        let p = 1i64 << k;
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                v.push(s * p + o);
                v.push(s * 3 * (p / 2) + o)
            }
        }
    }
    for p in [10i64, 100, 1000, 100000, 1_000_000_000] {
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                v.push(s * p + o);
                v.push(s * p / 2 + o);
            }
        }
    }
    let mut out: Vec<i32> = v
        .into_iter()
        .filter(|x| fits(*x as i128))
        .map(|x| x as i32)
        .collect();
    out.sort();
    out.dedup();
    out
}
const N1: usize = if cfg!(debug_assertions) {
    20_000
} else {
    2_000_000
};
const N2: usize = if cfg!(debug_assertions) {
    3_000
} else {
    300_000
};
fn singles(seed: u64) -> Vec<i32> {
    let mut g = grid();
    let mut r = Rng(seed | 1);
    for _ in 0..N1 {
        g.push(r.i32());
    }
    g
}
fn pairs(seed: u64) -> Vec<(i32, i32)> {
    let g = small_grid();
    let mut v = Vec::new();
    for &a in &g {
        for &b in &g {
            v.push((a, b));
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..N2 {
        v.push((r.i32(), r.i32()));
    }
    v
}

macro_rules! cross2 {
    ($f:ident, [$($a:literal),*], $bs:tt) => { $( cross2!(@in $f, $a, $bs); )* };
    (@in $f:ident, $a:literal, [$($b:literal),*]) => { $( $f::<$a, $b>(); )* };
}
macro_rules! cross3 {
    ($f:ident, [$($a:literal),*], $bs:tt, $cs:tt) => { $( cross3!(@b $f, $a, $bs, $cs); )* };
    (@b $f:ident, $a:literal, [$($b:literal),*], $cs:tt) => { $( cross3!(@c $f, $a, $b, $cs); )* };
    (@c $f:ident, $a:literal, $b:literal, [$($c:literal),*]) => { $( $f::<$a, $b, $c>(); )* };
}
macro_rules! each { ($f:ident, [$($a:literal),*]) => { $( $f::<$a>(); )* }; }

fn p10(d: u32) -> i128 {
    10i128.pow(d)
}
fn p2(f: u32) -> i128 {
    1i128 << f
}

fn to_fx_chk<const D: u32, const F: u32>() {
    let s = singles(D as u64 * 31 + F as u64 + 7);
    for m in MODES {
        for &r in &s {
            let got = Dec32::<D>::from_raw(r).saturating_to_fx::<F>(m).raw();
            let exact = rnd(r as i128 * p2(F), p10(D), m);
            assert_eq!(got, sat(exact), "to_fx D={D} F={F} raw={r} {m:?}");
            assert_eq!(
                Dec32::<D>::from_raw(r)
                    .checked_to_fx::<F>(m)
                    .map(|x| x.raw()),
                fits(exact).then_some(exact as i32),
                "checked_to_fx D={D} F={F} raw={r} {m:?}"
            );
            if !fits(exact) {
                assert_eq!(got, if r < 0 { i32::MIN } else { i32::MAX });
            } else {
                // error bound in units of 2^-F * 10^-D
                let err = (got as i128 * p10(D) - r as i128 * p2(F)).abs();
                match m {
                    Floor | Ceil | Trunc => assert!(err < p10(D)),
                    _ => assert!(2 * err <= p10(D)),
                }
            }
            // monotonic against neighbour
            if r < i32::MAX {
                assert!(
                    got <= Dec32::<D>::from_raw(r + 1).saturating_to_fx::<F>(m).raw(),
                    "mono D={D} F={F} {r} {m:?}"
                );
            }
        }
        let g = grid();
        let mut prev = i32::MIN;
        for &r in &g {
            let x = Dec32::<D>::from_raw(r).saturating_to_fx::<F>(m).raw();
            assert!(x >= prev);
            prev = x;
        }
    }
}
fn to_dec_chk<const F: u32, const D: u32>() {
    let s = singles(D as u64 * 131 + F as u64 + 9);
    for m in MODES {
        for &r in &s {
            let got = Fx32::<F>::from_raw(r).saturating_to_dec::<D>(m).raw();
            let exact = rnd(r as i128 * p10(D), p2(F), m);
            assert_eq!(got, sat(exact), "to_dec F={F} D={D} raw={r} {m:?}");
            assert_eq!(
                Fx32::<F>::from_raw(r)
                    .checked_to_dec::<D>(m)
                    .map(|x| x.raw()),
                fits(exact).then_some(exact as i32),
                "checked_to_dec F={F} D={D} raw={r} {m:?}"
            );
            if !fits(exact) {
                assert_eq!(got, if r < 0 { i32::MIN } else { i32::MAX });
                assert!(p10(D) > p2(F));
            } else {
                let err = (got as i128 * p2(F) - r as i128 * p10(D)).abs();
                match m {
                    Floor | Ceil | Trunc => assert!(err < p2(F)),
                    _ => assert!(2 * err <= p2(F)),
                }
            }
        }
    }
}
fn to_dec_mono_chk<const F: u32, const D: u32>() {
    let g = grid();
    for m in MODES {
        let mut prev = i32::MIN;
        for &r in &g {
            let x = Fx32::<F>::from_raw(r).saturating_to_dec::<D>(m).raw();
            assert!(x >= prev, "to_dec mono F={F} D={D} raw={r} {m:?}");
            prev = x;
            if r < i32::MAX {
                assert!(x <= Fx32::<F>::from_raw(r + 1).saturating_to_dec::<D>(m).raw());
            }
        }
    }
}
fn dec_rescale_chk<const D: u32, const D2: u32>() {
    let s = singles(D as u64 * 17 + D2 as u64);
    for m in MODES {
        for &r in &s {
            let got = Dec32::<D>::from_raw(r)
                .checked_rescale::<D2>(m)
                .map(|x| x.raw());
            let exp = if D2 >= D {
                let w = r as i128 * p10(D2 - D);
                if fits(w) { Some(w as i32) } else { None }
            } else {
                let w = rnd(r as i128, p10(D - D2), m);
                assert!(fits(w));
                Some(w as i32)
            };
            assert_eq!(got, exp, "dec rescale {D}->{D2} raw={r} {m:?}");
        }
    }
}
fn fx_rescale_chk<const F: u32, const F2: u32>() {
    let s = singles(F as u64 * 19 + F2 as u64);
    for m in MODES {
        for &r in &s {
            let got = Fx32::<F>::from_raw(r)
                .checked_rescale::<F2>(m)
                .map(|x| x.raw());
            let w = if F2 >= F {
                r as i128 * p2(F2 - F)
            } else {
                rnd(r as i128, p2(F - F2), m)
            };
            let exp = if fits(w) { Some(w as i32) } else { None };
            assert_eq!(got, exp, "fx rescale {F}->{F2} raw={r} {m:?}");
        }
    }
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
/// The round-trip theorem: decimal -> binary -> decimal is the identity
/// when the way back rounds to nearest and the binary step is fine enough.
fn roundtrip_chk<const D: u32, const F: u32>() {
    let s = singles(D as u64 * 57 + F as u64 + 3);
    // Forward nearest needs 10^D < 2^F; forward directed needs twice that.
    // D = 0 is exact in both directions whatever F is.
    let fine = D == 0 || p10(D) < p2(F);
    let finer = D == 0 || 2 * p10(D) <= p2(F);
    for fwd in MODES {
        let holds = if NEAREST.contains(&fwd) { fine } else { finer };
        if !holds {
            continue;
        }
        for back in NEAREST {
            for &r in &s {
                let x = Dec32::<D>::from_raw(r);
                // Outside the binary range there is nothing to come back from.
                if let Some(y) = x.checked_to_fx::<F>(fwd) {
                    assert_eq!(
                        y.checked_to_dec::<D>(back),
                        Some(x),
                        "roundtrip D={D} F={F} raw={r} {fwd:?} {back:?}"
                    );
                }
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
fn disp(r: i32, d: u32) -> String {
    let w = r as i128;
    let mag = w.abs();
    let sign = if w < 0 { "-" } else { "" };
    let int = mag / p10(d);
    let frac = mag % p10(d);
    if d == 0 {
        format!("{sign}{int}")
    } else {
        let mut fs = frac.to_string();
        while (fs.len() as u32) < d {
            fs.insert(0, '0');
        }
        format!("{sign}{int}.{fs}")
    }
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
fn grid_to_fx() {
    cross2!(
        to_fx_chk,
        [0, 1, 2, 3, 5, 8, 9],
        [0, 1, 2, 8, 15, 16, 24, 29, 30]
    );
}
#[test]
fn grid_to_dec_monotonic() {
    cross2!(
        to_dec_mono_chk,
        [0, 1, 2, 8, 15, 16, 24, 29, 30],
        [0, 1, 2, 3, 5, 8, 9]
    );
}
#[test]
fn grid_to_dec() {
    cross2!(
        to_dec_chk,
        [0, 1, 2, 8, 15, 16, 24, 29, 30],
        [0, 1, 2, 3, 5, 8, 9]
    );
}
#[test]
fn grid_dec_rescale() {
    cross2!(
        dec_rescale_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
    );
}
#[test]
fn grid_fx_rescale() {
    cross2!(
        fx_rescale_chk,
        [0, 1, 2, 8, 15, 16, 24, 29, 30],
        [0, 1, 2, 8, 15, 16, 24, 29, 30]
    );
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
/// The linear coding of a signal in every decimal format: decoding is the
/// exact `raw * factor + offset`, encoding the rounded quotient, and
/// encoding a decoded value gives the raw integer back.
fn signal_chk<const D: u32>() {
    let ps = pairs(D as u64 * 5003 + 13);
    let factors = [1, -1, 2, -3, 5, 75, -100, 1000, 65_536, i32::MAX, i32::MIN];
    for (k, &(a, b)) in ps.iter().enumerate() {
        let f = factors[k % factors.len()];
        let coding = Linear::<D>::new(Dec32::from_raw(f), Dec32::from_raw(b)).expect("non-zero");
        // Raw integers of 32 bits, and some far beyond.
        for raw in [
            a as i64,
            a as i64 - b as i64,
            (a as i64) << 20,
            a as i64 / 1000,
        ] {
            let exact = raw as i128 * f as i128 + b as i128;
            let got = coding.checked_decode(raw);
            assert_eq!(
                got.map(|v| v.raw()),
                fits(exact).then_some(exact as i32),
                "decode D={D} f={f} o={b} raw={raw}"
            );
            if let Some(v) = got {
                for m in MODES {
                    assert_eq!(coding.encode(v, m), raw, "round trip D={D} f={f} o={b}");
                }
            }
        }
        for m in MODES {
            let want = rnd(a as i128 - b as i128, f as i128, m);
            assert_eq!(
                coding.encode(Dec32::from_raw(a), m) as i128,
                want,
                "encode D={D} f={f} o={b} v={a} {m:?}"
            );
        }
        // The text of a signal: that of its value, in a field or not, or
        // the word of its state, to the right like a number.
        let v = Dec32::<D>::from_raw(a);
        let w = k % 20;
        assert_eq!(Signal::Valid(v).to_string(), v.to_string());
        assert_eq!(format!("{:w$}", Signal::Valid(v)), format!("{v:w$}"));
        for (state, word) in [
            (Signal::<Dec32<D>>::NotAvailable, "not available"),
            (Signal::Error, "error"),
            (Signal::OutOfRange, "out of range"),
        ] {
            assert_eq!(state.to_string(), word, "D={D}");
            assert_eq!(format!("{state:w$}"), format!("{word:>w$}"), "D={D} w={w}");
            assert_eq!(format!("{state:^w$}"), format!("{word:^w$}"), "D={D} w={w}");
        }
    }
}
/// The flags of a formatter on a decimal text whose plain form is `plain`.
/// Second reference: the plain text placed in the field as the standard
/// library places a string, with the sign, the zeros and the digits a
/// precision adds counted here. The width and the precision come from
/// `seed`.
fn flags_chk<T: std::fmt::Display>(x: &T, plain: &str, negative: bool, digits: u32, seed: u32) {
    let (w, p) = ((seed % 29) as usize, (seed % 13) as usize);
    let at = format!("{plain:?} w={w} p={p}");
    assert_eq!(format!("{x:w$}"), format!("{plain:>w$}"), "{at}");
    assert_eq!(format!("{x:>w$}"), format!("{plain:>w$}"), "{at}");
    assert_eq!(format!("{x:<w$}"), format!("{plain:<w$}"), "{at}");
    assert_eq!(format!("{x:^w$}"), format!("{plain:^w$}"), "{at}");
    assert_eq!(format!("{x:#^w$}"), format!("{plain:#^w$}"), "{at}");
    // The plus sign, for a value that is not negative.
    let signed = if negative {
        plain.to_string()
    } else {
        format!("+{plain}")
    };
    assert_eq!(format!("{x:+}"), signed, "{at}");
    assert_eq!(format!("{x:<+w$}"), format!("{signed:<w$}"), "{at}");
    // Zeros between the sign and the digits, whatever the alignment.
    let (sign, body) = signed.split_at(1);
    let zeros = "0".repeat(w.saturating_sub(signed.len()));
    assert_eq!(format!("{x:+0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    let (sign, body) = plain.split_at(usize::from(negative));
    let zeros = "0".repeat(w.saturating_sub(plain.len()));
    assert_eq!(format!("{x:0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    assert_eq!(format!("{x:*<0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    // A precision adds zeros beyond the digits and removes nothing.
    let d = digits as usize;
    let longer = if p > d {
        let point = if d == 0 { "." } else { "" };
        format!("{plain}{point}{}", "0".repeat(p - d))
    } else {
        plain.to_string()
    };
    assert_eq!(format!("{x:.p$}"), longer, "{at}");
    assert_eq!(format!("{x:>w$.p$}"), format!("{longer:>w$}"), "{at}");
}

/// The exact decimal text of `raw * 2^-f`: a binary fraction of `f` bits
/// has `f` decimal digits, found one at a time. Written here a second
/// time, apart from the oracle's.
fn binary_text(raw: i128, f: u32) -> String {
    let (mag, mut text) = (raw.unsigned_abs(), String::new());
    if raw < 0 {
        text.push('-');
    }
    text.push_str(&(mag >> f).to_string());
    let mut rem = mag & ((1u128 << f) - 1);
    for i in 0..f {
        if i == 0 {
            text.push('.');
        }
        rem *= 10;
        text.push_str(&(rem >> f).to_string());
        rem &= (1u128 << f) - 1;
    }
    text
}

/// Decimal text into `Fx32<F>`: the exact text of a value is read back in
/// every mode; the text of a decimal with `D` digits gives the rounded
/// quotient of the definition; a tie written out exactly goes where the
/// mode sends a half.
fn fx_parse_chk<const F: u32>() {
    let s = singles(F as u64 * 131 + 7);
    for (k, &r) in s.iter().enumerate() {
        let x = Fx32::<F>::from_raw(r);
        let exact = binary_text(r as i128, F);
        let tie = binary_text(2 * r as i128 + 1, F + 1);
        // A decimal with D digits, as Dec32 writes it.
        let d = (k % 10) as u32;
        let text = disp(r, d);
        for m in MODES {
            assert_eq!(Fx32::<F>::parse(&exact, m), Ok(x), "F={F} {exact} {m:?}");
            let want = rnd(2 * r as i128 + 1, 2, m);
            assert_eq!(
                Fx32::<F>::parse(&tie, m).ok().map(|v| v.raw() as i128),
                fits(want).then_some(want),
                "F={F} tie {tie} {m:?}"
            );
            let want = rnd(r as i128 * p2(F), p10(d), m);
            assert_eq!(
                Fx32::<F>::parse(&text, m).ok().map(|v| v.raw() as i128),
                fits(want).then_some(want),
                "F={F} D={d} {text} {m:?}"
            );
        }
    }
}
#[test]
fn grid_fx_parse() {
    each!(
        fx_parse_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}

/// The same for `Fx64<F>`, with the decimal written by `Dec64`.
fn fx64_parse_chk<const F: u32>() {
    let g = grid64(0x64A0 + F as u64);
    for (k, &r) in g.iter().enumerate() {
        let x = Fx64::<F>::from_raw(r);
        let exact = binary_text(r as i128, F);
        let tie = binary_text(2 * r as i128 + 1, F + 1);
        let d = (k % 19) as u32;
        let text = Dec64::<18>::from_raw(r).to_string();
        // Keep D digits of the 18: the same digits read as a shorter decimal.
        let text = &text[..text.len() - (18 - d as usize) - usize::from(d == 0)];
        let digits: String = text.chars().filter(|c| *c != '.').collect();
        let num: i128 = digits.parse().expect("an integer");
        for m in MODES {
            assert_eq!(Fx64::<F>::parse(&exact, m), Ok(x), "F={F} {exact} {m:?}");
            let want = rnd(2 * r as i128 + 1, 2, m);
            assert_eq!(
                Fx64::<F>::parse(&tie, m).ok().map(|v| v.raw() as i128),
                fits64(want).then_some(want),
                "F={F} tie {tie} {m:?}"
            );
            // |num| < 10^(1 + d) here and F <= 62: the product fits i128.
            let want = rnd(num << F, p10(d), m);
            let negative_zero = num == 0 && text.starts_with('-');
            if !negative_zero {
                assert_eq!(
                    Fx64::<F>::parse(text, m).ok().map(|v| v.raw() as i128),
                    fits64(want).then_some(want),
                    "F={F} D={d} {text} {m:?}"
                );
            }
        }
    }
}
#[test]
fn grid_fx64_parse() {
    each!(
        fx64_parse_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

#[test]
fn grid_signal() {
    each!(signal_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// The decimal text of a binary value: the exact value rounded once to
/// DIGITS digits, written as an integer with a point DIGITS from the end.
fn fx_display_chk<const DIGITS: u32, const F: u32>() {
    let s = singles(DIGITS as u64 * 71 + F as u64 + 11);
    for m in MODES {
        for (i, &r) in s.iter().enumerate() {
            let shown = Fx32::<F>::from_raw(r).display::<DIGITS>(m);
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            assert_eq!(
                shown.scaled() as i128,
                exact,
                "F={F} DIGITS={DIGITS} {r} {m:?}"
            );
            let mag = exact.abs();
            let sign = if exact < 0 { "-" } else { "" };
            let want = if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                let frac = format!("{:09}", mag % p10(DIGITS));
                let frac = &frac[9 - DIGITS as usize..];
                format!("{sign}{}.{frac}", mag / p10(DIGITS))
            };
            assert_eq!(format!("{shown}"), want, "F={F} DIGITS={DIGITS} {r} {m:?}");
            // The flags do not depend on how the value was rounded, and one
            // value in eight keeps this test within the time of the emulated
            // targets.
            if m == NearestTiesEven && i % 8 == 0 {
                flags_chk(&shown, &want, exact < 0, DIGITS, r.unsigned_abs());
            }
            assert_eq!(format!("{shown:?}"), format!("FxDisplay<{DIGITS}>({want})"));
            if DIGITS >= F {
                // Exact: the text holds the value itself.
                assert_eq!(exact * p2(F), r as i128 * p10(DIGITS));
            }
        }
    }
}
#[test]
fn grid_fx_display() {
    cross2!(
        fx_display_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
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
#[test]
fn grid_roundtrip_all_formats() {
    cross2!(
        roundtrip_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}
/// The conditions are needed. Below 10^D two decimals share a binary value;
/// between 10^D and 2 * 10^D a directed way there can lose a step.
#[test]
fn grid_roundtrip_needs_the_condition() {
    // D = 2, F = 6 (64 < 100): 0.01 and 0.02 both become 1/64.
    for m in NEAREST {
        let a: Fx32<6> = Dec32::<2>::from_raw(1).saturating_to_fx(m);
        let b: Fx32<6> = Dec32::<2>::from_raw(2).saturating_to_fx(m);
        assert_eq!(a, b);
    }
    // D = 2, F = 7 (100 < 128 < 200). 0.03 * 128 = 3.84: to nearest it is
    // 4/128 and comes back; Floor gives 3/128 = 0.0234, nearer to 0.02.
    let x = Dec32::<2>::from_raw(3);
    let down: Fx32<7> = x.saturating_to_fx(Floor);
    assert_eq!(down.raw(), 3);
    for back in NEAREST {
        for fwd in NEAREST {
            let near: Fx32<7> = x.saturating_to_fx(fwd);
            assert_eq!(near.saturating_to_dec::<2>(back), x);
        }
        assert_eq!(down.saturating_to_dec::<2>(back).raw(), 2);
    }
}
/// The mirror theorem: binary -> decimal -> binary is the identity when
/// the decimal step is the finer one.
fn roundtrip_back_chk<const F: u32, const D: u32>() {
    let s = singles(F as u64 * 61 + D as u64 + 5);
    let fine = F == 0 || p2(F) < p10(D);
    let finer = F == 0 || 2 * p2(F) <= p10(D);
    for fwd in MODES {
        let holds = if NEAREST.contains(&fwd) { fine } else { finer };
        if !holds {
            continue;
        }
        for back in NEAREST {
            for &r in &s {
                let x = Fx32::<F>::from_raw(r);
                if let Some(y) = x.checked_to_dec::<D>(fwd) {
                    assert_eq!(
                        y.checked_to_fx::<F>(back),
                        Some(x),
                        "roundtrip F={F} D={D} raw={r} {fwd:?} {back:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn grid_roundtrip_from_binary() {
    cross2!(
        roundtrip_back_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ],
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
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

/// Table lookup on pseudo-random tables of many lengths (powers of two and
/// their neighbours included). Points are distinct or, for `dups`, repeated;
/// they span the whole range or a narrow window; values are wide or within a
/// few steps, so that slopes rise and fall and ties occur. Every point, its
/// two neighbours, every midpoint and both sides outside are read in every
/// mode, against a linear scan for the last point not above the abscissa.
fn interp_chk<const F: u32, const G: u32, const D: u32, const D2: u32>(seed: u64) {
    let mut r = Rng(seed | 1);
    for n in [1usize, 2, 3, 4, 5, 7, 8, 9, 16, 17, 31, 64, 300] {
        for variant in 0..6 {
            let (narrow, small_y, dups) =
                (variant & 1 == 1, (2..4).contains(&variant), variant >= 4);
            let mut px: Vec<i32> = (0..n)
                .map(|_| if narrow { r.i32() >> 20 } else { r.i32() })
                .collect();
            px.sort_unstable();
            if dups {
                // Repeat some points: a non-decreasing table.
                for k in 1..n {
                    if r.next().is_multiple_of(3) {
                        px[k] = px[k - 1];
                    }
                }
                px.sort_unstable();
            } else {
                px.dedup();
            }
            let n = px.len();
            let py: Vec<i32> = (0..n)
                .map(|_| {
                    if small_y {
                        (r.next() % 7) as i32 - 3
                    } else {
                        r.i32()
                    }
                })
                .collect();
            let fx: Vec<Fx32<F>> = px.iter().map(|&v| Fx32::from_raw(v)).collect();
            let fy: Vec<Fx32<G>> = py.iter().map(|&v| Fx32::from_raw(v)).collect();
            let dx: Vec<Dec32<D>> = px.iter().map(|&v| Dec32::from_raw(v)).collect();
            let dy: Vec<Dec32<D2>> = py.iter().map(|&v| Dec32::from_raw(v)).collect();
            let mut probes = vec![i32::MIN, i32::MAX, 0];
            for &p in &px {
                probes.extend([p.saturating_sub(1), p, p.saturating_add(1)]);
            }
            for w in px.windows(2) {
                probes.push(((w[0] as i64 + w[1] as i64) / 2) as i32);
                probes.push(((w[0] as i64 + w[1] as i64 + 1) / 2) as i32);
            }
            for &x in &probes {
                for m in MODES {
                    let want = if x < px[0] || x > px[n - 1] {
                        None
                    } else {
                        let i = px.iter().rposition(|&p| p <= x).unwrap();
                        if px[i] == x {
                            Some(py[i] as i128)
                        } else {
                            let den = px[i + 1] as i128 - px[i] as i128;
                            let num = py[i] as i128 * den
                                + (py[i + 1] as i128 - py[i] as i128) * (x as i128 - px[i] as i128);
                            Some(rnd(num, den, m))
                        }
                    };
                    let got = Fx32::<F>::from_raw(x).checked_interp(&fx, &fy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                    let got = Dec32::<D>::from_raw(x).checked_interp(&dx, &dy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                }
            }
            // Mismatched lengths and the empty table.
            assert_eq!(fx[0].checked_interp(&fx, &fy[..n - 1], Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..n - 1], &fy, Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..0], &fy[..0], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx, &dy[..n - 1], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..n - 1], &dy, Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..0], &dy[..0], Floor), None);
        }
    }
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
const BASES: [Base; 3] = [Base::Two, Base::E, Base::Ten];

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
fn grid_roundtrip() {
    for m1 in NEAREST {
        for m2 in NEAREST {
            for r in -12800..12800 {
                let x: Fx32<24> = Dec32::<2>::from_raw(r).saturating_to_fx(m1);
                assert_eq!(x.saturating_to_dec::<2>(m2).raw(), r, "{r} {m1:?} {m2:?}");
            }
        }
    }
}
#[test]
fn grid_display_known() {
    assert_eq!(format!("{}", Dec32::<2>::from_raw(-5)), "-0.05");
    assert_eq!(
        format!("{}", Dec32::<9>::from_raw(i32::MIN)),
        "-2.147483648"
    );
    assert_eq!(format!("{}", Dec32::<0>::from_raw(i32::MIN)), "-2147483648");
    assert_eq!(format!("{}", Dec32::<9>::from_raw(-1)), "-0.000000001");
    assert_eq!(format!("{}", Dec32::<9>::from_raw(0)), "0.000000000");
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

/// The six results of one sine or cosine against each other: the directed
/// modes bracket the others, one step apart (the result is never a value
/// of the format but at zero).
fn trig_modes_chk(what: &str, raw: i32, call: impl Fn(Rounding) -> i32) {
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

/// The six results of one arctangent against each other: the directed
/// modes bracket the others, one step apart (two when a result is within
/// the allowance of a value). At the end of the range, where a directed
/// mode is `None`, only the contract is checked.
fn atan_modes_chk(what: &str, exact: bool, call: impl Fn(Rounding) -> Option<i32>) {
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

/// The low-pass filter for one shift: three samples from every pair of the
/// grid, against the recursion on exact integers, with the range of the
/// output and its distance to the exact filter.
fn low_pass_chk(shift: u32) {
    let one = p2(shift);
    for (y0, x) in pairs(0xF117 + shift as u64) {
        for m in MODES {
            let mut filter = LowPass::<20>::new(shift, Fx32::from_raw(y0), m).unwrap();
            let (lo, hi) = (y0.min(x), y0.max(x));
            let mut state = y0 as i128 * one;
            // The exact filter after n samples, times 2^(n shift).
            let (mut exact, mut scale) = (y0 as i128, 1i128);
            for _ in 0..3 {
                state += x as i128 - rnd(state, one, m);
                let got = filter.update(Fx32::from_raw(x)).raw();
                assert_eq!(got as i128, rnd(state, one, m), "{y0} {x} {shift} {m:?}");
                assert!(lo <= got && got <= hi, "{y0} {x} {shift} {m:?}");
                exact = exact * (one - 1) + x as i128 * scale;
                scale *= one;
                let err = (got as i128 * scale - exact).abs();
                match m {
                    Trunc => assert!(err < 2 * scale, "{y0} {x} {shift} {m:?}"),
                    Floor | Ceil => assert!(err < scale, "{y0} {x} {shift} {m:?}"),
                    _ => assert!(err <= scale, "{y0} {x} {shift} {m:?}"),
                }
            }
        }
    }
}

/// The integrator for one format of the step: limits and samples from the
/// grid, against the clamped exact sum.
fn integrator_chk<const G: u32>() {
    let one = p2(G);
    let g = small_grid();
    let steps = [1, 2, 3, 1000, 1 << 16, i32::MAX];
    for (k, &(a, b)) in pairs(0x1A7E + G as u64).iter().enumerate().take(4000) {
        let dt = steps[k % steps.len()];
        let (min, max) = (a.min(0), b.max(0));
        let lo = rnd(min as i128 * one, dt as i128, Ceil);
        let hi = rnd(max as i128 * one, dt as i128, Floor);
        let built = Integrator::<20>::new(
            Fx32::<G>::from_raw(dt),
            Fx32::from_raw(min),
            Fx32::from_raw(max),
        );
        // Refused exactly when no whole step fits on either side.
        assert_eq!(built.is_some(), lo < hi, "{dt} {min} {max}");
        let Some(mut integral) = built else { continue };
        let mut sum = 0i128;
        for j in 0..4 {
            let x = [a, b, g[(k + j) % g.len()], g[(7 * k + j) % g.len()]][j];
            integral.saturating_update(Fx32::from_raw(x));
            sum = (sum + x as i128).clamp(lo, hi);
            assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
            for m in MODES {
                let got = integral.value(m).raw();
                assert_eq!(
                    got as i128,
                    rnd(sum * dt as i128, one, m),
                    "{dt} {min} {max} {m:?}"
                );
                assert!(min <= got && got <= max, "{dt} {min} {max} {m:?}");
            }
        }
    }
    // A step that is not positive, or limits that do not hold zero.
    for dt in [0, -1, i32::MIN] {
        assert!(Integrator::<20>::new(Fx32::<G>::from_raw(dt), Fx32::MIN, Fx32::MAX).is_none());
    }
    let dt = Fx32::<G>::from_raw(1);
    assert!(Integrator::<20>::new(dt, Fx32::from_raw(1), Fx32::MAX).is_none());
    assert!(Integrator::<20>::new(dt, Fx32::MIN, Fx32::from_raw(-1)).is_none());
}

/// The moving average over `N` samples, sliding along the grid.
fn moving_average_chk<const N: usize>() {
    let g = grid();
    let mut mean = MovingAverage::<20, N>::new();
    for (k, &x) in g.iter().chain(g.iter().rev()).enumerate() {
        mean.update(Fx32::from_raw(x));
        let both: Vec<i32> = g.iter().chain(g.iter().rev()).copied().collect();
        let window = &both[(k + 1).saturating_sub(N)..=k];
        let sum: i128 = window.iter().map(|&v| v as i128).sum();
        for m in MODES {
            let got = mean.value(m).unwrap().raw();
            assert_eq!(got as i128, rnd(sum, window.len() as i128, m), "{k} {m:?}");
        }
    }
}

/// Every shift of the low-pass filter, every format of the integrator's
/// step, and windows from one sample to more than the grid holds.
#[test]
fn grid_filters() {
    for shift in 0..=30 {
        low_pass_chk(shift);
    }
    assert!(LowPass::<20>::new(31, Fx32::ZERO, Floor).is_none());
    each!(
        integrator_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(moving_average_chk, [1, 2, 3, 4, 7, 8, 64, 1000, 4096]);
}

/// Edge values of an `i64`: zero, both ends, the neighbours of powers of
/// two and of ten, and pseudo-random values.
fn grid64(seed: u64) -> Vec<i64> {
    let mut v: Vec<i128> = vec![0, i64::MIN as i128, i64::MAX as i128];
    for k in [0u32, 1, 2, 15, 30, 31, 32, 33, 47, 61, 62, 63] {
        for s in [-1i128, 1] {
            for o in [-1i128, 0, 1] {
                v.push(s * (1i128 << k) + o);
                v.push(s * 3 * (1i128 << k) / 2 + o);
            }
        }
    }
    for k in [1u32, 2, 9, 10, 17, 18] {
        for s in [-1i128, 1] {
            for o in [-1i128, 0, 1] {
                v.push(s * 10i128.pow(k) + o);
                v.push(s * 10i128.pow(k) / 2 + o);
            }
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..24 {
        v.push(r.next() as i64 as i128);
        v.push((r.next() as i64 >> 31) as i128);
    }
    let mut out: Vec<i64> = v
        .into_iter()
        .filter(|x| fits64(*x))
        .map(|x| x as i64)
        .collect();
    out.sort();
    out.dedup();
    out
}
fn fits64(x: i128) -> bool {
    x >= i64::MIN as i128 && x <= i64::MAX as i128
}
fn fit64(x: i128) -> Option<i64> {
    fits64(x).then_some(x as i64)
}
fn sat64(x: i128) -> i64 {
    x.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// The arithmetic of `Fx64<F>` on every pair of the grid.
fn fx64_chk<const F: u32>() {
    let one = 1i128 << F;
    let g = grid64(0x64F0 + F as u64);
    for &a in &g {
        let x = Fx64::<F>::from_raw(a);
        assert_eq!(
            Fx64::<F>::checked_from_int(a).map(Fx64::raw),
            fit64(a as i128 * one)
        );
        for m in MODES {
            assert_eq!(
                x.round_to_int(m) as i128,
                rnd(a as i128, one, m),
                "{a} F={F} {m:?}"
            );
            let up: Option<Fx64<62>> = x.checked_rescale(m);
            assert_eq!(
                up.map(Fx64::raw),
                fit64((a as i128) << (62 - F)),
                "{a} F={F}"
            );
            let down: Option<Fx64<0>> = x.checked_rescale(m);
            assert_eq!(
                down.map(Fx64::raw),
                fit64(rnd(a as i128, one, m)),
                "{a} F={F} {m:?}"
            );
        }
        for &b in &g {
            let y = Fx64::<F>::from_raw(b);
            assert_eq!(
                x.checked_add(y).map(Fx64::raw),
                fit64(a as i128 + b as i128)
            );
            assert_eq!(
                x.checked_sub(y).map(Fx64::raw),
                fit64(a as i128 - b as i128)
            );
            assert_eq!(x.saturating_add(y).raw(), sat64(a as i128 + b as i128));
            assert_eq!(x.saturating_sub(y).raw(), sat64(a as i128 - b as i128));
            assert_eq!(
                x.checked_mul_int(b).map(Fx64::raw),
                fit64(a as i128 * b as i128)
            );
            for m in MODES {
                let p = rnd(a as i128 * b as i128, one, m);
                assert_eq!(
                    x.checked_mul(y, m).map(Fx64::raw),
                    fit64(p),
                    "{a} * {b} F={F} {m:?}"
                );
                assert_eq!(
                    x.saturating_mul(y, m).raw(),
                    sat64(p),
                    "{a} * {b} F={F} {m:?}"
                );
                let q = (b != 0).then(|| rnd(a as i128 * one, b as i128, m));
                assert_eq!(
                    x.checked_div(y, m).map(Fx64::raw),
                    q.and_then(fit64),
                    "{a} / {b} F={F} {m:?}"
                );
                assert_eq!(
                    x.saturating_div(y, m).map(Fx64::raw),
                    q.map(sat64),
                    "{a} / {b} F={F} {m:?}"
                );
                let q = (b != 0).then(|| rnd(a as i128, b as i128, m));
                assert_eq!(x.checked_div_int(b, m).map(Fx64::raw), q.and_then(fit64));
            }
        }
    }
}

/// The arithmetic of `Dec64<D>` on every pair of the grid, and its text.
fn dec64_chk<const D: u32>() {
    let one = 10i128.pow(D);
    let g = grid64(0x64D0 + D as u64);
    for &a in &g {
        let x = Dec64::<D>::from_raw(a);
        assert_eq!(
            Dec64::<D>::checked_from_int(a).map(Dec64::raw),
            fit64(a as i128 * one)
        );
        let shown = x.to_string();
        assert_eq!(shown.parse(), Ok(x), "{shown}");
        flags_chk(&x, &shown, a < 0, D, (a.unsigned_abs() % 1009) as u32);
        // The text is the integer with a point D digits from the end.
        let digits: String = shown.chars().filter(|c| *c != '.').collect();
        assert_eq!(digits.parse::<i128>(), Ok(a as i128), "{shown}");
        assert_eq!(
            shown.find('.').map(|i| shown.len() - i - 1),
            (D > 0).then_some(D as usize)
        );
        for m in MODES {
            assert_eq!(
                x.round_to_int(m) as i128,
                rnd(a as i128, one, m),
                "{a} D={D} {m:?}"
            );
            let up: Option<Dec64<18>> = x.checked_rescale(m);
            assert_eq!(
                up.map(Dec64::raw),
                fit64(a as i128 * 10i128.pow(18 - D)),
                "{a} D={D}"
            );
            let down: Option<Dec64<0>> = x.checked_rescale(m);
            assert_eq!(
                down.map(Dec64::raw),
                fit64(rnd(a as i128, one, m)),
                "{a} D={D} {m:?}"
            );
        }
        for &b in &g {
            let y = Dec64::<D>::from_raw(b);
            assert_eq!(
                x.checked_add(y).map(Dec64::raw),
                fit64(a as i128 + b as i128)
            );
            assert_eq!(
                x.checked_sub(y).map(Dec64::raw),
                fit64(a as i128 - b as i128)
            );
            assert_eq!(x.saturating_add(y).raw(), sat64(a as i128 + b as i128));
            assert_eq!(x.saturating_sub(y).raw(), sat64(a as i128 - b as i128));
            assert_eq!(
                x.checked_mul_int(b).map(Dec64::raw),
                fit64(a as i128 * b as i128)
            );
            for m in MODES {
                let p = rnd(a as i128 * b as i128, one, m);
                assert_eq!(
                    x.checked_mul(y, m).map(Dec64::raw),
                    fit64(p),
                    "{a} * {b} D={D} {m:?}"
                );
                assert_eq!(
                    x.saturating_mul(y, m).raw(),
                    sat64(p),
                    "{a} * {b} D={D} {m:?}"
                );
                let q = (b != 0).then(|| rnd(a as i128 * one, b as i128, m));
                assert_eq!(
                    x.checked_div(y, m).map(Dec64::raw),
                    q.and_then(fit64),
                    "{a} / {b} D={D} {m:?}"
                );
                assert_eq!(
                    x.saturating_div(y, m).map(Dec64::raw),
                    q.map(sat64),
                    "{a} / {b} D={D} {m:?}"
                );
                let q = (b != 0).then(|| rnd(a as i128, b as i128, m));
                assert_eq!(x.checked_div_int(b, m).map(Dec64::raw), q.and_then(fit64));
            }
        }
    }
}

/// Both conversions between `Dec64<D>` and `Fx64<F>`: the rounded value,
/// its error bound in units of the result, the direction of saturation and
/// the order of consecutive grid values.
fn conv64_chk<const D: u32, const F: u32>() {
    let (ten, two) = (10i128.pow(D), 1i128 << F);
    let g = grid64(0x64C0 + (D * 64 + F) as u64);
    for m in MODES {
        let (mut last_fx, mut last_dec) = (i64::MIN, i64::MIN);
        for &a in &g {
            let want = rnd(a as i128 * two, ten, m);
            let x = Dec64::<D>::from_raw(a);
            assert_eq!(
                x.checked_to_fx::<F>(m).map(Fx64::raw),
                fit64(want),
                "{a} {D} {F} {m:?}"
            );
            let got = x.saturating_to_fx::<F>(m).raw();
            assert_eq!(got, sat64(want), "{a} {D} {F} {m:?}");
            // |want * 10^D - a * 2^F| < 10^D, half of it for a nearest mode.
            let err = (want * ten - a as i128 * two).abs();
            assert!(if NEAREST.contains(&m) {
                2 * err <= ten
            } else {
                err < ten
            });
            assert!(last_fx <= got);
            last_fx = got;
            // The round trip: back to the same decimal with a nearest mode
            // when the binary step is fine enough for the way there.
            let fine = if NEAREST.contains(&m) {
                ten < two
            } else {
                2 * ten <= two
            };
            if let (true, Some(y)) = (fine, x.checked_to_fx::<F>(m)) {
                for back in NEAREST {
                    assert_eq!(
                        y.checked_to_dec::<D>(back).map(Dec64::raw),
                        Some(a),
                        "{a} {D} {F} {m:?} {back:?}"
                    );
                }
            }

            let want = rnd(a as i128 * ten, two, m);
            let x = Fx64::<F>::from_raw(a);
            assert_eq!(
                x.checked_to_dec::<D>(m).map(Dec64::raw),
                fit64(want),
                "{a} {F} {D} {m:?}"
            );
            let got = x.saturating_to_dec::<D>(m).raw();
            assert_eq!(got, sat64(want), "{a} {F} {D} {m:?}");
            let err = (want * two - a as i128 * ten).abs();
            assert!(if NEAREST.contains(&m) {
                2 * err <= two
            } else {
                err < two
            });
            // Exact when the decimal has at least as many digits as the
            // binary has bits.
            assert!(D < F || err == 0, "{a} {F} {D} {m:?}");
            assert!(last_dec <= got);
            last_dec = got;
        }
    }
}

/// The decimal text of a 64-bit binary value: the exact value rounded once
/// to DIGITS digits, written as an integer with a point DIGITS from the end.
fn fx64_display_chk<const DIGITS: u32, const F: u32>() {
    let g = grid64(0xD15 + (DIGITS * 64 + F) as u64);
    for m in MODES {
        for &r in &g {
            let shown = Fx64::<F>::from_raw(r).display::<DIGITS>(m);
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            assert_eq!(shown.scaled(), exact, "F={F} DIGITS={DIGITS} {r} {m:?}");
            let mag = exact.unsigned_abs();
            let sign = if exact < 0 { "-" } else { "" };
            let ten = 10u128.pow(DIGITS);
            let want = if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                let frac = format!("{:018}", mag % ten);
                let frac = &frac[18 - DIGITS as usize..];
                format!("{sign}{}.{frac}", mag / ten)
            };
            assert_eq!(format!("{shown}"), want, "F={F} DIGITS={DIGITS} {r} {m:?}");
            if DIGITS >= F {
                // Exact: the text holds the value itself.
                assert_eq!(exact * p2(F), r as i128 * p10(DIGITS));
            }
            // The text of the 32-bit type, where both exist.
            if let (true, Ok(n)) = (F <= 30 && DIGITS <= 9, i32::try_from(r)) {
                assert_eq!(
                    fx32_text::<DIGITS, F>(n, m),
                    want,
                    "F={F} DIGITS={DIGITS} {r}"
                );
            }
        }
    }
}

/// `Fx32::display` for a format the 32-bit type has; never called otherwise.
fn fx32_text<const DIGITS: u32, const F: u32>(r: i32, m: Rounding) -> String {
    match (F, DIGITS) {
        (0, 0) => Fx32::<0>::from_raw(r).display::<0>(m).to_string(),
        (0, 9) => Fx32::<0>::from_raw(r).display::<9>(m).to_string(),
        (1, 0) => Fx32::<1>::from_raw(r).display::<0>(m).to_string(),
        (16, 4) => Fx32::<16>::from_raw(r).display::<4>(m).to_string(),
        (30, 9) => Fx32::<30>::from_raw(r).display::<9>(m).to_string(),
        (30, 0) => Fx32::<30>::from_raw(r).display::<0>(m).to_string(),
        _ => {
            // Every other pair: the definition, which `grid_fx_display` holds
            // the 32-bit text to.
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            let (mag, sign) = (exact.unsigned_abs(), if exact < 0 { "-" } else { "" });
            let ten = 10u128.pow(DIGITS);
            if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                format!("{sign}{}.{:0w$}", mag / ten, mag % ten, w = DIGITS as usize)
            }
        }
    }
}

/// Every `DIGITS` with every `F`: 19 by 63 pairs.
#[test]
fn grid_fx64_display() {
    cross2!(
        fx64_display_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

/// Every `F` of `Fx64`.
#[test]
fn grid_fx64() {
    each!(
        fx64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

/// Every `D` of `Dec64`.
#[test]
fn grid_dec64() {
    each!(
        dec64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// Every pair of a `D` and an `F`: 19 by 63 formats.
#[test]
fn grid_conv64() {
    cross2!(
        conv64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

// ---- Interpolation on the 64-bit types ----

/// The interpolated value by a second route: the step `|y1 - y0| * num /
/// den` is divided natively on 128 bits, and the fraction left is rounded
/// by [`rnd`] on a stand-in for the integer part that keeps its sign and
/// its parity (the two things a rounding mode reads).
fn lerp_ref64(y0: i64, y1: i64, num: u64, den: u64, m: Rounding) -> i128 {
    let prod = y1.abs_diff(y0) as u128 * num as u128;
    let (q, r) = ((prod / den as u128) as i128, (prod % den as u128) as i128);
    let s = if y1 >= y0 { 1 } else { -1 };
    let base = y0 as i128 + s * q;
    let stand_in = if (-1..=1).contains(&base) {
        base
    } else {
        base.signum() * (2 + (base & 1))
    };
    base - stand_in + rnd(stand_in * den as i128 + s * r, den as i128, m)
}

/// The weights of a lerp check: 0, 1, the middle, a third, and their
/// neighbours, for the scale `one`.
fn lerp_weights(one: i64) -> Vec<i64> {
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
    ts
}

/// Interpolation with a weight in `Fx64<T>`: end pairs over the whole
/// range, weights at 0, 1, the middle and around them; the result against
/// the reference, between the ends, and monotonic in the weight.
fn fx64_lerp_chk<const F: u32, const T: u32>() {
    let one = 1i64 << T;
    let ts = lerp_weights(one);
    let g: Vec<i64> = grid64(T as u64 * 31 + F as u64)
        .into_iter()
        .step_by(5)
        .collect();
    for &a in &g {
        for &b in &g {
            for m in MODES {
                let mut prev: Option<i64> = None;
                for &t in &ts {
                    let got = Fx64::<F>::from_raw(a)
                        .checked_lerp(Fx64::from_raw(b), Fx64::<T>::from_raw(t), m)
                        .expect("weight in range")
                        .raw();
                    let want = lerp_ref64(a, b, t as u64, one as u64, m);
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
        let (a, b) = (Fx64::<F>::from_raw(1), Fx64::<F>::from_raw(2));
        assert_eq!(a.checked_lerp(b, Fx64::<T>::from_raw(-1), m), None);
        assert_eq!(a.checked_lerp(b, Fx64::<T>::from_raw(one + 1), m), None);
        assert_eq!(a.checked_lerp(b, Fx64::<T>::from_raw(i64::MAX), m), None);
        assert_eq!(a.checked_lerp(b, Fx64::<T>::from_raw(i64::MIN), m), None);
    }
}

fn dec64_lerp_chk<const D: u32, const T: u32>() {
    let one = p10(T) as i64;
    let ts = lerp_weights(one);
    let g: Vec<i64> = grid64(T as u64 * 37 + D as u64)
        .into_iter()
        .step_by(5)
        .collect();
    for &a in &g {
        for &b in &g {
            for m in MODES {
                let mut prev: Option<i64> = None;
                for &t in &ts {
                    let got = Dec64::<D>::from_raw(a)
                        .checked_lerp(Dec64::from_raw(b), Dec64::<T>::from_raw(t), m)
                        .expect("weight in range")
                        .raw();
                    let want = lerp_ref64(a, b, t as u64, one as u64, m);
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
        let (a, b) = (Dec64::<D>::from_raw(1), Dec64::<D>::from_raw(2));
        assert_eq!(a.checked_lerp(b, Dec64::<T>::from_raw(-1), m), None);
        assert_eq!(a.checked_lerp(b, Dec64::<T>::from_raw(one + 1), m), None);
        assert_eq!(a.checked_lerp(b, Dec64::<T>::from_raw(i64::MAX), m), None);
        assert_eq!(a.checked_lerp(b, Dec64::<T>::from_raw(i64::MIN), m), None);
    }
}

/// Every weight format of both types, with the end formats at both ends of
/// their range and in the middle.
#[test]
fn grid_lerp64() {
    macro_rules! weights {
        ($f:ident, $a:literal, [$($t:literal),*]) => { $( $f::<$a, $t>(); )* };
    }
    weights!(
        fx64_lerp_chk,
        32,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    cross2!(fx64_lerp_chk, [0, 62], [0, 1, 31, 32, 33, 62]);
    weights!(
        dec64_lerp_chk,
        4,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    cross2!(dec64_lerp_chk, [0, 18], [0, 1, 9, 10, 18]);
}

/// [`interp_chk`] for the 64-bit types: the points and the values span the
/// whole `i64` range, so that a segment and a slope can exceed 2^63.
fn interp64_chk<const F: u32, const G: u32, const D: u32, const D2: u32>(seed: u64) {
    let mut r = Rng(seed | 1);
    for n in [1usize, 2, 3, 4, 5, 7, 8, 9, 16, 17, 31, 64, 300] {
        for variant in 0..6 {
            let (narrow, small_y, dups) =
                (variant & 1 == 1, (2..4).contains(&variant), variant >= 4);
            let mut px: Vec<i64> = (0..n)
                .map(|_| if narrow { r.i64() >> 52 } else { r.i64() })
                .collect();
            px.sort_unstable();
            if dups {
                // Repeat some points: a non-decreasing table.
                for k in 1..n {
                    if r.next().is_multiple_of(3) {
                        px[k] = px[k - 1];
                    }
                }
                px.sort_unstable();
            } else {
                px.dedup();
            }
            let n = px.len();
            let py: Vec<i64> = (0..n)
                .map(|_| {
                    if small_y {
                        (r.next() % 7) as i64 - 3
                    } else {
                        r.i64()
                    }
                })
                .collect();
            let fx: Vec<Fx64<F>> = px.iter().map(|&v| Fx64::from_raw(v)).collect();
            let fy: Vec<Fx64<G>> = py.iter().map(|&v| Fx64::from_raw(v)).collect();
            let dx: Vec<Dec64<D>> = px.iter().map(|&v| Dec64::from_raw(v)).collect();
            let dy: Vec<Dec64<D2>> = py.iter().map(|&v| Dec64::from_raw(v)).collect();
            let mut probes = vec![i64::MIN, i64::MAX, 0];
            for &p in &px {
                probes.extend([p.saturating_sub(1), p, p.saturating_add(1)]);
            }
            for w in px.windows(2) {
                probes.push(((w[0] as i128 + w[1] as i128) / 2) as i64);
                probes.push(((w[0] as i128 + w[1] as i128 + 1) / 2) as i64);
            }
            for &x in &probes {
                for m in MODES {
                    let want = if x < px[0] || x > px[n - 1] {
                        None
                    } else {
                        let i = px.iter().rposition(|&p| p <= x).unwrap();
                        if px[i] == x {
                            Some(py[i] as i128)
                        } else {
                            let (num, den) = (x.abs_diff(px[i]), px[i + 1].abs_diff(px[i]));
                            Some(lerp_ref64(py[i], py[i + 1], num, den, m))
                        }
                    };
                    let got = Fx64::<F>::from_raw(x).checked_interp(&fx, &fy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                    let got = Dec64::<D>::from_raw(x).checked_interp(&dx, &dy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                }
            }
            // Mismatched lengths and the empty table.
            assert_eq!(fx[0].checked_interp(&fx, &fy[..n - 1], Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..n - 1], &fy, Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..0], &fy[..0], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx, &dy[..n - 1], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..n - 1], &dy, Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..0], &dy[..0], Floor), None);
        }
    }
}

#[test]
fn grid_interp64() {
    interp64_chk::<0, 0, 0, 0>(1);
    interp64_chk::<32, 48, 4, 12>(0x9E37_79B9);
    interp64_chk::<62, 0, 18, 0>(0xDEAD_BEEF_0001);
    interp64_chk::<8, 62, 1, 18>(77_777);
}

/// Pairs of the 64-bit grid: one value against a few others, so that both
/// ends and both signs meet.
fn pairs64(seed: u64) -> Vec<(i64, i64)> {
    let g = grid64(seed);
    let mut out = Vec::new();
    for (k, &a) in g.iter().enumerate() {
        for j in [0, 1, 5, 31, 77, 139] {
            out.push((a, g[(k * 7 + j) % g.len()]));
        }
        out.push((a, g[g.len() - 1 - k]));
    }
    out
}

/// The 64-bit linear coding of a signal in one decimal format: decoding is
/// the exact `raw * factor + offset`, encoding the rounded quotient when it
/// fits, and encoding a decoded value gives the raw integer back.
fn signal64_chk<const D: u32>() {
    let factors = [1, -1, 2, -3, 5, 75, -100, 1000, 1 << 40, i64::MAX, i64::MIN];
    for (k, &(a, b)) in pairs64(D as u64 * 5003 + 13).iter().enumerate() {
        let f = factors[k % factors.len()];
        let coding = Linear64::<D>::new(Dec64::from_raw(f), Dec64::from_raw(b)).expect("non-zero");
        for raw in [a, a.wrapping_sub(b), a >> 20, a / 1000] {
            let exact = raw as i128 * f as i128 + b as i128;
            let got = coding.checked_decode(raw);
            assert_eq!(
                got.map(|v| v.raw()),
                fit64(exact),
                "decode D={D} f={f} o={b} raw={raw}"
            );
            if let Some(v) = got {
                for m in MODES {
                    assert_eq!(
                        coding.checked_encode(v, m),
                        Some(raw),
                        "round trip D={D} f={f} o={b}"
                    );
                }
            }
        }
        for m in MODES {
            let want = rnd(a as i128 - b as i128, f as i128, m);
            assert_eq!(
                coding.checked_encode(Dec64::from_raw(a), m),
                fit64(want),
                "encode D={D} f={f} o={b} v={a} {m:?}"
            );
            // The description sends it only if it reads back as a value.
            let def = SignalDef64 {
                coding,
                raw_min: i64::MIN,
                raw_max: i64::MAX,
                not_available: Some(a),
                error: None,
            };
            let back =
                fit64(want).filter(|q| *q != a && fits64(*q as i128 * f as i128 + b as i128));
            assert_eq!(def.checked_encode(Dec64::from_raw(a), m), back);
        }
    }
}
#[test]
fn grid_signal64() {
    each!(
        signal64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// The 64-bit low-pass filter for one shift: three samples from pairs of
/// the grid, against the recursion on exact integers, with the range of
/// the output and, while it fits 128 bits, its distance to the exact
/// filter.
fn low_pass64_chk(shift: u32) {
    let one = 1i128 << shift;
    for (y0, x) in pairs64(0xF117 + shift as u64) {
        for m in MODES {
            let mut filter = LowPass64::<20>::new(shift, Fx64::from_raw(y0), m).unwrap();
            let (lo, hi) = (y0.min(x), y0.max(x));
            let mut state = y0 as i128 * one;
            // The exact filter after n samples, times 2^(n shift).
            let (mut exact, mut scale) = (y0 as i128, 1i128);
            for _ in 0..3 {
                state += x as i128 - rnd(state, one, m);
                let got = filter.update(Fx64::from_raw(x)).raw();
                assert_eq!(got as i128, rnd(state, one, m), "{y0} {x} {shift} {m:?}");
                assert!(lo <= got && got <= hi, "{y0} {x} {shift} {m:?}");
                if shift > 20 {
                    continue;
                }
                exact = exact * (one - 1) + x as i128 * scale;
                scale *= one;
                let err = (got as i128 * scale - exact).abs();
                match m {
                    Trunc => assert!(err < 2 * scale, "{y0} {x} {shift} {m:?}"),
                    Floor | Ceil => assert!(err < scale, "{y0} {x} {shift} {m:?}"),
                    _ => assert!(err <= scale, "{y0} {x} {shift} {m:?}"),
                }
            }
        }
    }
}

/// The 64-bit integrator for one format of the step: limits and samples
/// from the grid, against the clamped exact sum.
fn integrator64_chk<const G: u32>() {
    let one = 1i128 << G;
    let g = grid64(0x1A7F);
    let steps = [1, 2, 3, 1000, 1 << 16, 1 << 40, i64::MAX];
    for (k, &(a, b)) in pairs64(0x1A7E + G as u64).iter().enumerate() {
        let dt = steps[k % steps.len()];
        let (min, max) = (a.min(0), b.max(0));
        let lo = rnd(min as i128 * one, dt as i128, Ceil);
        let hi = rnd(max as i128 * one, dt as i128, Floor);
        let built = Integrator64::<20>::new(
            Fx64::<G>::from_raw(dt),
            Fx64::from_raw(min),
            Fx64::from_raw(max),
        );
        // Refused exactly when no whole step fits on either side.
        assert_eq!(built.is_some(), lo < hi, "{dt} {min} {max}");
        let Some(mut integral) = built else { continue };
        let mut sum = 0i128;
        for j in 0..4 {
            let x = [a, b, g[(k + j) % g.len()], g[(7 * k + j) % g.len()]][j];
            integral.saturating_update(Fx64::from_raw(x));
            sum = (sum + x as i128).clamp(lo, hi);
            assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
            for m in MODES {
                let got = integral.value(m).raw();
                assert_eq!(
                    got as i128,
                    rnd(sum * dt as i128, one, m),
                    "{dt} {min} {max} {m:?}"
                );
                assert!(min <= got && got <= max, "{dt} {min} {max} {m:?}");
            }
        }
    }
    // A step that is not positive, or limits that do not hold zero.
    for dt in [0, -1, i64::MIN] {
        assert!(Integrator64::<20>::new(Fx64::<G>::from_raw(dt), Fx64::MIN, Fx64::MAX).is_none());
    }
    let dt = Fx64::<G>::from_raw(1);
    assert!(Integrator64::<20>::new(dt, Fx64::from_raw(1), Fx64::MAX).is_none());
    assert!(Integrator64::<20>::new(dt, Fx64::MIN, Fx64::from_raw(-1)).is_none());
}

/// The 64-bit moving average over `N` samples, sliding along the grid.
fn moving_average64_chk<const N: usize>() {
    let g = grid64(0xA7E6);
    let both: Vec<i64> = g.iter().chain(g.iter().rev()).copied().collect();
    let mut mean = MovingAverage64::<20, N>::new();
    for (k, &x) in both.iter().enumerate() {
        mean.update(Fx64::from_raw(x));
        let window = &both[(k + 1).saturating_sub(N)..=k];
        let sum: i128 = window.iter().map(|&v| v as i128).sum();
        for m in MODES {
            let got = mean.value(m).unwrap().raw();
            assert_eq!(got as i128, rnd(sum, window.len() as i128, m), "{k} {m:?}");
        }
    }
}

/// Every shift of the 64-bit low-pass filter, every format of the
/// integrator's step, and windows from one sample to more than the grid
/// holds.
#[test]
fn grid_filters64() {
    for shift in 0..=62 {
        low_pass64_chk(shift);
    }
    assert!(LowPass64::<20>::new(63, Fx64::ZERO, Floor).is_none());
    each!(
        integrator64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(moving_average64_chk, [1, 2, 3, 4, 7, 8, 64, 1000]);
}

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

/// A result of the 256-bit reference in the `i64` range, where `FAR` never
/// is.
fn fit_far(x: i128) -> Option<i64> {
    assert!(x.abs() <= FAR);
    fit64(x)
}

/// The square root and the reciprocal of one 64-bit format with scale
/// `one`, on the grid: the computed reference, the order of consecutive
/// values, and the squares.
fn roots64_chk(
    one: u128,
    seed: u64,
    sqrt: impl Fn(i64, Rounding) -> Option<i64>,
    recip: impl Fn(i64, Rounding) -> Option<i64>,
) {
    let g = grid64(seed);
    for m in MODES {
        let mut last_root = 0;
        // The reciprocal decreases on each side of zero; out of range it is
        // beyond the end it left by.
        let (mut last_neg, mut last_pos) = (i128::MAX, i128::MAX);
        for &a in &g {
            let got = sqrt(a, m);
            if a < 0 {
                assert_eq!(got, None, "sqrt {a} {one} {m:?}");
            } else {
                let want = sqrt_ref_256(a as u128 * one, m);
                assert_eq!(got.map(|r| r as u128), Some(want), "sqrt {a} {one} {m:?}");
                assert!(last_root <= want, "sqrt order {a} {one} {m:?}");
                last_root = want;
            }
            let got = recip(a, m);
            if a == 0 {
                assert_eq!(got, None, "recip 0 {one} {m:?}");
                continue;
            }
            let want = round_256(a < 0, U256::new(one * one), a.unsigned_abs() as u128, m);
            assert_eq!(got, fit_far(want), "recip {a} {one} {m:?}");
            let last = if a < 0 { &mut last_neg } else { &mut last_pos };
            assert!(want <= *last, "recip order {a} {one} {m:?}");
            *last = want;
        }
        // The root of the square of an integer, while it fits.
        for k in [0u128, 1, 2, 3, 7, 10, 1000, 46_341, 65_536, 3_037_000_499] {
            let square = k * k * one;
            if square <= i64::MAX as u128 {
                assert_eq!(
                    sqrt(square as i64, m).map(|r| r as u128),
                    Some(k * one),
                    "sqrt of {k}^2 {one} {m:?}"
                );
            }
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

fn fx64_roots_chk<const F: u32>() {
    roots64_chk(
        1 << F,
        0x6400 + F as u64,
        |a, m| Fx64::<F>::from_raw(a).checked_sqrt(m).map(Fx64::raw),
        |a, m| Fx64::<F>::from_raw(a).checked_recip(m).map(Fx64::raw),
    );
}

fn dec64_roots_chk<const D: u32>() {
    roots64_chk(
        10u128.pow(D),
        0x6480 + D as u64,
        |a, m| Dec64::<D>::from_raw(a).checked_sqrt(m).map(Dec64::raw),
        |a, m| Dec64::<D>::from_raw(a).checked_recip(m).map(Dec64::raw),
    );
}

/// Every `F` and every `D`: the square root and the reciprocal.
#[test]
fn grid_roots64() {
    each!(
        fx64_roots_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(
        dec64_roots_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// The wide checker itself: it accepts the results the contract allows
/// and rejects their neighbours, at the size of a 64-bit result.
#[test]
fn wide_checker_rejects_what_the_contract_forbids() {
    let eta = Big::real(1).shr(37);
    let ok = |got, neg, y: &Big, m| check_faithful_wide(got, neg, y, m, &eta).is_ok();
    let base = 1i64 << 62;
    let y = Big::real(base as u64).add(&Big::real(23).div_u64(10)); // 2^62 + 2.3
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
        for r in -5i64..=5 {
            let v = if neg { r - base } else { r + base };
            assert_eq!(ok(Some(v), neg, &y, m), r == good, "{neg} {m:?} {r}");
        }
        assert!(!ok(None, neg, &y, m), "None for a result that fits {m:?}");
    }
    // Within eta of a boundary, the two neighbours pass; outside, one.
    let tiny = Big::real(1).shr(40);
    let wide = Big::real(1).shr(30);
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
        }
    }
    // The ends of the range.
    let top = Big::real(1 << 63);
    assert!(ok(None, false, &top, NearestTiesEven));
    assert!(ok(None, false, &top, Ceil));
    assert!(!ok(None, false, &top.sub(&Big::real(1)), Floor));
    assert!(ok(Some(i64::MAX), false, &top.sub(&wide), Floor));
    assert!(ok(Some(i64::MIN), true, &top, NearestTiesEven));
    assert!(!ok(None, true, &top, NearestTiesEven));
    assert!(ok(None, true, &top.add(&Big::real(1)), Floor));
    assert!(ok(None, false, &Big::real(1).shl(80), Floor));
    assert!(!ok(Some(5), false, &Big::real(1).shl(80), Floor));
    // The exponential checker beside zero.
    let dust = Big::real(1).shr(90);
    assert!(check_exp_wide(Some(0), &dust, Floor).is_ok());
    assert!(check_exp_wide(Some(1), &dust, Ceil).is_ok());
    assert!(check_exp_wide(Some(1), &dust, Floor).is_err());
    assert!(check_exp_wide(Some(0), &dust, Ceil).is_err());
    assert!(check_exp_wide(Some(0), &Big::zero(), NearestTiesEven).is_ok());
}

/// Fewer values, for the operations of two operands whose reference
/// divides one bit at a time: both ends, small values, the neighbours of
/// the powers that matter and a few pseudo-random values.
fn small_grid64(seed: u64) -> Vec<i64> {
    let mut v = vec![0i64, 1, 2, 3, 7, i64::MAX, i64::MAX - 1];
    for k in [31u32, 32, 62] {
        v.extend([(1i64 << k) - 1, 1 << k, (1 << k) + 1]);
    }
    for k in [9u32, 18] {
        v.extend([10i64.pow(k) - 1, 10i64.pow(k), 5 * 10i64.pow(k)]);
    }
    // The largest leg of a hypotenuse of two equal legs that fits, and the
    // next one.
    v.extend([6_521_908_912_666_391_106, 6_521_908_912_666_391_107]);
    let mut r = Rng(seed | 1);
    for _ in 0..4 {
        v.push((r.next() >> 1) as i64);
        v.push((r.next() >> 33) as i64);
    }
    let mut out: Vec<i64> = v.iter().flat_map(|&x| [x, -x]).collect();
    out.push(i64::MIN);
    out.sort();
    out.dedup();
    out
}

/// The hypotenuse in a binary and a decimal format: the scale cancels, so
/// both are the rounded root of the sum of the raw squares.
fn hypot64_chk<const F: u32, const D: u32>() {
    let g = small_grid64(0x64A0 + (F * 64 + D) as u64);
    for m in MODES {
        for &a in &g {
            let mut last = 0;
            for &b in g.iter().filter(|b| **b >= 0) {
                let (ua, ub) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128);
                let root = sqrt_ref_256(ua * ua + ub * ub, m);
                let want = (root <= i64::MAX as u128).then_some(root as i64);
                let fx = |a: i64, b: i64| {
                    Fx64::<F>::from_raw(a)
                        .checked_hypot(Fx64::from_raw(b), m)
                        .map(Fx64::raw)
                };
                let dec = |a: i64, b: i64| {
                    Dec64::<D>::from_raw(a)
                        .checked_hypot(Dec64::from_raw(b), m)
                        .map(Dec64::raw)
                };
                for (x, y) in [(a, b), (b, a), (a, b.wrapping_neg()), (b.wrapping_neg(), a)] {
                    assert_eq!(fx(x, y), want, "hypot {x} {y} F={F} {m:?}");
                    assert_eq!(dec(x, y), want, "hypot {x} {y} D={D} {m:?}");
                }
                // Never below a leg, never decreasing with one.
                assert!(root >= ua && root >= ub && root >= last);
                last = root;
            }
        }
    }
}

#[test]
fn grid_hypot64() {
    hypot64_chk::<0, 0>();
    hypot64_chk::<32, 4>();
    hypot64_chk::<62, 18>();
}

/// `a * b * up / down` and `a * up / (b * down)` on the small grid, for a
/// product and a quotient of two formats into a third.
fn to64_chk(
    seed: u64,
    (mul_up, mul_down): (u128, u128),
    (div_up, div_down): (u128, u128),
    mul: impl Fn(i64, i64, Rounding) -> (Option<i64>, i64),
    div: impl Fn(i64, i64, Rounding) -> (Option<i64>, Option<i64>),
    what: &str,
) {
    let g = small_grid64(seed);
    for m in MODES {
        for &a in &g {
            for &b in &g {
                let negative = (a < 0) != (b < 0);
                let (ua, ub) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128);
                let prod = U256::mul(ua * ub, mul_up);
                let want = round_256(negative, prod, mul_down, m);
                assert_eq!(
                    mul(a, b, m),
                    (fit_far(want), sat64(want)),
                    "{a} * {b} {what} {m:?}"
                );
                let want =
                    (b != 0).then(|| round_256(negative, U256::mul(ua, div_up), ub * div_down, m));
                assert_eq!(
                    div(a, b, m),
                    (want.and_then(fit_far), want.map(sat64)),
                    "{a} / {b} {what} {m:?}"
                );
            }
        }
    }
}

fn fx64_to_chk<const F: u32, const G: u32, const OUT: u32>() {
    let two = |up: u32, down: u32| {
        (
            1u128 << up.saturating_sub(down),
            1u128 << down.saturating_sub(up),
        )
    };
    to64_chk(
        0x64B0 + ((F * 64 + G) * 64 + OUT) as u64,
        two(OUT, F + G),
        two(OUT + G, F),
        |a, b, m| {
            let (x, y) = (Fx64::<F>::from_raw(a), Fx64::<G>::from_raw(b));
            // A product does not depend on the order of its factors.
            assert_eq!(
                x.checked_mul_to::<G, OUT>(y, m),
                y.checked_mul_to::<F, OUT>(x, m)
            );
            (
                x.checked_mul_to::<G, OUT>(y, m).map(Fx64::raw),
                x.saturating_mul_to::<G, OUT>(y, m).raw(),
            )
        },
        |a, b, m| {
            let (x, y) = (Fx64::<F>::from_raw(a), Fx64::<G>::from_raw(b));
            (
                x.checked_div_to::<G, OUT>(y, m).map(Fx64::raw),
                x.saturating_div_to::<G, OUT>(y, m).map(Fx64::raw),
            )
        },
        &format!("Fx64 {F} {G} {OUT}"),
    );
}

fn dec64_to_chk<const D: u32, const D2: u32, const OUT: u32>() {
    let ten = |up: u32, down: u32| {
        (
            10u128.pow(up.saturating_sub(down)),
            10u128.pow(down.saturating_sub(up)),
        )
    };
    to64_chk(
        0x64E0 + ((D * 32 + D2) * 32 + OUT) as u64,
        ten(OUT, D + D2),
        ten(OUT + D2, D),
        |a, b, m| {
            let (x, y) = (Dec64::<D>::from_raw(a), Dec64::<D2>::from_raw(b));
            // A product does not depend on the order of its factors.
            assert_eq!(
                x.checked_mul_to::<D2, OUT>(y, m),
                y.checked_mul_to::<D, OUT>(x, m)
            );
            (
                x.checked_mul_to::<D2, OUT>(y, m).map(Dec64::raw),
                x.saturating_mul_to::<D2, OUT>(y, m).raw(),
            )
        },
        |a, b, m| {
            let (x, y) = (Dec64::<D>::from_raw(a), Dec64::<D2>::from_raw(b));
            (
                x.checked_div_to::<D2, OUT>(y, m).map(Dec64::raw),
                x.saturating_div_to::<D2, OUT>(y, m).map(Dec64::raw),
            )
        },
        &format!("Dec64 {D} {D2} {OUT}"),
    );
}

/// The ends and the middle of each of the three formats: 125 triples of
/// `Fx64`, with the shifts beside 63 and 64 bits where the numerator of a
/// quotient starts to leave 127 bits.
#[test]
fn grid_fx64_to() {
    cross3!(
        fx64_to_chk,
        [0, 1, 31, 32, 62],
        [0, 1, 31, 32, 62],
        [0, 1, 31, 32, 62]
    );
    // Scaling a quotient up by 2^63, 2^64 and 2^65.
    fx64_to_chk::<0, 1, 62>();
    fx64_to_chk::<0, 2, 62>();
    fx64_to_chk::<0, 3, 62>();
    fx64_to_chk::<40, 20, 32>();
}

/// The ends and the middle of each of the three formats: 64 triples of
/// `Dec64`, with the steps beside 10^18, where a product goes from one
/// division to two, and beside 10^19, where the numerator of a quotient
/// starts to leave 127 bits.
#[test]
fn grid_dec64_to() {
    cross3!(dec64_to_chk, [0, 1, 9, 18], [0, 1, 9, 18], [0, 1, 9, 18]);
    // Steps of 10^17, 10^19 and 10^20 in a product (10^18 is above).
    dec64_to_chk::<18, 17, 18>();
    dec64_to_chk::<18, 18, 17>();
    dec64_to_chk::<18, 18, 16>();
    // Scaling a quotient up by 10^19 and 10^20.
    dec64_to_chk::<0, 1, 18>();
    dec64_to_chk::<0, 2, 18>();
    dec64_to_chk::<12, 9, 2>();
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

/// Coordinates for the 64-bit arctangent in a format of scale `den`: zero,
/// the smallest values, one, the ends of the range, values whose quotients
/// fall on the ends of the table intervals, and a few random ones.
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

#[cfg(feature = "float")]
mod float_grid {
    use super::*;

    use super::float::{check_to_float, from_float_ref};

    const SPECIAL: [f64; 16] = [
        0.0,
        -0.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        2_147_483_647.5,
        2_147_483_648.0,
        -2_147_483_648.5,
        -2_147_483_649.0,
        0.5,
    ];

    /// The floats of the checks from a grid value `r` over `scale`: its
    /// nearest float, the midpoints on both sides, and their neighbours.
    fn around(r: i32, scale: f64) -> [f64; 9] {
        let x = r as f64 / scale;
        let (below, above) = ((r as f64 - 0.5) / scale, (r as f64 + 0.5) / scale);
        [
            x,
            x.next_up(),
            x.next_down(),
            below,
            below.next_up(),
            below.next_down(),
            above,
            above.next_up(),
            above.next_down(),
        ]
    }

    fn from_chk(
        x: f64,
        mult: i128,
        m: Rounding,
        got64: Option<i32>,
        got32: Option<i32>,
        what: &str,
    ) {
        assert_eq!(
            got64,
            from_float_ref(x, mult, m),
            "{what} from f64 {x:e} {m:?}"
        );
        let y = x as f32;
        assert_eq!(
            got32,
            from_float_ref(y as f64, mult, m),
            "{what} from f32 {y:e} {m:?}"
        );
    }

    fn dec_chk<const D: u32>() {
        let (g, ten) = (grid(), p10(D));
        let raw = |v: Option<Dec32<D>>| v.map(|x| x.raw());
        for m in MODES {
            for &r in &g {
                let x = Dec32::<D>::from_raw(r);
                check_to_float(x.to_f64(m), r as i128, ten, m, "Dec32 to f64");
                check_to_float(x.to_f32(m), r as i128, ten, m, "Dec32 to f32");
                // Floor is never above Ceil, and both keep the order of the grid.
                assert!(x.to_f64(Floor) <= x.to_f64(Ceil) && x.to_f32(Floor) <= x.to_f32(Ceil));
                for f in around(r, ten as f64) {
                    let (a, b) = (
                        Dec32::<D>::checked_from_f64(f, m),
                        Dec32::<D>::checked_from_f32(f as f32, m),
                    );
                    from_chk(f, ten, m, raw(a), raw(b), "Dec32");
                }
            }
            for f in SPECIAL {
                let (a, b) = (
                    Dec32::<D>::checked_from_f64(f, m),
                    Dec32::<D>::checked_from_f32(f as f32, m),
                );
                from_chk(f, ten, m, raw(a), raw(b), "Dec32");
            }
            let mut prev = f64::NEG_INFINITY;
            for &r in &g {
                let f = Dec32::<D>::from_raw(r).to_f64(m);
                assert!(f >= prev, "to_f64 is not monotonic at {r} {m:?}");
                prev = f;
            }
        }
    }

    fn fx_chk<const F: u32>() {
        let (g, two) = (grid(), p2(F));
        let raw = |v: Option<Fx32<F>>| v.map(|x| x.raw());
        for m in MODES {
            for &r in &g {
                let x = Fx32::<F>::from_raw(r);
                assert_eq!(x.to_f64().to_bits(), (r as f64 / two as f64).to_bits());
                check_to_float(x.to_f64(), r as i128, two, m, "Fx32 to f64");
                check_to_float(x.to_f32(m), r as i128, two, m, "Fx32 to f32");
                assert_eq!(Fx32::<F>::checked_from_f64(x.to_f64(), m), Some(x));
                for f in around(r, two as f64) {
                    let (a, b) = (
                        Fx32::<F>::checked_from_f64(f, m),
                        Fx32::<F>::checked_from_f32(f as f32, m),
                    );
                    from_chk(f, two, m, raw(a), raw(b), "Fx32");
                }
            }
            for f in SPECIAL {
                let (a, b) = (
                    Fx32::<F>::checked_from_f64(f, m),
                    Fx32::<F>::checked_from_f32(f as f32, m),
                );
                from_chk(f, two, m, raw(a), raw(b), "Fx32");
            }
        }
    }

    /// Every `D` of `Dec32`.
    #[test]
    fn grid_dec_float() {
        each!(dec_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    /// Every `F` of `Fx32`.
    #[test]
    fn grid_fx_float() {
        each!(
            fx_chk,
            [
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23, 24, 25, 26, 27, 28, 29, 30
            ]
        );
    }
}

/// The decimal text of `raw * 10^-digits`, from the integer formatting of
/// the standard library: sign, integer part, a point and `digits` digits.
fn text_of(raw: i128, digits: u32) -> String {
    let (mag, sign) = (raw.unsigned_abs(), if raw < 0 { "-" } else { "" });
    if digits == 0 {
        return format!("{sign}{mag}");
    }
    let one = 10u128.pow(digits);
    let frac = format!("{:018}", mag % one);
    let frac = &frac[18 - digits as usize..];
    format!("{sign}{}.{frac}", mag / one)
}
/// The contract of a `checked_text` on its buffer: `want` at its start when
/// it is long enough, with nothing written after; `None`, and nothing
/// written, for every shorter one.
fn check_text(
    want: &str,
    max_len: usize,
    write: impl for<'a> Fn(&'a mut [u8]) -> Option<&'a [u8]>,
) {
    let len = want.len();
    assert!(len <= max_len, "{want}: longer than TEXT_LEN = {max_len}");
    for size in 0..=max_len + 1 {
        let mut buf = vec![b'#'; size];
        if size < len {
            assert_eq!(write(&mut buf), None, "{want} into {size}");
            assert!(buf.iter().all(|&b| b == b'#'), "{want} into {size}");
        } else {
            assert_eq!(write(&mut buf), Some(want.as_bytes()), "{want} into {size}");
            assert_eq!(&buf[..len], want.as_bytes(), "{want} into {size}");
            assert!(buf[len..].iter().all(|&b| b == b'#'), "{want} into {size}");
        }
    }
}

/// `checked_text` of a `Dec32<D>`: the reference text, the text of
/// `Display`, and the contract on the buffer; the longest text fills
/// `TEXT_LEN` exactly.
fn dec_text_chk<const D: u32>() {
    for &r in &singles(D as u64 + 0x7E87) {
        let x = Dec32::<D>::from_raw(r);
        let want = text_of(r as i128, D);
        assert_eq!(x.to_string(), want);
        check_text(&want, Dec32::<D>::TEXT_LEN, |buf| x.checked_text(buf));
    }
    let longest = text_of(i32::MIN as i128, D);
    assert_eq!(longest.len(), Dec32::<D>::TEXT_LEN, "D={D}");
}
/// The same for a `Dec64<D>`.
fn dec64_text_chk<const D: u32>() {
    for &r in &grid64(D as u64 + 0x7E88) {
        let x = Dec64::<D>::from_raw(r);
        let want = text_of(r as i128, D);
        assert_eq!(x.to_string(), want);
        check_text(&want, Dec64::<D>::TEXT_LEN, |buf| x.checked_text(buf));
    }
    let longest = text_of(i64::MIN as i128, D);
    assert_eq!(longest.len(), Dec64::<D>::TEXT_LEN, "D={D}");
}
/// The same for the text of an `Fx32<F>` rounded to `DIGITS` digits; the
/// longest text of all is that of the least `Fx32<0>`.
fn fx_text_chk<const DIGITS: u32, const F: u32>() {
    for m in [Rounding::Floor, Rounding::NearestTiesEven] {
        for &r in &singles(DIGITS as u64 * 73 + F as u64 + 0x7E89) {
            let shown = Fx32::<F>::from_raw(r).display::<DIGITS>(m);
            let want = text_of(shown.scaled() as i128, DIGITS);
            assert_eq!(shown.to_string(), want);
            check_text(&want, FxDisplay::<DIGITS>::TEXT_LEN, |buf| {
                shown.checked_text(buf)
            });
        }
    }
    if F == 0 {
        let longest = Fx32::<0>::MIN.display::<DIGITS>(Rounding::Floor);
        let mut buf = [0u8; 32];
        assert_eq!(
            longest.checked_text(&mut buf).map(<[u8]>::len),
            Some(FxDisplay::<DIGITS>::TEXT_LEN),
            "DIGITS={DIGITS}"
        );
    }
}
#[test]
fn grid_text_bytes() {
    each!(dec_text_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    each!(
        dec64_text_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    cross2!(
        fx_text_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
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
