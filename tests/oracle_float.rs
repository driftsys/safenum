//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the conversions from and to floats.

#![cfg(feature = "float")]

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use proptest::prelude::*;
use safenum::{Dec32, Fx32, Rounding};
use strategy::*;

/// The float conversions (feature `float`), against exact integer checks
/// and, where one operation of the hardware is correctly rounded, against it.
#[cfg(feature = "float")]
mod float {
    use super::*;
    use common::float::{check_to_float, from_float_ref};

    /// Every bit pattern, and values where the types live: binary and
    /// decimal fractions of an `i32`, and the midpoints between them.
    fn any_f64() -> impl Strategy<Value = f64> {
        prop_oneof![
            any::<u64>().prop_map(f64::from_bits),
            (any::<i64>(), 0i32..80).prop_map(|(m, k)| m as f64 / 2f64.powi(k)),
            (raw(), 0i32..=9).prop_map(|(r, d)| r as f64 / 10f64.powi(d)),
            (raw(), 0i32..=31).prop_map(|(r, k)| (r as f64 + 0.5) / 2f64.powi(k)),
            (raw(), 0i32..=9).prop_map(|(r, d)| (r as f64 + 0.5) / 10f64.powi(d)),
        ]
    }

    fn any_f32() -> impl Strategy<Value = f32> {
        prop_oneof![
            any::<u32>().prop_map(f32::from_bits),
            (any::<i32>(), 0i32..40).prop_map(|(m, k)| m as f32 / 2f32.powi(k)),
            (-(1i32 << 24)..(1 << 24), 0i32..=24)
                .prop_map(|(r, k)| (r as f32 + 0.5) / 2f32.powi(k)),
            any_f64().prop_map(|x| x as f32),
        ]
    }

    macro_rules! floats {
        ($name:ident, $d:literal, $f:literal) => {
            mod $name {
                use super::*;
                const TEN: i128 = 10i128.pow($d);
                const TWO: i128 = 1i128 << $f;
                proptest! {
                    #[test]
                    fn dec_to_float(r in raw(), m in mode()) {
                        let x = Dec32::<$d>::from_raw(r);
                        check_to_float(x.to_f64(m), r as i128, TEN, m, "Dec32 to f64");
                        check_to_float(x.to_f32(m), r as i128, TEN, m, "Dec32 to f32");
                        // One correctly rounded division of two exact floats.
                        let native = r as f64 / 10f64.powi($d);
                        prop_assert_eq!(x.to_f64(Rounding::NearestTiesEven).to_bits(), (native + 0.0).to_bits());
                    }

                    #[test]
                    fn fx_to_float(r in raw(), m in mode()) {
                        let x = Fx32::<$f>::from_raw(r);
                        // Exact: a division by a power of two.
                        let native = r as f64 / 2f64.powi($f);
                        prop_assert_eq!(x.to_f64().to_bits(), native.to_bits());
                        check_to_float(x.to_f32(m), r as i128, TWO, m, "Fx32 to f32");
                        // One rounding of an exact f64.
                        prop_assert_eq!(x.to_f32(Rounding::NearestTiesEven).to_bits(), (native as f32).to_bits());
                    }

                    #[test]
                    fn dec_from_float(x in any_f64(), y in any_f32(), m in mode()) {
                        prop_assert_eq!(
                            Dec32::<$d>::checked_from_f64(x, m).map(|v| v.raw()),
                            from_float_ref(x, TEN, m)
                        );
                        prop_assert_eq!(
                            Dec32::<$d>::checked_from_f32(y, m).map(|v| v.raw()),
                            from_float_ref(y as f64, TEN, m)
                        );
                    }

                    #[test]
                    fn fx_from_float(x in any_f64(), y in any_f32(), m in mode()) {
                        prop_assert_eq!(
                            Fx32::<$f>::checked_from_f64(x, m).map(|v| v.raw()),
                            from_float_ref(x, TWO, m)
                        );
                        prop_assert_eq!(
                            Fx32::<$f>::checked_from_f32(y, m).map(|v| v.raw()),
                            from_float_ref(y as f64, TWO, m)
                        );
                    }

                    /// A value survives the trip through an `f64`: exactly
                    /// for a binary one, in every nearest mode for a decimal.
                    #[test]
                    fn round_trip(r in raw(), m in mode()) {
                        let x = Fx32::<$f>::from_raw(r);
                        prop_assert_eq!(Fx32::<$f>::checked_from_f64(x.to_f64(), m), Some(x));
                        let d = Dec32::<$d>::from_raw(r);
                        for near in [Rounding::NearestTiesAway, Rounding::NearestTiesEven, Rounding::NearestTiesUp] {
                            prop_assert_eq!(Dec32::<$d>::checked_from_f64(d.to_f64(m), near), Some(d));
                        }
                    }
                }
            }
        };
    }

    floats!(d2_f24, 2, 24);
    floats!(d0_f0, 0, 0);
    floats!(d9_f30, 9, 30);
    floats!(d4_f16, 4, 16);
}
