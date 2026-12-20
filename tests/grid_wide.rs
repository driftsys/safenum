//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the arithmetic, the conversions, the roots and interpolation of the 64-bit types.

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
use big::Big;
use faithful::{check_exp_wide, check_faithful_wide};
use safenum::{Dec64, Fx64, Rounding};
use shared::*;
use wide::{FAR, U256, round_256, sqrt_ref_256};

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
        assert_eq!(format!("{x:?}"), format!("Fx64<{F}>(raw {a})"));
        assert_eq!(format!("{x:#?}"), format!("Fx64<{F}>(\n    raw {a},\n)"));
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
        assert_eq!(format!("{x:?}"), format!("Dec64<{D}>({shown})"));
        assert_eq!(format!("{x:#?}"), format!("Dec64<{D}>(\n    {shown},\n)"));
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
