//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).

mod common;
use common::big::{Base, exp_ref, log_ref};
use common::faithful::{
    PowiSpec, check_atan2, check_atan2_wide, check_exp_wide, check_faithful, check_faithful_signed,
    check_faithful_wide, check_pow, check_powi, check_trig, check_trig_wide, exp_ref_wide,
    exp_window, exp_window_wide, log_eta, log_eta_wide, pow_spec, pow_spec_wide, powi_spec,
    powi_spec_wide,
};
use common::wide::{FAR, U256, exact_round_256, is_rounded_sqrt_256, sqrt_ref_256};
use common::{
    MODES, binary_text, check_text, decimal_text_ref, display_ref, exact_round, exact_round_wide,
    fit, fit64, fx32_parse_ref, fx64_parse_ref, interp_ref_wide, is_rounded_quotient,
    is_rounded_quotient_wide, is_rounded_sqrt, parse_ref, parse_ref64, sat, sat64,
};
use proptest::prelude::*;
use safenum::{
    Dec32, Dec64, Fx32, Fx64, FxDisplay, Integrator, Linear, LowPass, MovingAverage, Rounding,
    Signal, SignalDef, div_round,
};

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
                fn fx_euclid(a in raw(), b in raw()) {
                    let (x, y) = (Fx32::<$f>::from_raw(a), Fx32::<$f>::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        // The definition, in 128 bits: the one pair with
                        // a = q * b + r and 0 <= r < |b|.
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), (wq == sat(wq)).then_some(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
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

                /// The product at one scale: the exact product over
                /// `10^D`, rounded once, then checked or clamped; the same
                /// value as the product into a named format.
                #[test]
                fn dec_mul(a in raw(), b in raw(), m in mode()) {
                    let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d>::from_raw(b));
                    let want = exact_round((a as i128) * (b as i128), 10i128.pow($d), m);
                    let checked = x.checked_mul(y, m);
                    prop_assert_eq!(checked.map(|v| v.raw() as i128), (want == sat(want)).then_some(want));
                    prop_assert_eq!(x.saturating_mul(y, m).raw() as i128, sat(want));
                    prop_assert_eq!(checked, x.checked_mul_to::<$d, $d>(y, m));
                    prop_assert_eq!(checked, y.checked_mul(x, m));
                }

                /// The text under 64 format specifications, against an
                /// independent writing with strings.
                #[test]
                fn display_flags(r in raw(), w in 0usize..30, p in 0usize..14) {
                    let x = Dec32::<$d>::from_raw(r);
                    for (flags, text) in flag_texts!(x, w, p) {
                        prop_assert_eq!(&text, &display_ref(r as i128, $d, flags), "{:?}", flags);
                    }
                }

                /// `Debug` names the digits and holds the exact value: an
                /// independent reader gets the raw integer back from it.
                #[test]
                fn debug(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    let text = format!("{x:?}");
                    let value = text
                        .strip_prefix(concat!("Dec32<", $d, ">("))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(|v| parse_ref(v, $d)), Some(Ok(r as i128)), "{}", text);
                    let pretty = format!("{x:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Dec32<", $d, ">(\n    "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(|v| parse_ref(v, $d)), Some(Ok(r as i128)), "{}", pretty);
                    // The raw integer of a binary value, with its format.
                    let y = Fx32::<$f>::from_raw(r);
                    let text = format!("{y:?}");
                    let value = text
                        .strip_prefix(concat!("Fx32<", $f, ">(raw "))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(str::parse::<i32>), Some(Ok(r)), "{}", text);
                    let pretty = format!("{y:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Fx32<", $f, ">(\n    raw "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(str::parse::<i32>), Some(Ok(r)), "{}", pretty);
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
                fn fx_fract(r in raw()) {
                    let x = Fx32::<$f>::from_raw(r);
                    // Rust's `%` keeps the sign of the dividend: the remainder
                    // of the division towards zero.
                    prop_assert_eq!(x.fract().raw() as i128, r as i128 % (1i128 << $f));
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!((whole << $f) + x.fract().raw() as i128, r as i128);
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
                fn euclid(a in raw(), b in raw()) {
                    let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d>::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        // The definition, in 128 bits: the one pair with
                        // a = q * b + r and 0 <= r < |b|.
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), (wq == sat(wq)).then_some(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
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

                #[test]
                fn fract(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(x.fract().raw() as i128, r as i128 % 10i128.pow($d));
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!(whole * 10i128.pow($d) + x.fract().raw() as i128, r as i128);
                }
            }
        }
    };
}

/// The exact sum of the products `xs[i] * ys[i]`, or `None` if it leaves an
/// i128. It adds the high and the low halves of the products apart, so no
/// partial sum can overflow: a different route from the library's count of
/// wraps.
fn exact_dot(xs: &[i128], ys: &[i128]) -> Option<i128> {
    const MASK: i128 = (1 << 64) - 1;
    let (mut high, mut low) = (0i128, 0i128);
    for (&x, &y) in xs.iter().zip(ys) {
        let p = x * y;
        high += p >> 64;
        low += p & MASK;
    }
    high += low >> 64;
    low &= MASK;
    // The sum is high * 2^64 + low with low below 2^64: it fits an i128
    // exactly when high fits an i64.
    i64::try_from(high).ok().map(|h| ((h as i128) << 64) | low)
}

// Sum and dot product: the exact total in 128 bits (or beyond, refused),
// rounded once by the reference.
macro_rules! sum_dot {
    ($name:ident, $ty:ty, $raw:ident, $round:ident, $fit:ident) => {
        mod $name {
            use super::*;
            const ONE: i128 = <$ty>::ONE.raw() as i128;

            fn values(raws: &[i128]) -> Vec<$ty> {
                raws.iter().map(|&r| <$ty>::from_raw(r as _)).collect()
            }

            // Whole range, values near one unit, and small ones: totals in
            // range, beyond it, and partial sums that leave and come back.
            fn term() -> impl Strategy<Value = i128> {
                prop_oneof![
                    $raw().prop_map(|r| r as i128),
                    (-3i128..=3).prop_map(|d| ONE + d),
                    (-3i128..=3).prop_map(|d| -ONE + d),
                    -1000i128..1000,
                ]
            }

            proptest! {
                #[test]
                fn sum(raws in proptest::collection::vec(term(), 0..9)) {
                    let want = raws.iter().sum::<i128>();
                    let got = <$ty>::checked_sum(&values(&raws));
                    prop_assert_eq!(got.map(|v| v.raw() as i128), $fit(want));
                }

                #[test]
                fn dot(pairs in proptest::collection::vec((term(), term()), 0..9), m in mode()) {
                    let (xs, ys): (Vec<i128>, Vec<i128>) = pairs.into_iter().unzip();
                    let want = exact_dot(&xs, &ys).and_then(|total| $fit($round(total, ONE, m)));
                    let got = <$ty>::checked_dot(&values(&xs), &values(&ys), m);
                    prop_assert_eq!(got.map(|v| v.raw() as i128), want);
                    // The order of the terms and of the factors does not matter.
                    let (rx, ry): (Vec<i128>, Vec<i128>) = (ys.iter().rev().copied().collect(), xs.iter().rev().copied().collect());
                    prop_assert_eq!(<$ty>::checked_dot(&values(&rx), &values(&ry), m), got);
                }

                #[test]
                fn lengths_must_agree(xs in proptest::collection::vec(term(), 0..5), ys in proptest::collection::vec(term(), 0..5), m in mode()) {
                    if xs.len() != ys.len() {
                        prop_assert_eq!(<$ty>::checked_dot(&values(&xs), &values(&ys), m), None);
                    }
                }

                // Against ones, the dot product is the sum: nothing to round.
                #[test]
                fn dot_with_ones_is_the_sum(raws in proptest::collection::vec(term(), 0..9), m in mode()) {
                    let xs = values(&raws);
                    let ones = vec![<$ty>::ONE; xs.len()];
                    prop_assert_eq!(<$ty>::checked_dot(&xs, &ones, m), <$ty>::checked_sum(&xs));
                }
            }
        }
    };
}
sum_dot!(sum_dot_dec0, Dec32<0>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_dec2, Dec32<2>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_dec9, Dec32<9>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_fx0, Fx32<0>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_fx24, Fx32<24>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_fx30, Fx32<30>, raw, exact_round_wide, fit32);
sum_dot!(sum_dot_dec64_0, Dec64<0>, raw64, exact_round_wide, fit64);
sum_dot!(sum_dot_dec64_4, Dec64<4>, raw64, exact_round_wide, fit64);
sum_dot!(sum_dot_dec64_18, Dec64<18>, raw64, exact_round_wide, fit64);
sum_dot!(sum_dot_fx64_0, Fx64<0>, raw64, exact_round_wide, fit64);
sum_dot!(sum_dot_fx64_40, Fx64<40>, raw64, exact_round_wide, fit64);
sum_dot!(sum_dot_fx64_62, Fx64<62>, raw64, exact_round_wide, fit64);

/// `Some(w)` for a `w` inside an i32.
fn fit32(w: i128) -> Option<i128> {
    (w == sat(w)).then_some(w)
}

// `a * b + c` rounded once: the exact sum over the scale, in 128 bits,
// rounded by the reference; `None` or the bound exactly when it leaves the
// type.
macro_rules! mul_add {
    ($name:ident, $ty:ty, $raw:ident, $round:ident, $fit:ident, $sat:ident) => {
        mod $name {
            use super::*;
            const ONE: i128 = <$ty>::ONE.raw() as i128;

            fn check(a: i128, b: i128, c: i128, m: Rounding) -> Result<(), TestCaseError> {
                let want = $round(a * b + c * ONE, ONE, m);
                let (x, y, z) = (
                    <$ty>::from_raw(a as _),
                    <$ty>::from_raw(b as _),
                    <$ty>::from_raw(c as _),
                );
                prop_assert_eq!(
                    x.checked_mul_add(y, z, m).map(|v| v.raw() as i128),
                    $fit(want)
                );
                prop_assert_eq!(x.saturating_mul_add(y, z, m).raw() as i128, $sat(want));
                Ok(())
            }

            proptest! {
                #[test]
                fn rounded_once(a in $raw(), b in $raw(), c in $raw(), m in mode()) {
                    check(a as i128, b as i128, c as i128, m)?;
                }

                // A factor beside 1 keeps the sum near the operands, so the
                // ends of the range are reached from both sides.
                #[test]
                fn near_the_range(a in $raw(), d in -3i128..=3, c in $raw(), m in mode()) {
                    check(a as i128, ONE + d, c as i128, m)?;
                    check(a as i128, -ONE + d, c as i128, m)?;
                }

                // By exactly 1 nothing is rounded: the exact sum.
                #[test]
                fn by_one_is_the_sum(a in $raw(), c in $raw(), m in mode()) {
                    let (x, z) = (<$ty>::from_raw(a), <$ty>::from_raw(c));
                    prop_assert_eq!(x.checked_mul_add(<$ty>::ONE, z, m), x.checked_add(z));
                    prop_assert_eq!(x.saturating_mul_add(<$ty>::ONE, z, m), x.saturating_add(z));
                }
            }
        }
    };
}
mul_add!(mul_add_dec0, Dec32<0>, raw, exact_round, fit32, sat);
mul_add!(mul_add_dec2, Dec32<2>, raw, exact_round, fit32, sat);
mul_add!(mul_add_dec9, Dec32<9>, raw, exact_round, fit32, sat);
mul_add!(mul_add_fx0, Fx32<0>, raw, exact_round, fit32, sat);
mul_add!(mul_add_fx24, Fx32<24>, raw, exact_round, fit32, sat);
mul_add!(mul_add_fx30, Fx32<30>, raw, exact_round, fit32, sat);
mul_add!(
    mul_add_dec64_0,
    Dec64<0>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);
