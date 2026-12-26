//! Deterministic grids: every point is checked against an exact reference.
//!
//! This file: the saturating forms of the operations that only fail on an
//! overflow, on the four types, over the values around zero, around one and
//! at the two ends, in every rounding mode.

#[path = "common/big.rs"]
mod big;
#[path = "common/grid.rs"]
mod grid;
use grid::MODES;
use safenum::{Dec32, Dec64, Fx32, Fx64};

macro_rules! saturating_grid {
    ($name:ident, $ty:ident, $int:ty, $n:literal, $up:literal, $down:literal, $scale:expr, $ratio:expr) => {
        #[test]
        fn $name() {
            type X = $ty<$n>;
            const LO: i128 = <$int>::MIN as i128;
            const HI: i128 = <$int>::MAX as i128;
            let scale: i128 = $scale;
            let ratio: i128 = $ratio;
            // Around zero, around one and its multiples, and at the two ends.
            let mut raws: Vec<$int> = Vec::new();
            for centre in [
                0,
                scale,
                -scale,
                2 * scale,
                12 * scale,
                -12 * scale,
                HI / ratio,
                LO / ratio,
                HI / 2,
                LO / 2,
            ] {
                for d in -2..=2 {
                    raws.push((centre + d).clamp(LO, HI) as $int);
                }
            }
            for d in 0..=3 {
                raws.push((HI - d) as $int);
                raws.push((LO + d) as $int);
            }
            let x = X::from_raw;

            for &a in &raws {
                assert_eq!(
                    X::saturating_from_int(a).raw() as i128,
                    (a as i128 * scale).clamp(LO, HI),
                    "from_int {a}"
                );
                assert_eq!(X::saturating_sum(&[x(a)]), x(a));
                for &b in &raws {
                    assert_eq!(
                        x(a).saturating_mul_int(b).raw() as i128,
                        (a as i128 * b as i128).clamp(LO, HI),
                        "mul_int {a} {b}"
                    );
                    for c in [a, b, <$int>::MAX, <$int>::MIN] {
                        let want = (a as i128 + b as i128 + c as i128).clamp(LO, HI);
                        assert_eq!(
                            X::saturating_sum(&[x(a), x(b), x(c)]).raw() as i128,
                            want,
                            "sum {a} {b} {c}"
                        );
                    }
                }
                for m in MODES {
                    assert_eq!(
                        x(a).saturating_rescale::<$up>(m).raw() as i128,
                        (a as i128 * ratio).clamp(LO, HI),
                        "rescale {a} {m:?}"
                    );
                    assert_eq!(
                        Some(x(a).saturating_rescale::<$down>(m)),
                        x(a).checked_rescale::<$down>(m)
                    );
                    for (name, sat, checked) in [
                        ("exp", x(a).saturating_exp(m), x(a).checked_exp(m)),
                        ("exp2", x(a).saturating_exp2(m), x(a).checked_exp2(m)),
                        ("exp10", x(a).saturating_exp10(m), x(a).checked_exp10(m)),
                    ] {
                        match checked {
                            Some(v) => assert_eq!(sat, v, "{name} {a} {m:?}"),
                            None => {
                                assert!(a > 0, "{name} {a} {m:?}");
                                assert_eq!(sat, X::MAX, "{name} {a} {m:?}");
                            }
                        }
                    }
                    for &b in &raws {
                        let sat = x(a).saturating_hypot(x(b), m);
                        match x(a).checked_hypot(x(b), m) {
                            Some(v) => assert_eq!(sat, v, "hypot {a} {b} {m:?}"),
                            None => {
                                let n = (a as i128).unsigned_abs().pow(2)
                                    + (b as i128).unsigned_abs().pow(2);
                                assert!(n > (HI as u128).pow(2), "hypot {a} {b} {m:?}");
                                assert_eq!(sat, X::MAX, "hypot {a} {b} {m:?}");
                            }
                        }
                    }
                }
            }
            // The largest exponential is reached, not only passed.
            assert_eq!(X::MAX.saturating_exp(MODES[0]), X::MAX);
            assert_eq!(X::saturating_sum(&[]), X::ZERO);
        }
    };
}

saturating_grid!(fx32_16, Fx32, i32, 16, 24, 3, 1i128 << 16, 1i128 << 8);
saturating_grid!(fx32_0, Fx32, i32, 0, 30, 0, 1i128, 1i128 << 30);
saturating_grid!(fx32_30, Fx32, i32, 30, 30, 7, 1i128 << 30, 1i128);
saturating_grid!(dec32_4, Dec32, i32, 4, 6, 1, 10i128.pow(4), 100i128);
saturating_grid!(dec32_0, Dec32, i32, 0, 9, 0, 1i128, 10i128.pow(9));
saturating_grid!(dec32_9, Dec32, i32, 9, 9, 2, 10i128.pow(9), 1i128);
saturating_grid!(fx64_16, Fx64, i64, 16, 24, 3, 1i128 << 16, 1i128 << 8);
saturating_grid!(fx64_0, Fx64, i64, 0, 62, 0, 1i128, 1i128 << 62);
saturating_grid!(fx64_62, Fx64, i64, 62, 62, 7, 1i128 << 62, 1i128);
saturating_grid!(dec64_4, Dec64, i64, 4, 6, 1, 10i128.pow(4), 100i128);
saturating_grid!(dec64_0, Dec64, i64, 0, 18, 0, 1i128, 10i128.pow(18));
saturating_grid!(dec64_18, Dec64, i64, 18, 18, 2, 10i128.pow(18), 1i128);

/// The 64-bit value brought back to 32 bits: the raw value, clamped.
#[test]
fn narrowing() {
    let (lo, hi) = (i64::from(i32::MIN), i64::from(i32::MAX));
    for centre in [0, lo, hi, 2 * lo, 2 * hi] {
        for d in -3..=3 {
            let w = centre + d;
            assert_eq!(
                i64::from(Fx64::<16>::from_raw(w).saturating_to_fx32().raw()),
                w.clamp(lo, hi)
            );
            assert_eq!(
                i64::from(Dec64::<4>::from_raw(w).saturating_to_dec32().raw()),
                w.clamp(lo, hi)
            );
        }
    }
    for w in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
        assert_eq!(
            i64::from(Fx64::<0>::from_raw(w).saturating_to_fx32().raw()),
            w.clamp(lo, hi)
        );
        assert_eq!(
            i64::from(Dec64::<9>::from_raw(w).saturating_to_dec32().raw()),
            w.clamp(lo, hi)
        );
    }
}
