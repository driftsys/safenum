//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the faithful functions of the 32-bit types.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::big::{Base, Big, atan2_ref, exp_ref, log_ref, sin_cos_ref};
use common::faithful::{
    angle_ref, check_atan2, check_atan2_turns, check_faithful, check_faithful_signed, check_pow,
    check_powi, check_trig, check_trig_turns, exp_window, log_eta, log_eta_full, trig_eta,
};
use proptest::prelude::*;
use safenum::{Dec32, Fx32, Rounding};
use strategy::*;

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

log!(log_dec3_fx10, 3, 10);

log!(log_dec5_fx17, 5, 17);

/// Arguments whose true logarithm is within the bound of the short kernel,
/// `2^-35` of the scale, of a rounding boundary: found by comparing the two
/// kernels on every positive argument of `Fx32<16>` and of `Dec32<4>`.
/// Every mode honours the contract with that bound; with the bound of the
/// full kernel one mode at least would not.
#[test]
fn log_short_kernel_boundaries() {
    // The format (true for Fx32<16>, false for Dec32<4>), the base and
    // the raw argument.
    let cases: [(bool, Base, i32); 14] = [
        (true, Base::E, 764_941),
        (true, Base::E, 1_813_509),
        (true, Base::E, 7_017_810),
        (true, Base::E, 4_370_142),
        (true, Base::E, 2_809_675),
        (true, Base::Two, 1_847_221),
        (true, Base::Two, 10_388_521),
        (true, Base::Two, 17_642_454),
        (true, Base::Two, 3_062_406),
        (false, Base::E, 60_997_313),
        (false, Base::E, 66_243_001),
        (false, Base::E, 28_038_535),
        (false, Base::E, 14_984_702),
        (false, Base::E, 12_616_807),
    ];
    for (fx, base, raw) in cases {
        let den: u64 = if fx { 1 << 16 } else { 10_000 };
        let (neg, y) = log_ref(base, raw as u64, den, den);
        let mut refused = 0;
        for m in common::MODES {
            let got = match (fx, base) {
                (true, Base::E) => Fx32::<16>::from_raw(raw).checked_ln(m).map(|x| x.raw()),
                (true, _) => Fx32::<16>::from_raw(raw).checked_log2(m).map(|x| x.raw()),
                (false, _) => Dec32::<4>::from_raw(raw).checked_ln(m).map(|x| x.raw()),
            };
            assert_eq!(
                check_faithful_signed(got, neg, &y, m, &log_eta(den)),
                Ok(()),
                "{fx} {raw} {m:?}"
            );
            refused += check_faithful_signed(got, neg, &y, m, &log_eta_full(den)).is_err() as u32;
        }
        assert!(refused > 0, "{fx} {raw}");
    }
}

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

/// Arguments for the sine and cosine: any raw value, small ones, values
/// within a few turns, and values beside the multiples of a quarter turn.
fn trig_arg(den: u64) -> impl Strategy<Value = i32> {
    let one = den as i64;
    let fit = |x: i64| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    // pi / 2 = 1.5707963267948966...
    let quarter = move |k: i64| {
        (k as i128 * one as i128 * 15_707_963_267_948_966 / 10_000_000_000_000_000) as i64
    };
    // Quarter turns that fit in the format, and eight units at most.
    let turns = (i32::MAX as i64 / quarter(1).max(1)).min(40);
    let span = (8 * one).min(i32::MAX as i64);
    prop_oneof![
        3 => raw(),
        2 => -2000i32..=2000,
        3 => (-span..=span).prop_map(fit),
        4 => (-turns..=turns, -3i64..=3).prop_map(move |(k, e)| fit(quarter(k) + e)),
    ]
}