mul_add!(
    mul_add_dec64_4,
    Dec64<4>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);
mul_add!(
    mul_add_dec64_18,
    Dec64<18>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);
mul_add!(
    mul_add_fx64_0,
    Fx64<0>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);
mul_add!(
    mul_add_fx64_40,
    Fx64<40>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);
mul_add!(
    mul_add_fx64_62,
    Fx64<62>,
    raw64,
    exact_round_wide,
    fit64,
    sat64
);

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

/// Raw integers of a bus field: small, of 32 bits either way, and extreme.
fn bus_raw() -> impl Strategy<Value = i64> {
    prop_oneof![
        -70_000i64..70_000,
        (i32::MIN as i64)..=(u32::MAX as i64),
        any::<i64>(),
        (0u32..63).prop_map(|k| 1i64 << k),
        (0u32..64).prop_map(|k| (-1i64) << k)
    ]
}

/// A factor: small as in a bus database, or any non-zero raw value.
fn factor() -> impl Strategy<Value = i32> {
    prop_oneof![1i32..2000, -2000i32..0, raw()].prop_filter("not zero", |f| *f != 0)
}

macro_rules! signal {
    ($name:ident, $d:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn decode(r in bus_raw(), f in factor(), o in raw()) {
                    let coding = Linear::<$d>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
                    let want = (r as i128) * (f as i128) + (o as i128);
                    let got = coding.checked_decode(r);
                    prop_assert_eq!(got.map(|v| v.raw() as i128), fit(want));
                    // Encoding a decoded value gives the raw integer back.
                    if let Some(v) = got {
                        for m in MODES {
                            prop_assert_eq!(coding.encode(v, m), r);
                        }
                    }
                }

                #[test]
                fn encode(v in raw(), f in factor(), o in raw(), m in mode()) {
                    let coding = Linear::<$d>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
                    let want = exact_round((v as i128) - (o as i128), f as i128, m);
                    prop_assert_eq!(coding.encode(Dec32::from_raw(v), m) as i128, want);
                }

                #[test]
                fn def(
                    r in -300i64..600, v in -700i32..1400, f in prop_oneof![1i32..6, -5i32..0],
                    o in -50i32..50, lo in -10i64..300, len in -5i64..300,
                    na in proptest::option::of(-10i64..520), err in proptest::option::of(-10i64..520),
                    m in mode(),
                ) {
                    let coding = Linear::<$d>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
                    let def = SignalDef { coding, raw_min: lo, raw_max: lo + len, not_available: na, error: err };
                    let reserved = na == Some(r) || err == Some(r);
                    let want = if na == Some(r) {
                        Signal::NotAvailable
                    } else if err == Some(r) {
                        Signal::Error
                    } else if r < lo || r > lo + len {
                        Signal::OutOfRange
                    } else {
                        Signal::Valid(Dec32::from_raw((r * f as i64 + o as i64) as i32))
                    };
                    prop_assert_eq!(def.decode(r), want);
                    prop_assert_eq!(def.decode(r).is_valid(), !reserved && r >= lo && r <= lo + len);
                    // A value is sent only as a valid raw integer.
                    let q = exact_round((v - o) as i128, f as i128, m) as i64;
                    let sendable = q >= lo && q <= lo + len && na != Some(q) && err != Some(q);
                    let sent = def.checked_encode(Dec32::from_raw(v), m);
                    prop_assert_eq!(sent, sendable.then_some(q));
                    if let Some(q) = sent {
                        prop_assert!(def.decode(q).is_valid());
                    }
                }

                /// Any value and coding, a range wider than 32 bits: the
                /// rounded raw integer is sent only if its own value fits.
                #[test]
                fn def_wide(v in raw(), f in factor(), o in raw(), m in mode()) {
                    let coding = Linear::<$d>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
                    let def = SignalDef {
                        coding, raw_min: -(1i64 << 33), raw_max: 1i64 << 33, not_available: None, error: None,
                    };
                    let q = exact_round((v as i128) - (o as i128), f as i128, m);
                    let back = fit(q * (f as i128) + (o as i128));
                    let sent = def.checked_encode(Dec32::from_raw(v), m);
                    prop_assert_eq!(sent.map(|q| q as i128), back.map(|_| q));
                    if let Some(sent) = sent {
                        prop_assert_eq!(def.decode(sent).valid().map(|x| x.raw() as i128), back);
                    }
                }

                /// The text of a signal: that of the value with the same
                /// flags, or the word of the state placed in the field as
                /// the standard library places a string.
                #[test]
                fn display(v in raw(), state in 0u8..4, w in 0usize..24, p in 0usize..4) {
                    let x = Dec32::<$d>::from_raw(v);
                    let (signal, word) = match state {
                        0 => (Signal::Valid(x), None),
                        1 => (Signal::NotAvailable, Some("not available")),
                        2 => (Signal::Error, Some("error")),
                        _ => (Signal::OutOfRange, Some("out of range")),
                    };
                    match word {
                        None => {
                            prop_assert_eq!(signal.to_string(), x.to_string());
                            prop_assert_eq!(format!("{signal:w$}"), format!("{x:w$}"));
                            prop_assert_eq!(format!("{signal:<w$}"), format!("{x:<w$}"));
                            prop_assert_eq!(format!("{signal:*^w$}"), format!("{x:*^w$}"));
                            prop_assert_eq!(format!("{signal:>+w$.p$}"), format!("{x:>+w$.p$}"));
                            prop_assert_eq!(format!("{signal:0w$}"), format!("{x:0w$}"));
                        }
                        Some(word) => {
                            prop_assert_eq!(signal.to_string(), word);
                            prop_assert_eq!(format!("{signal:w$}"), format!("{word:>w$}"));
                            prop_assert_eq!(format!("{signal:>w$}"), format!("{word:>w$}"));
                            prop_assert_eq!(format!("{signal:<w$}"), format!("{word:<w$}"));
                            prop_assert_eq!(format!("{signal:^w$}"), format!("{word:^w$}"));
                            prop_assert_eq!(format!("{signal:*^w$}"), format!("{word:*^w$}"));
                            prop_assert_eq!(format!("{signal:#<w$}"), format!("{word:#<w$}"));
                            // The flags that do not apply to a word.
                            prop_assert_eq!(format!("{signal:^+0w$.p$}"), format!("{word:^w$}"));
                        }
                    }
                }
            }
        }
    };
}

macro_rules! fx_display {
    ($name:ident, $f:literal, $digits:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let shown = Fx32::<$f>::from_raw(r).display::<$digits>(m);
                let want = exact_round((r as i128) * 10i128.pow($digits), 1i128 << $f, m);
                prop_assert_eq!(shown.scaled() as i128, want);
                // Independent check of the text: without the point it is
                // the rounded integer, and the point sits DIGITS from the end.
                let text = shown.to_string();
                let digits: String = text.chars().filter(|c| *c != '.').collect();
                prop_assert_eq!(digits.parse::<i128>().ok(), Some(want));
                match text.find('.') {
                    Some(i) => {
                        prop_assert_eq!(text.len() - i - 1, $digits as usize);
                        prop_assert!(i > usize::from(want < 0), "an integer digit precedes the point");
                    }
                    None => prop_assert_eq!($digits, 0),
                }
                prop_assert_eq!(text.starts_with('-'), want < 0);
                // Reading the text as a decimal gives the same number.
                if let Ok(back) = text.parse::<Dec32<$digits>>() {
                    prop_assert_eq!(back.raw() as i128, want);
                } else {
                    prop_assert!(fit(want).is_none());
                }
                // The flags place the rounded value and do not round again.
                let (w, p) = ((r.unsigned_abs() % 28) as usize, (r.unsigned_abs() % 13) as usize);
                for (flags, text) in flag_texts!(shown, w, p) {
                    prop_assert_eq!(&text, &display_ref(want, $digits, flags), "{:?}", flags);
                }
            }
        }
    };
}

signal!(signal_0, 0u32);
signal!(signal_2, 2u32);
signal!(signal_9, 9u32);

fx_display!(fx_display_16_4, 16u32, 4u32);
fx_display!(fx_display_24_9, 24u32, 9u32);
fx_display!(fx_display_30_9, 30u32, 9u32);
fx_display!(fx_display_30_0, 30u32, 0u32);
fx_display!(fx_display_0_0, 0u32, 0u32);
fx_display!(fx_display_0_9, 0u32, 9u32);
fx_display!(fx_display_1_0, 1u32, 0u32);
fx_display!(fx_display_8_8, 8u32, 8u32);
fx_display!(fx_display_3_1, 3u32, 1u32);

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

