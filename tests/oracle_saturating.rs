//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the saturating forms of the operations that only fail on an
//! overflow, on the four types. Each one must equal its `checked_` form
//! wherever that returns a value, and the bound on the side of the true
//! result elsewhere.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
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

proptest! {
    /// The 64-bit value brought back to 32 bits: the raw value, clamped.
    #[test]
    fn narrowing(w in edge64()) {
        let want = w.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        prop_assert_eq!(i64::from(Fx64::<16>::from_raw(w).saturating_to_fx32().raw()), want);
        prop_assert_eq!(i64::from(Dec64::<4>::from_raw(w).saturating_to_dec32().raw()), want);
    }
}