macro_rules! trig {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_sin_cos(r in trig_arg(FX), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    prop_assert_eq!(check_trig(x.sin(m).raw(), r, FX, false, m), Ok(()));
                    prop_assert_eq!(check_trig(x.cos(m).raw(), r, FX, true, m), Ok(()));
                }

                #[test]
                fn dec_sin_cos(r in trig_arg(DEC), m in mode()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(check_trig(x.sin(m).raw(), r, DEC, false, m), Ok(()));
                    prop_assert_eq!(check_trig(x.cos(m).raw(), r, DEC, true, m), Ok(()));
                }

                /// The sine is odd and the cosine even: the opposite
                /// argument gives the opposite sine with the directed
                /// modes exchanged, and the same cosine.
                #[test]
                fn symmetry(r in trig_arg(FX), m in mode()) {
                    // -2^31 has no opposite.
                    let r = r.max(-i32::MAX);
                    let mirror = match m {
                        Rounding::Floor => Rounding::Ceil,
                        Rounding::Ceil => Rounding::Floor,
                        other => other,
                    };
                    let (x, y) = (Fx32::<$f>::from_raw(r), Fx32::<$f>::from_raw(-r));
                    prop_assert_eq!(x.cos(m), y.cos(m));
                    prop_assert_eq!(x.sin(m).raw(), -y.sin(mirror).raw());
                    let (x, y) = (Dec32::<$d>::from_raw(r), Dec32::<$d>::from_raw(-r));
                    prop_assert_eq!(x.cos(m), y.cos(m));
                    prop_assert_eq!(x.sin(m).raw(), -y.sin(mirror).raw());
                }
            }
        }
    };
}

trig!(trig_dec2_fx24, 2, 24);

trig!(trig_dec0_fx0, 0, 0);

trig!(trig_dec9_fx30, 9, 30);

trig!(trig_dec4_fx16, 4, 16);

trig!(trig_dec1_fx1, 1, 1);

trig!(trig_dec7_fx27, 7, 27);

trig!(trig_dec3_fx10, 3, 10);

trig!(trig_dec5_fx17, 5, 17);

/// Arguments whose true result is within the bound of the short kernel,
/// `2^-35` of the scale, of a rounding boundary: found by comparing the
/// two kernels on every positive argument of `Fx32<16>` and of `Dec32<4>`.
/// Every mode honours the contract with that bound, both signs; and with
/// the bound of the full kernel one mode at least would not, so that these
/// are the arguments that tell the two bounds apart.
#[test]
fn trig_short_kernel_boundaries() {
    let old = |den: u64| Big::real(den).shr(57);
    let cases: [(u64, i32, bool); 14] = [
        (1 << 16, 510_752, false),
        (1 << 16, 752_137, false),
        (1 << 16, 1_724_516, false),
        (1 << 16, 3_095_718, false),
        (1 << 16, 723_602, true),
        (1 << 16, 848_950, true),
        (1 << 16, 1_208_381, true),
        (1 << 16, 546_099, true),
        (10_000, 5_646_032, false),
        (10_000, 5_659_325, false),
        (10_000, 532_476, false),
        (10_000, 877_567, false),
        (10_000, 1_613_085, true),
        (10_000, 453_242, true),
    ];
    for (den, raw, cosine) in cases {
        let mut refused = 0;
        for raw in [raw, -raw] {
            let (negative, y) = sin_cos_ref(raw as i64, den, den, cosine);
            for m in common::MODES {
                let got = match (den, cosine) {
                    (10_000, false) => Dec32::<4>::from_raw(raw).sin(m).raw(),
                    (10_000, true) => Dec32::<4>::from_raw(raw).cos(m).raw(),
                    (_, false) => Fx32::<16>::from_raw(raw).sin(m).raw(),
                    (_, true) => Fx32::<16>::from_raw(raw).cos(m).raw(),
                };
                assert_eq!(
                    check_trig(got, raw, den, cosine, m),
                    Ok(()),
                    "{den} {raw} {cosine} {m:?}"
                );
                assert!(check_faithful_signed(Some(got), negative, &y, m, &trig_eta(den)).is_ok());
                refused +=
                    check_faithful_signed(Some(got), negative, &y, m, &old(den)).is_err() as u32;
            }
        }
        assert!(refused > 0, "{den} {raw} {cosine}");
    }
}

/// Angles in turns: any raw value, small ones, and values beside the
/// multiples of an eighth, a twelfth and a sixteenth of a turn, some of
/// them many turns away.
fn turn_arg(den: u64) -> impl Strategy<Value = i32> {
    let one = den as i128;
    let fit = |x: i128| x.clamp(i32::MIN as i128, i32::MAX as i128) as i32;
    let turns = (i32::MAX as i128 / one).min(1_000_000);
    prop_oneof![
        2 => raw(),
        1 => -2000i32..=2000,
        4 => (-64i128..=64, prop_oneof![Just(8i128), Just(12), Just(16)], -2i128..=2)
            .prop_map(move |(k, part, e)| fit(k * one / part + e)),
        2 => (-turns..=turns, -16i128..=16, -2i128..=2)
            .prop_map(move |(t, k, e)| fit(t * one + k * one / 16 + e)),
    ]
}

