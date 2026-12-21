//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the faithful functions of the 64-bit types.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::big::{Base, exp_ref, log_ref};
use common::faithful::{
    PowiSpec, angle_ref, check_atan2_turns_wide, check_atan2_wide, check_exp_wide, check_faithful,
    check_faithful_signed, check_faithful_wide, check_trig_turns_wide, check_trig_wide,
    exp_ref_wide, exp_window_wide, log_eta_full, log_eta_wide, pow_spec, pow_spec_wide, powi_spec,
    powi_spec_wide,
};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, Rounding};
use strategy::*;

/// Arguments of a 64-bit exponential: any raw value, and values in the
/// window where the result is neither zero nor out of range.
fn exp_arg64(base: Base, den: u64) -> impl Strategy<Value = i64> {
    let (lo, hi) = exp_window_wide(base, den);
    prop_oneof![3 => lo..=hi, 1 => raw64(), 1 => -5000i64..5000]
}

macro_rules! exp64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_exp(r in exp_arg64(Base::E, FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_exp(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::E, r, FX);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }

                #[test]
                fn fx_exp2(r in exp_arg64(Base::Two, FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_exp2(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::Two, r, FX);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }

                #[test]
                fn fx_exp10(r in exp_arg64(Base::Ten, FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_exp10(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::Ten, r, FX);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp(r in exp_arg64(Base::E, DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_exp(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::E, r, DEC);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp2(r in exp_arg64(Base::Two, DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_exp2(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::Two, r, DEC);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }

                #[test]
                fn dec_exp10(r in exp_arg64(Base::Ten, DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_exp10(m).map(|x| x.raw());
                    let y = exp_ref_wide(Base::Ten, r, DEC);
                    prop_assert_eq!(check_exp_wide(got, &y, m), Ok(()));
                }
            }
        }
    };
}

/// An exponent that fits 32 bits: any, or one near the arguments whose
/// exponential is in the range of the 32-bit format.
fn narrow_exp_arg(den: u64) -> impl Strategy<Value = i32> {
    let span = (24 * den as i64).min(i32::MAX as i64) as i32;
    prop_oneof![raw(), -span..=span, -70_000i32..70_000]
}

/// A value that fits 32 bits, through both widths. The functions are
/// faithful, not correctly rounded, so the two results are not always the
/// same integer: both are faithful to the same true value, so they are at
/// most one step apart (the 64-bit one has the smaller allowance). Where the
/// 32-bit result leaves its range, at either end, the 64-bit one is at that
/// end or beyond.
macro_rules! explog64_narrow {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            fn same(n: Option<i32>, w: Option<i64>) -> Result<(), String> {
                match (n, w) {
                    (Some(n), Some(w)) if (w - n as i64).abs() <= 1 => Ok(()),
                    (None, Some(w)) if w >= i32::MAX as i64 - 1 || w <= i32::MIN as i64 + 1 => Ok(()),
                    (None, None) => Ok(()),
                    _ => Err(format!("32 bits: {n:?}, 64 bits: {w:?}")),
                }
            }
            proptest! {
                #[test]
                fn fx(r in narrow_exp_arg(1 << $f), p in raw(), m in mode()) {
                    let (n, w) = (Fx32::<$f>::from_raw(r), Fx64::<$f>::from_raw(r as i64));
                    let raw = |x: Fx32<$f>| x.raw();
                    let wide = |x: Fx64<$f>| x.raw();
                    prop_assert_eq!(same(n.checked_exp(m).map(raw), w.checked_exp(m).map(wide)), Ok(()));
                    prop_assert_eq!(same(n.checked_exp2(m).map(raw), w.checked_exp2(m).map(wide)), Ok(()));
                    prop_assert_eq!(same(n.checked_exp10(m).map(raw), w.checked_exp10(m).map(wide)), Ok(()));
                    for r in [r, p] {
                        let (n, w) = (Fx32::<$f>::from_raw(r), Fx64::<$f>::from_raw(r as i64));
                        prop_assert_eq!(same(n.checked_ln(m).map(raw), w.checked_ln(m).map(wide)), Ok(()));
                        prop_assert_eq!(same(n.checked_log2(m).map(raw), w.checked_log2(m).map(wide)), Ok(()));
                        prop_assert_eq!(same(n.checked_log10(m).map(raw), w.checked_log10(m).map(wide)), Ok(()));
                    }
                }

                #[test]
                fn dec(r in narrow_exp_arg(10u64.pow($d)), p in raw(), m in mode()) {
                    let (n, w) = (Dec32::<$d>::from_raw(r), Dec64::<$d>::from_raw(r as i64));
                    let raw = |x: Dec32<$d>| x.raw();
                    let wide = |x: Dec64<$d>| x.raw();
                    prop_assert_eq!(same(n.checked_exp(m).map(raw), w.checked_exp(m).map(wide)), Ok(()));
                    prop_assert_eq!(same(n.checked_exp2(m).map(raw), w.checked_exp2(m).map(wide)), Ok(()));
                    prop_assert_eq!(same(n.checked_exp10(m).map(raw), w.checked_exp10(m).map(wide)), Ok(()));
                    for r in [r, p] {
                        let (n, w) = (Dec32::<$d>::from_raw(r), Dec64::<$d>::from_raw(r as i64));
                        prop_assert_eq!(same(n.checked_ln(m).map(raw), w.checked_ln(m).map(wide)), Ok(()));
                        prop_assert_eq!(same(n.checked_log2(m).map(raw), w.checked_log2(m).map(wide)), Ok(()));
                        prop_assert_eq!(same(n.checked_log10(m).map(raw), w.checked_log10(m).map(wide)), Ok(()));
                    }
                }
            }
        }
    };
}

explog64_narrow!(explog64_narrow_dec2_fx24, 2, 24);

explog64_narrow!(explog64_narrow_dec0_fx0, 0, 0);

explog64_narrow!(explog64_narrow_dec9_fx30, 9, 30);

explog64_narrow!(explog64_narrow_dec4_fx16, 4, 16);

exp64!(exp64_dec2_fx24, 2, 24);

exp64!(exp64_dec0_fx0, 0, 0);

exp64!(exp64_dec18_fx62, 18, 62);

exp64!(exp64_dec9_fx32, 9, 32);

exp64!(exp64_dec1_fx1, 1, 1);

exp64!(exp64_dec12_fx48, 12, 48);

/// Arguments of a 64-bit logarithm: any positive raw value, small ones,
/// ones of 32 bits, and ones around the value 1 of the format.
fn log_arg64(den: u64) -> impl Strategy<Value = i64> {
    let one = den as i64;
    let span = (one / 16).max(40);
    prop_oneof![
        3 => 1..=i64::MAX,
        1 => 1..=70_000i64,
        1 => 1..=i32::MAX as i64,
        1 => (one - span).max(1)..=one.saturating_add(span),
        1 => (0u32..63, -3i64..=3).prop_map(|(k, o)| ((1i64 << k) + o).max(1)),
        1 => (0u32..19, -3i64..=3).prop_map(|(k, o)| (10i64.pow(k) + o).max(1)),
    ]
}

macro_rules! log64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            fn check(
                got: Option<i64>,
                base: Base,
                r: i64,
                den: u64,
                m: Rounding,
            ) -> Result<(), String> {
                let (neg, y) = log_ref(base, r as u64, den, den);
                check_faithful_wide(got, neg, &y, m, &log_eta_wide(den))
            }
            proptest! {
                #[test]
                fn fx_ln(r in log_arg64(FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_ln(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::E, r, FX, m), Ok(()));
                }

                #[test]
                fn fx_log2(r in log_arg64(FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_log2(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Two, r, FX, m), Ok(()));
                }

                #[test]
                fn fx_log10(r in log_arg64(FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_log10(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Ten, r, FX, m), Ok(()));
                }

                #[test]
                fn dec_ln(r in log_arg64(DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_ln(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::E, r, DEC, m), Ok(()));
                }

                #[test]
                fn dec_log2(r in log_arg64(DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_log2(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Two, r, DEC, m), Ok(()));
                }

                #[test]
                fn dec_log10(r in log_arg64(DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_log10(m).map(|x| x.raw());
                    prop_assert_eq!(check(got, Base::Ten, r, DEC, m), Ok(()));
                }

                #[test]
                fn non_positive(r in i64::MIN..=0, m in mode()) {
                    prop_assert_eq!(Fx64::<$f>::from_raw(r).checked_ln(m), None);
                    prop_assert_eq!(Fx64::<$f>::from_raw(r).checked_log2(m), None);
                    prop_assert_eq!(Fx64::<$f>::from_raw(r).checked_log10(m), None);
                    prop_assert_eq!(Dec64::<$d>::from_raw(r).checked_ln(m), None);
                    prop_assert_eq!(Dec64::<$d>::from_raw(r).checked_log2(m), None);
                    prop_assert_eq!(Dec64::<$d>::from_raw(r).checked_log10(m), None);
                }
            }
        }
    };
}

