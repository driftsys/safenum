//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the square root, the reciprocal, the hypotenuse and interpolation on the 32-bit types.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::{exact_round, fit, is_rounded_sqrt};
use proptest::prelude::*;
use safenum::{Dec32, Fx32, Rounding};
use strategy::*;

macro_rules! recip_hypot {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn fx_recip(r in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_recip(m).map(|x| x.raw() as i128);
                    let want = if r == 0 { None } else { fit(exact_round(1i128 << (2 * $f), r as i128, m)) };
                    prop_assert_eq!(got, want);
                }

                #[test]
                fn dec_recip(r in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_recip(m).map(|x| x.raw() as i128);
                    let want = if r == 0 { None } else { fit(exact_round(10i128.pow(2 * $d), r as i128, m)) };
                    prop_assert_eq!(got, want);
                }

                #[test]
                fn hypot(a in raw(), b in raw(), m in mode()) {
                    let n = (a as i128 * a as i128 + b as i128 * b as i128) as u128;
                    let fx = Fx32::<$f>::from_raw(a).checked_hypot(Fx32::from_raw(b), m).map(|x| x.raw());
                    let dec = Dec32::<$d>::from_raw(a).checked_hypot(Dec32::from_raw(b), m).map(|x| x.raw());
                    prop_assert_eq!(fx, dec);
                    match fx {
                        Some(r) => prop_assert!(r >= 0 && is_rounded_sqrt(n, m, r as u128)),
                        // Out of range: the sum exceeds MAX^2 and MAX is not its
                        // rounded root, so the rounded root is at least 2^31.
                        None => prop_assert!(!is_rounded_sqrt(n, m, i32::MAX as u128) && n > (i32::MAX as u128).pow(2)),
                    }
                }
            }
        }
    };
}

recip_hypot!(rh_dec2_fx24, 2, 24);

recip_hypot!(rh_dec0_fx0, 0, 0);

recip_hypot!(rh_dec9_fx30, 9, 30);

recip_hypot!(rh_dec4_fx16, 4, 16);

recip_hypot!(rh_dec1_fx1, 1, 1);

/// A weight in `[0, scale]`, biased to the ends and the middle.
fn weight(scale: i32) -> impl Strategy<Value = i32> {
    prop_oneof![
        0..=scale,
        Just(0),
        Just(scale),
        Just(scale / 2),
        (0..=3i32).prop_map(move |k| (scale - k).max(0)),
    ]
}

macro_rules! lerp {
    ($name:ident, $d:literal, $f:literal, $td:literal, $tf:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn fx(a in raw(), b in raw(), t in weight(1 << $tf), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a)
                        .checked_lerp(Fx32::from_raw(b), Fx32::<$tf>::from_raw(t), m)
                        .expect("weight in range");
                    let den = 1i128 << $tf;
                    let want = exact_round(a as i128 * den + (b as i128 - a as i128) * t as i128, den, m);
                    prop_assert_eq!(got.raw() as i128, want);
                    prop_assert!(a.min(b) <= got.raw() && got.raw() <= a.max(b));
                }

                #[test]
                fn dec(a in raw(), b in raw(), t in weight(10i32.pow($td)), m in mode()) {
                    let got = Dec32::<$d>::from_raw(a)
                        .checked_lerp(Dec32::from_raw(b), Dec32::<$td>::from_raw(t), m)
                        .expect("weight in range");
                    let den = 10i128.pow($td);
                    let want = exact_round(a as i128 * den + (b as i128 - a as i128) * t as i128, den, m);
                    prop_assert_eq!(got.raw() as i128, want);
                    prop_assert!(a.min(b) <= got.raw() && got.raw() <= a.max(b));
                }

                #[test]
                fn outside(a in raw(), b in raw(), t in raw(), m in mode()) {
                    let fx = Fx32::<$f>::from_raw(a).checked_lerp(Fx32::from_raw(b), Fx32::<$tf>::from_raw(t), m);
                    prop_assert_eq!(fx.is_some(), (0..=1i64 << $tf).contains(&(t as i64)));
                    let dec = Dec32::<$d>::from_raw(a).checked_lerp(Dec32::from_raw(b), Dec32::<$td>::from_raw(t), m);
                    prop_assert_eq!(dec.is_some(), (0..=10i64.pow($td)).contains(&(t as i64)));
                }
            }
        }
    };
}

lerp!(lerp_dec2_fx24, 2, 24, 2, 24);

lerp!(lerp_dec0_fx0, 0, 0, 0, 0);

lerp!(lerp_dec9_fx30, 9, 30, 9, 30);

lerp!(lerp_dec4_fx16, 4, 16, 1, 8);

lerp!(lerp_dec1_fx8, 1, 8, 9, 30);

