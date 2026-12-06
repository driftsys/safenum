//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).

mod common;
use common::big::{Base, exp_ref, log_ref};
use common::faithful::{
    check_faithful, check_faithful_signed, check_pow, check_powi, exp_window, log_eta,
};
use common::{
    MODES, exact_round, exact_round_wide, fit, fit64, is_rounded_quotient,
    is_rounded_quotient_wide, is_rounded_sqrt, parse_ref, parse_ref64, sat, sat64,
};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, Rounding, div_round};

fn mode() -> impl Strategy<Value = Rounding> {
    prop::sample::select(MODES.to_vec())
}

/// Mix of uniform values and values near the edges.
fn raw() -> impl Strategy<Value = i32> {
    prop_oneof![
        any::<i32>(),
        -1000i32..1000,
        (0i32..1000).prop_map(|x| i32::MAX - x),
        (0i32..1000).prop_map(|x| i32::MIN + x),
        // Around the saturation edge of the working pair Dec32<2> -> Fx32<24>.
        (-3i32..=3).prop_map(|x| 12_800 + x),
        (-3i32..=3).prop_map(|x| -12_800 + x),
    ]
}

macro_rules! conversions {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn to_fx(r in raw(), m in mode()) {
                    let got: Fx32<$f> = Dec32::<$d>::from_raw(r).saturating_to_fx(m);
                    let want = sat(exact_round((r as i128) << $f, 10i128.pow($d), m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn to_dec(r in raw(), m in mode()) {
                    let got: Dec32<$d> = Fx32::<$f>::from_raw(r).saturating_to_dec(m);
                    let want = sat(exact_round((r as i128) * 10i128.pow($d), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn checked_to_fx(r in raw(), m in mode()) {
                    let got: Option<Fx32<$f>> = Dec32::<$d>::from_raw(r).checked_to_fx(m);
                    let want = exact_round((r as i128) << $f, 10i128.pow($d), m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
                }

                #[test]
                fn checked_to_dec(r in raw(), m in mode()) {
                    let got: Option<Dec32<$d>> = Fx32::<$f>::from_raw(r).checked_to_dec(m);
                    let want = exact_round((r as i128) * 10i128.pow($d), 1i128 << $f, m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
                }

                #[test]
                fn fx_mul_int(r in raw(), k in raw()) {
                    let got = Fx32::<$f>::from_raw(r).checked_mul_int(k).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, fit((r as i128) * (k as i128)));
                }

                #[test]
                fn fx_div_int(r in raw(), k in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_div_int(k, m).map(|v| v.raw() as i128);
                    if k == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        prop_assert_eq!(got, fit(exact_round(r as i128, k as i128, m)));
                    }
                }

                #[test]
                fn parse_display(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(x.to_string().parse(), Ok(x));
                    prop_assert_eq!(Dec32::<$d>::parse(&x.to_string()), Ok(x));
                }

                #[test]
                fn to_fx_monotonic(a in raw(), b in raw(), m in mode()) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    let x: Fx32<$f> = Dec32::<$d>::from_raw(lo).saturating_to_fx(m);
                    let y: Fx32<$f> = Dec32::<$d>::from_raw(hi).saturating_to_fx(m);
                    prop_assert!(x <= y);
                }

                #[test]
                fn mul(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).saturating_mul(Fx32::from_raw(b), m);
                    let want = sat(exact_round((a as i128) * (b as i128), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn checked_mul(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).checked_mul(Fx32::from_raw(b), m);
                    let want = exact_round((a as i128) * (b as i128), 1i128 << $f, m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), (want == sat(want)).then_some(want));
                }

                #[test]
                fn fx_from_int(i in raw()) {
                    let want = (i as i128) << $f;
                    let got = Fx32::<$f>::checked_from_int(i).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn fx_round_to_int(r in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).round_to_int(m);
                    prop_assert_eq!(got as i128, exact_round(r as i128, 1i128 << $f, m));
                }

                #[test]
                fn div(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).checked_div(Fx32::from_raw(b), m);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let want = exact_round((a as i128) << $f, b as i128, m);
                        if want == sat(want) {
                            prop_assert_eq!(got.map(|x| x.raw() as i128), Some(want));
                        } else {
                            prop_assert_eq!(got, None);
                        }
                    }
                }

                #[test]
                fn from_int(i in raw()) {
                    let want = (i as i128) * 10i128.pow($d);
                    let got = Dec32::<$d>::checked_from_int(i).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn mul_int(r in raw(), k in raw()) {
                    let want = (r as i128) * (k as i128);
                    let got = Dec32::<$d>::from_raw(r).checked_mul_int(k).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn div_int(r in raw(), k in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_div_int(k, m).map(|v| v.raw() as i128);
                    if k == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let want = exact_round(r as i128, k as i128, m);
                        prop_assert_eq!(got, (want == sat(want)).then_some(want));
                    }
                }

                #[test]
                fn display(r in raw()) {
                    let text = Dec32::<$d>::from_raw(r).to_string();
                    // Independent check: removing the point gives the raw
                    // integer back, and the point sits D digits from the end.
                    let digits: String = text.chars().filter(|c| *c != '.').collect();
                    prop_assert_eq!(digits.parse::<i128>().ok(), Some(r as i128));
                    match text.find('.') {
                        Some(i) => {
                            prop_assert_eq!(text.len() - i - 1, $d as usize);
                            prop_assert!(i > usize::from(r < 0), "an integer digit precedes the point");
                        }
                        None => prop_assert_eq!($d, 0),
                    }
                    prop_assert_eq!(text.starts_with('-'), r < 0);
                }

                #[test]
                fn round_to_int(r in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).round_to_int(m);
                    prop_assert_eq!(got as i128, exact_round(r as i128, 10i128.pow($d), m));
                }
            }
        }
    };
}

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
            let pick = prop_oneof![
                3 => lo..=hi,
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

// The working pair (Dec32<2>, Fx32<24>), the general default, and the extremes
// of the allowed parameter ranges.
conversions!(dec2_fx24, 2, 24);
conversions!(dec2_fx16, 2, 16);
conversions!(dec3_fx8, 3, 8);
conversions!(dec0_fx0, 0, 0);
conversions!(dec9_fx30, 9, 30);

macro_rules! rescale {
    ($name:ident, $from:literal, $to:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let got: Option<Dec32<$to>> = Dec32::<$from>::from_raw(r).checked_rescale(m);
                let got = got.map(|v| v.raw() as i128);
                let (from, to): (u32, u32) = ($from, $to);
                let want = if to >= from {
                    (r as i128) * 10i128.pow(to - from)
                } else {
                    exact_round(r as i128, 10i128.pow(from - to), m)
                };
                prop_assert_eq!(got, (want == sat(want)).then_some(want));
            }
        }
    };
}