log64!(log64_dec2_fx24, 2, 24);

log64!(log64_dec0_fx0, 0, 0);

log64!(log64_dec18_fx62, 18, 62);

log64!(log64_dec9_fx32, 9, 32);

log64!(log64_dec1_fx1, 1, 1);

log64!(log64_dec15_fx56, 15, 56);

/// A base and an exponent for a 64-bit integer power: any pair, small
/// pairs (where the result is often exact), bases beside one with an
/// exponent large enough to move the result across the whole range, and
/// values of the 32-bit types.
fn powi_arg64(den: u64) -> impl Strategy<Value = (i64, i32)> {
    let one = den as i128;
    let beside_one = (
        -3000i128..=3000,
        any::<u32>(),
        any::<bool>(),
        any::<bool>(),
        0u32..40,
    )
        .prop_map(move |(k, u, neg, minus, far)| {
            let k = if k == 0 { 1 } else { k } << (far.min(one.ilog2().saturating_sub(12)));
            // |n ln x| up to about 46: n up to 46 * den / |k|.
            let span = (46 * one / k.abs()).clamp(1, i32::MAX as i128);
            let n = (u as i128 % (span + 1)) as i32;
            let raw = (one + k).clamp(1, i64::MAX as i128) as i64;
            // Beside minus one as well: the directed modes are mirrored.
            (if minus { -raw } else { raw }, if neg { -n } else { n })
        });
    prop_oneof![
        2 => (raw64(), -12i32..=12),
        2 => (-300i64..=300, -130i32..=130),
        4 => beside_one,
        1 => (raw64(), any::<i32>()),
        1 => (raw64(), -2000i32..=2000),
        1 => (raw().prop_map(i64::from), -70i32..=70),
    ]
}