/// Decimal text into a binary value: the exact value of the text rounded
/// once, against big integers; a tie written out exactly and the texts next
/// to it, against the rounding of a half; the exact text of a value, read
/// back in every mode.
macro_rules! fx_parse {
    ($name:ident, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn any_text(text in prop_oneof![
                    // Well formed, with many more digits than the format holds.
                    "-?[0-9]{1,6}(\\.[0-9]{0,40})?",
                    // Around the ends of the range of every format.
                    "-?(1|2|127|128|32767|32768|2147483647|2147483648)(\\.[0-9]{0,12})?",
                    "-?(1|32767|2147483647)\\.9{1,40}[0-9]{0,2}",
                    // Anything made of the alphabet, mostly malformed.
                    "[-+0-9. e]{0,8}",
                ], m in mode()) {
                    let got = Fx32::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx32_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn ties(r in raw(), tail in "(|0{1,30}|0{0,30}[1-9]|[0-9]{1,6})", m in mode()) {
                    // (2r + 1) / 2^(F+1) lies half way between r and r + 1.
                    let tie = binary_text(2 * r as i128 + 1, $f + 1);
                    let exact = fit(exact_round(2 * r as i128 + 1, 2, m));
                    let got = Fx32::<$f>::parse(&tie, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got.ok(), exact, "{:?} {:?}", tie, m);
                    // More digits after the tie: still a tie, or just above.
                    let text = format!("{tie}{tail}");
                    let got = Fx32::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx32_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                    if tail.bytes().any(|b| b != b'0') {
                        // Above the tie in magnitude: the nearest modes agree.
                        let away = if r >= 0 { r as i128 + 1 } else { r as i128 };
                        if !matches!(m, Rounding::Floor | Rounding::Ceil | Rounding::Trunc) {
                            prop_assert_eq!(got.ok(), fit(away), "{:?} {:?}", text, m);
                        }
                    }
                }

                #[test]
                fn exact_text(r in raw(), zeros in 0usize..20, m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    let text = binary_text(r as i128, $f);
                    prop_assert_eq!(Fx32::parse(&text, m), Ok(x), "{:?}", text);
                    if text.contains('.') {
                        let longer = format!("{text}{}", "0".repeat(zeros));
                        prop_assert_eq!(Fx32::parse(&longer, m), Ok(x), "{:?}", longer);
                    }
                }
            }
        }
    };
}

fx_parse!(fx_parse_0, 0u32);
fx_parse!(fx_parse_1, 1u32);
fx_parse!(fx_parse_8, 8u32);
fx_parse!(fx_parse_16, 16u32);
fx_parse!(fx_parse_24, 24u32);
fx_parse!(fx_parse_30, 30u32);

macro_rules! fx64_parse {
    ($name:ident, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn any_text(text in prop_oneof![
                    "-?[0-9]{1,20}(\\.[0-9]{0,70})?",
                    "-?(1|2|2147483647|2147483648|9223372036854775807|9223372036854775808)(\\.[0-9]{0,24})?",
                    "-?(1|2147483647|9223372036854775807)\\.9{1,70}[0-9]{0,2}",
                    "[-+0-9. e]{0,8}",
                ], m in mode()) {
                    let got = Fx64::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx64_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn ties(r in raw64(), tail in "(|0{1,30}|0{0,30}[1-9]|[0-9]{1,6})", m in mode()) {
                    let tie = binary_text(2 * r as i128 + 1, $f + 1);
                    let exact = fit64(exact_round_wide(2 * r as i128 + 1, 2, m));
                    let got = Fx64::<$f>::parse(&tie, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got.ok(), exact, "{:?} {:?}", tie, m);
                    let text = format!("{tie}{tail}");
                    let got = Fx64::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx64_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn exact_text(r in raw64(), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    let text = binary_text(r as i128, $f);
                    prop_assert_eq!(Fx64::parse(&text, m), Ok(x), "{:?}", text);
                }
            }
        }
    };
}

fx64_parse!(fx64_parse_0, 0u32);
fx64_parse!(fx64_parse_1, 1u32);
fx64_parse!(fx64_parse_32, 32u32);
fx64_parse!(fx64_parse_48, 48u32);
fx64_parse!(fx64_parse_62, 62u32);

proptest! {
    /// The text of `display` with at least as many digits as fractional
    /// bits is read back to the same value, whatever the two modes.
    #[test]
    fn fx_parse_reads_display_back(r in raw(), shown in mode(), read in mode()) {
        let x = Fx32::<9>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<9>(shown).to_string(), read), Ok(x));
        let x = Fx32::<4>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<4>(shown).to_string(), read), Ok(x));
        prop_assert_eq!(Fx32::parse(&x.display::<9>(shown).to_string(), read), Ok(x));
        let x = Fx32::<0>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<0>(shown).to_string(), read), Ok(x));
        // With fewer digits than bits the text is rounded: reading it gives
        // the rounding of that text, which the reference computes.
        let y = Fx32::<16>::from_raw(r);
        let text = y.display::<4>(shown).to_string();
        let got = Fx32::<16>::parse(&text, read).map(|v| v.raw() as i128);
        prop_assert_eq!(got, fx32_parse_ref(&text, 16, read));
    }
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

/// Sign and ordering helpers of one type, against arithmetic on 128 bits:
/// the sign, the two predicates, the clamped negation and absolute value,
/// the distance (checked and clamped) and the mean in every mode.
macro_rules! sign_ordering {
    ($name:ident, $ty:ty, $int:ty, $raw:expr) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn sign(a in $raw) {
                    let x = <$ty>::from_raw(a);
                    prop_assert_eq!(x.signum() as i128, (a as i128).signum());
                    prop_assert_eq!(x.is_zero(), a == 0);
                    prop_assert_eq!(x.is_negative(), a < 0);
                    let clamp = |v: i128| v.clamp(<$int>::MIN as i128, <$int>::MAX as i128);
                    prop_assert_eq!(x.saturating_neg().raw() as i128, clamp(-(a as i128)));
                    prop_assert_eq!(x.saturating_abs().raw() as i128, clamp((a as i128).abs()));
                    prop_assert_eq!(x.checked_neg().is_some(), x.saturating_neg().raw() as i128 == -(a as i128));
                }

                #[test]
                fn abs_diff(a in $raw, b in $raw) {
                    let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
                    let want = (a as i128 - b as i128).abs();
                    let fits = want <= <$int>::MAX as i128;
                    prop_assert_eq!(x.checked_abs_diff(y).map(|v| v.raw() as i128), fits.then_some(want));
                    prop_assert_eq!(x.saturating_abs_diff(y).raw() as i128, want.min(<$int>::MAX as i128));
                    prop_assert_eq!(x.checked_abs_diff(y), y.checked_abs_diff(x));
                }

                #[test]
                fn midpoint(a in $raw, b in $raw, m in mode()) {
                    let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
                    let want = exact_round(a as i128 + b as i128, 2, m);
                    prop_assert_eq!(x.midpoint(y, m).raw() as i128, want);
                    prop_assert_eq!(x.midpoint(y, m), y.midpoint(x, m));
                    prop_assert!(a.min(b) as i128 <= want && want <= a.max(b) as i128);
                }

                /// Neighbours and equal operands: the odd sums, where the
                /// mode decides, at both ends of the range.
                #[test]
                fn midpoint_near(a in $raw, k in -3i128..=3, m in mode()) {
                    let b = (a as i128 + k).clamp(<$int>::MIN as i128, <$int>::MAX as i128) as $int;
                    let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
                    let want = exact_round(a as i128 + b as i128, 2, m);
                    prop_assert_eq!(x.midpoint(y, m).raw() as i128, want);
                }
            }
        }
    };
}
sign_ordering!(sign_dec32, Dec32<2>, i32, raw());
sign_ordering!(sign_fx32, Fx32<24>, i32, raw());
sign_ordering!(sign_dec64, Dec64<4>, i64, raw64());
sign_ordering!(sign_fx64, Fx64<40>, i64, raw64());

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
atan!(atan_dec2_fx24, 2, 24);
atan!(atan_dec0_fx0, 0, 0);
atan!(atan_dec9_fx30, 9, 30);
atan!(atan_dec4_fx16, 4, 16);
atan!(atan_dec1_fx1, 1, 1);
atan!(atan_dec8_fx29, 8, 29);

/// Samples of a filter: any raw value, or values of a narrow band.
fn samples(max: usize) -> impl Strategy<Value = Vec<i32>> {
    prop_oneof![
        proptest::collection::vec(raw(), 0..max),
        (raw(), 0i32..50).prop_flat_map(move |(base, width)| {
            proptest::collection::vec(
                (0..=width).prop_map(move |d| base.saturating_add(d)),
                0..max,
            )
        }),
    ]
}

proptest! {
    /// The recursion of the book, on exact integers: the output is the
    /// rounded state, and the state moves by the sample minus the output.
    #[test]
    fn low_pass(shift in 0u32..=30, y0 in raw(), xs in samples(60), m in mode()) {
        let mut filter = LowPass::<12>::new(shift, Fx32::from_raw(y0), m).unwrap();
        let mut state = (y0 as i128) << shift;
        let (mut lo, mut hi) = (y0, y0);
        prop_assert_eq!(filter.value().raw(), y0);
        for x in xs {
            state += x as i128 - exact_round(state, 1 << shift, m);
            let want = exact_round(state, 1 << shift, m);
            let got = filter.update(Fx32::from_raw(x)).raw();
            prop_assert_eq!(got as i128, want);
            prop_assert_eq!(filter.value().raw(), got);
            // Between the smallest and the largest value seen so far.
            (lo, hi) = (lo.min(x), hi.max(x));
            prop_assert!(lo <= got && got <= hi);
        }
    }

    /// Against the filter computed without rounding, y + (x - y) / 2^shift
    /// as an exact fraction: less than two steps away for `Trunc`, less
    /// than one for `Floor` and `Ceil`, at most one for a nearest mode.
    #[test]
    fn low_pass_follows_the_exact_filter(
        shift in 0u32..=4, y0 in raw(), xs in samples(20), m in mode(),
    ) {
        let mut filter = LowPass::<12>::new(shift, Fx32::from_raw(y0), m).unwrap();
        // The exact output is num / 2^bits.
        let (mut num, mut bits) = (y0 as i128, 0u32);
        for x in xs {
            // Y + (x - Y) / 2^k = (Y (2^k - 1) + x) / 2^k
            num = num * ((1 << shift) - 1) + ((x as i128) << bits);
            bits += shift;
            let got = filter.update(Fx32::from_raw(x)).raw() as i128;
            let twice_err = 2 * ((got << bits) - num).abs();
            match m {
                Rounding::Trunc => prop_assert!(twice_err < 4 << bits, "{got} {num} {bits}"),
                Rounding::Floor | Rounding::Ceil => {
                    prop_assert!(twice_err < 2 << bits, "{got} {num} {bits}")
                }
                _ => prop_assert!(twice_err <= 2 << bits, "{got} {num} {bits}"),
            }
        }
    }

    /// A constant input is reached exactly, without overshoot, and kept.
    #[test]
    fn low_pass_reaches_its_input(shift in 0u32..=8, y0 in raw(), x in raw(), m in mode()) {
        let mut filter = LowPass::<12>::new(shift, Fx32::from_raw(y0), m).unwrap();
        let (mut last, mut steps) = (y0, 0u32);
        while last != x {
            let y = filter.update(Fx32::from_raw(x)).raw();
            let towards = if y0 < x { last <= y && y <= x } else { x <= y && y <= last };
            prop_assert!(towards);
            last = y;
            steps += 1;
            // The bound of the book: 45 times 2^shift samples.
            prop_assert!(steps <= 45 << shift, "{steps}");
        }
        for _ in 0..5 {
            prop_assert_eq!(filter.update(Fx32::from_raw(x)).raw(), x);
        }
    }
}