rescale!(rescale_2_to_2, 2u32, 2u32);
rescale!(rescale_2_to_4, 2u32, 4u32);
rescale!(rescale_4_to_2, 4u32, 2u32);
rescale!(rescale_0_to_9, 0u32, 9u32);
rescale!(rescale_9_to_0, 9u32, 0u32);
rescale!(rescale_3_to_1, 3u32, 1u32);

macro_rules! fx_rescale {
    ($name:ident, $from:literal, $to:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let got: Option<Fx32<$to>> = Fx32::<$from>::from_raw(r).checked_rescale(m);
                let got = got.map(|v| v.raw() as i128);
                let (from, to): (u32, u32) = ($from, $to);
                let want = if to >= from {
                    (r as i128) << (to - from)
                } else {
                    exact_round(r as i128, 1i128 << (from - to), m)
                };
                prop_assert_eq!(got, (want == sat(want)).then_some(want));
            }
        }
    };
}

fx_rescale!(fx_rescale_16_to_16, 16u32, 16u32);
fx_rescale!(fx_rescale_16_to_24, 16u32, 24u32);
fx_rescale!(fx_rescale_24_to_16, 24u32, 16u32);
fx_rescale!(fx_rescale_0_to_30, 0u32, 30u32);
fx_rescale!(fx_rescale_30_to_0, 30u32, 0u32);
fx_rescale!(fx_rescale_1_to_0, 1u32, 0u32);

macro_rules! mul_to {
    ($name:ident, $f:literal, $g:literal, $out:literal) => {
        proptest! {
            #[test]
            fn $name(a in raw(), b in raw(), m in mode()) {
                let got: Fx32<$out> = Fx32::<$f>::from_raw(a).saturating_mul_to(Fx32::<$g>::from_raw(b), m);
                let prod = (a as i128) * (b as i128);
                let (bits, out): (u32, u32) = ($f + $g, $out);
                let want = if out <= bits {
                    exact_round(prod, 1i128 << (bits - out), m)
                } else {
                    prod << (out - bits)
                };
                prop_assert_eq!(got.raw() as i128, sat(want));
                let got: Option<Fx32<$out>> = Fx32::<$f>::from_raw(a).checked_mul_to(Fx32::<$g>::from_raw(b), m);
                prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
            }
        }
    };
}

mul_to!(mul_to_16_24_16, 16u32, 24u32, 16u32);
mul_to!(mul_to_16_24_24, 16u32, 24u32, 24u32);
mul_to!(mul_to_24_24_24, 24u32, 24u32, 24u32);
mul_to!(mul_to_0_0_30, 0u32, 0u32, 30u32);
mul_to!(mul_to_30_30_0, 30u32, 30u32, 0u32);
mul_to!(mul_to_30_30_30, 30u32, 30u32, 30u32);
mul_to!(mul_to_8_4_16, 8u32, 4u32, 16u32);
mul_to!(mul_to_0_1_0, 0u32, 1u32, 0u32);
mul_to!(mul_to_3_5_8, 3u32, 5u32, 8u32);

/// Divisors that make the quotient land near the edges as well as inside.
fn divisor() -> impl Strategy<Value = i32> {
    prop_oneof![
        raw(),
        -70_000i32..70_000,
        (0u32..31).prop_map(|k| 1i32 << k),
        (0u32..32).prop_map(|k| (-1i32) << k)
    ]
}

macro_rules! div_to {
    ($name:ident, $f:literal, $g:literal, $out:literal) => {
        proptest! {
            #[test]
            fn $name(a in raw(), b in divisor(), m in mode()) {
                let got: Option<Fx32<$out>> = Fx32::<$f>::from_raw(a).checked_div_to(Fx32::<$g>::from_raw(b), m);
                let got = got.map(|x| x.raw() as i128);
                if b == 0 {
                    prop_assert_eq!(got, None);
                } else {
                    // (a / 2^f) / (b / 2^g) * 2^out = a * 2^(g + out) / (b * 2^f)
                    let (f, up): (u32, u32) = ($f, $g + $out);
                    let want = exact_round((a as i128) << up, (b as i128) << f, m);
                    prop_assert_eq!(got, fit(want));
                }
                // The clamped quotient: the same value, or the end beyond
                // which it lies.
                let clamped: Option<Fx32<$out>> = Fx32::<$f>::from_raw(a).saturating_div_to(Fx32::<$g>::from_raw(b), m);
                if b == 0 {
                    prop_assert_eq!(clamped, None);
                } else {
                    let (f, up): (u32, u32) = ($f, $g + $out);
                    let want = exact_round((a as i128) << up, (b as i128) << f, m);
                    prop_assert_eq!(clamped.map(|x| x.raw() as i128), Some(sat(want)));
                }
            }
        }
    };
}

div_to!(div_to_16_16_16, 16u32, 16u32, 16u32);
div_to!(div_to_24_24_24, 24u32, 24u32, 24u32);
div_to!(div_to_8_16_12, 8u32, 16u32, 12u32);
div_to!(div_to_0_0_0, 0u32, 0u32, 0u32);
div_to!(div_to_0_0_30, 0u32, 0u32, 30u32);
div_to!(div_to_0_30_30, 0u32, 30u32, 30u32);
div_to!(div_to_30_0_0, 30u32, 0u32, 0u32);
div_to!(div_to_30_30_30, 30u32, 30u32, 30u32);
div_to!(div_to_30_1_0, 30u32, 1u32, 0u32);
div_to!(div_to_24_16_8, 24u32, 16u32, 8u32);