macro_rules! turns {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_turns(r in turn_arg(FX), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    prop_assert_eq!(check_trig_turns(x.sin_turns(m).raw(), r, FX, false, m), Ok(()));
                    prop_assert_eq!(check_trig_turns(x.cos_turns(m).raw(), r, FX, true, m), Ok(()));
                }

                #[test]
                fn dec_turns(r in turn_arg(DEC), m in mode()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(check_trig_turns(x.sin_turns(m).raw(), r, DEC, false, m), Ok(()));
                    prop_assert_eq!(check_trig_turns(x.cos_turns(m).raw(), r, DEC, true, m), Ok(()));
                }

                /// One reduction gives the two values of the separate
                /// calls, in radians and in turns.
                #[test]
                fn pairs(r in turn_arg(FX), s in turn_arg(DEC), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    prop_assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)));
                    prop_assert_eq!(x.sin_cos_turns(m), (x.sin_turns(m), x.cos_turns(m)));
                    let x = Dec32::<$d>::from_raw(s);
                    prop_assert_eq!(x.sin_cos(m), (x.sin(m), x.cos(m)));
                    prop_assert_eq!(x.sin_cos_turns(m), (x.sin_turns(m), x.cos_turns(m)));
                }

                /// A whole number of turns changes nothing, and the sine
                /// is odd and the cosine even, as in radians.
                #[test]
                fn period_and_symmetry(r in turn_arg(FX), s in turn_arg(DEC), t in -8i32..=8, m in mode()) {
                    let (r, s) = (r.max(-i32::MAX), s.max(-i32::MAX));
                    let (x, y) = (Fx32::<$f>::from_raw(r), Fx32::<$f>::from_raw(-r));
                    prop_assert_eq!(x.cos_turns(m), y.cos_turns(m));
                    prop_assert_eq!(x.sin_turns(m).raw(), -y.sin_turns(mirror(m)).raw());
                    if let Some(far) = (FX as i32).checked_mul(t).and_then(|w| w.checked_add(r)) {
                        prop_assert_eq!(Fx32::<$f>::from_raw(far).sin_cos_turns(m), x.sin_cos_turns(m));
                    }
                    let (x, y) = (Dec32::<$d>::from_raw(s), Dec32::<$d>::from_raw(-s));
                    prop_assert_eq!(x.cos_turns(m), y.cos_turns(m));
                    prop_assert_eq!(x.sin_turns(m).raw(), -y.sin_turns(mirror(m)).raw());
                    if let Some(far) = (DEC as i32).checked_mul(t).and_then(|w| w.checked_add(s)) {
                        // The same side of zero: the decimal reduction
                        // works on the magnitude.
                        if (far < 0) == (s < 0) {
                            prop_assert_eq!(Dec32::<$d>::from_raw(far).sin_cos_turns(m), x.sin_cos_turns(m));
                        }
                    }
                }

                /// The cosine is the sine a quarter turn ahead, bit for
                /// bit in a binary format, where the quarter is exact.
                #[test]
                fn quarter_shift(r in turn_arg(FX), m in mode()) {
                    if let (true, Some(ahead)) = ($f >= 2, r.checked_add((FX / 4) as i32)) {
                        let x = Fx32::<$f>::from_raw(r);
                        prop_assert_eq!(x.cos_turns(m), Fx32::<$f>::from_raw(ahead).sin_turns(m));
                    }
                }
            }
        }
    };
}

turns!(turns_dec2_fx24, 2, 24);

turns!(turns_dec0_fx0, 0, 0);

turns!(turns_dec9_fx30, 9, 30);

turns!(turns_dec4_fx16, 4, 16);

turns!(turns_dec1_fx1, 1, 1);

/// Arguments for the arctangent: any raw value, the small ones, and the
/// multiples of a common factor, whose quotients repeat.
fn atan_arg() -> impl Strategy<Value = i32> {
    prop_oneof![
        3 => raw(),
        2 => -200i32..=200,
        2 => (-130i32..=130, 0u32..24).prop_map(|(k, s)| k << s),
        1 => (-130i32..=130, 0u32..24, -1i32..=1).prop_map(|(k, s, e)| (k << s) + e),
    ]
}

fn mirror(m: Rounding) -> Rounding {
    match m {
        Rounding::Floor => Rounding::Ceil,
        Rounding::Ceil => Rounding::Floor,
        other => other,
    }
}