macro_rules! moving_average {
    ($name:ident, $n:literal) => {
        proptest! {
            /// The rounded mean of the last samples, at most the window.
            #[test]
            fn $name(xs in samples(40), m in mode()) {
                let mut mean = MovingAverage::<12, $n>::new();
                prop_assert_eq!(mean.value(m), None);
                for (k, &x) in xs.iter().enumerate() {
                    mean.update(Fx32::from_raw(x));
                    let window = &xs[(k + 1).saturating_sub($n)..=k];
                    let sum: i128 = window.iter().map(|&v| v as i128).sum();
                    prop_assert_eq!(mean.len(), window.len());
                    let got = mean.value(m).unwrap().raw();
                    prop_assert_eq!(got as i128, exact_round(sum, window.len() as i128, m));
                    let (lo, hi) = (window.iter().min().unwrap(), window.iter().max().unwrap());
                    prop_assert!(*lo <= got && got <= *hi);
                }
                // After a reset it behaves as a new window.
                mean.reset();
                prop_assert!(mean.is_empty());
                prop_assert_eq!(mean.value(m), None);
                let mut fresh = MovingAverage::<12, $n>::new();
                for &x in xs.iter().rev() {
                    mean.update(Fx32::from_raw(x));
                    fresh.update(Fx32::from_raw(x));
                    prop_assert_eq!(mean.len(), fresh.len());
                    prop_assert_eq!(mean.value(m), fresh.value(m));
                }
            }
        }
    };
}

moving_average!(moving_average_1, 1usize);
moving_average!(moving_average_2, 2usize);
moving_average!(moving_average_5, 5usize);
moving_average!(moving_average_16, 16usize);

macro_rules! integrator {
    ($name:ident, $g:literal) => {
        proptest! {
            /// The exact sum times the step, held between the largest sums
            /// that stay inside the limits, and rounded when read.
            #[test]
            fn $name(
                dt in prop_oneof![1i32..5000, 1i32..=i32::MAX],
                min in prop_oneof![-100_000i32..=0, i32::MIN..=0],
                max in prop_oneof![0i32..100_000, 0i32..=i32::MAX],
                xs in samples(40), m in mode(),
            ) {
                let (lo_raw, hi_raw) = (Fx32::<12>::from_raw(min), Fx32::<12>::from_raw(max));
                let built = Integrator::new(Fx32::<$g>::from_raw(dt), lo_raw, hi_raw);
                let one: i128 = 1 << $g;
                let lo = exact_round(min as i128 * one, dt as i128, Rounding::Ceil);
                let hi = exact_round(max as i128 * one, dt as i128, Rounding::Floor);
                // Refused exactly when no whole step fits on either side.
                prop_assert_eq!(built.is_some(), lo < hi);
                let Some(mut integral) = built else { return Ok(()) };
                let (mut sum, mut free, mut clamped) = (0i128, 0i128, false);
                prop_assert_eq!(integral.value(m).raw(), 0);
                for x in xs {
                    integral.saturating_update(Fx32::from_raw(x));
                    free += x as i128;
                    clamped |= sum + x as i128 != (sum + x as i128).clamp(lo, hi);
                    sum = (sum + x as i128).clamp(lo, hi);
                    let got = integral.value(m).raw();
                    prop_assert_eq!(got as i128, exact_round(sum * dt as i128, one, m));
                    prop_assert!(min <= got && got <= max);
                    prop_assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
                    // Until a limit acts, the value is the integral rounded once.
                    if !clamped {
                        prop_assert_eq!(got as i128, exact_round(free * dt as i128, one, m));
                    }
                }
                integral.reset();
                prop_assert_eq!(integral.value(m).raw(), 0);
            }
        }
    };
}

integrator!(integrator_0, 0u32);
integrator!(integrator_10, 10u32);
integrator!(integrator_16, 16u32);
integrator!(integrator_30, 30u32);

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

/// The rounded quotient of the definition: the one integer beside the exact
/// quotient that the definition of the mode accepts, and the only one.
fn round64(n: i128, d: i128, m: Rounding) -> i128 {
    let q = exact_round_wide(n, d, m);
    assert!(!is_rounded_quotient_wide(n, d, m, q - 1));
    assert!(!is_rounded_quotient_wide(n, d, m, q + 1));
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
                    let clamped = T::from_raw(a).saturating_div(T::from_raw(b), m).map(|v| v.raw() as i128);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                        prop_assert_eq!(clamped, None);
                    } else {
                        // The same rational over a positive divisor.
                        let (n, d) = (a as i128 * ONE, b as i128);
                        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                        prop_assert_eq!(got, fit64(round64(n, d, m)));
                        prop_assert_eq!(clamped, Some(sat64(round64(n, d, m))));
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
                fn euclid(a in raw64(), b in raw64()) {
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), fit64(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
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
                    prop_assert_eq!(x.fract().raw() as i128, a as i128 % ONE);
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!(whole * ONE + x.fract().raw() as i128, a as i128);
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
                    let clamped = T::from_raw(a).saturating_div(T::from_raw(b), m).map(|v| v.raw() as i128);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                        prop_assert_eq!(clamped, None);
                    } else {
                        let (n, d) = (a as i128 * ONE, b as i128);
                        let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
                        prop_assert_eq!(got, fit64(round64(n, d, m)));
                        prop_assert_eq!(clamped, Some(sat64(round64(n, d, m))));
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
                fn euclid(a in raw64(), b in raw64()) {
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), fit64(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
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
                    prop_assert_eq!(x.fract().raw() as i128, a as i128 % ONE);
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!(whole * ONE + x.fract().raw() as i128, a as i128);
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
                fn text_flags(a in raw64(), w in 0usize..44, p in 0usize..24) {
                    let x = T::from_raw(a);
                    for (flags, text) in flag_texts!(x, w, p) {
                        prop_assert_eq!(&text, &display_ref(a as i128, $d, flags), "{:?}", flags);
                    }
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
                            prop_assert!(!frac.is_empty() && frac.len() as u32 == $d && !int.is_empty());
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

/// The decimal text of a 64-bit binary value: the exact value rounded once,
/// its text, and the text of `Fx32::display` when the value fits 32 bits.
macro_rules! fx64_display {
    ($name:ident, $f:literal, $digits:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw64(), m in mode()) {
                let shown = Fx64::<$f>::from_raw(r).display::<$digits>(m);
                let want = round64((r as i128) * 10i128.pow($digits), 1i128 << $f, m);
                prop_assert_eq!(shown.scaled(), want);
                // Independent check of the text: without the point it is
                // the rounded integer, and the point sits DIGITS from the end.
                let text = shown.to_string();
                let digits: String = text.chars().filter(|c| *c != '.').collect();
                prop_assert_eq!(digits.parse::<i128>().ok(), Some(want));
                match text.find('.') {
                    Some(i) => {
                        prop_assert_eq!(text.len() - i - 1, $digits as usize);
                        prop_assert!(i > usize::from(want < 0), "an integer digit precedes the point");
                    }
                    None => prop_assert_eq!($digits, 0),
                }
                prop_assert_eq!(text.starts_with('-'), want < 0);
                // Reading the text as a decimal gives the same number.
                if let Ok(back) = text.parse::<Dec64<$digits>>() {
                    prop_assert_eq!(back.raw() as i128, want);
                } else {
                    prop_assert!(fit64(want).is_none());
                }
            }
        }
    };
}

/// A value that fits 32 bits: the text of `Fx32::display`.
macro_rules! fx64_display_narrow {
    ($name:ident, $f:literal, $digits:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let narrow = Fx32::<$f>::from_raw(r);
                let wide = narrow.to_fx64().display::<$digits>(m);
                prop_assert_eq!(wide.scaled(), narrow.display::<$digits>(m).scaled() as i128);
                prop_assert_eq!(wide.to_string(), narrow.display::<$digits>(m).to_string());
            }
        }
    };
}

