//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the saturating forms on the four types. Each one must equal
//! its `checked_` form wherever that returns a value, the bound on the side
//! of the true result where that overflows, and `None` only where the
//! operation has no value at all.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::exact_round_wide;
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64};
use strategy::mode;

/// Mix of uniform values and values near zero and the two ends.
fn edge32() -> impl Strategy<Value = i32> {
    prop_oneof![
        any::<i32>(),
        -1000i32..1000,
        (0i32..1000).prop_map(|x| i32::MAX - x),
        (0i32..1000).prop_map(|x| i32::MIN + x),
    ]
}

/// The same for 64 bits, with the values around the 32-bit range.
fn edge64() -> impl Strategy<Value = i64> {
    prop_oneof![
        any::<i64>(),
        -1000i64..1000,
        (0i64..1000).prop_map(|x| i64::MAX - x),
        (0i64..1000).prop_map(|x| i64::MIN + x),
        (-1000i64..1000).prop_map(|x| i64::from(i32::MAX) + x),
        (-1000i64..1000).prop_map(|x| i64::from(i32::MIN) + x),
        any::<i32>().prop_map(i64::from),
    ]
}

macro_rules! saturating {
    ($name:ident, $ty:ident, $int:ty, $edge:ident, $n:literal, $up:literal, $down:literal, $scale:expr, $ratio:expr) => {
        mod $name {
            use super::*;
            type X = $ty<$n>;
            const LO: i128 = <$int>::MIN as i128;
            const HI: i128 = <$int>::MAX as i128;
            fn x(raw: $int) -> X {
                X::from_raw(raw)
            }

            proptest! {
                #[test]
                fn from_int(i in $edge()) {
                    let want = (i as i128 * $scale).clamp(LO, HI);
                    prop_assert_eq!(X::saturating_from_int(i).raw() as i128, want);
                }

                #[test]
                fn mul_int(a in $edge(), k in $edge()) {
                    let want = (a as i128 * k as i128).clamp(LO, HI);
                    prop_assert_eq!(x(a).saturating_mul_int(k).raw() as i128, want);
                }

                #[test]
                fn sum(raws in prop::collection::vec($edge(), 0..12)) {
                    let xs: Vec<X> = raws.iter().map(|&r| x(r)).collect();
                    let want = raws.iter().map(|&r| r as i128).sum::<i128>().clamp(LO, HI);
                    prop_assert_eq!(X::saturating_sum(&xs).raw() as i128, want);
                }

                #[test]
                fn rescale(a in $edge(), m in mode()) {
                    // To a finer format the value is multiplied, exactly.
                    let want = (a as i128 * $ratio).clamp(LO, HI);
                    prop_assert_eq!(x(a).saturating_rescale::<$up>(m).raw() as i128, want);
                    // To a coarser one it always fits.
                    prop_assert_eq!(Some(x(a).saturating_rescale::<$down>(m)), x(a).checked_rescale::<$down>(m));
                    prop_assert_eq!(x(a).saturating_rescale::<$n>(m), x(a));
                }

                #[test]
                fn hypot(a in $edge(), b in $edge(), m in mode()) {
                    let got = x(a).saturating_hypot(x(b), m);
                    match x(a).checked_hypot(x(b), m) {
                        Some(v) => prop_assert_eq!(got, v),
                        None => {
                            // The length is beyond the largest value.
                            let n = (a as i128).unsigned_abs().pow(2) + (b as i128).unsigned_abs().pow(2);
                            prop_assert!(n > (HI as u128).pow(2));
                            prop_assert_eq!(got, X::MAX);
                        }
                    }
                }

                #[test]
                fn exponentials(a in $edge(), m in mode()) {
                    let v = x(a);
                    let all = [
                        (v.saturating_exp(m), v.checked_exp(m)),
                        (v.saturating_exp2(m), v.checked_exp2(m)),
                        (v.saturating_exp10(m), v.checked_exp10(m)),
                    ];
                    for (sat, checked) in all {
                        match checked {
                            Some(c) => prop_assert_eq!(sat, c),
                            None => {
                                // Only a positive argument takes the result out of range.
                                prop_assert!(a > 0);
                                prop_assert_eq!(sat, X::MAX);
                            }
                        }
                        prop_assert!(sat >= X::ZERO);
                    }
                }
            }
        }
    };
}

