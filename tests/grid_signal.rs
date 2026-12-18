//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: signals and filters, on 32 and 64 bits.

#[path = "common/big.rs"]
mod big;
#[path = "common/faithful.rs"]
mod faithful;
#[cfg(feature = "float")]
#[path = "common/float.rs"]
mod float;
#[macro_use]
#[path = "common/grid.rs"]
mod shared;
#[path = "common/wide.rs"]
mod wide;

use Rounding::*;
use safenum::{
    Dec32, Dec64, Fx32, Fx64, Integrator, Integrator64, Linear, Linear64, LowPass, LowPass64,
    MovingAverage, MovingAverage64, Rounding, Signal, SignalDef64,
};
use shared::*;

/// The linear coding of a signal in every decimal format: decoding is the
/// exact `raw * factor + offset`, encoding the rounded quotient, and
/// encoding a decoded value gives the raw integer back.
fn signal_chk<const D: u32>() {
    let ps = pairs(D as u64 * 5003 + 13);
    let factors = [1, -1, 2, -3, 5, 75, -100, 1000, 65_536, i32::MAX, i32::MIN];
    for (k, &(a, b)) in ps.iter().enumerate() {
        let f = factors[k % factors.len()];
        let coding = Linear::<D>::new(Dec32::from_raw(f), Dec32::from_raw(b)).expect("non-zero");
        // Raw integers of 32 bits, and some far beyond.
        for raw in [
            a as i64,
            a as i64 - b as i64,
            (a as i64) << 20,
            a as i64 / 1000,
        ] {
            let exact = raw as i128 * f as i128 + b as i128;
            let got = coding.checked_decode(raw);
            assert_eq!(
                got.map(|v| v.raw()),
                fits(exact).then_some(exact as i32),
                "decode D={D} f={f} o={b} raw={raw}"
            );
            if let Some(v) = got {
                for m in MODES {
                    assert_eq!(coding.encode(v, m), raw, "round trip D={D} f={f} o={b}");
                }
            }
        }
        for m in MODES {
            let want = rnd(a as i128 - b as i128, f as i128, m);
            assert_eq!(
                coding.encode(Dec32::from_raw(a), m) as i128,
                want,
                "encode D={D} f={f} o={b} v={a} {m:?}"
            );
        }
        // The text of a signal: that of its value, in a field or not, or
        // the word of its state, to the right like a number.
        let v = Dec32::<D>::from_raw(a);
        let w = k % 20;
        assert_eq!(Signal::Valid(v).to_string(), v.to_string());
        assert_eq!(format!("{:w$}", Signal::Valid(v)), format!("{v:w$}"));
        for (state, word) in [
            (Signal::<Dec32<D>>::NotAvailable, "not available"),
            (Signal::Error, "error"),
            (Signal::OutOfRange, "out of range"),
        ] {
            assert_eq!(state.to_string(), word, "D={D}");
            assert_eq!(format!("{state:w$}"), format!("{word:>w$}"), "D={D} w={w}");
            assert_eq!(format!("{state:^w$}"), format!("{word:^w$}"), "D={D} w={w}");
        }
    }
}

