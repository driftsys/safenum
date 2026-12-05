//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).

mod common;
use common::{MODES, exact_round, is_rounded_quotient, sat};
use proptest::prelude::*;
use safenum::{Dec, Fx, Rounding, div_round, sat_i32};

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
    ]
}

macro_rules! conversions {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn to_fx(r in raw(), m in mode()) {
                    let got: Fx<$f> = Dec::<$d>::from_raw(r).to_fx(m);
                    let want = sat(exact_round((r as i128) << $f, 10i128.pow($d), m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn to_dec(r in raw(), m in mode()) {
                    let got: Dec<$d> = Fx::<$f>::from_raw(r).to_dec(m);
                    let want = sat(exact_round((r as i128) * 10i128.pow($d), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn to_fx_monotonic(a in raw(), b in raw(), m in mode()) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    let x: Fx<$f> = Dec::<$d>::from_raw(lo).to_fx(m);
                    let y: Fx<$f> = Dec::<$d>::from_raw(hi).to_fx(m);
                    prop_assert!(x <= y);
                }

                #[test]
                fn mul(a in raw(), b in raw(), m in mode()) {
                    let got = Fx::<$f>::from_raw(a).saturating_mul(Fx::from_raw(b), m);
                    let want = sat(exact_round((a as i128) * (b as i128), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn div(a in raw(), b in raw(), m in mode()) {
                    let got = Fx::<$f>::from_raw(a).checked_div(Fx::from_raw(b), m);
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
                fn round_to_int(r in raw(), m in mode()) {
                    let got = Dec::<$d>::from_raw(r).round_to_int(m);
                    prop_assert_eq!(got as i128, exact_round(r as i128, 10i128.pow($d), m));
                }
            }
        }
    };
}

// The working pair of the technote, the general default, and the extremes
// of the allowed parameter ranges.
conversions!(dec2_fx24, 2, 24);
conversions!(dec2_fx16, 2, 16);
conversions!(dec3_fx8, 3, 8);
conversions!(dec0_fx0, 0, 0);
conversions!(dec9_fx30, 9, 30);

proptest! {
    #[test]
    fn div_round_matches_spec(n in any::<i64>(), d in any::<i64>(), m in mode()) {
        match div_round(n, d, m) {
            Some(q) => prop_assert!(is_rounded_quotient(n as i128, d as i128, m, q as i128)),
            None => prop_assert!(d == 0 || (d < 0 && (n == i64::MIN || d == i64::MIN))),
        }
    }

    #[test]
    fn div_round_small_divisors(n in any::<i64>(), d in -1000i64..1000, m in mode()) {
        if let Some(q) = div_round(n, d, m) {
            prop_assert!(is_rounded_quotient(n as i128, d as i128, m, q as i128));
        }
    }

    #[test]
    fn sat_i32_clamps(x in any::<i64>()) {
        prop_assert_eq!(sat_i32(x) as i128, sat(x as i128));
    }

    #[test]
    fn dec_add_sub(a in raw(), b in raw()) {
        let (x, y) = (Dec::<2>::from_raw(a), Dec::<2>::from_raw(b));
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
        let (x, y) = (Fx::<16>::from_raw(a), Fx::<16>::from_raw(b));
        let sum = a as i128 + b as i128;
        let diff = a as i128 - b as i128;
        prop_assert_eq!(x.checked_add(y).map(|v| v.raw() as i128), (sum == sat(sum)).then_some(sum));
        prop_assert_eq!(x.checked_sub(y).map(|v| v.raw() as i128), (diff == sat(diff)).then_some(diff));
        prop_assert_eq!(x.saturating_add(y).raw() as i128, sat(sum));
        prop_assert_eq!(x.saturating_sub(y).raw() as i128, sat(diff));
    }
}

#[test]
fn dec_neg_abs_min() {
    assert_eq!(Dec::<2>::MIN.checked_neg(), None);
    assert_eq!(Dec::<2>::MIN.checked_abs(), None);
    assert_eq!(Dec::<2>::from_raw(-5).checked_abs(), Some(Dec::from_raw(5)));
    assert_eq!(Dec::<2>::from_raw(5).checked_neg(), Some(Dec::from_raw(-5)));
}