fx64_display!(fx64_display_32_12, 32u32, 12u32);
fx64_display!(fx64_display_62_18, 62u32, 18u32);
fx64_display!(fx64_display_62_0, 62u32, 0u32);
fx64_display!(fx64_display_0_0, 0u32, 0u32);
fx64_display!(fx64_display_0_18, 0u32, 18u32);
fx64_display!(fx64_display_1_0, 1u32, 0u32);
fx64_display!(fx64_display_16_16, 16u32, 16u32);
fx64_display!(fx64_display_48_9, 48u32, 9u32);
fx64_display!(fx64_display_3_1, 3u32, 1u32);
fx64_display_narrow!(fx64_display_narrow_16_4, 16u32, 4u32);
fx64_display_narrow!(fx64_display_narrow_30_9, 30u32, 9u32);
fx64_display_narrow!(fx64_display_narrow_0_9, 0u32, 9u32);
fx64_display_narrow!(fx64_display_narrow_24_0, 24u32, 0u32);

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
                    } else if $d == 0 && $f == 0 {
                        // No digit and no bit: the identity in every mode.
                        prop_assert_eq!(z, Some(a as i128));
                    } else if nearest(there) || $directed {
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

// ---- Interpolation on the 64-bit types ----

/// A weight in `[0, scale]`, biased to the ends and the middle.
fn weight64(scale: i64) -> impl Strategy<Value = i64> {
    prop_oneof![
        0..=scale,
        Just(0),
        Just(scale),
        Just(scale / 2),
        (0..=3i64).prop_map(move |k| (scale - k).max(0)),
        (0..=3i64).prop_map(move |k| (scale / 2 + k - 1).clamp(0, scale)),
    ]
}

macro_rules! lerp64 {
    ($name:ident, $d:literal, $f:literal, $td:literal, $tf:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn fx(a in raw64(), b in raw64(), t in weight64(1 << $tf), m in mode()) {
                    let got = Fx64::<$f>::from_raw(a)
                        .checked_lerp(Fx64::from_raw(b), Fx64::<$tf>::from_raw(t), m)
                        .expect("weight in range");
                    let want = interp_ref_wide(a, b, t as u64, 1 << $tf, m);
                    prop_assert_eq!(got.raw() as i128, want);
                    prop_assert!(a.min(b) <= got.raw() && got.raw() <= a.max(b));
                }

                #[test]
                fn dec(a in raw64(), b in raw64(), t in weight64(10i64.pow($td)), m in mode()) {
                    let got = Dec64::<$d>::from_raw(a)
                        .checked_lerp(Dec64::from_raw(b), Dec64::<$td>::from_raw(t), m)
                        .expect("weight in range");
                    let want = interp_ref_wide(a, b, t as u64, 10u64.pow($td), m);
                    prop_assert_eq!(got.raw() as i128, want);
                    prop_assert!(a.min(b) <= got.raw() && got.raw() <= a.max(b));
                }

                #[test]
                fn outside(a in raw64(), b in raw64(), t in raw64(), m in mode()) {
                    let fx = Fx64::<$f>::from_raw(a).checked_lerp(Fx64::from_raw(b), Fx64::<$tf>::from_raw(t), m);
                    prop_assert_eq!(fx.is_some(), (0..=1i64 << $tf).contains(&t));
                    let dec = Dec64::<$d>::from_raw(a).checked_lerp(Dec64::from_raw(b), Dec64::<$td>::from_raw(t), m);
                    prop_assert_eq!(dec.is_some(), (0..=10i64.pow($td)).contains(&t));
                }

                /// A value that fits 32 bits gives the same result through
                /// the 64-bit type, whenever the weight format exists on 32
                /// bits.
                #[test]
                fn same_as_32_bits(a in raw(), b in raw(), t in raw(), m in mode()) {
                    if $tf <= 30 {
                        let t = t.rem_euclid((1 << ($tf as u32).min(30)) + 2) - 1;
                        let narrow = Fx32::<{ if $f <= 30 { $f } else { 30 } }>::from_raw(a)
                            .checked_lerp(Fx32::from_raw(b), Fx32::<{ if $tf <= 30 { $tf } else { 30 } }>::from_raw(t), m);
                        let wide = Fx64::<$f>::from_raw(a as i64)
                            .checked_lerp(Fx64::from_raw(b as i64), Fx64::<$tf>::from_raw(t as i64), m);
                        prop_assert_eq!(narrow.map(|v| v.raw() as i64), wide.map(|v| v.raw()));
                    }
                    if $td <= 9 {
                        let t = t.rem_euclid(10i32.pow(($td as u32).min(9)) + 2) - 1;
                        let narrow = Dec32::<{ if $d <= 9 { $d } else { 9 } }>::from_raw(a)
                            .checked_lerp(Dec32::from_raw(b), Dec32::<{ if $td <= 9 { $td } else { 9 } }>::from_raw(t), m);
                        let wide = Dec64::<$d>::from_raw(a as i64)
                            .checked_lerp(Dec64::from_raw(b as i64), Dec64::<$td>::from_raw(t as i64), m);
                        prop_assert_eq!(narrow.map(|v| v.raw() as i64), wide.map(|v| v.raw()));
                    }
                }
            }
        }
    };
}
lerp64!(lerp64_dec2_fx24, 2, 24, 2, 24);
lerp64!(lerp64_dec0_fx0, 0, 0, 0, 0);
lerp64!(lerp64_dec18_fx62, 18, 62, 18, 62);
lerp64!(lerp64_dec4_fx32, 4, 32, 1, 8);
lerp64!(lerp64_dec1_fx8, 1, 8, 18, 62);
lerp64!(lerp64_dec12_fx48, 12, 48, 9, 30);

/// [`table`] for the 64-bit types: up to eight strictly increasing points
/// over the whole `i64` range, and an abscissa.
fn table64() -> impl Strategy<Value = (Vec<i64>, Vec<i64>, i64)> {
    (
        proptest::collection::btree_set(raw64(), 1..=8),
        raw64(),
        any::<bool>(),
    )
        .prop_flat_map(|(set, any_x, small)| {
            let xs: Vec<i64> = set.into_iter().collect();
            let n = xs.len();
            let (lo, hi) = (xs[0], xs[n - 1]);
            let mid = |i: usize| ((xs[i] as i128 + xs[(i + 1).min(n - 1)] as i128) / 2) as i64;
            let near: Vec<i64> = (0..n)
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
                (-3..=3i64).boxed()
            } else {
                raw64().boxed()
            };
            (Just(xs), proptest::collection::vec(y, n), pick)
        })
}

/// The reference for a 64-bit table: scan for the segment, then the exact
/// value.
fn interp_ref64(xs: &[i64], ys: &[i64], x: i64, m: Rounding) -> Option<i128> {
    if x < xs[0] || x > xs[xs.len() - 1] {
        return None;
    }
    for i in 0..xs.len() {
        if xs[i] == x {
            return Some(ys[i] as i128);
        }
        if i + 1 < xs.len() && xs[i] < x && x < xs[i + 1] {
            let (num, den) = (x.abs_diff(xs[i]), xs[i + 1].abs_diff(xs[i]));
            return Some(interp_ref_wide(ys[i], ys[i + 1], num, den, m));
        }
    }
    unreachable!("x is inside a sorted table")
}

proptest! {
    #[test]
    fn fx64_interp((xs, ys, x) in table64(), m in mode()) {
        let fx: Vec<Fx64<12>> = xs.iter().map(|&r| Fx64::from_raw(r)).collect();
        let fy: Vec<Fx64<40>> = ys.iter().map(|&r| Fx64::from_raw(r)).collect();
        let got = Fx64::<12>::from_raw(x).checked_interp(&fx, &fy, m);
        prop_assert_eq!(got.map(|v| v.raw() as i128), interp_ref64(&xs, &ys, x, m));
    }

    #[test]
    fn dec64_interp((xs, ys, x) in table64(), m in mode()) {
        let dx: Vec<Dec64<1>> = xs.iter().map(|&r| Dec64::from_raw(r)).collect();
        let dy: Vec<Dec64<12>> = ys.iter().map(|&r| Dec64::from_raw(r)).collect();
        let got = Dec64::<1>::from_raw(x).checked_interp(&dx, &dy, m);
        prop_assert_eq!(got.map(|v| v.raw() as i128), interp_ref64(&xs, &ys, x, m));
    }

    /// Any slices at all, sorted or not, equal lengths or not: no panic, and
    /// a result comes from entries that hold or bracket the abscissa.
    #[test]
    fn interp64_never_panics(xs in proptest::collection::vec(raw64(), 0..6), ys in proptest::collection::vec(raw64(), 0..6), x in raw64(), m in mode()) {
        let fx: Vec<Fx64<12>> = xs.iter().map(|&r| Fx64::from_raw(r)).collect();
        let fy: Vec<Fx64<40>> = ys.iter().map(|&r| Fx64::from_raw(r)).collect();
        let got = Fx64::<12>::from_raw(x).checked_interp(&fx, &fy, m);
        if xs.is_empty() || xs.len() != ys.len() {
            prop_assert_eq!(got, None);
        } else if let Some(v) = got {
            let r = v.raw();
            let at_point = (0..xs.len()).any(|i| xs[i] == x && ys[i] == r);
            let bracketed = (0..xs.len() - 1).any(|i| {
                xs[i] <= x && x <= xs[i + 1] && ys[i].min(ys[i + 1]) <= r && r <= ys[i].max(ys[i + 1])
            });
            prop_assert!(at_point || bracketed);
        }
        let dx: Vec<Dec64<1>> = xs.iter().map(|&r| Dec64::from_raw(r)).collect();
        let dy: Vec<Dec64<12>> = ys.iter().map(|&r| Dec64::from_raw(r)).collect();
        let got_dec = Dec64::<1>::from_raw(x).checked_interp(&dx, &dy, m);
        prop_assert_eq!(got_dec.map(|v| v.raw()), got.map(|v| v.raw()));
    }

    /// A table that fits 32 bits gives the same value through the 64-bit
    /// types as through the 32-bit ones.
    #[test]
    fn interp64_same_as_32_bits((xs, ys, x) in table(), m in mode()) {
        let narrow_x: Vec<Fx32<12>> = xs.iter().map(|&r| Fx32::from_raw(r)).collect();
        let narrow_y: Vec<Fx32<20>> = ys.iter().map(|&r| Fx32::from_raw(r)).collect();
        let wide_x: Vec<Fx64<12>> = xs.iter().map(|&r| Fx64::from_raw(r as i64)).collect();
        let wide_y: Vec<Fx64<20>> = ys.iter().map(|&r| Fx64::from_raw(r as i64)).collect();
        let narrow = Fx32::<12>::from_raw(x).checked_interp(&narrow_x, &narrow_y, m);
        let wide = Fx64::<12>::from_raw(x as i64).checked_interp(&wide_x, &wide_y, m);
        prop_assert_eq!(narrow.map(|v| v.raw() as i64), wide.map(|v| v.raw()));
        let narrow_x: Vec<Dec32<1>> = xs.iter().map(|&r| Dec32::from_raw(r)).collect();
        let narrow_y: Vec<Dec32<3>> = ys.iter().map(|&r| Dec32::from_raw(r)).collect();
        let wide_x: Vec<Dec64<1>> = xs.iter().map(|&r| Dec64::from_raw(r as i64)).collect();
        let wide_y: Vec<Dec64<3>> = ys.iter().map(|&r| Dec64::from_raw(r as i64)).collect();
        let narrow = Dec32::<1>::from_raw(x).checked_interp(&narrow_x, &narrow_y, m);
        let wide = Dec64::<1>::from_raw(x as i64).checked_interp(&wide_x, &wide_y, m);
        prop_assert_eq!(narrow.map(|v| v.raw() as i64), wide.map(|v| v.raw()));
    }
}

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
            prop_assert_eq!(check_faithful_signed(v, neg, &y, m, &log_eta(10_000)), Ok(()));
        }
    }
}

/// Does the rounded root of `n` leave the `i64` range? The root is at least
/// `2^63` after rounding: from `2^126` on when rounded down, above
/// `(2^63 - 1)^2` when rounded up, above `(2^63 - 1/2)^2` to the nearest.
fn root_leaves_i64(n: u128, m: Rounding) -> bool {
    let max = i64::MAX as u128;
    match m {
        Rounding::Floor | Rounding::Trunc => n >= 1 << 126,
        Rounding::Ceil => n > max * max,
        // 4 n > (2^64 - 1)^2 = 4 max^2 + 4 max + 1.
        _ => n > max * max + max,
    }
}

/// The reference of a result of the 64-bit types: `Some` in the `i64`
/// range, where [`FAR`] never is.
fn fit_far(x: i128) -> Option<i128> {
    assert!(x.abs() <= FAR);
    fit64(x)
}

/// `a * b * up / down` of the magnitudes, with the sign of the product.
fn scaled_product(a: i64, b: i64, up: u128, down: u128, m: Rounding) -> i128 {
    let prod = a.unsigned_abs() as u128 * b.unsigned_abs() as u128;
    // The product is at most 2^126; `up` is one unless the product is
    // scaled up, where the reference takes it as it comes.
    let n = if up == 1 {
        U256::new(prod)
    } else {
        U256::mul(prod, up)
    };
    exact_round_256((a < 0) != (b < 0), n, down, m)
}