macro_rules! dec_mul_to {
    ($name:ident, $d:literal, $d2:literal, $out:literal) => {
        proptest! {
            #[test]
            fn $name(a in raw(), b in raw(), m in mode()) {
                let got: Option<Dec32<$out>> = Dec32::<$d>::from_raw(a).checked_mul_to(Dec32::<$d2>::from_raw(b), m);
                let prod = (a as i128) * (b as i128);
                let (digits, out): (u32, u32) = ($d + $d2, $out);
                let want = if out <= digits {
                    exact_round(prod, 10i128.pow(digits - out), m)
                } else {
                    prod * 10i128.pow(out - digits)
                };
                prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
            }
        }
    };
}

dec_mul_to!(dec_mul_to_2_2_2, 2u32, 2u32, 2u32);
dec_mul_to!(dec_mul_to_2_3_2, 2u32, 3u32, 2u32);
dec_mul_to!(dec_mul_to_2_2_4, 2u32, 2u32, 4u32);
dec_mul_to!(dec_mul_to_0_0_0, 0u32, 0u32, 0u32);
dec_mul_to!(dec_mul_to_0_0_9, 0u32, 0u32, 9u32);
dec_mul_to!(dec_mul_to_9_9_0, 9u32, 9u32, 0u32);
dec_mul_to!(dec_mul_to_9_9_9, 9u32, 9u32, 9u32);
dec_mul_to!(dec_mul_to_1_2_6, 1u32, 2u32, 6u32);
dec_mul_to!(dec_mul_to_4_4_3, 4u32, 4u32, 3u32);

macro_rules! dec_div_to {
    ($name:ident, $d:literal, $d2:literal, $out:literal) => {
        proptest! {
            #[test]
            fn $name(a in raw(), b in divisor(), m in mode()) {
                let got: Option<Dec32<$out>> = Dec32::<$d>::from_raw(a).checked_div_to(Dec32::<$d2>::from_raw(b), m);
                let got = got.map(|x| x.raw() as i128);
                if b == 0 {
                    prop_assert_eq!(got, None);
                } else {
                    // (a / 10^d) / (b / 10^d2) * 10^out = a * 10^(d2 + out) / (b * 10^d)
                    let (d, up): (u32, u32) = ($d, $d2 + $out);
                    let want = exact_round((a as i128) * 10i128.pow(up), (b as i128) * 10i128.pow(d), m);
                    prop_assert_eq!(got, fit(want));
                }
            }
        }
    };
}

dec_div_to!(dec_div_to_2_2_2, 2u32, 2u32, 2u32);
dec_div_to!(dec_div_to_1_2_3, 1u32, 2u32, 3u32);
dec_div_to!(dec_div_to_0_0_0, 0u32, 0u32, 0u32);
dec_div_to!(dec_div_to_0_0_9, 0u32, 0u32, 9u32);
dec_div_to!(dec_div_to_0_9_9, 0u32, 9u32, 9u32);
dec_div_to!(dec_div_to_9_0_0, 9u32, 0u32, 0u32);
dec_div_to!(dec_div_to_9_9_9, 9u32, 9u32, 9u32);
dec_div_to!(dec_div_to_9_1_0, 9u32, 1u32, 0u32);
dec_div_to!(dec_div_to_4_2_6, 4u32, 2u32, 6u32);

/// Same format in and out, for both types: the two-argument forms.
macro_rules! div_same {
    ($name:ident, $f:literal, $d:literal) => {
        proptest! {
            #[test]
            fn $name(a in raw(), b in divisor(), m in mode()) {
                let (x, y) = (Fx32::<$f>::from_raw(a), Fx32::<$f>::from_raw(b));
                let want = (b != 0).then(|| exact_round((a as i128) << $f, b as i128, m));
                prop_assert_eq!(x.checked_div(y, m).map(|v| v.raw() as i128), want.and_then(fit));
                prop_assert_eq!(x.saturating_div(y, m).map(|v| v.raw() as i128), want.map(sat));
                let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d>::from_raw(b));
                let want = (b != 0).then(|| exact_round((a as i128) * 10i128.pow($d), b as i128, m));
                prop_assert_eq!(x.checked_div(y, m).map(|v| v.raw() as i128), want.and_then(fit));
            }
        }
    };
}

div_same!(div_same_0_0, 0u32, 0u32);
div_same!(div_same_16_2, 16u32, 2u32);
div_same!(div_same_24_4, 24u32, 4u32);
div_same!(div_same_30_9, 30u32, 9u32);

macro_rules! parse {
    ($name:ident, $d:literal) => {
        proptest! {
            #[test]
            fn $name(text in prop_oneof![
                // Mostly well formed, sometimes too long or out of range.
                "-?[0-9]{1,12}(\\.[0-9]{0,11})?",
                // Around the range limits of every format.
                "-?0{0,3}214748[0-9]{0,5}(\\.[0-9]{0,10})?",
                // Anything made of the alphabet, mostly malformed.
                "[-+0-9. e]{0,8}",
            ]) {
                let got = Dec32::<$d>::parse(&text).map(|x| x.raw() as i128);
                prop_assert_eq!(got, parse_ref(&text, $d), "{:?}", text);
                prop_assert_eq!(text.parse::<Dec32<$d>>().map(|x| x.raw() as i128), got);
            }
        }
    };
}

parse!(parse_0, 0u32);
parse!(parse_2, 2u32);
parse!(parse_4, 4u32);
parse!(parse_9, 9u32);