macro_rules! atan {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_atan2(y in atan_arg(), x in atan_arg(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(y).checked_atan2(Fx32::from_raw(x), m);
                    prop_assert_eq!(check_atan2(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                }

                #[test]
                fn dec_atan2(y in atan_arg(), x in atan_arg(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(y).checked_atan2(Dec32::from_raw(x), m);
                    prop_assert_eq!(check_atan2(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// `atan(x)` is `atan2(x, 1)`, always fits, and is never
                /// larger than its argument.
                #[test]
                fn atan_of_one_argument(r in atan_arg(), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    let got = x.atan(m);
                    prop_assert_eq!(Some(got), x.checked_atan2(Fx32::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= r.unsigned_abs());
                    prop_assert_eq!(check_atan2(Some(got.raw()), r, FX as i32, FX, m), Ok(()));
                    let x = Dec32::<$d>::from_raw(r);
                    let got = x.atan(m);
                    prop_assert_eq!(Some(got), x.checked_atan2(Dec32::ONE, m));
                    prop_assert!(got.raw().unsigned_abs() <= r.unsigned_abs());
                    prop_assert_eq!(check_atan2(Some(got.raw()), r, DEC as i32, DEC, m), Ok(()));
                }

                /// The opposite ordinate gives the opposite angle, with
                /// the directed modes exchanged; where one of the two is
                /// at the end of the range, both fit or the magnitude is
                /// the last one.
                #[test]
                fn symmetry(y in atan_arg(), x in atan_arg(), m in mode()) {
                    // -2^31 has no opposite; the angle of the negative
                    // axis is pi on both sides.
                    let y = y.max(-i32::MAX);
                    if y != 0 {
                        let a = Fx32::<$f>::from_raw(y).checked_atan2(Fx32::from_raw(x), m);
                        let b = Fx32::<$f>::from_raw(-y).checked_atan2(Fx32::from_raw(x), mirror(m));
                        match (a, b) {
                            (Some(a), Some(b)) => prop_assert_eq!(a.raw(), -b.raw()),
                            (Some(a), None) => prop_assert_eq!(a.raw(), i32::MIN),
                            (None, Some(b)) => prop_assert_eq!(b.raw(), i32::MIN),
                            (None, None) => {}
                        }
                        let a = Dec32::<$d>::from_raw(y).checked_atan2(Dec32::from_raw(x), m);
                        let b = Dec32::<$d>::from_raw(-y).checked_atan2(Dec32::from_raw(x), mirror(m));
                        match (a, b) {
                            (Some(a), Some(b)) => prop_assert_eq!(a.raw(), -b.raw()),
                            (Some(a), None) => prop_assert_eq!(a.raw(), i32::MIN),
                            (None, Some(b)) => prop_assert_eq!(b.raw(), i32::MIN),
                            (None, None) => {}
                        }
                    }
                }

                /// The angle depends on the quotient only.
                #[test]
                fn common_factor(y in -30_000i32..=30_000, x in -30_000i32..=30_000, k in 1i32..=60_000, m in mode()) {
                    let a = Fx32::<$f>::from_raw(y).checked_atan2(Fx32::from_raw(x), m);
                    let b = Fx32::<$f>::from_raw(y * k).checked_atan2(Fx32::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                    let a = Dec32::<$d>::from_raw(y).checked_atan2(Dec32::from_raw(x), m);
                    let b = Dec32::<$d>::from_raw(y * k).checked_atan2(Dec32::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                }
            }
        }
    };
}

/// A coordinate for the angle in turns: those of the arctangent, and
/// small ones, which meet on the axes and the diagonals.
fn turn_coord() -> impl Strategy<Value = i32> {
    prop_oneof![3 => atan_arg(), 1 => -3i32..=3]
}

macro_rules! atan_turns {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            const FX: u64 = 1 << $f;
            const DEC: u64 = 10u64.pow($d);
            proptest! {
                #[test]
                fn fx_atan2_turns(y in turn_coord(), x in turn_coord(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(y).checked_atan2_turns(Fx32::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                }

                #[test]
                fn dec_atan2_turns(y in turn_coord(), x in turn_coord(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(y).checked_atan2_turns(Dec32::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// On the axes and the diagonals the result is the whole
                /// number of eighths of a turn, rounded once.
                #[test]
                fn eight_directions(a in 1i32..=i32::MAX, k in 0usize..8, m in mode()) {
                    let (y, x) = [(0, a), (a, a), (a, 0), (a, -a), (0, -a), (-a, -a), (-a, 0), (-a, a)][k];
                    let got = Fx32::<$f>::from_raw(y).checked_atan2_turns(Fx32::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns(got.map(|v| v.raw()), y, x, FX, m), Ok(()));
                    let got = Dec32::<$d>::from_raw(y).checked_atan2_turns(Dec32::from_raw(x), m);
                    prop_assert_eq!(check_atan2_turns(got.map(|v| v.raw()), y, x, DEC, m), Ok(()));
                }

                /// `atan_turns(x)` is `atan2_turns(x, 1)`, and stays within
                /// a quarter of a turn.
                #[test]
                fn atan_turns_of_one_argument(r in atan_arg(), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    let got = x.atan_turns(m);
                    prop_assert_eq!(Some(got), x.checked_atan2_turns(Fx32::ONE, m));
                    prop_assert!(u64::from(got.raw().unsigned_abs()) <= FX / 4 + 1);
                    let x = Dec32::<$d>::from_raw(r);
                    let got = x.atan_turns(m);
                    prop_assert_eq!(Some(got), x.checked_atan2_turns(Dec32::ONE, m));
                    prop_assert!(u64::from(got.raw().unsigned_abs()) <= DEC / 4 + 1);
                }

                /// Away from the eight directions, the opposite ordinate
                /// gives the opposite angle, with the directed modes
                /// exchanged.
                #[test]
                fn symmetry(y in atan_arg(), x in atan_arg(), m in mode()) {
                    let y = y.max(-i32::MAX);
                    if common::faithful::turn_eighths(y as i64, x as i64).is_none() && (y, x) != (0, 0) {
                        let a = Fx32::<$f>::from_raw(y).checked_atan2_turns(Fx32::from_raw(x), m);
                        let b = Fx32::<$f>::from_raw(-y).checked_atan2_turns(Fx32::from_raw(x), mirror(m));
                        prop_assert_eq!(a.map(|v| v.raw()), b.map(|v| -v.raw()));
                        let a = Dec32::<$d>::from_raw(y).checked_atan2_turns(Dec32::from_raw(x), m);
                        let b = Dec32::<$d>::from_raw(-y).checked_atan2_turns(Dec32::from_raw(x), mirror(m));
                        prop_assert_eq!(a.map(|v| v.raw()), b.map(|v| -v.raw()));
                    }
                }

                /// The angle depends on the quotient only.
                #[test]
                fn common_factor(y in -30_000i32..=30_000, x in -30_000i32..=30_000, k in 1i32..=60_000, m in mode()) {
                    let a = Fx32::<$f>::from_raw(y).checked_atan2_turns(Fx32::from_raw(x), m);
                    let b = Fx32::<$f>::from_raw(y * k).checked_atan2_turns(Fx32::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                    let a = Dec32::<$d>::from_raw(y).checked_atan2_turns(Dec32::from_raw(x), m);
                    let b = Dec32::<$d>::from_raw(y * k).checked_atan2_turns(Dec32::from_raw(x * k), m);
                    prop_assert_eq!(a, b);
                }
            }
        }
    };
}

atan_turns!(atan_turns_dec2_fx24, 2, 24);

atan_turns!(atan_turns_dec0_fx0, 0, 0);

atan_turns!(atan_turns_dec9_fx30, 9, 30);

atan_turns!(atan_turns_dec4_fx16, 4, 16);

atan_turns!(atan_turns_dec1_fx1, 1, 1);

atan!(atan_dec2_fx24, 2, 24);

atan!(atan_dec0_fx0, 0, 0);

atan!(atan_dec9_fx30, 9, 30);

atan!(atan_dec4_fx16, 4, 16);

atan!(atan_dec1_fx1, 1, 1);

atan!(atan_dec8_fx29, 8, 29);

atan!(atan_dec3_fx10, 3, 10);

atan!(atan_dec5_fx17, 5, 17);

atan_turns!(atan_turns_dec3_fx10, 3, 10);

/// Points whose true angle is within the bound of the short kernel, six
/// units of `2^-45` of a radian, of a rounding boundary: found by
/// comparing the two kernels on random points of `Fx32<16>` and of
/// `Dec32<4>`. Every mode honours the contract with that bound, in radians
/// and in turns; and with the bound of the full kernel, `2^-34`, one mode
/// at least would not in radians, so that these are the points that tell
/// the two bounds apart.
#[test]
fn atan_short_kernel_boundaries() {
    let old = Big::real(1).shr(34);
    let cases: [(u64, i32, i32, bool); 10] = [
        (1 << 16, 371_638_127, 1_864_776_330, false),
        (1 << 16, 517_816_073, 181_913_391, false),
        (1 << 16, -1_679_695_436, -1_647_981_510, false),
        (1 << 16, -1_486_089_832, 817_966_079, false),
        (1 << 16, 1_390_610_342, 1_029_075_470, true),
        (1 << 16, 850_250_176, 2_031_717_858, true),
        (10_000, 1_074_810_920, 1_242_651_753, false),
        (10_000, 1_196_786_554, 519_586_510, false),
        (10_000, 569_819_297, 1_132_368_675, true),
        (10_000, 66_009_922, 108_789_547, true),
    ];
    for (den, y, x, turns) in cases {
        let mut refused = 0;
        let (negative, v) = atan2_ref(y as i64, x as i64, den);
        for m in common::MODES {
            let (dy, dx) = (Dec32::<4>::from_raw(y), Dec32::<4>::from_raw(x));
            let (fy, fx) = (Fx32::<16>::from_raw(y), Fx32::<16>::from_raw(x));
            let got = match (den, turns) {
                (10_000, false) => dy.checked_atan2(dx, m).map(|r| r.raw()),
                (10_000, true) => dy.checked_atan2_turns(dx, m).map(|r| r.raw()),
                (_, false) => fy.checked_atan2(fx, m).map(|r| r.raw()),
                (_, true) => fy.checked_atan2_turns(fx, m).map(|r| r.raw()),
            };
            if turns {
                assert_eq!(
                    check_atan2_turns(got, y, x, den, m),
                    Ok(()),
                    "{den} {y} {x} {m:?}"
                );
            } else {
                assert_eq!(
                    check_atan2(got, y, x, den, m),
                    Ok(()),
                    "{den} {y} {x} {m:?}"
                );
                refused += check_faithful_signed(got, negative, &v, m, &old).is_err() as u32;
            }
        }
        assert!(turns || refused > 0, "{den} {y} {x}");
    }
}

/// Angles to convert: any raw value, the small ones, and the values beside
/// the largest one whose degrees fit (`i32::MAX * pi / 180`).
fn angle_arg() -> impl Strategy<Value = i32> {
    prop_oneof![
        3 => raw(),
        1 => -2000i32..=2000,
        1 => (-40i32..=40).prop_map(|e| 37_480_660 + e),
        1 => (-40i32..=40).prop_map(|e| -37_480_660 + e),
    ]
}

macro_rules! angle {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                /// The degrees and the radians are the correctly rounded
                /// products, and the degrees are refused or clamped when
                /// they do not fit.
                #[test]
                fn fx_degrees_radians(r in angle_arg(), m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    let deg = angle_ref(r as i64, true, m);
                    prop_assert_eq!(x.checked_to_degrees(m).map(|y| y.raw() as i128), common::fit(deg));
                    prop_assert_eq!(x.saturating_to_degrees(m).raw() as i128, common::sat(deg));
                    prop_assert_eq!(x.to_radians(m).raw() as i128, angle_ref(r as i64, false, m));
                }

                #[test]
                fn dec_degrees_radians(r in angle_arg(), m in mode()) {
                    let x = Dec32::<$d>::from_raw(r);
                    let deg = angle_ref(r as i64, true, m);
                    prop_assert_eq!(x.checked_to_degrees(m).map(|y| y.raw() as i128), common::fit(deg));
                    prop_assert_eq!(x.saturating_to_degrees(m).raw() as i128, common::sat(deg));
                    prop_assert_eq!(x.to_radians(m).raw() as i128, angle_ref(r as i64, false, m));
                }

                /// The conversions are odd: the opposite angle gives the
                /// opposite result, with the directed modes exchanged.
                #[test]
                fn symmetry(r in angle_arg(), m in mode()) {
                    // -2^31 has no opposite.
                    let r = r.max(-i32::MAX);
                    let (x, y) = (Fx32::<$f>::from_raw(r), Fx32::<$f>::from_raw(-r));
                    prop_assert_eq!(x.to_radians(m).raw(), -y.to_radians(mirror(m)).raw());
                    prop_assert_eq!(
                        x.checked_to_degrees(m).map(|d| d.raw()),
                        y.checked_to_degrees(mirror(m)).map(|d| -d.raw())
                    );
                }
            }
        }
    };
}

angle!(angle_dec2_fx24, 2, 24);

angle!(angle_dec0_fx0, 0, 0);

angle!(angle_dec9_fx30, 9, 30);