#[test]
fn grid_signal() {
    each!(signal_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

/// The low-pass filter for one shift: three samples from every pair of the
/// grid, against the recursion on exact integers, with the range of the
/// output and its distance to the exact filter.
fn low_pass_chk(shift: u32) {
    let one = p2(shift);
    for (y0, x) in pairs(0xF117 + shift as u64) {
        for m in MODES {
            let mut filter = LowPass::<20>::new(shift, Fx32::from_raw(y0), m).unwrap();
            let (lo, hi) = (y0.min(x), y0.max(x));
            let mut state = y0 as i128 * one;
            // The exact filter after n samples, times 2^(n shift).
            let (mut exact, mut scale) = (y0 as i128, 1i128);
            for _ in 0..3 {
                state += x as i128 - rnd(state, one, m);
                let got = filter.update(Fx32::from_raw(x)).raw();
                assert_eq!(got as i128, rnd(state, one, m), "{y0} {x} {shift} {m:?}");
                assert!(lo <= got && got <= hi, "{y0} {x} {shift} {m:?}");
                exact = exact * (one - 1) + x as i128 * scale;
                scale *= one;
                let err = (got as i128 * scale - exact).abs();
                match m {
                    Trunc => assert!(err < 2 * scale, "{y0} {x} {shift} {m:?}"),
                    Floor | Ceil => assert!(err < scale, "{y0} {x} {shift} {m:?}"),
                    _ => assert!(err <= scale, "{y0} {x} {shift} {m:?}"),
                }
            }
        }
    }
}

/// The integrator for one format of the step: limits and samples from the
/// grid, against the clamped exact sum.
fn integrator_chk<const G: u32>() {
    let one = p2(G);
    let g = small_grid();
    let steps = [1, 2, 3, 1000, 1 << 16, i32::MAX];
    for (k, &(a, b)) in pairs(0x1A7E + G as u64).iter().enumerate().take(4000) {
        let dt = steps[k % steps.len()];
        let (min, max) = (a.min(0), b.max(0));
        let lo = rnd(min as i128 * one, dt as i128, Ceil);
        let hi = rnd(max as i128 * one, dt as i128, Floor);
        let built = Integrator::<20>::new(
            Fx32::<G>::from_raw(dt),
            Fx32::from_raw(min),
            Fx32::from_raw(max),
        );
        // Refused exactly when no whole step fits on either side.
        assert_eq!(built.is_some(), lo < hi, "{dt} {min} {max}");
        let Some(mut integral) = built else { continue };
        let mut sum = 0i128;
        for j in 0..4 {
            let x = [a, b, g[(k + j) % g.len()], g[(7 * k + j) % g.len()]][j];
            integral.saturating_update(Fx32::from_raw(x));
            sum = (sum + x as i128).clamp(lo, hi);
            assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
            for m in MODES {
                let got = integral.value(m).raw();
                assert_eq!(
                    got as i128,
                    rnd(sum * dt as i128, one, m),
                    "{dt} {min} {max} {m:?}"
                );
                assert!(min <= got && got <= max, "{dt} {min} {max} {m:?}");
            }
        }
    }
    // A step that is not positive, or limits that do not hold zero.
    for dt in [0, -1, i32::MIN] {
        assert!(Integrator::<20>::new(Fx32::<G>::from_raw(dt), Fx32::MIN, Fx32::MAX).is_none());
    }
    let dt = Fx32::<G>::from_raw(1);
    assert!(Integrator::<20>::new(dt, Fx32::from_raw(1), Fx32::MAX).is_none());
    assert!(Integrator::<20>::new(dt, Fx32::MIN, Fx32::from_raw(-1)).is_none());
}

/// The moving average over `N` samples, sliding along the grid.
fn moving_average_chk<const N: usize>() {
    let g = grid();
    let mut mean = MovingAverage::<20, N>::new();
    for (k, &x) in g.iter().chain(g.iter().rev()).enumerate() {
        mean.update(Fx32::from_raw(x));
        let both: Vec<i32> = g.iter().chain(g.iter().rev()).copied().collect();
        let window = &both[(k + 1).saturating_sub(N)..=k];
        let sum: i128 = window.iter().map(|&v| v as i128).sum();
        for m in MODES {
            let got = mean.value(m).unwrap().raw();
            assert_eq!(got as i128, rnd(sum, window.len() as i128, m), "{k} {m:?}");
        }
    }
}

/// Every shift of the low-pass filter, every format of the integrator's
/// step, and windows from one sample to more than the grid holds.
#[test]
fn grid_filters() {
    for shift in 0..=30 {
        low_pass_chk(shift);
    }
    assert!(LowPass::<20>::new(31, Fx32::ZERO, Floor).is_none());
    each!(
        integrator_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
    each!(moving_average_chk, [1, 2, 3, 4, 7, 8, 64, 1000, 4096]);
}

/// Pairs of the 64-bit grid: one value against a few others, so that both
/// ends and both signs meet.
fn pairs64(seed: u64) -> Vec<(i64, i64)> {
    let g = grid64(seed);
    let mut out = Vec::new();
    for (k, &a) in g.iter().enumerate() {
        for j in [0, 1, 5, 31, 77, 139] {
            out.push((a, g[(k * 7 + j) % g.len()]));
        }
        out.push((a, g[g.len() - 1 - k]));
    }
    out
}

/// The 64-bit linear coding of a signal in one decimal format: decoding is
/// the exact `raw * factor + offset`, encoding the rounded quotient when it
/// fits, and encoding a decoded value gives the raw integer back.
fn signal64_chk<const D: u32>() {
    let factors = [1, -1, 2, -3, 5, 75, -100, 1000, 1 << 40, i64::MAX, i64::MIN];
    for (k, &(a, b)) in pairs64(D as u64 * 5003 + 13).iter().enumerate() {
        let f = factors[k % factors.len()];
        let coding = Linear64::<D>::new(Dec64::from_raw(f), Dec64::from_raw(b)).expect("non-zero");
        for raw in [a, a.wrapping_sub(b), a >> 20, a / 1000] {
            let exact = raw as i128 * f as i128 + b as i128;
            let got = coding.checked_decode(raw);
            assert_eq!(
                got.map(|v| v.raw()),
                fit64(exact),
                "decode D={D} f={f} o={b} raw={raw}"
            );
            if let Some(v) = got {
                for m in MODES {
                    assert_eq!(
                        coding.checked_encode(v, m),
                        Some(raw),
                        "round trip D={D} f={f} o={b}"
                    );
                }
            }
        }
        for m in MODES {
            let want = rnd(a as i128 - b as i128, f as i128, m);
            assert_eq!(
                coding.checked_encode(Dec64::from_raw(a), m),
                fit64(want),
                "encode D={D} f={f} o={b} v={a} {m:?}"
            );
            // The description sends it only if it reads back as a value.
            let def = SignalDef64 {
                coding,
                raw_min: i64::MIN,
                raw_max: i64::MAX,
                not_available: Some(a),
                error: None,
            };
            let back =
                fit64(want).filter(|q| *q != a && fits64(*q as i128 * f as i128 + b as i128));
            assert_eq!(def.checked_encode(Dec64::from_raw(a), m), back);
        }
    }
}

#[test]
fn grid_signal64() {
    each!(
        signal64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
}

/// The 64-bit low-pass filter for one shift: three samples from pairs of
/// the grid, against the recursion on exact integers, with the range of
/// the output and, while it fits 128 bits, its distance to the exact
/// filter.
fn low_pass64_chk(shift: u32) {
    let one = 1i128 << shift;
    for (y0, x) in pairs64(0xF117 + shift as u64) {
        for m in MODES {
            let mut filter = LowPass64::<20>::new(shift, Fx64::from_raw(y0), m).unwrap();
            let (lo, hi) = (y0.min(x), y0.max(x));
            let mut state = y0 as i128 * one;
            // The exact filter after n samples, times 2^(n shift).
            let (mut exact, mut scale) = (y0 as i128, 1i128);
            for _ in 0..3 {
                state += x as i128 - rnd(state, one, m);
                let got = filter.update(Fx64::from_raw(x)).raw();
                assert_eq!(got as i128, rnd(state, one, m), "{y0} {x} {shift} {m:?}");
                assert!(lo <= got && got <= hi, "{y0} {x} {shift} {m:?}");
                if shift > 20 {
                    continue;
                }
                exact = exact * (one - 1) + x as i128 * scale;
                scale *= one;
                let err = (got as i128 * scale - exact).abs();
                match m {
                    Trunc => assert!(err < 2 * scale, "{y0} {x} {shift} {m:?}"),
                    Floor | Ceil => assert!(err < scale, "{y0} {x} {shift} {m:?}"),
                    _ => assert!(err <= scale, "{y0} {x} {shift} {m:?}"),
                }
            }
        }
    }
}

/// The 64-bit integrator for one format of the step: limits and samples
/// from the grid, against the clamped exact sum.
fn integrator64_chk<const G: u32>() {
    let one = 1i128 << G;
    let g = grid64(0x1A7F);
    let steps = [1, 2, 3, 1000, 1 << 16, 1 << 40, i64::MAX];
    for (k, &(a, b)) in pairs64(0x1A7E + G as u64).iter().enumerate() {
        let dt = steps[k % steps.len()];
        let (min, max) = (a.min(0), b.max(0));
        let lo = rnd(min as i128 * one, dt as i128, Ceil);
        let hi = rnd(max as i128 * one, dt as i128, Floor);
        let built = Integrator64::<20>::new(
            Fx64::<G>::from_raw(dt),
            Fx64::from_raw(min),
            Fx64::from_raw(max),
        );
        // Refused exactly when no whole step fits on either side.
        assert_eq!(built.is_some(), lo < hi, "{dt} {min} {max}");
        let Some(mut integral) = built else { continue };
        let mut sum = 0i128;
        for j in 0..4 {
            let x = [a, b, g[(k + j) % g.len()], g[(7 * k + j) % g.len()]][j];
            integral.saturating_update(Fx64::from_raw(x));
            sum = (sum + x as i128).clamp(lo, hi);
            assert_eq!(integral.is_saturated(), sum == lo || sum == hi);
            for m in MODES {
                let got = integral.value(m).raw();
                assert_eq!(
                    got as i128,
                    rnd(sum * dt as i128, one, m),
                    "{dt} {min} {max} {m:?}"
                );
                assert!(min <= got && got <= max, "{dt} {min} {max} {m:?}");
            }
        }
    }
    // A step that is not positive, or limits that do not hold zero.
    for dt in [0, -1, i64::MIN] {
        assert!(Integrator64::<20>::new(Fx64::<G>::from_raw(dt), Fx64::MIN, Fx64::MAX).is_none());
    }
    let dt = Fx64::<G>::from_raw(1);
    assert!(Integrator64::<20>::new(dt, Fx64::from_raw(1), Fx64::MAX).is_none());
    assert!(Integrator64::<20>::new(dt, Fx64::MIN, Fx64::from_raw(-1)).is_none());
}

/// The 64-bit moving average over `N` samples, sliding along the grid.
fn moving_average64_chk<const N: usize>() {
    let g = grid64(0xA7E6);
    let both: Vec<i64> = g.iter().chain(g.iter().rev()).copied().collect();
    let mut mean = MovingAverage64::<20, N>::new();
    for (k, &x) in both.iter().enumerate() {
        mean.update(Fx64::from_raw(x));
        let window = &both[(k + 1).saturating_sub(N)..=k];
        let sum: i128 = window.iter().map(|&v| v as i128).sum();
        for m in MODES {
            let got = mean.value(m).unwrap().raw();
            assert_eq!(got as i128, rnd(sum, window.len() as i128, m), "{k} {m:?}");
        }
    }
}

/// Every shift of the 64-bit low-pass filter, every format of the
/// integrator's step, and windows from one sample to more than the grid
/// holds.
#[test]
fn grid_filters64() {
    for shift in 0..=62 {
        low_pass64_chk(shift);
    }
    assert!(LowPass64::<20>::new(63, Fx64::ZERO, Floor).is_none());
    each!(
        integrator64_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
    each!(moving_average64_chk, [1, 2, 3, 4, 7, 8, 64, 1000]);
}