macro_rules! powi64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_powi((r, n) in powi_arg64(FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(powi_spec_wide(r, n as i64, FX).check(got, m), Ok(()));
                }

                #[test]
                fn dec_powi((r, n) in powi_arg64(DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(powi_spec_wide(r, n as i64, DEC).check(got, m), Ok(()));
                }

                /// A square is the product of the value by itself, rounded
                /// once, over the whole range.
                #[test]
                fn square_is_the_product(r in raw64(), (b, _) in powi_arg64(FX), m in mode()) {
                    for r in [r, b] {
                        let x = Fx64::<$f>::from_raw(r);
                        prop_assert_eq!(x.checked_powi(2, m), x.checked_mul(x, m));
                        let x = Dec64::<$d>::from_raw(r);
                        prop_assert_eq!(x.checked_powi(2, m), x.checked_mul(x, m));
                    }
                }

                /// A negative base gives the result of its opposite, with
                /// the sign of an odd power and the mode mirrored.
                #[test]
                fn odd_symmetry((r, n) in powi_arg64(FX), m in mode()) {
                    prop_assume!(r != i64::MIN);
                    let mirror = match m {
                        Rounding::Floor => Rounding::Ceil,
                        Rounding::Ceil => Rounding::Floor,
                        other => other,
                    };
                    let pos = Fx64::<$f>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    let neg = Fx64::<$f>::from_raw(-r).checked_powi(n, mirror).map(|x| x.raw());
                    if n % 2 == 0 {
                        let same = Fx64::<$f>::from_raw(-r).checked_powi(n, m).map(|x| x.raw());
                        prop_assert_eq!(pos, same);
                    } else if !matches!(m, Rounding::NearestTiesUp) {
                        // An odd power is an odd function. (-2^63 is a
                        // value and 2^63 is not: compare where both fit.)
                        if let (Some(p), Some(q)) = (pos, neg) {
                            prop_assert_eq!(p, -q);
                        }
                    }
                }
            }
        }
    };
}

powi64!(powi64_dec2_fx24, 2, 24);

powi64!(powi64_dec0_fx0, 0, 0);

powi64!(powi64_dec18_fx62, 18, 62);

powi64!(powi64_dec9_fx32, 9, 32);

powi64!(powi64_dec1_fx1, 1, 1);

powi64!(powi64_dec15_fx56, 15, 56);

/// Arguments for the 64-bit power with an exponent of the same format: any
/// positive base with a moderate exponent, any pair, bases beside one with
/// exponents that reach the whole range, and exact powers (a base
/// `(s / t)^b` with an exponent `n / b`).
fn pow_arg64(den: u64) -> impl Strategy<Value = (i64, i64)> {
    let one = den as i128;
    let fit = |x: i128| x.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    let beside_one = (-3000i128..=3000, any::<u64>(), any::<bool>(), 0u32..40).prop_map(
        move |(k, u, neg, far)| {
            let k = if k == 0 { 1 } else { k } << (far.min(one.ilog2().saturating_sub(12)));
            // |y ln x| up to about 46: y up to 46 * den / |k|.
            let span = (46 * one / k.abs())
                .saturating_mul(one)
                .clamp(1, i64::MAX as i128);
            let exp = (u as i128 % (span + 1)) as i64;
            (fit((one + k).max(1)), if neg { -exp } else { exp })
        },
    );
    let exact = (1u64..=30, 1u64..=12, 0usize..6, -12i128..=12).prop_map(move |(s, t, b, n)| {
        let b = [2u32, 2, 4, 5, 8, 10][b];
        // (s / t)^b * den and n / b * den, truncated when they are not
        // exact: any pair is a valid argument.
        let raw = (s as u128).pow(b).saturating_mul(den as u128) / (t as u128).pow(b).max(1);
        (
            fit(raw.min(i64::MAX as u128) as i128),
            fit(n * one / b as i128),
        )
    });
    prop_oneof![
        3 => ((1i64..=i64::MAX), (-4 * one..=4 * one).prop_map(fit)),
        2 => (0i64..=300, (-3 * one..=3 * one).prop_map(fit)),
        3 => beside_one,
        2 => exact,
        1 => (raw64(), any::<i64>()),
        1 => (raw64(), -200i64..=200),
        1 => ((1i64..=i32::MAX as i64), (-4 * one..=4 * one).prop_map(fit)),
    ]
}

macro_rules! pow64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_pow((r, e) in pow_arg64(FX), m in mode()) {
                    let got = Fx64::<$f>::from_raw(r).checked_pow(Fx64::from_raw(e), m);
                    prop_assert_eq!(pow_spec_wide(r, e, FX).check(got.map(|x| x.raw()), m), Ok(()));
                }

                #[test]
                fn dec_pow((r, e) in pow_arg64(DEC), m in mode()) {
                    let got = Dec64::<$d>::from_raw(r).checked_pow(Dec64::from_raw(e), m);
                    prop_assert_eq!(pow_spec_wide(r, e, DEC).check(got.map(|x| x.raw()), m), Ok(()));
                }

                /// An integer exponent gives the integer power.
                #[test]
                fn integer_exponent(r in raw64(), n in -70i32..=70, m in mode()) {
                    if let Some(e) = (n as i64).checked_mul(FX as i64) {
                        let x = Fx64::<$f>::from_raw(r);
                        prop_assert_eq!(x.checked_pow(Fx64::from_raw(e), m), x.checked_powi(n, m));
                    }
                    if let Some(e) = (n as i64).checked_mul(DEC as i64) {
                        let x = Dec64::<$d>::from_raw(r);
                        prop_assert_eq!(x.checked_pow(Dec64::from_raw(e), m), x.checked_powi(n, m));
                    }
                }
            }
        }
    };
}