proptest! {
    #[test]
    fn div_round_matches_spec(n in any::<i64>(), d in any::<i64>(), m in mode()) {
        match div_round(n, d, m) {
            Some(q) => prop_assert!(is_rounded_quotient(n as i128, d as i128, m, q as i128)),
            None => prop_assert!(d == 0 || (n == i64::MIN && d == -1)),
        }
    }

    #[test]
    fn div_round_small_divisors(n in any::<i64>(), d in -1000i64..1000, m in mode()) {
        match div_round(n, d, m) {
            Some(q) => prop_assert!(is_rounded_quotient(n as i128, d as i128, m, q as i128)),
            None => prop_assert!(d == 0 || (n == i64::MIN && d == -1)),
        }
    }

    /// Operands at the edges of i64, where the old kernel gave up.
    #[test]
    fn div_round_edges(a in 0i64..1000, b in 0i64..1000, sn in any::<bool>(), sd in any::<bool>(), m in mode()) {
        let n = if sn { i64::MIN + a } else { i64::MAX - a };
        for d in [if sd { i64::MIN + b } else { i64::MAX - b }, -1 - b, 1 + b] {
            match div_round(n, d, m) {
                Some(q) => prop_assert!(is_rounded_quotient(n as i128, d as i128, m, q as i128)),
                None => prop_assert!(n == i64::MIN && d == -1),
            }
        }
    }

    #[test]
    fn dec_add_sub(a in raw(), b in raw()) {
        let (x, y) = (Dec32::<2>::from_raw(a), Dec32::<2>::from_raw(b));
        let sum = a as i128 + b as i128;
        let diff = a as i128 - b as i128;
        prop_assert_eq!(x.checked_add(y).map(|v| v.raw() as i128), (sum == sat(sum)).then_some(sum));
        prop_assert_eq!(x.checked_sub(y).map(|v| v.raw() as i128), (diff == sat(diff)).then_some(diff));
        prop_assert_eq!(x.saturating_add(y).raw() as i128, sat(sum));
        prop_assert_eq!(x.saturating_sub(y).raw() as i128, sat(diff));
        prop_assert_eq!(x.cmp(&y), a.cmp(&b));
    }

    #[test]
    fn fx_add_sub(a in raw(), b in raw()) {
        let (x, y) = (Fx32::<16>::from_raw(a), Fx32::<16>::from_raw(b));
        let sum = a as i128 + b as i128;
        let diff = a as i128 - b as i128;
        prop_assert_eq!(x.checked_add(y).map(|v| v.raw() as i128), (sum == sat(sum)).then_some(sum));
        prop_assert_eq!(x.checked_sub(y).map(|v| v.raw() as i128), (diff == sat(diff)).then_some(diff));
        prop_assert_eq!(x.saturating_add(y).raw() as i128, sat(sum));
        prop_assert_eq!(x.saturating_sub(y).raw() as i128, sat(diff));
        prop_assert_eq!(x.cmp(&y), a.cmp(&b));
        prop_assert_eq!(x.checked_neg().map(|v| v.raw() as i128), (a != i32::MIN).then_some(-(a as i128)));
        prop_assert_eq!(x.checked_abs().map(|v| v.raw() as i128), (a != i32::MIN).then_some((a as i128).abs()));
    }
}

/// The oracle itself, against values worked out by hand.
#[test]
fn oracle_self_test() {
    use Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};
    // (n, d, mode, the one correct quotient)
    let table = [
        (5, 2, Floor, 2),
        (5, 2, Trunc, 2),
        (5, 2, NearestTiesAway, 3),
        (5, 2, NearestTiesEven, 2),
        (7, 2, NearestTiesEven, 4),
        (-5, 2, Floor, -3),
        (-5, 2, Trunc, -2),
        (-5, 2, NearestTiesAway, -3),
        (-5, 2, NearestTiesEven, -2),
        (-7, 2, NearestTiesEven, -4),
        (5, -2, Floor, -3),
        (5, -2, Trunc, -2),
        (-5, -2, NearestTiesAway, 3),
        (7, 3, NearestTiesAway, 2),
        (8, 3, NearestTiesEven, 3),
        (-1, 3, Floor, -1),
        (-1, 3, Trunc, 0),
        (0, 7, Floor, 0),
        (5, 2, Ceil, 3),
        (-5, 2, Ceil, -2),
        (5, -2, Ceil, -2),
        (-5, -2, Ceil, 3),
        (6, 2, Ceil, 3),
        (1, 3, Ceil, 1),
        (-1, 3, Ceil, 0),
        (0, 7, Ceil, 0),
        (5, 2, NearestTiesUp, 3),
        (-5, 2, NearestTiesUp, -2),
        (5, -2, NearestTiesUp, -2),
        (-5, -2, NearestTiesUp, 3),
        (-7, 2, NearestTiesUp, -3),
        (7, 3, NearestTiesUp, 2),
        (-8, 3, NearestTiesUp, -3),
        (-7, 3, NearestTiesUp, -2),
    ];
    for (n, d, m, want) in table {
        for q in want - 2..=want + 2 {
            assert_eq!(
                is_rounded_quotient(n, d, m, q),
                q == want,
                "{n}/{d} {m:?} candidate {q}"
            );
        }
        assert_eq!(exact_round(n, d, m), want);
    }
}

#[test]
fn dec_neg_abs_min() {
    assert_eq!(Dec32::<2>::MIN.checked_neg(), None);
    assert_eq!(Dec32::<2>::MIN.checked_abs(), None);
    assert_eq!(
        Dec32::<2>::from_raw(-5).checked_abs(),
        Some(Dec32::from_raw(5))
    );
    assert_eq!(
        Dec32::<2>::from_raw(5).checked_neg(),
        Some(Dec32::from_raw(-5))
    );
}

/// Arguments of an exponential: any raw value, and values in the window
/// where the result is neither zero nor out of range.
fn exp_arg(base: Base, den: u64) -> impl Strategy<Value = i32> {
    let (lo, hi) = exp_window(base, den);
    prop_oneof![3 => lo..=hi, 1 => raw()]
}