/// `a * up / (b * down)` of the magnitudes, with the sign of the quotient.
fn scaled_quotient(a: i64, b: i64, up: u128, down: u128, m: Rounding) -> i128 {
    let n = U256::mul(a.unsigned_abs() as u128, up);
    exact_round_256((a < 0) != (b < 0), n, b.unsigned_abs() as u128 * down, m)
}

/// The square root, the reciprocal and the hypotenuse of one 64-bit format,
/// with scale `$one`, against the definitions.
macro_rules! roots64 {
    ($name:ident, $t:ty, $one:expr) => {
        mod $name {
            use super::*;
            type T = $t;
            const ONE: u128 = $one;
            proptest! {
                #[test]
                fn sqrt(a in raw64(), m in mode()) {
                    let got = T::from_raw(a).checked_sqrt(m);
                    if a < 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let r = got.expect("the root of a value that is not negative").raw();
                        prop_assert!(r >= 0);
                        prop_assert!(is_rounded_sqrt_256(a as u128 * ONE, m, r as u128), "{}", r);
                    }
                }

                #[test]
                fn sqrt_of_a_square(k in any::<u64>(), m in mode()) {
                    // The smallest raw root whose square is a raw value:
                    // a power of the base with half the bits or digits.
                    let base: u128 = if ONE.is_multiple_of(10) { 10 } else { 2 };
                    let mut unit: u128 = 1;
                    while !(unit * unit).is_multiple_of(ONE) {
                        unit *= base;
                    }
                    // A multiple of it whose square is in range: up to the
                    // root of the largest value.
                    let top = sqrt_ref_256(i64::MAX as u128 * ONE, Rounding::Floor);
                    let r = (k as u128 % (top / unit + 1)) * unit;
                    let x = T::from_raw((r * r / ONE) as i64);
                    prop_assert_eq!(x.checked_sqrt(m), Some(T::from_raw(r as i64)));
                }

                #[test]
                fn sqrt_is_monotonic(a in raw64(), b in raw64(), m in mode()) {
                    let (lo, hi) = (a.min(b).max(0), a.max(b).max(0));
                    prop_assert!(T::from_raw(lo).checked_sqrt(m) <= T::from_raw(hi).checked_sqrt(m));
                }

                #[test]
                fn recip(a in raw64(), m in mode()) {
                    let got = T::from_raw(a).checked_recip(m).map(|v| v.raw() as i128);
                    if a == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let want = exact_round_256(a < 0, U256::new(ONE * ONE), a.unsigned_abs() as u128, m);
                        prop_assert_eq!(got, fit_far(want));
                    }
                }

                #[test]
                fn hypot(a in raw64(), b in raw64(), m in mode()) {
                    let (x, y) = (T::from_raw(a), T::from_raw(b));
                    let (ua, ub) = (a.unsigned_abs() as u128, b.unsigned_abs() as u128);
                    let n = ua * ua + ub * ub;
                    let got = x.checked_hypot(y, m);
                    prop_assert_eq!(got, y.checked_hypot(x, m));
                    match got {
                        Some(r) => {
                            let r = r.raw() as u128;
                            prop_assert!(is_rounded_sqrt_256(n, m, r), "{}", r);
                            prop_assert!(r >= ua && r >= ub);
                        }
                        // A None is a true overflow.
                        None => prop_assert!(root_leaves_i64(n, m)),
                    }
                    prop_assert_eq!(got.is_none(), root_leaves_i64(n, m));
                }
            }
        }
    };
}

roots64!(roots64_fx_0, Fx64<0>, 1);
roots64!(roots64_fx_1, Fx64<1>, 1 << 1);
roots64!(roots64_fx_17, Fx64<17>, 1 << 17);
roots64!(roots64_fx_32, Fx64<32>, 1 << 32);
roots64!(roots64_fx_62, Fx64<62>, 1 << 62);
roots64!(roots64_dec_0, Dec64<0>, 1);
roots64!(roots64_dec_2, Dec64<2>, 100);
roots64!(roots64_dec_9, Dec64<9>, 10u128.pow(9));
roots64!(roots64_dec_12, Dec64<12>, 10u128.pow(12));
roots64!(roots64_dec_18, Dec64<18>, 10u128.pow(18));

/// The product and the quotient of two 64-bit formats into a third, with
/// `$scale(n)` the scale of `n` bits or digits, against the definition.
macro_rules! to64 {
    ($name:ident, $ty:ident, $scale:expr, $f:literal, $g:literal, $out:literal) => {
        mod $name {
            use super::*;
            const SCALE: fn(u32) -> u128 = $scale;
            proptest! {
                #[test]
                fn mul_to(a in raw64(), b in raw64(), m in mode()) {
                    let (x, y) = ($ty::<$f>::from_raw(a), $ty::<$g>::from_raw(b));
                    let (bits, out): (u32, u32) = ($f + $g, $out);
                    let want = scaled_product(
                        a,
                        b,
                        SCALE(out.saturating_sub(bits)),
                        SCALE(bits.saturating_sub(out)),
                        m,
                    );
                    let got: Option<$ty<$out>> = x.checked_mul_to(y, m);
                    prop_assert_eq!(got.map(|v| v.raw() as i128), fit_far(want));
                    let got: $ty<$out> = x.saturating_mul_to(y, m);
                    prop_assert_eq!(got.raw() as i128, sat64(want));
                }

                #[test]
                fn div_to(a in raw64(), b in raw64(), m in mode()) {
                    let (x, y) = ($ty::<$f>::from_raw(a), $ty::<$g>::from_raw(b));
                    let got: Option<$ty<$out>> = x.checked_div_to(y, m);
                    let clamped: Option<$ty<$out>> = x.saturating_div_to(y, m);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                        prop_assert_eq!(clamped, None);
                    } else {
                        let (up, down): (u32, u32) = ($out + $g, $f);
                        let want = scaled_quotient(
                            a,
                            b,
                            SCALE(up.saturating_sub(down)),
                            SCALE(down.saturating_sub(up)),
                            m,
                        );
                        prop_assert_eq!(got.map(|v| v.raw() as i128), fit_far(want));
                        prop_assert_eq!(clamped.map(|v| v.raw() as i128), Some(sat64(want)));
                    }
                }
            }
        }
    };
}

fn scale2(bits: u32) -> u128 {
    1 << bits
}
fn scale10(digits: u32) -> u128 {
    10u128.pow(digits)
}

to64!(to64_fx_32_32_32, Fx64, scale2, 32u32, 32u32, 32u32);
to64!(to64_fx_40_20_32, Fx64, scale2, 40u32, 20u32, 32u32);
to64!(to64_fx_0_0_62, Fx64, scale2, 0u32, 0u32, 62u32);
to64!(to64_fx_62_62_0, Fx64, scale2, 62u32, 62u32, 0u32);
to64!(to64_fx_62_0_0, Fx64, scale2, 62u32, 0u32, 0u32);
to64!(to64_fx_0_62_62, Fx64, scale2, 0u32, 62u32, 62u32);
to64!(to64_fx_62_62_62, Fx64, scale2, 62u32, 62u32, 62u32);
to64!(to64_fx_17_3_50, Fx64, scale2, 17u32, 3u32, 50u32);
to64!(to64_dec_4_4_4, Dec64, scale10, 4u32, 4u32, 4u32);
to64!(to64_dec_2_6_2, Dec64, scale10, 2u32, 6u32, 2u32);
to64!(to64_dec_0_0_18, Dec64, scale10, 0u32, 0u32, 18u32);
to64!(to64_dec_18_18_0, Dec64, scale10, 18u32, 18u32, 0u32);
to64!(to64_dec_18_18_17, Dec64, scale10, 18u32, 18u32, 17u32);
to64!(to64_dec_18_0_0, Dec64, scale10, 18u32, 0u32, 0u32);
to64!(to64_dec_0_18_18, Dec64, scale10, 0u32, 18u32, 18u32);
to64!(to64_dec_18_18_18, Dec64, scale10, 18u32, 18u32, 18u32);
to64!(to64_dec_12_9_2, Dec64, scale10, 12u32, 9u32, 2u32);

/// A value that fits 32 bits gives the same result through the 64-bit type
/// as through the 32-bit one, when that result fits 32 bits too; where it
/// does not, the 32-bit type has no result.
macro_rules! same_as_32 {
    ($name:ident, $narrow:ident, $wide:ident, $to_wide:ident, $to_narrow:ident, $f:literal, $g:literal, $out:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn functions(a in raw(), b in raw(), m in mode()) {
                    let (x, y) = ($narrow::<$f>::from_raw(a), $narrow::<$f>::from_raw(b));
                    let (wx, wy) = (x.$to_wide(), y.$to_wide());
                    prop_assert_eq!(x.checked_sqrt(m), wx.checked_sqrt(m).and_then(|v| v.$to_narrow()));
                    prop_assert_eq!(x.checked_recip(m), wx.checked_recip(m).and_then(|v| v.$to_narrow()));
                    prop_assert_eq!(x.checked_hypot(y, m), wx.checked_hypot(wy, m).and_then(|v| v.$to_narrow()));
                }

                #[test]
                fn formats(a in raw(), b in raw(), m in mode()) {
                    let (x, y) = ($narrow::<$f>::from_raw(a), $narrow::<$g>::from_raw(b));
                    let (wx, wy) = (x.$to_wide(), y.$to_wide());
                    let narrow: Option<$narrow<$out>> = x.checked_mul_to(y, m);
                    let wide: Option<$wide<$out>> = wx.checked_mul_to(wy, m);
                    prop_assert_eq!(narrow, wide.and_then(|v| v.$to_narrow()));
                    let narrow: Option<$narrow<$out>> = x.checked_div_to(y, m);
                    let wide: Option<$wide<$out>> = wx.checked_div_to(wy, m);
                    prop_assert_eq!(narrow, wide.and_then(|v| v.$to_narrow()));
                }
            }
        }
    };
}