pow64!(pow64_dec2_fx24, 2, 24);

pow64!(pow64_dec0_fx0, 0, 0);

pow64!(pow64_dec18_fx62, 18, 62);

pow64!(pow64_dec9_fx32, 9, 32);

pow64!(pow64_dec1_fx1, 1, 1);

pow64!(pow64_dec15_fx56, 15, 56);

/// The 64-bit powers against the 32-bit ones, on arguments of 32 bits: the
/// same result where the contract of the 32-bit power is a correct rounding
/// or a fixed case, and at most one step apart elsewhere (neither is
/// correctly rounded there, and the 64-bit one has the smaller allowance).
/// Where the 32-bit result leaves its range, the 64-bit one is at an end of
/// that range or beyond.
macro_rules! pow64_narrow {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            fn same(spec: PowiSpec, n: Option<i32>, w: Option<i64>) -> Result<(), String> {
                let exact = !matches!(spec, PowiSpec::Faithful(..));
                match (n, w) {
                    (Some(n), Some(w)) if w == n as i64 => Ok(()),
                    (Some(n), Some(w)) if !exact && (w - n as i64).abs() <= 1 => Ok(()),
                    (None, Some(w)) if exact && (w > i32::MAX as i64 || w < i32::MIN as i64) => Ok(()),
                    (None, Some(w)) if !exact && (w >= i32::MAX as i64 || w <= i32::MIN as i64) => Ok(()),
                    (None, None) => Ok(()),
                    _ => Err(format!("32 bits: {n:?}, 64 bits: {w:?}, exact: {exact}")),
                }
            }
            proptest! {
                #[test]
                fn fx_powi((r, n) in powi_arg(FX), m in mode()) {
                    let narrow = Fx32::<$f>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    let wide = Fx64::<$f>::from_raw(r as i64).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(same(powi_spec(r, n, FX), narrow, wide), Ok(()));
                }

                #[test]
                fn dec_powi((r, n) in powi_arg(DEC), m in mode()) {
                    let narrow = Dec32::<$d>::from_raw(r).checked_powi(n, m).map(|x| x.raw());
                    let wide = Dec64::<$d>::from_raw(r as i64).checked_powi(n, m).map(|x| x.raw());
                    prop_assert_eq!(same(powi_spec(r, n, DEC), narrow, wide), Ok(()));
                }

                #[test]
                fn fx_pow((r, e) in pow_arg(FX), m in mode()) {
                    let narrow = Fx32::<$f>::from_raw(r).checked_pow(Fx32::from_raw(e), m).map(|x| x.raw());
                    let wide = Fx64::<$f>::from_raw(r as i64)
                        .checked_pow(Fx64::from_raw(e as i64), m)
                        .map(|x| x.raw());
                    prop_assert_eq!(same(pow_spec(r, e, FX), narrow, wide), Ok(()));
                }

                #[test]
                fn dec_pow((r, e) in pow_arg(DEC), m in mode()) {
                    let narrow = Dec32::<$d>::from_raw(r).checked_pow(Dec32::from_raw(e), m).map(|x| x.raw());
                    let wide = Dec64::<$d>::from_raw(r as i64)
                        .checked_pow(Dec64::from_raw(e as i64), m)
                        .map(|x| x.raw());
                    prop_assert_eq!(same(pow_spec(r, e, DEC), narrow, wide), Ok(()));
                }
            }
        }
    };
}

pow64_narrow!(pow64_narrow_dec2_fx24, 2, 24);

pow64_narrow!(pow64_narrow_dec0_fx0, 0, 0);

pow64_narrow!(pow64_narrow_dec9_fx30, 9, 30);

pow64_narrow!(pow64_narrow_dec4_fx16, 4, 16);

/// Where both widths hold the argument and the result, the 64-bit function
/// returns a value the 32-bit one could have returned: they agree whenever
/// the true result is further from a rounding boundary than the bound of
/// the 32-bit function, and the 64-bit one meets the tighter bound.
mod exp_log_64_agrees_with_the_contract_of_32 {
    use super::*;
    proptest! {
        #[test]
        fn exp(r in -(40i64 << 16)..(10 << 16), m in mode()) {
            let wide = Fx64::<16>::from_raw(r).checked_exp(m).map(|x| x.raw());
            let y = exp_ref(Base::E, r, 1 << 16, 1 << 16);
            if let Some(v) = wide.and_then(|v| i32::try_from(v).ok()) {
                prop_assert_eq!(check_faithful(Some(v), &y, m), Ok(()));
            }
        }

        #[test]
        fn ln(r in 1..=i32::MAX as i64, m in mode()) {
            let wide = Dec64::<4>::from_raw(r).checked_ln(m).map(|x| x.raw());
            let (neg, y) = log_ref(Base::E, r as u64, 10_000, 10_000);
            let v = wide.and_then(|v| i32::try_from(v).ok());
            prop_assert_eq!(check_faithful_signed(v, neg, &y, m, &log_eta_full(10_000)), Ok(()));
        }
    }
}