macro_rules! exp {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_exp(r in exp_arg(Base::E, FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_exp(m).map(|x| x.raw());
                    let y = exp_ref(Base::E, r as i64, FX, FX);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }

                #[test]
                fn fx_exp2(r in exp_arg(Base::Two, FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_exp2(m).map(|x| x.raw());
                    let y = exp_ref(Base::Two, r as i64, FX, FX);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }

                #[test]
                fn fx_exp10(r in exp_arg(Base::Ten, FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_exp10(m).map(|x| x.raw());
                    let y = exp_ref(Base::Ten, r as i64, FX, FX);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp(r in exp_arg(Base::E, DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_exp(m).map(|x| x.raw());
                    let y = exp_ref(Base::E, r as i64, DEC, DEC);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp2(r in exp_arg(Base::Two, DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_exp2(m).map(|x| x.raw());
                    let y = exp_ref(Base::Two, r as i64, DEC, DEC);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp10(r in exp_arg(Base::Ten, DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_exp10(m).map(|x| x.raw());
                    let y = exp_ref(Base::Ten, r as i64, DEC, DEC);
                    prop_assert_eq!(check_faithful(got, &y, m), Ok(()));
                }
            }
        }
    };
}
exp!(exp_dec2_fx24, 2, 24);
exp!(exp_dec0_fx0, 0, 0);
exp!(exp_dec9_fx30, 9, 30);
exp!(exp_dec4_fx16, 4, 16);
exp!(exp_dec1_fx1, 1, 1);

/// Arguments of a logarithm: any positive raw value, small ones, and ones
/// around the value 1 of the format.
fn log_arg(den: u64) -> impl Strategy<Value = i32> {
    let one = den as i32;
    let span = (one / 16).max(40);
    prop_oneof![
        3 => 1..=i32::MAX,
        1 => 1..=70_000i32,
        1 => (one - span).max(1)..=one.saturating_add(span),
    ]
}

macro_rules! log {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            fn check(
                got: Option<i32>,
                base: Base,
                r: i32,
                den: u64,
                m: Rounding,
            ) -> Result<(), String> {
                let (neg, y) = log_ref(base, r as u64, den, den);
                check_faithful_signed(got, neg, &y, m, &log_eta(den))
            }
            proptest! {
                #[test]
                fn fx_ln(r in log_arg(FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_ln(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::E, r, FX, m), Ok(()));
                }

                #[test]
                fn fx_log2(r in log_arg(FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_log2(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Two, r, FX, m), Ok(()));
                }

                #[test]
                fn fx_log10(r in log_arg(FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_log10(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Ten, r, FX, m), Ok(()));
                }

                #[test]
                fn dec_ln(r in log_arg(DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_ln(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::E, r, DEC, m), Ok(()));
                }

                #[test]
                fn dec_log2(r in log_arg(DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_log2(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Two, r, DEC, m), Ok(()));
                }

                #[test]
                fn dec_log10(r in log_arg(DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_log10(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Ten, r, DEC, m), Ok(()));
                }

                #[test]
                fn non_positive(r in i32::MIN..=0, m in mode()) {
                    prop_assert_eq!(Fx32::<$f>::from_raw(r).checked_ln(m), None);
                    prop_assert_eq!(Fx32::<$f>::from_raw(r).checked_log2(m), None);
                    prop_assert_eq!(Fx32::<$f>::from_raw(r).checked_log10(m), None);
                    prop_assert_eq!(Dec32::<$d>::from_raw(r).checked_ln(m), None);
                    prop_assert_eq!(Dec32::<$d>::from_raw(r).checked_log2(m), None);
                    prop_assert_eq!(Dec32::<$d>::from_raw(r).checked_log10(m), None);
                }
            }
        }
    };
}
log!(log_dec2_fx24, 2, 24);
log!(log_dec0_fx0, 0, 0);
log!(log_dec9_fx30, 9, 30);
log!(log_dec4_fx16, 4, 16);
log!(log_dec1_fx1, 1, 1);
log!(log_dec7_fx27, 7, 27);

/// A base and an exponent for an integer power: any pair, small pairs
/// (where the result is often exact), and bases beside one with an
/// exponent large enough to move the result across the whole range.
fn powi_arg(den: u64) -> impl Strategy<Value = (i32, i32)> {
    let one = den as i64;
    let beside_one = (-3000i64..=3000, any::<u32>(), any::<bool>(), any::<bool>()).prop_map(
        move |(k, u, neg, minus)| {
            let k = if k == 0 { 1 } else { k };
            // |n ln x| up to about 22: n up to 22 * den / |k|.
            let span = (22 * one / k.abs()).clamp(1, i32::MAX as i64);
            let n = (u as i64 % (span + 1)) as i32;
            let raw = (one + k).clamp(1, i32::MAX as i64) as i32;
            // Beside minus one as well: the directed modes are mirrored.
            (if minus { -raw } else { raw }, if neg { -n } else { n })
        },
    );
    prop_oneof![
        2 => (raw(), -12i32..=12),
        2 => (-300i32..=300, -70i32..=70),
        3 => beside_one,
        1 => (raw(), any::<i32>()),
        1 => (raw(), -2000i32..=2000),
    ]
}

macro_rules! powi {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_powi((r, n) in powi_arg(FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(check_powi(got, r, n, FX, m), Ok(()));
                }

                #[test]
                fn dec_powi((r, n) in powi_arg(DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(check_powi(got, r, n, DEC, m), Ok(()));
                }

                /// A negative base gives the result of its opposite, with
                /// the sign of an odd power and the mode mirrored.
                #[test]
                fn odd_symmetry((r, n) in powi_arg(FX), m in mode()) {
                    prop_assume!(r != i32::MIN);
                    let mirror = match m {
                        Rounding::Floor => Rounding::Ceil,
                        Rounding::Ceil => Rounding::Floor,
                        other => other,
                    };
                    let pos = Fx32::<$f>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    let neg = Fx32::<$f>::from_raw(-r).checked_powi(n, mirror).map(|x| x.raw());
                    if n % 2 == 0 {
                        let same = Fx32::<$f>::from_raw(-r).checked_powi(n, m).map(|x| x.raw());
                        prop_assert_eq!(pos, same);
                    } else if !matches!(m, Rounding::NearestTiesUp) {
                        // An odd power is an odd function. (-2^31 is a
                        // value and 2^31 is not: compare where both fit.)
                        if let (Some(p), Some(q)) = (pos, neg) {
                            prop_assert_eq!(p, -q);
                        }
                    }
                }
            }
        }
    };
}
powi!(powi_dec2_fx24, 2, 24);
powi!(powi_dec0_fx0, 0, 0);
powi!(powi_dec9_fx30, 9, 30);
powi!(powi_dec4_fx16, 4, 16);
powi!(powi_dec1_fx1, 1, 1);
powi!(powi_dec7_fx27, 7, 27);

/// Arguments for the power with an exponent of the same format: any
/// positive base with a moderate exponent, any pair, bases beside one with
/// exponents that reach the whole range, and exact powers (a base
/// `(s / t)^b` with an exponent `n / b`).
fn pow_arg(den: u64) -> impl Strategy<Value = (i32, i32)> {
    let one = den as i64;
    let fit = |x: i64| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let beside_one = (-3000i64..=3000, any::<u32>(), any::<bool>()).prop_map(move |(k, u, neg)| {
        let k = if k == 0 { 1 } else { k };
        // |y ln x| up to about 22: y up to 22 * den / |k|.
        let span = (22 * one / k.abs())
            .saturating_mul(one)
            .clamp(1, i32::MAX as i64);
        let exp = (u as i64 % (span + 1)) as i32;
        (fit((one + k).max(1)), if neg { -exp } else { exp })
    });
    let exact = (1u64..=30, 1u64..=12, 0usize..6, -12i64..=12).prop_map(move |(s, t, b, n)| {
        let b = [2u32, 2, 4, 5, 8, 10][b];
        // (s / t)^b * den and n / b * den, truncated when they are not
        // exact: any pair is a valid argument.
        let raw = (s as u128).pow(b) * den as u128 / (t as u128).pow(b).max(1);
        (
            fit(raw.min(i32::MAX as u128) as i64),
            fit(n * one / b as i64),
        )
    });
    prop_oneof![
        3 => ((1i32..=i32::MAX), (-4 * one..=4 * one).prop_map(fit)),
        2 => (0i32..=300, (-3 * one..=3 * one).prop_map(fit)),
        3 => beside_one,
        2 => exact,
        1 => (raw(), any::<i32>()),
        1 => (raw(), -200i32..=200),
    ]
}

macro_rules! pow {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_pow((r, e) in pow_arg(FX), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_pow(Fx32::from_raw(e), m);
                    prop_assert_eq!(check_pow(got.map(|x| x.raw()), r, e, FX, m), Ok(()));
                }

                #[test]
                fn dec_pow((r, e) in pow_arg(DEC), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_pow(Dec32::from_raw(e), m);
                    prop_assert_eq!(check_pow(got.map(|x| x.raw()), r, e, DEC, m), Ok(()));
                }

                /// An integer exponent gives the integer power.
                #[test]
                fn integer_exponent(r in raw(), n in -40i32..=40, m in mode()) {
                    if let Some(e) = n.checked_mul(FX as i32) {
                        let x = Fx32::<$f>::from_raw(r);
                        prop_assert_eq!(x.checked_pow(Fx32::from_raw(e), m), x.checked_powi(n, m));
                    }
                    if let Some(e) = n.checked_mul(DEC as i32) {
                        let x = Dec32::<$d>::from_raw(r);
                        prop_assert_eq!(x.checked_pow(Dec32::from_raw(e), m), x.checked_powi(n, m));
                    }
                }
            }
        }
    };
}
pow!(pow_dec2_fx24, 2, 24);
pow!(pow_dec0_fx0, 0, 0);
pow!(pow_dec9_fx30, 9, 30);
pow!(pow_dec4_fx16, 4, 16);
pow!(pow_dec1_fx1, 1, 1);
pow!(pow_dec7_fx27, 7, 27);

