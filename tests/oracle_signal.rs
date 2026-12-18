//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: signals and filters, on 32 and 64 bits.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::{MODES, exact_round, fit, fit64};
use proptest::prelude::*;
use safenum::{
    Dec32, Dec64, Fx32, Fx64, Integrator, Linear, LowPass, MovingAverage, Rounding, Signal,
    SignalDef,
};
use strategy::*;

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

signal!(signal_0, 0u32);

signal!(signal_2, 2u32);

signal!(signal_9, 9u32);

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