saturating!(
    fx32_16,
    Fx32,
    i32,
    edge32,
    16,
    24,
    3,
    1i128 << 16,
    1i128 << 8
);
saturating!(fx32_0, Fx32, i32, edge32, 0, 30, 0, 1i128, 1i128 << 30);
saturating!(fx32_30, Fx32, i32, edge32, 30, 30, 7, 1i128 << 30, 1i128);
saturating!(dec32_4, Dec32, i32, edge32, 4, 6, 1, 10i128.pow(4), 100i128);
saturating!(dec32_0, Dec32, i32, edge32, 0, 9, 0, 1i128, 10i128.pow(9));
saturating!(dec32_9, Dec32, i32, edge32, 9, 9, 2, 10i128.pow(9), 1i128);
saturating!(
    fx64_16,
    Fx64,
    i64,
    edge64,
    16,
    24,
    3,
    1i128 << 16,
    1i128 << 8
);
saturating!(fx64_0, Fx64, i64, edge64, 0, 62, 0, 1i128, 1i128 << 62);
saturating!(fx64_62, Fx64, i64, edge64, 62, 62, 7, 1i128 << 62, 1i128);
saturating!(dec64_4, Dec64, i64, edge64, 4, 6, 1, 10i128.pow(4), 100i128);
saturating!(dec64_0, Dec64, i64, edge64, 0, 18, 0, 1i128, 10i128.pow(18));
saturating!(
    dec64_18,
    Dec64,
    i64,
    edge64,
    18,
    18,
    2,
    10i128.pow(18),
    1i128
);

/// A small exponent, of either sign.
fn power() -> impl Strategy<Value = i32> {
    prop_oneof![-7i32..=7, any::<i32>()]
}