/// Raw values of the 64-bit types: uniform, small, of 32 bits, beside the
/// ends and beside every power of two and of ten.
fn raw64() -> impl Strategy<Value = i64> {
    prop_oneof![
        any::<i64>(),
        -1000i64..1000,
        any::<i32>().prop_map(i64::from),
        (0i64..1000).prop_map(|x| i64::MAX - x),
        (0i64..1000).prop_map(|x| i64::MIN + x),
        (0u32..63, -3i64..=3, any::<bool>())
            .prop_map(|(k, o, neg)| ((1i64 << k) + o) * if neg { -1 } else { 1 }),
        (0u32..19, -3i64..=3, any::<bool>())
            .prop_map(|(k, o, neg)| (10i64.pow(k) + o) * if neg { -1 } else { 1 }),
    ]
}

/// The rounded quotient of the definition, checked both ways: the kernel's
/// candidate satisfies the definition, and it is the one the search finds.
fn round64(n: i128, d: i128, m: Rounding) -> i128 {
    let q = exact_round_wide(n, d, m);
    assert!(is_rounded_quotient_wide(n, d, m, q));
    q
}

macro_rules! fx64 {
    ($name:ident, $f:literal) => {
        mod $name {
            use super::*;
            type T = Fx64<$f>;
            const ONE: i128 = 1 << $f;
            proptest! {
                #[test]
                fn mul(a in raw64(), b in raw64(), m in mode()) {
                    let want = round64(a as i128 * b as i128, ONE, m);
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    prop_assert_eq!(x.checked_mul(y, m).map(|v| v.raw() as i128), fit64(want));
                    prop_assert_eq!(x.saturating_mul(y, m).raw() as i128, sat64(want));
                    prop_assert_eq!(x.checked_mul(y, m), y.checked_mul(x, m));
                }

                #[test]
                fn div(a in raw64(), b in raw64(), m in mode()) {
                    let got = T::from_raw(a).checked_div(T::from_raw(b), m).map(|v| v.raw() as i128);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        // The same rational over a positive divisor.
                        let (n, d) = (a as i128 * ONE, b as i128);
                        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                        prop_assert_eq!(got, fit64(round64(n, d, m)));
                    }
                }

                #[test]
                fn sums(a in raw64(), b in raw64()) {
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    let (sum, diff) = (a as i128 + b as i128, a as i128 - b as i128);
                    prop_assert_eq!(x.checked_add(y).map(|v| v.raw() as i128), fit64(sum));
                    prop_assert_eq!(x.checked_sub(y).map(|v| v.raw() as i128), fit64(diff));
                    prop_assert_eq!(x.saturating_add(y).raw() as i128, sat64(sum));
                    prop_assert_eq!(x.saturating_sub(y).raw() as i128, sat64(diff));
                    prop_assert_eq!(x.checked_neg().map(|v| v.raw() as i128), fit64(-(a as i128)));
                    prop_assert_eq!(x.checked_abs().map(|v| v.raw() as i128), fit64((a as i128).abs()));
                    prop_assert_eq!(x.cmp(&y), a.cmp(&b));
                }

                #[test]
                fn integers(a in raw64(), k in raw64(), m in mode()) {
                    let x = T::from_raw(a);
                    prop_assert_eq!(T::checked_from_int(a).map(|v| v.raw() as i128), fit64(a as i128 * ONE));
                    prop_assert_eq!(x.checked_mul_int(k).map(|v| v.raw() as i128), fit64(a as i128 * k as i128));
                    let quotient = (k != 0).then(|| {
                        let (n, d) = if k < 0 { (-(a as i128), -(k as i128)) } else { (a as i128, k as i128) };
                        round64(n, d, m)
                    });
                    prop_assert_eq!(x.checked_div_int(k, m).map(|v| v.raw() as i128), quotient.and_then(fit64));
                    prop_assert_eq!(x.round_to_int(m) as i128, round64(a as i128, ONE, m));
                }

                #[test]
                fn rescale(a in raw64(), m in mode()) {
                    let x = T::from_raw(a);
                    // To no bit, to every bit, and to itself.
                    prop_assert_eq!(
                        x.checked_rescale::<0>(m).map(|v| v.raw() as i128),
                        fit64(round64(a as i128, ONE, m))
                    );
                    prop_assert_eq!(
                        x.checked_rescale::<62>(m).map(|v| v.raw() as i128),
                        fit64((a as i128) << (62 - $f))
                    );
                    prop_assert_eq!(x.checked_rescale::<$f>(m), Some(x));
                    prop_assert_eq!(
                        x.checked_rescale::<17>(m).map(|v| v.raw() as i128),
                        fit64(round64((a as i128) << 17, ONE, m))
                    );
                }
            }
        }
    };
}