/// A table of up to eight strictly increasing points and an abscissa. The
/// values are arbitrary or within a few steps of each other (so that ties
/// and exact interior values occur); the abscissa is inside the table, at a
/// point, next to a point, at a midpoint, or anywhere.
fn table() -> impl Strategy<Value = (Vec<i32>, Vec<i32>, i32)> {
    (
        proptest::collection::btree_set(raw(), 1..=8),
        raw(),
        any::<bool>(),
    )
        .prop_flat_map(|(set, any_x, small)| {
            let xs: Vec<i32> = set.into_iter().collect();
            let n = xs.len();
            let (lo, hi) = (xs[0], xs[n - 1]);
            let mid = |i: usize| ((xs[i] as i64 + xs[(i + 1).min(n - 1)] as i64) / 2) as i32;
            let near: Vec<i32> = (0..n)
                .flat_map(|i| [xs[i].saturating_sub(1), xs[i].saturating_add(1), mid(i)])
                .collect();
            // proptest overflows on the range MIN..=MIN: a table of one
            // entry is its own range.
            let inside = if lo == hi {
                Just(lo).boxed()
            } else {
                (lo..=hi).boxed()
            };
            let pick = prop_oneof![
                3 => inside,
                2 => proptest::sample::select(xs.clone()),
                3 => proptest::sample::select(near),
                1 => Just(any_x),
            ];
            let y = if small {
                (-3..=3i32).boxed()
            } else {
                raw().boxed()
            };
            (Just(xs), proptest::collection::vec(y, n), pick)
        })
}

/// The reference for a table: scan for the segment, then the exact value.
fn interp_ref(xs: &[i32], ys: &[i32], x: i32, m: Rounding) -> Option<i128> {
    if x < xs[0] || x > xs[xs.len() - 1] {
        return None;
    }
    for i in 0..xs.len() {
        if xs[i] == x {
            return Some(ys[i] as i128);
        }
        if i + 1 < xs.len() && xs[i] < x && x < xs[i + 1] {
            let den = xs[i + 1] as i128 - xs[i] as i128;
            let num = ys[i] as i128 * den
                + (ys[i + 1] as i128 - ys[i] as i128) * (x as i128 - xs[i] as i128);
            return Some(exact_round(num, den, m));
        }
    }
    unreachable!("x is inside a sorted table")
}

proptest! {
    #[test]
    fn fx_interp((xs, ys, x) in table(), m in mode()) {
        let fx: Vec<Fx32<12>> = xs.iter().map(|&r| Fx32::from_raw(r)).collect();
        let fy: Vec<Fx32<20>> = ys.iter().map(|&r| Fx32::from_raw(r)).collect();
        let got = Fx32::<12>::from_raw(x).checked_interp(&fx, &fy, m);
        prop_assert_eq!(got.map(|v| v.raw() as i128), interp_ref(&xs, &ys, x, m));
    }

    #[test]
    fn dec_interp((xs, ys, x) in table(), m in mode()) {
        let dx: Vec<Dec32<1>> = xs.iter().map(|&r| Dec32::from_raw(r)).collect();
        let dy: Vec<Dec32<3>> = ys.iter().map(|&r| Dec32::from_raw(r)).collect();
        let got = Dec32::<1>::from_raw(x).checked_interp(&dx, &dy, m);
        prop_assert_eq!(got.map(|v| v.raw() as i128), interp_ref(&xs, &ys, x, m));
    }

    /// Any slices at all, sorted or not, equal lengths or not: no panic, and
    /// a result comes from entries that hold or bracket the abscissa.
    #[test]
    fn interp_never_panics(xs in proptest::collection::vec(raw(), 0..6), ys in proptest::collection::vec(raw(), 0..6), x in raw(), m in mode()) {
        let fx: Vec<Fx32<12>> = xs.iter().map(|&r| Fx32::from_raw(r)).collect();
        let fy: Vec<Fx32<20>> = ys.iter().map(|&r| Fx32::from_raw(r)).collect();
        let got = Fx32::<12>::from_raw(x).checked_interp(&fx, &fy, m);
        if xs.is_empty() || xs.len() != ys.len() {
            prop_assert_eq!(got, None);
        } else if let Some(v) = got {
            // The value of an entry at x, or between the values of two
            // adjacent entries whose points bracket x.
            let r = v.raw();
            let at_point = (0..xs.len()).any(|i| xs[i] == x && ys[i] == r);
            let bracketed = (0..xs.len() - 1).any(|i| {
                xs[i] <= x && x <= xs[i + 1] && ys[i].min(ys[i + 1]) <= r && r <= ys[i].max(ys[i + 1])
            });
            prop_assert!(at_point || bracketed);
        }
        let dx: Vec<Dec32<1>> = xs.iter().map(|&r| Dec32::from_raw(r)).collect();
        let dy: Vec<Dec32<3>> = ys.iter().map(|&r| Dec32::from_raw(r)).collect();
        let got_dec = Dec32::<1>::from_raw(x).checked_interp(&dx, &dy, m);
        prop_assert_eq!(got_dec.map(|v| v.raw()), got.map(|v| v.raw()));
    }
}

macro_rules! sqrt {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn fx(r in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_sqrt(m);
                    if r < 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let got = got.expect("non-negative").raw();
                        prop_assert!(got >= 0);
                        prop_assert!(is_rounded_sqrt((r as u128) << $f, m, got as u128));
                    }
                }

                #[test]
                fn dec(r in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_sqrt(m);
                    if r < 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let got = got.expect("non-negative").raw();
                        prop_assert!(got >= 0);
                        prop_assert!(is_rounded_sqrt(r as u128 * 10u128.pow($d), m, got as u128));
                    }
                }
            }
        }
    };
}

sqrt!(sqrt_dec2_fx24, 2, 24);

sqrt!(sqrt_dec0_fx0, 0, 0);

sqrt!(sqrt_dec9_fx30, 9, 30);

sqrt!(sqrt_dec4_fx16, 4, 16);

sqrt!(sqrt_dec1_fx1, 1, 1);