/// Arguments for the 64-bit sine and cosine: any raw value, small ones,
/// values within a few turns, and values beside the multiples of a
/// quarter turn (to the 17 digits of the constant).
fn trig_arg64(den: u64) -> impl Strategy<Value = i64> {
    let one = den as i128;
    let fit = |x: i128| x.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    // pi / 2 = 1.5707963267948966...
    let quarter = move |k: i128| k * one * 15_707_963_267_948_966 / 10_000_000_000_000_000;
    // Quarter turns that fit in the format, a million at most.
    let turns = (i64::MAX as i128 / quarter(1).max(1)).min(1_000_000);
    let span = (8 * one).min(i64::MAX as i128);
    prop_oneof![
        3 => raw64(),
        2 => -2000i64..=2000,
        3 => (-span..=span).prop_map(fit),
        4 => (-turns..=turns, -3i128..=3).prop_map(move |(k, e)| fit(quarter(k) + e)),
    ]
}

macro_rules! trig64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_sin_cos(r in trig_arg64(FX), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    prop_assert_eq!(check_trig_wide(x.sin(m).raw(), r, FX, false, m), Ok(()));
                    prop_assert_eq!(check_trig_wide(x.cos(m).raw(), r, FX, true, m), Ok(()));
                }

                #[test]
                fn dec_sin_cos(r in trig_arg64(DEC), m in mode()) {
                    let x = Dec64::<$d>::from_raw(r);
                    prop_assert_eq!(check_trig_wide(x.sin(m).raw(), r, DEC, false, m), Ok(()));
                    prop_assert_eq!(check_trig_wide(x.cos(m).raw(), r, DEC, true, m), Ok(()));
                }

                /// The sine is odd and the cosine even: the opposite
                /// argument gives the opposite sine with the directed
                /// modes exchanged, and the same cosine.
                #[test]
                fn symmetry(r in trig_arg64(FX), m in mode()) {
                    // -2^63 has no opposite.
                    let r = r.max(-i64::MAX);
                    let (x, y) = (Fx64::<$f>::from_raw(r), Fx64::<$f>::from_raw(-r));
                    prop_assert_eq!(x.cos(m), y.cos(m));
                    prop_assert_eq!(x.sin(m).raw(), -y.sin(mirror(m)).raw());
                    let (x, y) = (Dec64::<$d>::from_raw(r), Dec64::<$d>::from_raw(-r));
                    prop_assert_eq!(x.cos(m), y.cos(m));
                    prop_assert_eq!(x.sin(m).raw(), -y.sin(mirror(m)).raw());
                }
            }
        }
    };
}

trig64!(trig64_dec2_fx24, 2, 24);

trig64!(trig64_dec0_fx0, 0, 0);

trig64!(trig64_dec18_fx62, 18, 62);

trig64!(trig64_dec9_fx32, 9, 32);

trig64!(trig64_dec1_fx1, 1, 1);

trig64!(trig64_dec15_fx48, 15, 48);

/// Arguments for the 64-bit arctangent: any raw value, the small ones, and
/// the multiples of a common factor, whose quotients repeat.
fn atan_arg64() -> impl Strategy<Value = i64> {
    prop_oneof![
        3 => raw64(),
        2 => -200i64..=200,
        2 => (-130i64..=130, 0u32..56).prop_map(|(k, s)| k << s),
        1 => (-130i64..=130, 0u32..56, -1i64..=1).prop_map(|(k, s, e)| (k << s) + e),
    ]
}