macro_rules! saturating_domain {
    ($name:ident, $ty:ident, $int:ty, $edge:ident, $n:literal, $scale:expr) => {
        mod $name {
            use super::*;
            type X = $ty<$n>;
            const LO: i128 = <$int>::MIN as i128;
            const HI: i128 = <$int>::MAX as i128;
            const SCALE: i128 = $scale;
            fn x(raw: $int) -> X {
                X::from_raw(raw)
            }
            /// The bound on the side of a result of this sign.
            fn bound(negative: bool) -> X {
                if negative { X::MIN } else { X::MAX }
            }
            /// `n / d` rounded, for a divisor of either sign.
            fn rounded(n: i128, d: i128, m: safenum::Rounding) -> i128 {
                if d < 0 { exact_round_wide(-n, -d, m) } else { exact_round_wide(n, d, m) }
            }

            proptest! {
                #[test]
                fn recip(a in $edge(), m in mode()) {
                    let want = (a != 0).then(|| rounded(SCALE * SCALE, a as i128, m).clamp(LO, HI));
                    prop_assert_eq!(x(a).saturating_recip(m).map(|v| v.raw() as i128), want);
                }

                #[test]
                fn div_int(a in $edge(), k in $edge(), m in mode()) {
                    let want = (k != 0).then(|| rounded(a as i128, k as i128, m).clamp(LO, HI));
                    prop_assert_eq!(x(a).saturating_div_int(k, m).map(|v| v.raw() as i128), want);
                }

                #[test]
                fn div_euclid(a in $edge(), b in $edge()) {
                    let want = (b != 0).then(|| (a as i128).div_euclid(b as i128).clamp(LO, HI));
                    prop_assert_eq!(x(a).saturating_div_euclid(x(b)).map(|q| q as i128), want);
                }

                #[test]
                fn logarithms(a in $edge(), m in mode()) {
                    let v = x(a);
                    let all = [
                        (v.saturating_ln(m), v.checked_ln(m)),
                        (v.saturating_log2(m), v.checked_log2(m)),
                        (v.saturating_log10(m), v.checked_log10(m)),
                    ];
                    for (sat, checked) in all {
                        if a <= 0 {
                            prop_assert_eq!(sat, None);
                        } else if checked.is_some() {
                            prop_assert_eq!(sat, checked);
                        } else {
                            // Only a value below one has a logarithm out of range.
                            prop_assert!((a as i128) < SCALE);
                            prop_assert_eq!(sat, Some(X::MIN));
                        }
                    }
                }

                #[test]
                fn powi(a in $edge(), n in power(), m in mode()) {
                    let sat = x(a).saturating_powi(n, m);
                    let checked = x(a).checked_powi(n, m);
                    if a == 0 && n < 0 {
                        prop_assert_eq!(sat, None);
                    } else if checked.is_some() {
                        prop_assert_eq!(sat, checked);
                    } else {
                        prop_assert_eq!(sat, Some(bound(a < 0 && n % 2 != 0)));
                    }
                }

                #[test]
                fn pow(a in $edge(), e in $edge(), m in mode()) {
                    let sat = x(a).saturating_pow(x(e), m);
                    let checked = x(a).checked_pow(x(e), m);
                    let whole = e as i128 % SCALE == 0;
                    if (a == 0 && e < 0) || (a < 0 && !whole) {
                        prop_assert_eq!(sat, None);
                        prop_assert_eq!(checked, None);
                    } else if checked.is_some() {
                        prop_assert_eq!(sat, checked);
                    } else {
                        let odd = (e as i128 / SCALE) % 2 != 0;
                        prop_assert_eq!(sat, Some(bound(a < 0 && odd)));
                    }
                }

                /// An integer power through `pow` is the one of `powi`.
                #[test]
                fn pow_of_a_whole_exponent(a in $edge(), n in -7i32..=7, m in mode()) {
                    if let Some(e) = X::checked_from_int(n as $int) {
                        prop_assert_eq!(x(a).saturating_pow(e, m), x(a).saturating_powi(n, m));
                    }
                }

                #[test]
                fn dot(
                    pairs in prop::collection::vec(($edge(), $edge()), 0..6),
                    extra in prop::option::of($edge()),
                    m in mode(),
                ) {
                    let xs: Vec<X> = pairs.iter().map(|p| x(p.0)).collect();
                    let mut ys: Vec<X> = pairs.iter().map(|p| x(p.1)).collect();
                    // The exact total, where it stays in the 128 bits of the reference.
                    let total = pairs.iter().try_fold(0i128, |t, p| t.checked_add(p.0 as i128 * p.1 as i128));
                    if let Some(total) = total {
                        let want = rounded(total, SCALE, m).clamp(LO, HI);
                        prop_assert_eq!(X::saturating_dot(&xs, &ys, m).map(|v| v.raw() as i128), Some(want));
                    }
                    if let Some(e) = extra {
                        ys.push(x(e));
                        prop_assert_eq!(X::saturating_dot(&xs, &ys, m), None);
                    }
                }
            }
        }
    };
}

saturating_domain!(fx32_16_domain, Fx32, i32, edge32, 16, 1i128 << 16);
saturating_domain!(fx32_0_domain, Fx32, i32, edge32, 0, 1i128);
saturating_domain!(fx32_30_domain, Fx32, i32, edge32, 30, 1i128 << 30);
saturating_domain!(dec32_4_domain, Dec32, i32, edge32, 4, 10i128.pow(4));
saturating_domain!(dec32_0_domain, Dec32, i32, edge32, 0, 1i128);
saturating_domain!(dec32_9_domain, Dec32, i32, edge32, 9, 10i128.pow(9));
saturating_domain!(fx64_16_domain, Fx64, i64, edge64, 16, 1i128 << 16);
saturating_domain!(fx64_0_domain, Fx64, i64, edge64, 0, 1i128);
saturating_domain!(fx64_62_domain, Fx64, i64, edge64, 62, 1i128 << 62);
saturating_domain!(dec64_4_domain, Dec64, i64, edge64, 4, 10i128.pow(4));
saturating_domain!(dec64_0_domain, Dec64, i64, edge64, 0, 1i128);
saturating_domain!(dec64_18_domain, Dec64, i64, edge64, 18, 10i128.pow(18));