same_as_32!(
    same_as_fx32_16,
    Fx32,
    Fx64,
    to_fx64,
    checked_to_fx32,
    16u32,
    16u32,
    16u32
);
same_as_32!(
    same_as_fx32_0_30,
    Fx32,
    Fx64,
    to_fx64,
    checked_to_fx32,
    0u32,
    30u32,
    30u32
);
same_as_32!(
    same_as_fx32_30_0,
    Fx32,
    Fx64,
    to_fx64,
    checked_to_fx32,
    30u32,
    30u32,
    0u32
);
same_as_32!(
    same_as_fx32_24_8,
    Fx32,
    Fx64,
    to_fx64,
    checked_to_fx32,
    24u32,
    8u32,
    12u32
);
same_as_32!(
    same_as_dec32_4,
    Dec32,
    Dec64,
    to_dec64,
    checked_to_dec32,
    4u32,
    4u32,
    4u32
);
same_as_32!(
    same_as_dec32_0_9,
    Dec32,
    Dec64,
    to_dec64,
    checked_to_dec32,
    0u32,
    9u32,
    9u32
);
same_as_32!(
    same_as_dec32_9_0,
    Dec32,
    Dec64,
    to_dec64,
    checked_to_dec32,
    9u32,
    9u32,
    0u32
);
same_as_32!(
    same_as_dec32_2_3,
    Dec32,
    Dec64,
    to_dec64,
    checked_to_dec32,
    2u32,
    3u32,
    1u32
);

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

/// The signals and the filters of the 64-bit types, against the same exact
/// integer arithmetic as the 32-bit ones, and against the 32-bit ones on
/// the values both hold.
mod wide_signals_filters {
    use safenum::{Integrator64, Linear64, LowPass64, MovingAverage64, SignalDef64};

    use super::*;

    /// A factor: small as in a bus database, or any non-zero raw value.
    fn factor64() -> impl Strategy<Value = i64> {
        prop_oneof![1i64..2000, -2000i64..0, raw64()].prop_filter("not zero", |f| *f != 0)
    }

    /// Samples of a filter: any raw value, or values of a narrow band.
    fn samples64(max: usize) -> impl Strategy<Value = Vec<i64>> {
        prop_oneof![
            proptest::collection::vec(raw64(), 0..max),
            (raw64(), 0i64..50).prop_flat_map(move |(base, width)| {
                proptest::collection::vec(
                    (0..=width).prop_map(move |d| base.saturating_add(d)),
                    0..max,
                )
            }),
        ]
    }

    macro_rules! signal64 {
        ($name:ident, $d:literal) => {
            mod $name {
                use super::*;
                proptest! {
                    #[test]
                    fn decode(r in prop_oneof![bus_raw(), raw64()], f in factor64(), o in raw64()) {
                        let coding = Linear64::<$d>::new(Dec64::from_raw(f), Dec64::from_raw(o)).unwrap();
                        let want = (r as i128) * (f as i128) + (o as i128);
                        let got = coding.checked_decode(r);
                        prop_assert_eq!(got.map(|v| v.raw() as i128), fit64(want));
                        // Encoding a decoded value gives the raw integer back.
                        if let Some(v) = got {
                            for m in MODES {
                                prop_assert_eq!(coding.checked_encode(v, m), Some(r));
                            }
                        }
                    }

                    #[test]
                    fn encode(v in raw64(), f in factor64(), o in raw64(), m in mode()) {
                        let coding = Linear64::<$d>::new(Dec64::from_raw(f), Dec64::from_raw(o)).unwrap();
                        let want = exact_round((v as i128) - (o as i128), f as i128, m);
                        let got = coding.checked_encode(Dec64::from_raw(v), m);
                        prop_assert_eq!(got.map(i128::from), fit64(want));
                    }

                    #[test]
                    fn def(
                        r in -300i64..600, v in -700i64..1400, f in prop_oneof![1i64..6, -5i64..0],
                        o in -50i64..50, lo in -10i64..300, len in -5i64..300,
                        na in proptest::option::of(-10i64..520), err in proptest::option::of(-10i64..520),
                        base in prop_oneof![Just(0i64), Just(1i64 << 40), Just(-(1i64 << 61))],
                        m in mode(),
                    ) {
                        // The same small signal, moved beyond 32 bits by its offset.
                        let o = o + base;
                        let v = v + base;
                        let coding = Linear64::<$d>::new(Dec64::from_raw(f), Dec64::from_raw(o)).unwrap();
                        let def = SignalDef64 { coding, raw_min: lo, raw_max: lo + len, not_available: na, error: err };
                        let reserved = na == Some(r) || err == Some(r);
                        let want = if na == Some(r) {
                            Signal::NotAvailable
                        } else if err == Some(r) {
                            Signal::Error
                        } else if r < lo || r > lo + len {
                            Signal::OutOfRange
                        } else {
                            Signal::Valid(Dec64::from_raw(r * f + o))
                        };
                        prop_assert_eq!(def.decode(r), want);
                        prop_assert_eq!(def.decode(r).is_valid(), !reserved && r >= lo && r <= lo + len);
                        // A value is sent only as a valid raw integer.
                        let q = exact_round((v - o) as i128, f as i128, m) as i64;
                        let sendable = q >= lo && q <= lo + len && na != Some(q) && err != Some(q);
                        let sent = def.checked_encode(Dec64::from_raw(v), m);
                        prop_assert_eq!(sent, sendable.then_some(q));
                        if let Some(q) = sent {
                            prop_assert!(def.decode(q).is_valid());
                        }
                    }

                    /// Any value and coding, the whole raw range: the rounded
                    /// raw integer is sent only if it and its own value fit.
                    #[test]
                    fn def_wide(v in raw64(), f in factor64(), o in raw64(), m in mode()) {
                        let coding = Linear64::<$d>::new(Dec64::from_raw(f), Dec64::from_raw(o)).unwrap();
                        let def = SignalDef64 {
                            coding, raw_min: i64::MIN, raw_max: i64::MAX, not_available: None, error: None,
                        };
                        let q = exact_round((v as i128) - (o as i128), f as i128, m);
                        let back = fit64(q).and_then(|q| fit64(q * (f as i128) + (o as i128)));
                        let sent = def.checked_encode(Dec64::from_raw(v), m);
                        prop_assert_eq!(sent.map(|q| q as i128), back.map(|_| q));
                        if let Some(sent) = sent {
                            prop_assert_eq!(def.decode(sent).valid().map(|x| x.raw() as i128), back);
                        }
                    }
                }
            }
        };
    }

    macro_rules! signal64_narrow {
        ($name:ident, $d:literal) => {
            proptest! {
                /// A coding and a value of 32 bits give the same answers
                /// through either width.
                #[test]
                fn $name(r in bus_raw(), v in raw(), f in factor(), o in raw(), m in mode()) {
                    let narrow = Linear::<$d>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
                    let wide = Linear64::<$d>::new(Dec32::from_raw(f).to_dec64(), Dec32::from_raw(o).to_dec64()).unwrap();
                    if let Some(value) = narrow.checked_decode(r) {
                        prop_assert_eq!(wide.checked_decode(r), Some(value.to_dec64()));
                    }
                    // Where the 32-bit decoding refuses, the value is
                    // beyond 32 bits, or beyond 64.
                    let decoded = wide.checked_decode(r).and_then(Dec64::checked_to_dec32);
                    prop_assert_eq!(decoded, narrow.checked_decode(r));
                    let value = Dec32::<$d>::from_raw(v);
                    prop_assert_eq!(wide.checked_encode(value.to_dec64(), m), Some(narrow.encode(value, m)));
                }
            }
        };
    }

    signal64_narrow!(signal64_narrow_dec0, 0);
    signal64_narrow!(signal64_narrow_dec2, 2);
    signal64_narrow!(signal64_narrow_dec9, 9);

    signal64!(signal64_dec0, 0);
    signal64!(signal64_dec2, 2);
    signal64!(signal64_dec9, 9);
    signal64!(signal64_dec18, 18);

    proptest! {
        /// The recursion of the book, on exact integers: the output is the
        /// rounded state, and the state moves by the sample minus the output.
        #[test]
        fn low_pass64(shift in 0u32..=62, y0 in raw64(), xs in samples64(60), m in mode()) {
            let mut filter = LowPass64::<12>::new(shift, Fx64::from_raw(y0), m).unwrap();
            let mut state = (y0 as i128) << shift;
            let (mut lo, mut hi) = (y0, y0);
            prop_assert_eq!(filter.value().raw(), y0);
            for x in xs {
                state += x as i128 - exact_round(state, 1 << shift, m);
                let want = exact_round(state, 1 << shift, m);
                let got = filter.update(Fx64::from_raw(x)).raw();
                prop_assert_eq!(got as i128, want);
                prop_assert_eq!(filter.value().raw(), got);
                // Between the smallest and the largest value seen so far.
                (lo, hi) = (lo.min(x), hi.max(x));
                prop_assert!(lo <= got && got <= hi);
            }
        }

        /// Against the filter computed without rounding, as an exact
        /// fraction: less than two steps away for `Trunc`, less than one
        /// for `Floor` and `Ceil`, at most one for a nearest mode.
        #[test]
        fn low_pass64_follows_the_exact_filter(
            shift in 0u32..=4, y0 in raw64(), xs in samples64(12), m in mode(),
        ) {
            let mut filter = LowPass64::<12>::new(shift, Fx64::from_raw(y0), m).unwrap();
            // The exact output is num / 2^bits: at most 64 + 44 + 4 bits.
            let (mut num, mut bits) = (y0 as i128, 0u32);
            for x in xs {
                num = num * ((1 << shift) - 1) + ((x as i128) << bits);
                bits += shift;
                let got = filter.update(Fx64::from_raw(x)).raw() as i128;
                let twice_err = 2 * ((got << bits) - num).abs();
                match m {
                    Rounding::Trunc => prop_assert!(twice_err < 4 << bits, "{got} {num} {bits}"),
                    Rounding::Floor | Rounding::Ceil => {
                        prop_assert!(twice_err < 2 << bits, "{got} {num} {bits}")
                    }
                    _ => prop_assert!(twice_err <= 2 << bits, "{got} {num} {bits}"),
                }
            }
        }

        /// A constant input is reached exactly, without overshoot, and kept.
        #[test]
        fn low_pass64_reaches_its_input(shift in 0u32..=6, y0 in raw64(), x in raw64(), m in mode()) {
            let mut filter = LowPass64::<12>::new(shift, Fx64::from_raw(y0), m).unwrap();
            let (mut last, mut steps) = (y0, 0u32);
            while last != x {
                let y = filter.update(Fx64::from_raw(x)).raw();
                let towards = if y0 < x { last <= y && y <= x } else { x <= y && y <= last };
                prop_assert!(towards);
                last = y;
                steps += 1;
                // The bound of the book: 90 times 2^shift samples.
                prop_assert!(steps <= 90 << shift, "{steps}");
            }
            for _ in 0..5 {
                prop_assert_eq!(filter.update(Fx64::from_raw(x)).raw(), x);
            }
        }

        /// Samples of 32 bits give the same outputs through either width,
        /// for the three filters.
        #[test]
        fn filters_narrow(
            shift in 0u32..=30, y0 in raw(), xs in samples(40), m in mode(),
            dt in prop_oneof![1i32..5000, 1i32..=i32::MAX],
            min in prop_oneof![-100_000i32..=0, i32::MIN..=0],
            max in prop_oneof![0i32..100_000, 0i32..=i32::MAX],
        ) {
            let mut narrow = LowPass::<12>::new(shift, Fx32::from_raw(y0), m).unwrap();
            let mut wide = LowPass64::<12>::new(shift, Fx32::from_raw(y0).to_fx64(), m).unwrap();
            let mut mean = MovingAverage::<12, 5>::new();
            let mut mean64 = MovingAverage64::<12, 5>::new();
            let (lo, hi) = (Fx32::<12>::from_raw(min), Fx32::<12>::from_raw(max));
            let step = Fx32::<16>::from_raw(dt);
            let integral = Integrator::new(step, lo, hi);
            let integral64 = Integrator64::new(step.to_fx64(), lo.to_fx64(), hi.to_fx64());
            prop_assert_eq!(integral.is_some(), integral64.is_some());
            let mut both = integral.zip(integral64);
            for x in xs {
                let x = Fx32::<12>::from_raw(x);
                prop_assert_eq!(wide.update(x.to_fx64()), narrow.update(x).to_fx64());
                mean.update(x);
                mean64.update(x.to_fx64());
                prop_assert_eq!(mean64.value(m), mean.value(m).map(Fx32::to_fx64));
                if let Some((a, b)) = both.as_mut() {
                    a.saturating_update(x);
                    b.saturating_update(x.to_fx64());
                    prop_assert_eq!(b.value(m), a.value(m).to_fx64());
                    prop_assert_eq!(b.is_saturated(), a.is_saturated());
                }
            }
        }
    }