macro_rules! atan64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_atan2(y in atan_arg64(), x in atan_arg64(), m in mode()) {
                    let got = Fx64::<$f>::from_raw(y).checked_atan2(Fx64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_wide(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                }

                #[test]
                fn dec_atan2(y in atan_arg64(), x in atan_arg64(), m in mode()) {
                    let got = Dec64::<$d>::from_raw(y).checked_atan2(Dec64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_wide(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// `atan(x)` is `atan2(x, 1)`, always fits, and is never
                /// larger than its argument.
                #[test]
                fn atan_of_one_argument(r in atan_arg64(), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    let got = x.atan(m);
                    prop_assert_eq!(Some(got), x.checked_atan2(Fx64::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= r.unsigned_abs());
                    prop_assert_eq!(check_atan2_wide(Some(got.raw()), r, FX as i64, FX, m), Ok(()));
                    let x = Dec64::<$d>::from_raw(r);
                    let got = x.atan(m);
                    prop_assert_eq!(Some(got), x.checked_atan2(Dec64::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= r.unsigned_abs());
                    prop_assert_eq!(check_atan2_wide(Some(got.raw()), r, DEC as i64, DEC, m), Ok(()));
                }

                /// The opposite ordinate gives the opposite angle, with
                /// the directed modes exchanged; where one of the two is
                /// at the end of the range, both fit or the magnitude is
                /// the last one.
                #[test]
                fn symmetry(y in atan_arg64(), x in atan_arg64(), m in mode()) {
                    // -2^63 has no opposite; the angle of the negative
                    // axis is pi on both sides.
                    let y = y.max(-i64::MAX);
                    if y != 0 {
                        let a = Fx64::<$f>::from_raw(y).checked_atan2(Fx64::from_raw(x), m);
                        let b = Fx64::<$f>::from_raw(-y).checked_atan2(Fx64::from_raw(x), mirror(m));
                        match (a, b) {
                            (Some(a), Some(b)) => prop_assert_eq!(a.raw(), -b.raw()),
                            (Some(a), None) => prop_assert_eq!(a.raw(), i64::MIN),
                            (None, Some(b)) => prop_assert_eq!(b.raw(), i64::MIN),
                            (None, None) => {}
                        }
                        let a = Dec64::<$d>::from_raw(y).checked_atan2(Dec64::from_raw(x), m);
                        let b = Dec64::<$d>::from_raw(-y).checked_atan2(Dec64::from_raw(x), mirror(m));
                        prop_assert_eq!(a.map(|v| v.raw()), b.map(|v| -v.raw()));
                    }
                }

                /// The angle depends on the quotient only.
                #[test]
                fn common_factor(
                    y in -1_000_000_000i64..=1_000_000_000,
                    x in -1_000_000_000i64..=1_000_000_000,
                    k in 1i64..=8_000_000_000,
                    m in mode(),
                ) {
                    let a = Fx64::<$f>::from_raw(y).checked_atan2(Fx64::from_raw(x), m);
                    let b = Fx64::<$f>::from_raw(y * k).checked_atan2(Fx64::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                    let a = Dec64::<$d>::from_raw(y).checked_atan2(Dec64::from_raw(x), m);
                    let b = Dec64::<$d>::from_raw(y * k).checked_atan2(Dec64::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                }
            }
        }
    };
}

/// A coordinate for the angle in turns: those of the arctangent, and
/// small ones, which meet on the axes and the diagonals.
fn turn_coord64() -> impl Strategy<Value = i64> {
    prop_oneof![3 => atan_arg64(), 1 => -3i64..=3]
}

macro_rules! atan_turns64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_atan2_turns(y in turn_coord64(), x in turn_coord64(), m in mode()) {
                    let got = Fx64::<$f>::from_raw(y).checked_atan2_turns(Fx64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns_wide(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                }

                #[test]
                fn dec_atan2_turns(y in turn_coord64(), x in turn_coord64(), m in mode()) {
                    let got = Dec64::<$d>::from_raw(y).checked_atan2_turns(Dec64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns_wide(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// On the axes and the diagonals the result is the whole
                /// number of eighths of a turn, rounded once.
                #[test]
                fn eight_directions(a in 1i64..=i64::MAX, k in 0usize..8, m in mode()) {
                    let (y, x) = [(0, a), (a, a), (a, 0), (a, -a), (0, -a), (-a, -a), (-a, 0), (-a, a)][k];
                    let got = Fx64::<$f>::from_raw(y).checked_atan2_turns(Fx64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns_wide(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                    let got = Dec64::<$d>::from_raw(y).checked_atan2_turns(Dec64::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns_wide(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// `atan_turns(x)` is `atan2_turns(x, 1)`, and stays within
                /// a quarter of a turn.
                #[test]
                fn atan_turns_of_one_argument(r in atan_arg64(), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    let got = x.atan_turns(m);
                    prop_assert_eq!(Some(got), x.checked_atan2_turns(Fx64::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= FX / 4 + 1);
                    let x = Dec64::<$d>::from_raw(r);
                    let got = x.atan_turns(m);
                    prop_assert_eq!(Some(got), x.checked_atan2_turns(Dec64::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= DEC / 4 + 1);
                }

                /// Away from the eight directions, the opposite ordinate
                /// gives the opposite angle, with the directed modes
                /// exchanged.
                #[test]
                fn symmetry(y in atan_arg64(), x in atan_arg64(), m in mode()) {
                    let y = y.max(-i64::MAX);
                    if common::faithful::turn_eighths(y as i64, x as i64).is_none() && (y, x) != (0, 0) {
                        let a = Fx64::<$f>::from_raw(y).checked_atan2_turns(Fx64::from_raw(x), m);
                        let b = Fx64::<$f>::from_raw(-y).checked_atan2_turns(Fx64::from_raw(x), mirror(m));
                        prop_assert_eq!(a.map(|v| v.raw()), b.map(|v| -v.raw()));
                        let a = Dec64::<$d>::from_raw(y).checked_atan2_turns(Dec64::from_raw(x), m);
                        let b = Dec64::<$d>::from_raw(-y).checked_atan2_turns(Dec64::from_raw(x), mirror(m));
                        prop_assert_eq!(a.map(|v| v.raw()), b.map(|v| -v.raw()));
                    }
                }

                /// The angle depends on the quotient only.
                #[test]
                fn common_factor(y in -30_000i64..=30_000, x in -30_000i64..=30_000, k in 1i64..=60_000, m in mode()) {
                    let a = Fx64::<$f>::from_raw(y).checked_atan2_turns(Fx64::from_raw(x), m);
                    let b = Fx64::<$f>::from_raw(y * k).checked_atan2_turns(Fx64::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                    let a = Dec64::<$d>::from_raw(y).checked_atan2_turns(Dec64::from_raw(x), m);
                    let b = Dec64::<$d>::from_raw(y * k).checked_atan2_turns(Dec64::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                }
            }
        }
    };
}

atan_turns64!(atan_turns64_dec2_fx24, 2, 24);

atan_turns64!(atan_turns64_dec0_fx0, 0, 0);

atan_turns64!(atan_turns64_dec18_fx62, 18, 62);

atan_turns64!(atan_turns64_dec9_fx32, 9, 32);

atan_turns64!(atan_turns64_dec1_fx1, 1, 1);

atan64!(atan64_dec2_fx24, 2, 24);

atan64!(atan64_dec0_fx0, 0, 0);

atan64!(atan64_dec18_fx62, 18, 62);

atan64!(atan64_dec9_fx32, 9, 32);

atan64!(atan64_dec1_fx1, 1, 1);

atan64!(atan64_dec17_fx61, 17, 61);

/// A value that fits 32 bits, through the 64-bit type of the same format:
/// both results are faithful to the same true value, so they are at most
/// one step apart, and equal wherever neither function is beside a value
/// of the format (the 64-bit one has the smaller allowance).
/// Angles in turns: any raw value, small ones, and values beside the
/// multiples of an eighth, a twelfth and a sixteenth of a turn, some of
/// them many turns away.
fn turn_arg64(den: u64) -> impl Strategy<Value = i64> {
    let one = den as i128;
    let fit = |x: i128| x.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    let turns = (i64::MAX as i128 / one).min(1_000_000);
    prop_oneof![
        2 => raw64(),
        1 => -2000i64..=2000,
        4 => (-64i128..=64, prop_oneof![Just(8i128), Just(12), Just(16)], -2i128..=2)
            .prop_map(move |(k, part, e)| fit(k * one / part + e)),
        2 => (-turns..=turns, -16i128..=16, -2i128..=2)
            .prop_map(move |(t, k, e)| fit(t * one + k * one / 16 + e)),
    ]
}

macro_rules! turns64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_turns(r in turn_arg64(FX), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    prop_assert_eq!(check_trig_turns_wide(x.sin_turns(m).raw(), r, FX, false, m), Ok(()));
                    prop_assert_eq!(check_trig_turns_wide(x.cos_turns(m).raw(), r, FX, true, m), Ok(()));
                }

                #[test]
                fn dec_turns(r in turn_arg64(DEC), m in mode()) {
                    let x = Dec64::<$d>::from_raw(r);
                    prop_assert_eq!(check_trig_turns_wide(x.sin_turns(m).raw(), r, DEC, false, m), Ok(()));
                    prop_assert_eq!(check_trig_turns_wide(x.cos_turns(m).raw(), r, DEC, true, m), Ok(()));
                }

                /// One reduction gives the two values of the separate
                /// calls, in radians and in turns.
                #[test]
                fn pairs(r in turn_arg64(FX), s in turn_arg64(DEC), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    prop_assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)));
                    prop_assert_eq!(x.sin_cos_turns(m), (x.sin_turns(m), x.cos_turns(m)));
                    let x = Dec64::<$d>::from_raw(s);
                    prop_assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)));
                    prop_assert_eq!(x.sin_cos_turns(m), (x.sin_turns(m), x.cos_turns(m)));
                }

                /// A whole number of turns changes nothing, and the sine
                /// is odd and the cosine even, as in radians.
                #[test]
                fn period_and_symmetry(r in turn_arg64(FX), s in turn_arg64(DEC), t in -8i64..=8, m in mode()) {
                    let (r, s) = (r.max(-i64::MAX), s.max(-i64::MAX));
                    let (x, y) = (Fx64::<$f>::from_raw(r), Fx64::<$f>::from_raw(-r));
                    prop_assert_eq!(x.cos_turns(m), y.cos_turns(m));
                    prop_assert_eq!(x.sin_turns(m).raw(), -y.sin_turns(mirror(m)).raw());
                    if let Some(far) = (FX as i64).checked_mul(t).and_then(|w| w.checked_add(r)) {
                        prop_assert_eq!(Fx64::<$f>::from_raw(far).sin_cos_turns(m), x.sin_cos_turns(m));
                    }
                    let (x, y) = (Dec64::<$d>::from_raw(s), Dec64::<$d>::from_raw(-s));
                    prop_assert_eq!(x.cos_turns(m), y.cos_turns(m));
                    prop_assert_eq!(x.sin_turns(m).raw(), -y.sin_turns(mirror(m)).raw());
                    if let Some(far) = (DEC as i64).checked_mul(t).and_then(|w| w.checked_add(s)) {
                        // The same side of zero: the decimal reduction
                        // works on the magnitude.
                        if (far < 0) == (s < 0) {
                            prop_assert_eq!(Dec64::<$d>::from_raw(far).sin_cos_turns(m), x.sin_cos_turns(m));
                        }
                    }
                }

                /// The cosine is the sine a quarter turn ahead, bit for
                /// bit in a binary format, where the quarter is exact.
                #[test]
                fn quarter_shift(r in turn_arg64(FX), m in mode()) {
                    if let (true, Some(ahead)) = ($f >= 2, r.checked_add((FX / 4) as i64)) {
                        let x = Fx64::<$f>::from_raw(r);
                        prop_assert_eq!(x.cos_turns(m), Fx64::<$f>::from_raw(ahead).sin_turns(m));
                    }
                }
            }
        }
    };
}

turns64!(turns64_dec2_fx24, 2, 24);

turns64!(turns64_dec0_fx0, 0, 0);

turns64!(turns64_dec18_fx62, 18, 62);

turns64!(turns64_dec9_fx30, 9, 30);

turns64!(turns64_dec1_fx1, 1, 1);

macro_rules! trig64_narrow {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn sin_cos(r in raw(), m in mode()) {
                    let (n, w) = (Fx32::<$f>::from_raw(r), Fx64::<$f>::from_raw(r as i64));
                    prop_assert!((w.sin(m).raw() - n.sin(m).raw() as i64).abs() <= 1);
                    prop_assert!((w.cos(m).raw() - n.cos(m).raw() as i64).abs() <= 1);
                    let (n, w) = (Dec32::<$d>::from_raw(r), Dec64::<$d>::from_raw(r as i64));
                    prop_assert!((w.sin(m).raw() - n.sin(m).raw() as i64).abs() <= 1);
                    prop_assert!((w.cos(m).raw() - n.cos(m).raw() as i64).abs() <= 1);
                }

                #[test]
                fn turns(r in raw(), m in mode()) {
                    let (n, w) = (Fx32::<$f>::from_raw(r), Fx64::<$f>::from_raw(r as i64));
                    prop_assert!((w.sin_turns(m).raw() - n.sin_turns(m).raw() as i64).abs() <= 1);
                    prop_assert!((w.cos_turns(m).raw() - n.cos_turns(m).raw() as i64).abs() <= 1);
                    let (n, w) = (Dec32::<$d>::from_raw(r), Dec64::<$d>::from_raw(r as i64));
                    prop_assert!((w.sin_turns(m).raw() - n.sin_turns(m).raw() as i64).abs() <= 1);
                    prop_assert!((w.cos_turns(m).raw() - n.cos_turns(m).raw() as i64).abs() <= 1);
                }

                #[test]
                fn atan2(y in atan_arg(), x in atan_arg(), m in mode()) {
                    let n = Fx32::<$f>::from_raw(y).checked_atan2(Fx32::from_raw(x), m);
                    let w = Fx64::<$f>::from_raw(y as i64).checked_atan2(Fx64::from_raw(x as i64), m);
                    // The 64-bit type holds every angle of these formats.
                    prop_assert_eq!(w.is_none(), y == 0 && x == 0);
                    if let (Some(n), Some(w)) = (n, w) {
                        prop_assert!((w.raw() - n.raw() as i64).abs() <= 1);
                    }
                    let n = Dec32::<$d>::from_raw(y).checked_atan2(Dec32::from_raw(x), m);
                    let w = Dec64::<$d>::from_raw(y as i64).checked_atan2(Dec64::from_raw(x as i64), m);
                    if let (Some(n), Some(w)) = (n, w) {
                        prop_assert!((w.raw() - n.raw() as i64).abs() <= 1);
                    }
                    let n = Fx32::<$f>::from_raw(y).atan(m).raw() as i64;
                    prop_assert!((Fx64::<$f>::from_raw(y as i64).atan(m).raw() - n).abs() <= 1);
                    let n = Dec32::<$d>::from_raw(y).atan(m).raw() as i64;
                    prop_assert!((Dec64::<$d>::from_raw(y as i64).atan(m).raw() - n).abs() <= 1);
                }
            }
        }
    };
}

trig64_narrow!(trig64_narrow_dec2_fx24, 2, 24);

trig64_narrow!(trig64_narrow_dec0_fx0, 0, 0);

trig64_narrow!(trig64_narrow_dec9_fx30, 9, 30);

trig64_narrow!(trig64_narrow_dec4_fx16, 4, 16);

/// Angles to convert on 64 bits: any raw value, the small ones, and the
/// values beside the largest one whose degrees fit (`i64::MAX * pi / 180`).
fn angle_arg64() -> impl Strategy<Value = i64> {
    prop_oneof![
        3 => raw64(),
        1 => -2000i64..=2000,
        1 => (-40i64..=40).prop_map(|e| 160_978_210_179_491_619 + e),
        1 => (-40i64..=40).prop_map(|e| -160_978_210_179_491_619 + e),
    ]
}

macro_rules! angle64 {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                /// The degrees and the radians are the correctly rounded
                /// products, and the degrees are refused or clamped when
                /// they do not fit.
                #[test]
                fn fx_degrees_radians(r in angle_arg64(), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    let deg = angle_ref(r, true, m);
                    prop_assert_eq!(x.checked_to_degrees(m).map(|y| y.raw() as i128), common::fit64(deg));
                    prop_assert_eq!(x.saturating_to_degrees(m).raw() as i128, common::sat64(deg));
                    prop_assert_eq!(x.to_radians(m).raw() as i128, angle_ref(r, false, m));
                }

                #[test]
                fn dec_degrees_radians(r in angle_arg64(), m in mode()) {
                    let x = Dec64::<$d>::from_raw(r);
                    let deg = angle_ref(r, true, m);
                    prop_assert_eq!(x.checked_to_degrees(m).map(|y| y.raw() as i128), common::fit64(deg));
                    prop_assert_eq!(x.saturating_to_degrees(m).raw() as i128, common::sat64(deg));
                    prop_assert_eq!(x.to_radians(m).raw() as i128, angle_ref(r, false, m));
                }

                /// A value of the 32-bit range converts as on 32 bits.
                #[test]
                fn agrees_with_32_bits(r in raw(), m in mode()) {
                    let (n, w) = (Dec32::<$d>::from_raw(r), Dec64::<$d>::from_raw(r as i64));
                    prop_assert_eq!(n.to_radians(m).raw() as i64, w.to_radians(m).raw());
                    prop_assert_eq!(
                        n.saturating_to_degrees(m).raw() as i64,
                        w.saturating_to_degrees(m).raw().clamp(i32::MIN as i64, i32::MAX as i64)
                    );
                }
            }
        }
    };
}

angle64!(angle64_dec2_fx24, 2, 24);

angle64!(angle64_dec0_fx0, 0, 0);

angle64!(angle64_dec9_fx62, 9, 62);