/// The angle of a point: `Dec64` has none of this form, since every angle
/// fits each of its formats.
macro_rules! saturating_atan2 {
    ($name:ident, $ty:ident, $int:ty, $edge:ident, $n:literal) => {
        proptest! {
            #[test]
            fn $name(y in $edge(), x in $edge(), m in mode()) {
                type X = $ty<$n>;
                let (vy, vx) = (X::from_raw(y), X::from_raw(x));
                let sat = vy.saturating_atan2(vx, m);
                let checked = vy.checked_atan2(vx, m);
                if y == 0 && x == 0 {
                    prop_assert_eq!(sat, None);
                } else if checked.is_some() {
                    prop_assert_eq!(sat, checked);
                } else {
                    // The angle has the sign of the ordinate; on the
                    // horizontal axis it is pi, to the left of the origin.
                    prop_assert!(y != 0 || x < 0);
                    prop_assert_eq!(sat, Some(if y < 0 { X::MIN } else { X::MAX }));
                }
            }
        }
    };
}

saturating_atan2!(fx32_16_atan2, Fx32, i32, edge32, 16);
saturating_atan2!(fx32_30_atan2, Fx32, i32, edge32, 30);
saturating_atan2!(dec32_4_atan2, Dec32, i32, edge32, 4);
saturating_atan2!(dec32_9_atan2, Dec32, i32, edge32, 9);
saturating_atan2!(fx64_16_atan2, Fx64, i64, edge64, 16);
saturating_atan2!(fx64_62_atan2, Fx64, i64, edge64, 62);

proptest! {
    /// The 64-bit value brought back to 32 bits: the raw value, clamped.
    #[test]
    fn narrowing(w in edge64()) {
        let want = w.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        prop_assert_eq!(i64::from(Fx64::<16>::from_raw(w).saturating_to_fx32().raw()), want);
        prop_assert_eq!(i64::from(Dec64::<4>::from_raw(w).saturating_to_dec32().raw()), want);
    }
}

/// The product and the quotient of two decimals into a third format,
/// against the exact rational result clamped to the range.
macro_rules! dec32_to {
    ($name:ident, $d:literal, $d2:literal, $out:literal) => {
        mod $name {
            use super::*;
            const LO: i128 = i32::MIN as i128;
            const HI: i128 = i32::MAX as i128;

            proptest! {
                #[test]
                fn mul_to(a in edge32(), b in edge32(), m in mode()) {
                    let got: Dec32<$out> = Dec32::<$d>::from_raw(a).saturating_mul_to(Dec32::<$d2>::from_raw(b), m);
                    let exact = exact_round_wide(a as i128 * b as i128 * 10i128.pow($out), 10i128.pow($d + $d2), m);
                    prop_assert_eq!(got.raw() as i128, exact.clamp(LO, HI));
                }

                #[test]
                fn div_to(a in edge32(), b in edge32(), m in mode()) {
                    let got: Option<Dec32<$out>> =
                        Dec32::<$d>::from_raw(a).saturating_div_to(Dec32::<$d2>::from_raw(b), m);
                    let want = (b != 0).then(|| {
                        let (n, d) = (a as i128 * 10i128.pow($out + $d2), b as i128 * 10i128.pow($d));
                        let q = if d < 0 { exact_round_wide(-n, -d, m) } else { exact_round_wide(n, d, m) };
                        q.clamp(LO, HI)
                    });
                    prop_assert_eq!(got.map(|v| v.raw() as i128), want);
                }
            }
        }
    };
}

