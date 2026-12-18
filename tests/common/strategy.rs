// Not a module of `common`: the fuzz targets include `common` and have no
// proptest. Each oracle file includes this one by path.
#![allow(dead_code)]

//! Strategies and small references shared by the oracle tests
//! (`tests/oracle_*.rs`).

use crate::common::MODES;
use proptest::prelude::*;
use safenum::Rounding;

pub fn mode() -> impl Strategy<Value = Rounding> {
    prop::sample::select(MODES.to_vec())
}

/// Mix of uniform values and values near the edges.
pub fn raw() -> impl Strategy<Value = i32> {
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

/// A weight in `[0, scale]`, biased to the ends and the middle.
pub fn weight(scale: i32) -> impl Strategy<Value = i32> {
    prop_oneof![
        0..=scale,
        Just(0),
        Just(scale),
        Just(scale / 2),
        (0..=3i32).prop_map(move |k| (scale - k).max(0)),
    ]
}

/// A table of up to eight strictly increasing points and an abscissa. The
/// values are arbitrary or within a few steps of each other (so that ties
/// and exact interior values occur); the abscissa is inside the table, at a
/// point, next to a point, at a midpoint, or anywhere.
pub fn table() -> impl Strategy<Value = (Vec<i32>, Vec<i32>, i32)> {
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

/// Divisors that make the quotient land near the edges as well as inside.
pub fn divisor() -> impl Strategy<Value = i32> {
    prop_oneof![
        raw(),
        -70_000i32..70_000,
        (0u32..31).prop_map(|k| 1i32 << k),
        (0u32..32).prop_map(|k| (-1i32) << k)
    ]
}

/// A factor: small as in a bus database, or any non-zero raw value.
pub fn factor() -> impl Strategy<Value = i32> {
    prop_oneof![1i32..2000, -2000i32..0, raw()].prop_filter("not zero", |f| *f != 0)
}

/// A base and an exponent for an integer power: any pair, small pairs
/// (where the result is often exact), and bases beside one with an
/// exponent large enough to move the result across the whole range.
pub fn powi_arg(den: u64) -> impl Strategy<Value = (i32, i32)> {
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

/// Arguments for the power with an exponent of the same format: any
/// positive base with a moderate exponent, any pair, bases beside one with
/// exponents that reach the whole range, and exact powers (a base
/// `(s / t)^b` with an exponent `n / b`).
pub fn pow_arg(den: u64) -> impl Strategy<Value = (i32, i32)> {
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

/// Arguments for the arctangent: any raw value, the small ones, and the
/// multiples of a common factor, whose quotients repeat.
pub fn atan_arg() -> impl Strategy<Value = i32> {
    prop_oneof![
        3 => raw(),
        2 => -200i32..=200,
        2 => (-130i32..=130, 0u32..24).prop_map(|(k, s)| k << s),
        1 => (-130i32..=130, 0u32..24, -1i32..=1).prop_map(|(k, s, e)| (k << s) + e),
    ]
}

pub fn mirror(m: Rounding) -> Rounding {
    match m {
        Rounding::Floor => Rounding::Ceil,
        Rounding::Ceil => Rounding::Floor,
        other => other,
    }
}

/// Raw values of the 64-bit types: uniform, small, of 32 bits, beside the
/// ends and beside every power of two and of ten.
pub fn raw64() -> impl Strategy<Value = i64> {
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