fx64!(fx64_0, 0u32);
fx64!(fx64_1, 1u32);
fx64!(fx64_17, 17u32);
fx64!(fx64_32, 32u32);
fx64!(fx64_48, 48u32);
fx64!(fx64_62, 62u32);

macro_rules! dec64 {
    ($name:ident, $d:literal) => {
        mod $name {
            use super::*;
            type T = Dec64<$d>;
            const ONE: i128 = 10i128.pow($d);
            proptest! {
                #[test]
                fn mul(a in raw64(), b in raw64(), m in mode()) {
                    let want = round64(a as i128 * b as i128, ONE, m);
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    prop_assert_eq!(x.checked_mul(y, m).map(|v| v.raw() as i128), fit64(want));
                    prop_assert_eq!(x.saturating_mul(y, m).raw() as i128, sat64(want));
                    prop_assert_eq!(x.checked_mul(y, m), y.checked_mul(x, m));
                }

                #[test]
                fn div(a in raw64(), b in raw64(), m in mode()) {
                    let got = T::from_raw(a).checked_div(T::from_raw(b), m).map(|v| v.raw() as i128);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let (n, d) = (a as i128 * ONE, b as i128);
                        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                        prop_assert_eq!(got, fit64(round64(n, d, m)));
                    }
                }

                #[test]
                fn sums(a in raw64(), b in raw64()) {
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    let (sum, diff) = (a as i128 + b as i128, a as i128 - b as i128);
                    prop_assert_eq!(x.checked_add(y).map(|v| v.raw() as i128), fit64(sum));
                    prop_assert_eq!(x.checked_sub(y).map(|v| v.raw() as i128), fit64(diff));
                    prop_assert_eq!(x.saturating_add(y).raw() as i128, sat64(sum));
                    prop_assert_eq!(x.saturating_sub(y).raw() as i128, sat64(diff));
                    prop_assert_eq!(x.checked_neg().map(|v| v.raw() as i128), fit64(-(a as i128)));
                    prop_assert_eq!(x.checked_abs().map(|v| v.raw() as i128), fit64((a as i128).abs()));
                    prop_assert_eq!(x.cmp(&y), a.cmp(&b));
                }

                #[test]
                fn integers(a in raw64(), k in raw64(), m in mode()) {
                    let x = T::from_raw(a);
                    prop_assert_eq!(T::checked_from_int(a).map(|v| v.raw() as i128), fit64(a as i128 * ONE));
                    prop_assert_eq!(x.checked_mul_int(k).map(|v| v.raw() as i128), fit64(a as i128 * k as i128));
                    let quotient = (k != 0).then(|| {
                        let (n, d) = if k < 0 { (-(a as i128), -(k as i128)) } else { (a as i128, k as i128) };
                        round64(n, d, m)
                    });
                    prop_assert_eq!(x.checked_div_int(k, m).map(|v| v.raw() as i128), quotient.and_then(fit64));
                    prop_assert_eq!(x.round_to_int(m) as i128, round64(a as i128, ONE, m));
                }

                #[test]
                fn rescale(a in raw64(), m in mode()) {
                    let x = T::from_raw(a);
                    prop_assert_eq!(
                        x.checked_rescale::<0>(m).map(|v| v.raw() as i128),
                        fit64(round64(a as i128, ONE, m))
                    );
                    prop_assert_eq!(
                        x.checked_rescale::<18>(m).map(|v| v.raw() as i128),
                        fit64(a as i128 * 10i128.pow(18 - $d))
                    );
                    prop_assert_eq!(x.checked_rescale::<$d>(m), Some(x));
                    prop_assert_eq!(
                        x.checked_rescale::<7>(m).map(|v| v.raw() as i128),
                        fit64(round64(a as i128 * 10i128.pow(7), ONE, m))
                    );
                }

                #[test]
                fn text(a in raw64()) {
                    let x = T::from_raw(a);
                    let shown = x.to_string();
                    prop_assert_eq!(T::parse(&shown), Ok(x));
                    prop_assert_eq!(parse_ref64(&shown, $d), Ok(a as i128));
                    // The shape: sign, digits, and exactly D digits after a point.
                    let body = shown.strip_prefix('-').unwrap_or(&shown);
                    prop_assert_eq!(shown.starts_with('-'), a < 0);
                    match body.split_once('.') {
                        Some((int, frac)) => {
                            prop_assert!($d > 0 && frac.len() as u32 == $d && !int.is_empty());
                            prop_assert!(int == "0" || !int.starts_with('0'));
                        }
                        None => prop_assert!($d == 0),
                    }
                }

                #[test]
                fn parse(text in prop_oneof![
                    "-?[0-9]{1,22}(\\.[0-9]{0,20})?",
                    // Around the range limits of every format.
                    "-?0{0,3}92233720368547758[0-9]{0,4}(\\.[0-9]{0,19})?",
                    "-?0{0,2}9\\.2233720368547758[0-9]{0,4}",
                    "[-+0-9. e]{0,8}",
                ]) {
                    let got = T::parse(&text).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, parse_ref64(&text, $d), "{:?}", text);
                    prop_assert_eq!(text.parse::<T>().map(|x| x.raw() as i128), got);
                }
            }
        }
    };
}