dec32_to!(dec32_to_2_3_2, 2, 3, 2);
dec32_to!(dec32_to_0_0_9, 0, 0, 9);
dec32_to!(dec32_to_9_9_0, 9, 9, 0);
dec32_to!(dec32_to_9_0_0, 9, 0, 0);
dec32_to!(dec32_to_0_9_9, 0, 9, 9);
dec32_to!(dec32_to_4_4_4, 4, 4, 4);
dec32_to!(dec32_to_2_3_0, 2, 3, 0);
dec32_to!(dec32_to_9_2_3, 9, 2, 3);

proptest! {
    /// The quotient in one format is the one into the same format.
    #[test]
    fn dec32_div(a in edge32(), b in edge32(), m in mode()) {
        let (x, y) = (Dec32::<4>::from_raw(a), Dec32::<4>::from_raw(b));
        prop_assert_eq!(x.saturating_div(y, m), x.saturating_div_to::<4, 4>(y, m));
        match x.checked_div(y, m) {
            Some(q) => prop_assert_eq!(x.saturating_div(y, m), Some(q)),
            None => prop_assert!(b == 0 || x.saturating_div(y, m).is_some()),
        }
    }
}

/// The table lookup held at its ends: inside the table it is the checked
/// lookup, outside it the first or the last value.
macro_rules! saturating_interp {
    ($name:ident, $ty:ident, $int:ty, $edge:ident) => {
        proptest! {
            #[test]
            fn $name(
                points in prop::collection::btree_set($edge(), 0..8),
                values in prop::collection::vec($edge(), 8),
                x in $edge(),
                inside in any::<prop::sample::Index>(),
                m in mode(),
            ) {
                type X = $ty<3>;
                type Y = $ty<5>;
                let xs: Vec<X> = points.iter().map(|&r| X::from_raw(r)).collect();
                let ys: Vec<Y> = values.iter().take(xs.len()).map(|&r| Y::from_raw(r)).collect();
                // The abscissa is drawn freely, or between the two ends.
                let mut tried = vec![X::from_raw(x)];
                if let (Some(&lo), Some(&hi)) = (points.first(), points.last()) {
                    let span = (hi as i128 - lo as i128 + 1) as u128;
                    tried.push(X::from_raw((lo as i128 + (inside.index(usize::MAX) as u128 % span) as i128) as $int));
                    tried.extend([X::from_raw(lo), X::from_raw(hi), X::MIN, X::MAX]);
                }
                for v in tried {
                    let got = v.saturating_interp(&xs, &ys, m);
                    match (xs.first(), xs.last()) {
                        (Some(first), Some(last)) if v < *first => {
                            prop_assert_eq!(got, ys.first().copied());
                            prop_assert_eq!(v.checked_interp(&xs, &ys, m), None);
                            let _ = last;
                        }
                        (Some(_), Some(last)) if v > *last => {
                            prop_assert_eq!(got, ys.last().copied());
                            prop_assert_eq!(v.checked_interp(&xs, &ys, m), None);
                        }
                        (Some(_), Some(_)) => {
                            prop_assert!(got.is_some());
                            prop_assert_eq!(got, v.checked_interp(&xs, &ys, m));
                        }
                        _ => prop_assert_eq!(got, None),
                    }
                    // Two lengths have no value.
                    if !ys.is_empty() {
                        prop_assert_eq!(v.saturating_interp(&xs, &ys[1..], m), None);
                    }
                }
            }
        }
    };
}

saturating_interp!(fx32_interp, Fx32, i32, edge32);
saturating_interp!(dec32_interp, Dec32, i32, edge32);
saturating_interp!(fx64_interp, Fx64, i64, edge64);
saturating_interp!(dec64_interp, Dec64, i64, edge64);
