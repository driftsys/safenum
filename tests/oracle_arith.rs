//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the exact and the rounded arithmetic of the 32-bit types.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::{exact_round, exact_round_wide, fit, fit64, is_rounded_quotient, sat, sat64};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, Rounding, div_round};
use strategy::*;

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