dec64!(dec64_0, 0u32);
dec64!(dec64_2, 2u32);
dec64!(dec64_9, 9u32);
dec64!(dec64_18, 18u32);

macro_rules! conv64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const TEN: i128 = 10i128.pow($d);
            const TWO: i128 = 1 << $f;
            proptest! {
                #[test]
                fn to_fx(a in raw64(), m in mode()) {
                    let want = round64(a as i128 * TWO, TEN, m);
                    let x = Dec64::<$d>::from_raw(a);
                    prop_assert_eq!(x.checked_to_fx::<$f>(m).map(|v| v.raw() as i128), fit64(want));
                    prop_assert_eq!(x.saturating_to_fx::<$f>(m).raw() as i128, sat64(want));
                }

                #[test]
                fn to_dec(a in raw64(), m in mode()) {
                    let want = round64(a as i128 * TEN, TWO, m);
                    let x = Fx64::<$f>::from_raw(a);
                    prop_assert_eq!(x.checked_to_dec::<$d>(m).map(|v| v.raw() as i128), fit64(want));
                    prop_assert_eq!(x.saturating_to_dec::<$d>(m).raw() as i128, sat64(want));
                }

                /// Both conversions keep the order, across saturation too.
                #[test]
                fn monotonic(a in raw64(), b in raw64(), m in mode()) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    prop_assert!(
                        Dec64::<$d>::from_raw(lo).saturating_to_fx::<$f>(m)
                            <= Dec64::<$d>::from_raw(hi).saturating_to_fx::<$f>(m)
                    );
                    prop_assert!(
                        Fx64::<$f>::from_raw(lo).saturating_to_dec::<$d>(m)
                            <= Fx64::<$f>::from_raw(hi).saturating_to_dec::<$d>(m)
                    );
                }
            }
        }
    };
}

conv64!(conv64_0_0, 0u32, 0u32);
conv64!(conv64_2_32, 2u32, 32u32);
conv64!(conv64_18_62, 18u32, 62u32);
conv64!(conv64_18_0, 18u32, 0u32);
conv64!(conv64_0_62, 0u32, 62u32);
conv64!(conv64_9_30, 9u32, 30u32);

proptest! {
    /// Between the 32-bit and the 64-bit types: exact, same raw value.
    #[test]
    fn narrow_and_widen(a in raw(), w in raw64()) {
        prop_assert_eq!(Fx32::<16>::from_raw(a).to_fx64().raw(), a as i64);
        prop_assert_eq!(Dec32::<4>::from_raw(a).to_dec64().raw(), a as i64);
        prop_assert_eq!(Fx32::<16>::from_raw(a).to_fx64().checked_to_fx32(), Some(Fx32::from_raw(a)));
        prop_assert_eq!(Dec32::<4>::from_raw(a).to_dec64().checked_to_dec32(), Some(Dec32::from_raw(a)));
        let fits = fit(w as i128).map(|v| v as i32);
        prop_assert_eq!(Fx64::<16>::from_raw(w).checked_to_fx32().map(|v| v.raw()), fits);
        prop_assert_eq!(Dec64::<4>::from_raw(w).checked_to_dec32().map(|v| v.raw()), fits);
    }

    /// The 128-bit reference agrees with the 64-bit one where both apply.
    #[test]
    fn wide_reference_agrees(n in any::<i64>(), d in 1i64..=i64::MAX, m in mode()) {
        prop_assert_eq!(exact_round_wide(n as i128, d as i128, m), exact_round(n as i128, d as i128, m));
    }
}

macro_rules! roundtrip64 {
    ($name:ident, $d:literal, $f:literal, $directed:literal) => {
        proptest! {
            /// The round-trip theorem on 64 bits: back to the same decimal
            /// with a nearest mode, whenever the binary value is in range
            /// and the formats satisfy the condition of the way there.
            #[test]
            fn $name(a in raw64(), there in mode(), back in mode()) {
                let x = Dec64::<$d>::from_raw(a);
                let nearest = |m: Rounding| !matches!(m, Rounding::Floor | Rounding::Ceil | Rounding::Trunc);
                if let Some(y) = x.checked_to_fx::<$f>(there) {
                    let z = y.checked_to_dec::<$d>(back).map(|v| v.raw() as i128);
                    if nearest(back) && (nearest(there) || $directed) {
                        prop_assert_eq!(z, Some(a as i128));
                    } else {
                        // A directed way back is at most one step off.
                        let off = z.map(|v| (v - a as i128).abs());
                        prop_assert!(off.is_none() || off <= Some(1), "{:?}", z);
                    }
                }
            }
        }
    };
}

// 10^3 < 2^32 and 2 * 10^3 <= 2^32; 10^9 < 2^30 but 2 * 10^9 > 2^30;
// 2 * 10^18 <= 2^62; no digit at all.
roundtrip64!(roundtrip64_3_32, 3u32, 32u32, true);
roundtrip64!(roundtrip64_9_30, 9u32, 30u32, false);
roundtrip64!(roundtrip64_18_62, 18u32, 62u32, true);
roundtrip64!(roundtrip64_18_60, 18u32, 60u32, false);
roundtrip64!(roundtrip64_0_0, 0u32, 0u32, true);