    macro_rules! moving_average64 {
        ($name:ident, $n:literal) => {
            proptest! {
                /// The rounded mean of the last samples, at most the window.
                #[test]
                fn $name(xs in samples64(40), m in mode()) {
                    let mut mean = MovingAverage64::<12, $n>::new();
                    prop_assert_eq!(mean.value(m), None);
                    for (k, &x) in xs.iter().enumerate() {
                        mean.update(Fx64::from_raw(x));
                        let window = &xs[(k + 1).saturating_sub($n)..=k];
                        let sum: i128 = window.iter().map(|&v| v as i128).sum();
                        prop_assert_eq!(mean.len(), window.len());
                        let got = mean.value(m).unwrap().raw();
                        prop_assert_eq!(got as i128, exact_round(sum, window.len() as i128, m));
                        let (lo, hi) = (window.iter().min().unwrap(), window.iter().max().unwrap());
                        prop_assert!(*lo <= got && got <= *hi);
                    }
                    // After a reset it behaves as a new window.
                    mean.reset();
                    prop_assert!(mean.is_empty());
                    prop_assert_eq!(mean.value(m), None);
                    let mut fresh = MovingAverage64::<12, $n>::new();
                    for &x in xs.iter().rev() {
                        mean.update(Fx64::from_raw(x));
                        fresh.update(Fx64::from_raw(x));
                        prop_assert_eq!(mean.len(), fresh.len());
                        prop_assert_eq!(mean.value(m), fresh.value(m));
                    }
                }
            }
        };
    }

    moving_average64!(moving_average64_1, 1usize);
    moving_average64!(moving_average64_2, 2usize);
    moving_average64!(moving_average64_5, 5usize);
    moving_average64!(moving_average64_16, 16usize);

    macro_rules! integrator64 {
        ($name:ident, $g:literal) => {
            proptest! {
                /// The exact sum times the step, held between the largest
                /// sums that stay inside the limits, and rounded when read.
                #[test]
                fn $name(
                    dt in prop_oneof![1i64..5000, 1i64..=i64::MAX],
                    min in prop_oneof![-100_000i64..=0, i64::MIN..=0],
                    max in prop_oneof![0i64..100_000, 0i64..=i64::MAX],
                    xs in samples64(40), m in mode(),
                ) {
                    let (lo_raw, hi_raw) = (Fx64::<12>::from_raw(min), Fx64::<12>::from_raw(max));
                    let built = Integrator64::new(Fx64::<$g>::from_raw(dt), lo_raw, hi_raw);
                    let one: i128 = 1 << $g;
                    let lo = exact_round(min as i128 * one, dt as i128, Rounding::Ceil);
                    let hi = exact_round(max as i128 * one, dt as i128, Rounding::Floor);
                    // Refused exactly when no whole step fits on either side.
                    prop_assert_eq!(built.is_some(), lo < hi);
                    let Some(mut integral) = built else { return Ok(()) };
                    let (mut sum, mut free, mut clamped) = (0i128, 0i128, false);
                    prop_assert_eq!(integral.value(m).raw(), 0);
                    for x in xs {
                        integral.saturating_update(Fx64::from_raw(x));
                        free += x as i128;
                        clamped |= sum + x as i128 != (sum + x as i128).clamp(lo, hi);
                        sum = (sum + x as i128).clamp(lo, hi);
                        let got = integral.value(m).raw();
                        prop_assert_eq!(got as i128, exact_round(sum * dt as i128, one, m));
                        prop_assert!(min <= got && got <= max);
                        prop_assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
                        // Until a limit acts, the value is the integral rounded
                        // once: the free sum is then the clamped one.
                        if !clamped {
                            prop_assert_eq!(free, sum);
                        }
                    }
                    integral.reset();
                    prop_assert_eq!(integral.value(m).raw(), 0);
                }
            }
        };
    }

    integrator64!(integrator64_0, 0u32);
    integrator64!(integrator64_10, 10u32);
    integrator64!(integrator64_32, 32u32);
    integrator64!(integrator64_62, 62u32);
}

/// `checked_text` against a text built digit by digit, and against
/// `Display`: the same bytes, `None` for every shorter buffer, nothing
/// written beyond the text.
macro_rules! text_bytes {
    ($name:ident, $d:literal, $digits:literal, $f:literal) => {
        mod $name {
            use super::*;

            proptest! {
                #[test]
                fn dec32(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    let want = decimal_text_ref(r as i128, $d);
                    prop_assert_eq!(&x.to_string(), &want);
                    check_text(&want, Dec32::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
                }

                #[test]
                fn dec64(r in raw64()) {
                    let x = Dec64::<$d>::from_raw(r);
                    let want = decimal_text_ref(r as i128, $d);
                    prop_assert_eq!(&x.to_string(), &want);
                    check_text(&want, Dec64::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
                }

                #[test]
                fn fx_display(r in raw(), m in mode()) {
                    let shown = Fx32::<$f>::from_raw(r).display::<$digits>(m);
                    let want = decimal_text_ref(shown.scaled() as i128, $digits);
                    prop_assert_eq!(&shown.to_string(), &want);
                    check_text(&want, FxDisplay::<$digits>::TEXT_LEN, |buf| shown.checked_text(buf));
                }
            }
        }
    };
}
text_bytes!(text_bytes_0, 0u32, 0u32, 0u32);
text_bytes!(text_bytes_1, 1u32, 9u32, 0u32);
text_bytes!(text_bytes_2, 2u32, 4u32, 16u32);
text_bytes!(text_bytes_9, 9u32, 9u32, 30u32);

/// The digits that only a 64-bit decimal has.
macro_rules! text_bytes_wide {
    ($name:ident, $d:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw64()) {
                let x = Dec64::<$d>::from_raw(r);
                let want = decimal_text_ref(r as i128, $d);
                prop_assert_eq!(&x.to_string(), &want);
                check_text(&want, Dec64::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
            }
        }
    };
}
text_bytes_wide!(text_bytes_wide_10, 10u32);
text_bytes_wide!(text_bytes_wide_18, 18u32);

/// The corners that random operands do not draw: the remainder of `MIN` by
/// the value of raw `-1` is zero although the quotient does not fit, and a
/// dot product on 64 bits whose exact total passes 128 bits is refused.
#[test]
fn euclid_and_dot_corners() {
    macro_rules! min_by_minus_one {
        ($($ty:ty),*) => {$(
            let minus = <$ty>::from_raw(-1);
            assert_eq!(<$ty>::MIN.checked_rem_euclid(minus), Some(<$ty>::ZERO));
            assert_eq!(<$ty>::MIN.checked_div_euclid(minus), None);
            assert_eq!(<$ty>::ONE.checked_rem_euclid(<$ty>::ZERO), None);
            assert_eq!(<$ty>::ONE.checked_div_euclid(<$ty>::ZERO), None);
        )*};
    }
    min_by_minus_one!(Dec32<2>, Fx32<24>, Dec64<4>, Fx64<40>);

    let (d, f) = ([Dec64::<4>::MIN; 4], [Fx64::<40>::MIN; 4]);
    assert_eq!(Dec64::checked_dot(&d, &d, Rounding::Floor), None);
    assert_eq!(Fx64::checked_dot(&f, &f, Rounding::Floor), None);
    // Two products of 2^126 fit 128 bits; the total is still far outside.
    assert_eq!(Fx64::checked_dot(&f[..2], &f[..2], Rounding::Floor), None);
    // On 32 bits the total always fits 128 bits; at scale one it can pass 64.
    let (d, f) = ([Dec32::<0>::MIN; 4], [Fx32::<0>::MIN; 4]);
    assert_eq!(Dec32::checked_dot(&d, &d, Rounding::Floor), None);
    assert_eq!(Fx32::checked_dot(&f, &f, Rounding::Floor), None);
}

/// The sign helpers at zero and at the ends of the range, which random
/// operands rarely draw.
#[test]
fn sign_corners() {
    macro_rules! corners {
        ($($ty:ty),*) => {$(
            let (zero, min, max) = (<$ty>::ZERO, <$ty>::MIN, <$ty>::MAX);
            assert!(zero.is_zero() && !zero.is_negative() && zero.signum() == 0);
            assert!(!min.is_zero() && min.is_negative() && min.signum() == -1);
            assert!(!max.is_zero() && !max.is_negative() && max.signum() == 1);
            assert_eq!(min.saturating_neg(), max);
            assert_eq!(min.saturating_abs(), max);
            assert_eq!(zero.saturating_neg(), zero);
            assert_eq!(min.checked_abs_diff(max), None);
            assert_eq!(min.saturating_abs_diff(max), max);
            assert_eq!(zero.checked_abs_diff(max), Some(max));
            assert_eq!(max.midpoint(max, Rounding::Floor), max);
            assert_eq!(min.midpoint(min, Rounding::Ceil), min);
        )*};
    }
    corners!(Dec32<2>, Fx32<24>, Dec64<4>, Fx64<40>);
}
