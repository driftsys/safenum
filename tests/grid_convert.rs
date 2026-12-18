//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the conversions between the two bases and the changes of scale.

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
use safenum::{Dec32, Fx32, Rounding};
use shared::*;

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
